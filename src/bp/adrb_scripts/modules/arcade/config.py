# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


CLIENT_SYSTEM = "ArcadeClient"
SERVER_SYSTEM = "ArcadeServer"


FAIL_MAP_BUTTON = (0.635, 0.885, 0.865, 0.965)
SONG_PAGE_SIZE = 4


FAIL_COLLISION_TIME = 0.6
FAIL_RESULT_TIME = 1.32
FAIL_ANIMATION_DURATION = 1.68


CALIBRATION_SOUND = "adrb.calibration"
CALIBRATION_VERSION = 2
CALIBRATION_ORBIT_CENTER = (261.0 / 768.0, 0.5)
CALIBRATION_OFFSET_BUTTONS = tuple(
    (direction, (x / 768.0, 224.0 / 512.0, (x + 44) / 768.0, 268.0 / 512.0))
    for direction, x in ((-1, 273), (1, 451))
)
