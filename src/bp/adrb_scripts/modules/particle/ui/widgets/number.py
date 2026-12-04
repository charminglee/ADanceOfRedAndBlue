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
将数字和标点按固定间距放置在粒子画布。
"""


from .geometry import centered
from .label import Label
from .theme import BODY_SIZE, INK


NUMBER_GLYPHS = {glyph: Label(glyph, 16, 22, BODY_SIZE) for glyph in "0123456789.%+-"}


def draw_number(canvas, key, value, x, y, glyph_width, height, tint=INK, alpha=1.0):
    """
    将数值或带单位的数字串居中排版。
    """
    text = str(value)
    start = x - (len(text) - 1) * glyph_width / 2.0
    for index, glyph in enumerate(text):
        canvas.image((key, index), NUMBER_GLYPHS[glyph], centered(start + index * glyph_width, y, glyph_width, height),
                   tint, alpha)
