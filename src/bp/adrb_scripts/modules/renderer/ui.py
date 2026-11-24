# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


import math

from ...common.constant import ScreenMode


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
