# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


from ...common.worlds import WORLDS


ANGLE_TICKS = 1020
TRACK_PATHS = tuple(sorted({path for world in WORLDS for _, path in world['charts']}))
TRACK_NUMBERS = {path: index + 1 for index, path in enumerate(TRACK_PATHS)}


def direction_code(angle):
    """
    量化砖边的连接方向，0 留给轨道首尾的空连接。
    """
    return 1 + int(round(angle * ANGLE_TICKS / 360.0)) % ANGLE_TICKS
