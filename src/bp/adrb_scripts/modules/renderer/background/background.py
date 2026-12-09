# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-03
#  ⠀
# =================================================


"""
供背景和谱面演出共用的原曲时钟。
"""


from ....common.constant import ScreenMode
from ....lib.chart import BACKGROUND_TIME_STEPS, song_tick


def song_position(state, now, start, origin):
    """
    取起播、游玩、定格或尾奏状态对应的原曲秒数。
    """
    mode = state['mode']
    if mode == ScreenMode.READY:
        elapsed = 0.0
    elif mode in (ScreenMode.PLAY, ScreenMode.CLEAR) and not state['interrupted']:
        elapsed = now - start
    else:
        elapsed = state['elapsed']
    return origin + max(0.0, elapsed)
