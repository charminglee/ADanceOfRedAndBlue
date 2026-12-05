# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


from mod.common.minecraftEnum import KeyBoardType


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
    KeyBoardType.KEY_Z: "auto",
    KeyBoardType.KEY_X: "no_fail",
    KeyBoardType.KEY_SPACE: "confirm",
    KeyBoardType.KEY_MOUSE_LEFT: "confirm",
    KeyBoardType.KEY_ESCAPE: "back",
    KeyBoardType.KEY_MOUSE_RIGHT: "back",
}


# 开始地图世界快捷跳转键位（主键盘 0–9）。
MAP_JUMP_KEYS = {
    KeyBoardType.KEY_0: 0,
    KeyBoardType.KEY_1: 1,
    KeyBoardType.KEY_2: 2,
    KeyBoardType.KEY_3: 3,
    KeyBoardType.KEY_4: 4,
    KeyBoardType.KEY_5: 5,
    KeyBoardType.KEY_6: 6,
    KeyBoardType.KEY_7: 7,
    KeyBoardType.KEY_8: 8,
    KeyBoardType.KEY_9: 9,
}


# 默认左右手击打键区。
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
MOUSE_KEYS = (KeyBoardType.KEY_MOUSE_LEFT, KeyBoardType.KEY_MOUSE_RIGHT)
DEFAULT_HIT_BINDINGS = {'left': LEFT_KEYS, 'right': RIGHT_KEYS, 'plain': MOUSE_KEYS}


HIT_BINDING_KEYS = LEFT_KEYS + RIGHT_KEYS + MOUSE_KEYS
