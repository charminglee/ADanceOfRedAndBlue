# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


from ...common.worlds import WORLD_IDS
from ..arcade.menu import CALIBRATION_TILE, CONTINUE_TILE, EXIT_TILE, MAP_TILES, WORLD_TILES


MAP_WIDTH = 12
MAP_HEIGHT = 7
ROW_BASE = 3 ** MAP_WIDTH
ROW_POWERS = tuple(3 ** column for column in range(MAP_WIDTH))
SPECIAL_BASE = MAP_WIDTH * MAP_HEIGHT + 1
WORLD_NUMBERS = {tile: WORLD_IDS.index(world) + 1 for tile, world in WORLD_TILES.items()}


def map_uniforms(first_column, first_row):
    """
    编码镜头内的砖型、世界编号和功能格的位置。
    """
    rows = []
    for y in range(first_row, first_row + MAP_HEIGHT):
        tiles = [(x, y) for x in range(first_column, first_column + MAP_WIDTH)]
        # 三进制每位对应空格、普通砖或世界入口，世界编号从本行首个入口累加。
        code = sum(
            power * (2 if tile in WORLD_NUMBERS else 1)
            for power, tile in zip(ROW_POWERS, tiles)
            if tile in MAP_TILES
        )
        first_world = next((WORLD_NUMBERS[tile] for tile in tiles if tile in WORLD_NUMBERS), 1)
        page, offset = divmod(first_world - 1, 15)
        # 小数部分精确容纳布局和编号余数，二进制指数容纳编号的商。
        rows.append((1.0 + (offset * ROW_BASE + code) / 8388608.0) * (2.0 ** page))

    markers = 0
    for tile, place in (
        (CONTINUE_TILE, 1), (CALIBRATION_TILE, SPECIAL_BASE), (EXIT_TILE, SPECIAL_BASE ** 2),
    ):
        if tile is None:
            continue
        x, y = tile[0] - first_column, tile[1] - first_row
        if 0 <= x < MAP_WIDTH and 0 <= y < MAP_HEIGHT:
            markers += (y * MAP_WIDTH + x + 1) * place
    return tuple(rows[:4]), tuple(rows[4:]) + (float(markers),)
