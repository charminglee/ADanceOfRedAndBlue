# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


from ..nuoyanlib.common.enum import IntEnum, auto


SCREEN_ANCHOR = "nuoyan:adrb_screen_anchor"
SCREEN_RANGE = 16.0
COUNT_IN = 4


class ScreenMode(IntEnum):
    """
    着色器与联机状态共用的屏幕页面编号。
    """
    IDLE = auto()
    SELECT = auto()
    PLAY = auto()
    CLEAR = auto()
    FAIL = auto()
