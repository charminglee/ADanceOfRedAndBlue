# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


import math

from ...common.worlds import MAP_LAYOUT, WORLD_IDS


# 方向依次为右、上、左、下，与公转角度的四个象限对应。
DIRECTIONS = ((1, 0), (0, 1), (-1, 0), (0, -1))
CONTINUE_TILE = (-2, 1)
CALIBRATION_TILE = (-3, -1)
WORLD_TILES = {(4 * index, 1): world_id for index, world_id in enumerate(WORLD_IDS, 1)}
MAP_TILES = frozenset(
    (column - 3, 1 - row)
    for row, tiles in enumerate(MAP_LAYOUT)
    for column, tile in enumerate(tiles)
    if tile == "o"
)
# x、y、入段方向、步数；步数用于交换双色球和丢弃重复操作。
MENU_SPAWN = (0, 0, 2, 0)
ORBIT_PERIOD = 1.0
TITLE_HEADING = 0.52
INTRO_DURATION = 0.42


def title_heading(now):
    """
    给标题页绘制和首步输入使用同一绕行角度。
    """
    return TITLE_HEADING - (now % ORBIT_PERIOD) * 2.0 * math.pi / ORBIT_PERIOD


def orbit_heading(direction, elapsed):
    """
    从上一块砖的方向开始顺时针绕行。
    """
    return ((direction + 2) % 4) * math.pi / 2.0 - (elapsed % ORBIT_PERIOD) * 2.0 * math.pi / ORBIT_PERIOD


def landing_direction(heading):
    """
    将下落方向吸附到最近的正交地砖。
    """
    return int(math.floor(heading / (math.pi / 2.0) + 0.5)) % 4


def adjacent_tile(menu, direction):
    """
    返回当前落脚砖在指定方向上的邻格。
    """
    dx, dy = DIRECTIONS[direction]
    return menu[0] + dx, menu[1] + dy
