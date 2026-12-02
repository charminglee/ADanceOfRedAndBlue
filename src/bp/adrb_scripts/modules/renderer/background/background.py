# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-03
#  ⠀
# =================================================


"""
按音轨的原曲时间取样背景动画。
"""


from ....common.constant import ScreenMode
from .config import BACKGROUND_TIME_STEPS


def background_tick(duration, state, now, start, origin):
    """
    将当前音轨在原曲上的位置量化到整段背景的时间范围内。
    """
    mode = state['mode']
    if mode == ScreenMode.READY:
        elapsed = 0.0
    elif mode in (ScreenMode.PLAY, ScreenMode.CLEAR) and not state['interrupted']:
        elapsed = now - start
    else:
        elapsed = state['elapsed']
    # 开播前显示起播画面，失败或中断留在当时的画面，尾奏播尽后停在曲终。
    position = origin + max(0.0, elapsed)
    return int(round(BACKGROUND_TIME_STEPS * min(1.0, max(0.0, position / duration))))
