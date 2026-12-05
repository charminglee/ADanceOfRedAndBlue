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
在设计坐标中绘制图片和文字，补偿粒子层的透视放大并支持裁剪。
"""


from ..atlas import Region
from ..theme import WHITE
from .geometry import HEIGHT, WIDTH, centered
from .label import Label


def _perspective(depth):
    """
    按正面机位距离与粒子层深度计算投影倍率。
    """
    return 1.0 - (0.012 + 0.004 * depth) / 1.65


def draw_image(canvas, key, region, x, y, alpha=1.0, depth=3, scale=1.0, tint=None, size=None, projection=None):
    """
    用设计像素给图块居中，默认按深度补偿正面机位的透视放大。
    """
    width, height = size or (region.width * 0.5, region.height * 0.5)
    if projection is None:
        projection = _perspective(depth)
    scale_x, scale_y = scale if isinstance(scale, tuple) else (scale, scale)
    bounds = centered(
        0.5 + (x / WIDTH - 0.5) * projection,
        0.5 + (y / HEIGHT - 0.5) * projection,
        width / WIDTH * projection * scale_x,
        height / HEIGHT * projection * scale_y,
    )
    canvas.image(key, region, bounds, tint, alpha, depth)


def draw_overlay_image(canvas, key, region, x, y, alpha, depth=9, scale=1.0, size=None, tint=None):
    """
    以固定投影倍率绘制覆盖层，令相邻深度的图块共用同一平面比例。
    """
    draw_image(canvas, key, region, x, y, alpha, depth, scale, tint, size, projection=0.973)


def draw_clipped_image(canvas, key, region, rect, alpha=1.0, depth=5, tint=None):
    """
    从设计像素定位粒子，抵消粒子层相对屏面的透视放大。
    """
    if alpha <= 0.0:
        return
    depth += 2
    x, y, width, height = rect
    bounds = (x, y, x + width, y + height)
    if isinstance(region, Label):
        for suffix, glyph, box, ink, layer in region.layout(bounds, tint, depth):
            _draw_clipped_region(canvas, (key, suffix), glyph, box, alpha, layer, ink)
        return
    _draw_clipped_region(canvas, key, region, bounds, alpha, depth, WHITE if tint is None else tint)


def _draw_clipped_region(canvas, key, region, bounds, alpha, depth, tint):
    """
    将图块或字形裁剪到外框内侧，再补偿所在粒子层的透视。
    """
    x, y, end_x, end_y = bounds
    # 镜头正对屏幕时，过场中的滑动图块也要裁剪到外框内侧。
    left, top = max(20.0, x), max(20.0, y)
    right, bottom = min(748.0, end_x), min(492.0, end_y)
    if left >= right or top >= bottom:
        return
    if left > x or top > y or right < end_x or bottom < end_y:
        du = (region.width - 1.0) / (end_x - x)
        dv = (region.height - 1.0) / (end_y - y)
        region = Region(
            region.atlas, region.x + (left - x) * du, region.y + (top - y) * dv,
            1.0 + (right - left) * du, 1.0 + (bottom - top) * dv,
        )
    projection = _perspective(depth)
    bounds = (
        0.5 + (left / WIDTH - 0.5) * projection,
        0.5 + (top / HEIGHT - 0.5) * projection,
        0.5 + (right / WIDTH - 0.5) * projection,
        0.5 + (bottom / HEIGHT - 0.5) * projection,
    )
    canvas.image(key, region, bounds, tint, alpha, depth)
