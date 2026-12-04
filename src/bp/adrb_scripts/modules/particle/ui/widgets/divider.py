# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Copyright (c) 2026 Nuoyan
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
绘制带红蓝端点和中心菱形的标题分隔线。
"""


from ..atlas import MENU_ATLAS, Region, glow


LINE = Region(MENU_ATLAS, 0, 1304, 448, 4)
LIGHTS = tuple(glow(Region(MENU_ATLAS, 464 + index * 72, 1276, 64, 64)) for index in range(3))


def draw_divider(place, canvas, keys, center, y, alpha, spread, diamond, depth):
    """
    根据展开量定位分隔线和两端，按调用方的图层键绘制中心标记。
    """
    line, caps, middle = keys
    if spread:
        place(canvas, line, LINE, center, y, alpha, depth, size=(224.0 * spread, 2.0))
        for index, direction in enumerate((-1, 1)):
            place(
                canvas, caps + (index,), LIGHTS[index], center + direction * 115.0 * spread, y, alpha * spread, depth + 1,
            )
    place(canvas, middle, LIGHTS[2], center, y, alpha * diamond, depth + 2)
