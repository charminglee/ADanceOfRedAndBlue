# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


from ...common.constant import ScreenMode
from ...common.config import COUNT_IN


def overlay_frame(mode, elapsed, beat, now, grade, feedback_at, x_score):
    """
    计算倒计时、判定的淡出和结算分数。倒计时使用预备拍的同一时间基准。
    """
    opening_stage = 0
    if mode == ScreenMode.PLAY:
        if elapsed < COUNT_IN * beat:
            # 逐拍比较，保持与音频调度在浮点边界上的取值一致。
            cues = sum(index * beat <= elapsed for index in range(COUNT_IN))
            opening_stage = COUNT_IN + 1 - max(1, cues)
        elif elapsed < (COUNT_IN + 1) * beat:
            opening_stage = COUNT_IN + 1
    glow = max(0.0, min(1.0, 1.0 - (now - feedback_at) / 0.42))
    feedback = round(glow, 3) if mode == ScreenMode.PLAY else float(x_score)
    return float(grade) + 16.0 * opening_stage, feedback
