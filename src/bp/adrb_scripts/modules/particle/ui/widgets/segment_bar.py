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
按语义状态排列一组进度格，颜色统一由主题映射。
"""


from ..atlas import SOLID
from ..theme import SEGMENT_COLORS
from .image import draw_overlay_image


def draw_segment_bar(canvas, key, states, x, y, pitch, size, alpha, regions=None):
    """
    以首格中心为起点排布进度格，按语义状态查找主题颜色和可选图块。
    """
    for index, state in enumerate(states):
        region = regions[state] if regions and state in regions else SOLID
        draw_overlay_image(
            canvas, (key, index), region, x + index * pitch, y, alpha, size=size, tint=SEGMENT_COLORS[state],
        )
