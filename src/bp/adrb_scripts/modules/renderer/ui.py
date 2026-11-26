# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


import math

from ...common.constant import ScreenMode
from ..arcade.calibration import CalibrationPhase, TAU
from .packing import WORD_BASE, pack_render_word, pack_screen_word


def calibration_frame(notice, active, calibration):
    """
    把校准页面与最多十五个取样点编码为渲染参数。
    """
    session = (pack_screen_word(ScreenMode.CALIBRATION), 0.0, notice, 0.0)
    if not active:
        return session, (float(CalibrationPhase.OBSERVING), 0.0, 0.0, 0.0)
    if calibration[0] == CalibrationPhase.READY:
        return session, tuple(float(value) for value in calibration)

    phase, milliseconds, rank, heading, mean_heading, samples = calibration
    if phase != CalibrationPhase.SAMPLING:
        return session, (float(phase), float(milliseconds), float(rank), 0.0)

    # 每个取样点使用 10 位角度和 1 位离群标记，两个点放在一个浮点数中。
    marks = [int(angle * 1024.0 / TAU) % 1024 + 1024 * int(outlier) for angle, outlier in samples]
    marks.extend([0] * (16 - len(marks)))
    packed = tuple(float(marks[i] + 2048 * marks[i + 1]) for i in range(0, 16, 2))
    return (
        session[:3] + (heading,),
        (float(phase), float(milliseconds), float(len(samples)), mean_heading),
        packed[:4],
        packed[4:],
    )


def clear_frame(result, song_label, tempo_frame):
    """
    复用通关后空出的粒子、错误位置和判定参数传送结算数据。
    """
    packs = []
    for index in range(0, 6, 2):
        first, second = (min(value, 32767) for value in result[index:index + 2])
        packs.append(pack_render_word((first % WORD_BASE, first // WORD_BASE + 32 * (second % 32), second // 32)))
    feedback = (float(song_label * 32 + tempo_frame), float(result[6]), packs[2], float(result[7]))
    return packs[:2], feedback


def overlay_frame(mode, song_time, opening, count_in, arc, now, grade, feedback_at, x_score):
    """
    把开场、停顿倒数和判定文字编码到屏幕反馈参数。
    """
    stage = 0
    if mode == ScreenMode.PLAY:
        if opening and song_time < opening.target:
            left = int(math.ceil((opening.target - song_time) / opening.initial_beat - 1e-8))
            if 0 < left <= min(count_in, 4):
                stage = left - 1 or 5
        if arc and arc.countdown and arc.start <= song_time < arc.motion_start:
            left = int(math.ceil((arc.motion_start - song_time) / arc.initial_beat - 1e-8))
            if 0 < left <= min(arc.countdown, 4):
                stage = left
    glow = max(0.0, min(1.0, 1.0 - (now - feedback_at) / 0.42))
    feedback = round(glow, 3) if mode == ScreenMode.PLAY else float(x_score)
    return float(grade) + 16.0 * stage, feedback
