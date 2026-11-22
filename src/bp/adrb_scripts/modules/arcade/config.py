# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-23
#  ⠀
# =================================================


from ...nuoyanlib.common.enum import IntEnum, auto


SCREEN_ITEM = "nuoyan:adrb_screen_placer"
SCREEN_ANCHOR = "nuoyan:adrb_screen_anchor"
SCREEN_PART = "nuoyan:adrb_screen_part"
SCREEN_BLOCKS = (SCREEN_ANCHOR, SCREEN_PART)
SCREEN_RANGE = 16.0
SCREEN_STORE = "adrb_screens"
PROGRESS_STORE = "adrb_progress"

CLIENT_SYSTEM = "ArcadeClient"
SERVER_SYSTEM = "ArcadeServer"


class ScreenMode(IntEnum):
    """
    着色器与联机状态共用的屏幕页面编号。
    """
    IDLE = auto()
    SELECT = auto()
    PLAY = auto()
    CLEAR = auto()
    FAIL = auto()


START_BUTTON = (0.16, 0.45, 0.84, 0.69)
RESTART_BUTTON = (0.27, 0.72, 0.73, 0.83)
EXIT_BUTTON = (0.74, 0.83, 0.95, 0.95)
