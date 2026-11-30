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
MAP_BUTTON = (0.65, 0.06, 0.86, 0.16)

SONG_PAGE_SIZE = 4
SONG_ROW = (0.14, 0.21, 0.86, 0.325)
SONG_ROW_PITCH = 0.135
SONG_PREVIOUS = (0.14, 0.79, 0.34, 0.90)
SONG_NEXT = (0.40, 0.79, 0.60, 0.90)
SONG_AUTO_PLAY = (0.66, 0.79, 0.86, 0.90)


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
