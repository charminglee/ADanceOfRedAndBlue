# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
集中定义街机客户端与服务端模块名，以及选曲分页、失败演出、校准按钮和音轨等共享配置。
"""


CLIENT_SYSTEM = "ArcadeClient"
SERVER_SYSTEM = "ArcadeServer"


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
