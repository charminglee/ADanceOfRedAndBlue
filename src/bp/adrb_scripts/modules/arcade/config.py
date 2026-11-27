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


START_BUTTON = (0.385, 0.885, 0.615, 0.965)
RESTART_BUTTON = (0.135, 0.885, 0.365, 0.965)
FAIL_MAP_BUTTON = (0.635, 0.885, 0.865, 0.965)
MAP_BUTTON = (0.74, 0.06, 0.95, 0.16)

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
CALIBRATION_OFFSETS = ("input", "output", "visual")
CALIBRATION_OFFSET_BUTTONS = tuple(
    (offset, direction, (x - 0.03, y - 0.04, x + 0.03, y + 0.04))
    for offset, y in zip(CALIBRATION_OFFSETS, (0.43, 0.55, 0.67))
    for direction, x in ((-1, 0.46), (1, 0.76))
)
