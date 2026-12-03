# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
将近期判定等级、持续时间和目标地砖编码到棋盘帧数据，为地砖反馈提供着色器参数。
"""


from math import ldexp

from .board.track import TRACK_FLOOR_BASE
from .packing import WORD_BASE, pack_render_word, replace_render_bits


JUDGMENT_LIMIT = 5
JUDGMENT_DURATION = 0.8
_FLOOR_BIAS = 6
_LABEL_BASE = 1 << 13


def pack_board_frame(frame, layout, step, judgments, now, background_tick):
    """
    在棋盘数据的空余位写入判定和 14 位背景时间。
    """
    labels = []
    rank = layout.judgment_ranks[step]
    for at, floor, grade in judgments:
        age = max(0.0, now - at) / JUDGMENT_DURATION
        offset = layout.judgment_ranks[floor] - rank + _FLOOR_BIAS
        # 旁观进度跳转后，已超出当前落砖范围的旧反馈不再绘制。
        if age < 1.0 and 0 <= offset < 8:
            opacity = max(1, int(round((1.0 - age ** 3) * 63.0)))
            labels.append(int(grade) + 16 * opacity + WORD_BASE * offset)
    labels.extend([0] * (JUDGMENT_LIMIT - len(labels)))
    first, second, third, fourth, fifth = labels
    session, feedback, track, orbit = frame

    # 第四条拆入当前砖号和绕行球 Y，第五条拆入曲目时钟和节奏图标。
    tempo = pack_render_word((int(feedback[0]) + 32 * (background_tick % 32), third + _LABEL_BASE * (fifth % 128)))
    clock = pack_render_word((int(track[2]), fifth // 128), 1 << 24)
    floor = pack_render_word((step, fourth % 4096), TRACK_FLOOR_BASE)
    planet_x = int(round(orbit[0] * 10000.0)) + 30000
    planet_y = int(round(orbit[1] * 10000.0)) + 30000
    # 背景时间低 8 位依次占用节奏图标、镜头和绕行球 X 的空位。镜头字第 28 位对应指数加 32。
    camera = ldexp(session[2], 32 * (background_tick // 32 % 4))
    x = pack_render_word((planet_x, first + _LABEL_BASE * (background_tick // 128 % 2)), 1 << 16)
    y = pack_render_word((planet_y, second + _LABEL_BASE * (fourth // 4096)), 1 << 16)
    # 高 6 位借用这六个编码值的符号，原字段均按绝对值解码。
    camera, tempo, clock, floor, x, y = (
        -word if background_tick & (256 << index) else word
        for index, word in enumerate((camera, tempo, clock, floor, x, y))
    )
    return (
        (session[0], session[1], camera, session[3]),
        (tempo,) + feedback[1:],
        track[:2] + (clock, floor),
        (x, y) + orbit[2:],
    )


def pack_board_flight_tail(frame, path, timing):
    """
    借用开局时空闲的判定和误触字段，保留完整的公转拖尾和飞行余尾。
    """
    session, feedback, track, orbit = frame
    heading, start, finish, guide = path
    age, duration, flags = timing

    # 五个判定字段各有十三位，余尾时钟分布在落点和引导点字段的高位。
    first = heading[0] + WORD_BASE * flags
    second = finish[0] + WORD_BASE * (age % 8)
    third = finish[1] + WORD_BASE * (age // 8 % 8)
    fourth = guide[0] + WORD_BASE * (age // 64 % 8)
    fifth = guide[1] + WORD_BASE * (age // 512)

    return (
        (replace_render_bits(session[0], 10, 10, duration),) + session[1:],
        (
            replace_render_bits(feedback[0], 10, 20, third + _LABEL_BASE * (fifth % 128)),
            feedback[1], -pack_render_word(start), feedback[3],
        ),
        track[:2] + (
            replace_render_bits(track[2], 24, 6, fifth // 128),
            replace_render_bits(track[3], TRACK_FLOOR_BASE.bit_length() - 1, 12, fourth % 4096),
        ),
        (
            replace_render_bits(orbit[0], 16, 13, first),
            replace_render_bits(orbit[1], 16, 14, second + _LABEL_BASE * (fourth // 4096)),
        ) + orbit[2:],
    )
