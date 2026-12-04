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
按统一基线绘制带正负号与毫秒单位的值。
"""


from .image import draw_overlay_image
from .label import Label, label
from .theme import BODY_SIZE, MUTED, SMALL_BODY_SIZE, TITLE_SIZE


OFFSET_GLYPHS = {char: Label(char, 40, 44, TITLE_SIZE, align=0.0) for char in u"+-0123456789—"}
SMALL_OFFSET_GLYPHS = {char: Label(char, 40, 44, BODY_SIZE, align=0.0) for char in OFFSET_GLYPHS}
UNIT = label("milliseconds", 26, 44, BODY_SIZE, align=0.0)
SMALL_UNIT = label("milliseconds", 26, 44, SMALL_BODY_SIZE, align=0.0)
UNIT_GAP = 4.0


def draw_milliseconds(canvas, key, value, x, y, alpha, roll=(0.0, 1.0), compact=False):
    """
    将带符号的偏移值和毫秒单位作为一组居中，并对齐文字基线。
    """
    if value is None:
        text = u"—"
    else:
        text = u"%+d" % value if value > 0 else u"%d" % value
    number_glyphs, suffix = (SMALL_OFFSET_GLYPHS, SMALL_UNIT) if compact else (OFFSET_GLYPHS, UNIT)
    glyphs = [number_glyphs[char] for char in text]
    width = sum(glyph.advance for glyph in glyphs) + UNIT_GAP + suffix.advance
    left = x - width * 0.5
    for index, glyph in enumerate(glyphs):
        draw_overlay_image(canvas, (key, index), glyph, left + glyph.width * 0.25, y + roll[0], alpha * roll[1])
        left += glyph.advance
    unit_y = y + (1.25 if compact else 7.0)
    draw_overlay_image(canvas, key + "_unit", suffix, left + UNIT_GAP + suffix.width * 0.25, unit_y, alpha, tint=MUTED)
