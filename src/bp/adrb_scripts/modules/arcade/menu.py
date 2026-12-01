# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
定义开始地图、标题公转、方向移动和入口地砖映射，为客户端与服务端提供一致的菜单导航规则和动画参数。
"""


import math

from ...common.worlds import START_MAP_LAYOUT, WORLD_IDS


def _parse_layout(layout, world_ids):
    """
    以起点为原点展开可走地砖，并按扫描顺序绑定世界入口。
    """
    positions = {marker: [] for marker in "ox#><w"}
    for row, tiles in enumerate(layout):
        for column, marker in enumerate(tiles):
            if marker != " ":
                positions[marker].append((column, row))

    if len(positions["x"]) != 1 or any(len(positions[marker]) > 1 for marker in "#><"):
        raise ValueError("START_MAP_LAYOUT requires one x and allows at most one #, > and <")
    if len(positions["w"]) > len(world_ids):
        raise ValueError("START_MAP_LAYOUT has more w markers than worlds")

    spawn_x, spawn_row = positions["x"][0]
    for marker, tiles in positions.items():
        positions[marker] = [(column - spawn_x, spawn_row - row) for column, row in tiles]
    tiles = frozenset(tile for group in positions.values() for tile in group)
    worlds = dict(zip(positions["w"], world_ids))
    return (
        tiles, worlds, next(iter(positions[">"]), None), next(iter(positions["#"]), None),
        next(iter(positions["<"]), None),
    )


MAP_TILES, WORLD_TILES, CONTINUE_TILE, CALIBRATION_TILE, EXIT_TILE = _parse_layout(START_MAP_LAYOUT, WORLD_IDS)


# 方向依次为右、上、左、下，与公转角度的四个象限对应。
DIRECTIONS = ((1, 0), (0, 1), (-1, 0), (0, -1))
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
