# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-02
#  ⠀
# =================================================


"""
集中定义街机模块名、键位、选曲分页、失败演出、校准按钮和音轨等配置。
"""


from mod.common.minecraftEnum import KeyBoardType


CLIENT_SYSTEM = "ArcadeClient"
SERVER_SYSTEM = "ArcadeServer"


# 触屏回调专用键码。
TOUCH_INPUT = -1000


# 界面导航、确认和返回键位。
UI_KEYS = {
    KeyBoardType.KEY_W: "up",
    KeyBoardType.KEY_S: "down",
    KeyBoardType.KEY_Q: "previous",
    KeyBoardType.KEY_E: "next",
    KeyBoardType.KEY_A: "decrease",
    KeyBoardType.KEY_D: "increase",
    KeyBoardType.KEY_X: "auto",
    KeyBoardType.KEY_SPACE: "confirm",
    KeyBoardType.KEY_MOUSE_LEFT: "confirm",
    KeyBoardType.KEY_ESCAPE: "back",
    KeyBoardType.KEY_MOUSE_RIGHT: "back",
}


# 左右手键区与空格的镜头输入映射，同时定义打拍白名单和自动打拍用键。
LEFT_KEYS = (
    KeyBoardType.KEY_Q, KeyBoardType.KEY_W, KeyBoardType.KEY_E, KeyBoardType.KEY_R, KeyBoardType.KEY_T,
    KeyBoardType.KEY_A, KeyBoardType.KEY_S, KeyBoardType.KEY_D, KeyBoardType.KEY_F, KeyBoardType.KEY_G,
    KeyBoardType.KEY_Z, KeyBoardType.KEY_X, KeyBoardType.KEY_C, KeyBoardType.KEY_V, KeyBoardType.KEY_B,
)
RIGHT_KEYS = (
    KeyBoardType.KEY_Y, KeyBoardType.KEY_U, KeyBoardType.KEY_I, KeyBoardType.KEY_O, KeyBoardType.KEY_P,
    KeyBoardType.KEY_H, KeyBoardType.KEY_J, KeyBoardType.KEY_K, KeyBoardType.KEY_L,
    KeyBoardType.KEY_M, KeyBoardType.KEY_N,
)
CAMERA_INPUT_TARGETS = {KeyBoardType.KEY_SPACE: ("Confirm",)} # type: dict
CAMERA_INPUT_TARGETS.update((key, ("Action1",)) for key in LEFT_KEYS)
CAMERA_INPUT_TARGETS.update((key, ("Action2",)) for key in RIGHT_KEYS)
PLAY_INPUTS = LEFT_KEYS + RIGHT_KEYS + (KeyBoardType.KEY_MOUSE_LEFT, KeyBoardType.KEY_MOUSE_RIGHT, TOUCH_INPUT)
AUTO_PLAY_KEYS = (KeyBoardType.KEY_F, KeyBoardType.KEY_J)


SONG_PAGE_SIZE = 4


FAIL_COLLISION_TIME = 0.6
FAIL_RESULT_TIME = 1.32
FAIL_ANIMATION_DURATION = 1.68


CALIBRATION_SOUND = "adrb.calibration"
CALIBRATION_VERSION = 2
CALIBRATION_ORBIT_CENTER = (261.0 / 768.0, 0.5)
CALIBRATION_OFFSET_BUTTONS = tuple(
    (delta, (x / 768.0, 224.0 / 512.0, (x + 44) / 768.0, 268.0 / 512.0))
    for delta, x in ((-10, 217), (-1, 273), (1, 451), (10, 507))
)
