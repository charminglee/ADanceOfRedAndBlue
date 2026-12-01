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


from .board.track import TRACK_FLOOR_BASE
from .packing import WORD_BASE, pack_render_word


JUDGMENT_LIMIT = 5
JUDGMENT_DURATION = 0.8
_FLOOR_BIAS = 6
_LABEL_BASE = 1 << 13


def pack_board_frame(frame, layout, step, judgments, now):
    """
    在棋盘数据的空余位写入判定。每条保留 6 位透明度、4 位等级和 3 位相对落砖序号。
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
    tempo = pack_render_word((int(feedback[0]), third + _LABEL_BASE * (fifth % 128)))
    clock = pack_render_word((int(track[2]), fifth // 128), 1 << 24)
    floor = pack_render_word((step, fourth % 4096), TRACK_FLOOR_BASE)
    planet_x = int(round(orbit[0] * 10000.0)) + 30000
    planet_y = int(round(orbit[1] * 10000.0)) + 30000
    packed_orbit = (
        pack_render_word((planet_x, first), 1 << 16),
        pack_render_word((planet_y, second + _LABEL_BASE * (fourth // 4096)), 1 << 16),
    )
    return session, (tempo,) + feedback[1:], track[:2] + (clock, floor), packed_orbit + orbit[2:]
