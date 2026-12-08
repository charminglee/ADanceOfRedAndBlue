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
from .config import BACKGROUND_TIME_STEPS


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


def song_tick(position, start, end):
    """
    把指定范围内的原曲秒数量化到现有 14 位屏幕时钟。
    """
    progress = min(1.0, max(0.0, (position - start) / (end - start)))
    return int(BACKGROUND_TIME_STEPS * progress + 0.5)
