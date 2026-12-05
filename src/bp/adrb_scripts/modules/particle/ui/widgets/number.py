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
对齐并绘制固定间距、可变字宽和逐位缩放的数字。
"""


from ..theme import BODY_SIZE, TITLE_SIZE, TextRole, Tone, tone_color
from .geometry import centered
from .image import draw_clipped_image, draw_image
from .label import Label


DIGIT_WIDTH, DIGIT_HEIGHT = 36.0, 46.0
DIGIT_ADVANCE = 29.0 * (TITLE_SIZE / 64.0)
NUMBER_GLYPHS = {glyph: Label(glyph, 16, 22, TextRole.BODY) for glyph in "0123456789.%+-"}
ROW_DIGITS = {glyph: Label(glyph, 14, 22, TextRole.BODY) for glyph in u"0123456789/.%— "}
LARGE_DIGITS = {glyph: Label(glyph, 36, 46, TextRole.HEADLINE) for glyph in "0123456789.-%"}
SMALL_DIGITS = {glyph: Label(glyph, 24, 26, TextRole.BODY) for glyph in "0123456789.-%"}


def draw_number(canvas, key, value, x, y, glyph_width, height, tone=Tone.INK, alpha=1.0):
    """
    将数值或带单位的数字串居中排版。
    """
    text = str(value)
    tint = tone_color(tone)
    start = x - (len(text) - 1) * glyph_width / 2.0
    for index, glyph in enumerate(text):
        bounds = centered(start + index * glyph_width, y, glyph_width, height)
        canvas.image((key, index), NUMBER_GLYPHS[glyph], bounds, tint, alpha)


def draw_baseline_number(canvas, key, text, left, baseline, large=False, tone=Tone.INK, alpha=1.0, scale=1.0):
    """
    沿共同基线逐字排数字，按主题字号和实际字宽推进。
    """
    size = TITLE_SIZE if large else BODY_SIZE
    digits = LARGE_DIGITS if large else SMALL_DIGITS
    tint = tone_color(tone)
    offset = -size * (10.0 / 32.0)
    for index, glyph in enumerate(text):
        width = digits[glyph].advance * scale
        draw_image(
            canvas, (key, index), digits[glyph], left + width * 0.5, baseline + offset * scale,
            alpha, scale=scale, tint=tint,
        )
        left += width


def number_row_advance(glyph):
    """
    读取正文尺寸数字与标点的实际字宽。
    """
    return ROW_DIGITS[glyph].advance


def layout_number_row(text, left, top):
    """
    计算同一行数字与标点的逐字矩形位置。
    """
    for index, glyph in enumerate(text):
        advance = number_row_advance(glyph)
        if glyph != " ":
            yield index, ROW_DIGITS[glyph], (left + (advance - 14.0) * 0.5, top, 14, 22)
        left += advance


def draw_number_row(canvas, key, text, left, top, alpha=1.0, depth=5, tone=Tone.MUTED):
    """
    在屏内裁剪区域中沿同一行排版数字和标点。
    """
    tint = tone_color(tone)
    for index, glyph, rect in layout_number_row(text, left, top):
        draw_clipped_image(canvas, (key, index), glyph, rect, alpha, depth, tint)


def draw_centered_digits(canvas, key, text, x, y, scale_x, scale_y, tone=Tone.INK, alpha=1.0, depth=4.0):
    """
    按固定字距居中绘制数字，分别缩放横轴和纵轴。
    """
    if alpha <= 0.005:
        return
    tint = tone_color(tone)
    advance = DIGIT_ADVANCE * scale_x
    left = x - len(text) * advance * 0.5
    for index, glyph in enumerate(text):
        draw_image(
            canvas, (key, index), LARGE_DIGITS[glyph], left + (index + 0.5) * advance, y,
            min(1.0, alpha), depth, scale=(scale_x, scale_y), tint=tint, size=(DIGIT_WIDTH, DIGIT_HEIGHT),
        )
