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
排列一组独立着色的进度格。
"""


from .image import draw_overlay_image


def draw_segment_bar(canvas, key, segments, x, y, pitch, size, alpha):
    """
    以首格中心为起点排布进度格，调用方指定每格的图块与颜色。
    """
    for index, (region, tint) in enumerate(segments):
        draw_overlay_image(canvas, (key, index), region, x + index * pitch, y, alpha, size=size, tint=tint)
