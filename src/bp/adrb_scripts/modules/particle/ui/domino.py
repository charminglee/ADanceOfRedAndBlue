# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-03
#  ⠀
# =================================================


"""
让粒子界面的内容随所在区域的多米诺地砖翻面逐步显现。
"""


from math import floor, hypot, pi, sin

from .timeline import smooth, unit


_TILE_ROTATION = 0.70710678 / 64.0
_STAGGER = 0.62
_FLIP = 0.34
_HALF_FLIP = _FLIP * 0.5


def _face_opacities(bounds, progress, tiles):
    """
    按 adrb_page_transition.h 中的 768×512 菱形网格计算控件处两面的可见度。
    """
    left, top, right, bottom = bounds
    if right - left > 0.8 and bottom - top > 0.8:
        # 跨越整屏的星空底图随整波渐变，避免盖住仍在翻动的边缘砖。
        return 1.0 - smooth(progress / _FLIP), smooth((progress - _HALF_FLIP) / (_STAGGER + _HALF_FLIP))

    x, y = (left + right - 1.0) * 384.0, (top + bottom - 1.0) * 256.0
    column = floor((x + y) * _TILE_ROTATION + 0.5)
    row = floor((y - x) * _TILE_ROTATION + 0.5)
    tile = (column, row)
    if tile not in tiles:
        order = row * 0.4 + sin(column * 0.7) * 1.5 + hypot(column, row) * 0.83205
        start = _STAGGER * smooth((order + 0.35) / 9.7)
        turn = (progress - start) / _HALF_FLIP
        tiles[tile] = (sin((1.0 - unit(turn)) * pi * 0.5), sin(unit(turn - 1.0) * pi * 0.5))
    return tiles[tile]


def domino_sprites(departure, arrival, progress):
    """
    同一帧可绘制尚未翻走的旧控件和已经展开的新控件。
    """
    tiles, visible = {}, {}
    for side, sprites in enumerate((departure, arrival)):
        for key, sprite in sprites.iteritems():
            if sprite.color[3] <= 0.0:
                continue
            alpha = _face_opacities(sprite.bounds, progress, tiles)[side]
            if alpha > 0.0:
                visible[key] = sprite._replace(color=sprite.color[:3] + (sprite.color[3] * alpha,))
    return visible
