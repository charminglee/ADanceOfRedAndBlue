# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-30
#  ⠀
# =================================================


"""
使用共用字体图集的进位与基线，在粒子界面中排版文字。
"""


from ....common.worlds import WORLD_CHARTS
from .font_layout import ATLAS_SIZE, BASELINE, CELL_SIZE, FONT_SIZE, GLYPH_UVS, LEFT
from .sprites import Atlas, Region
from .texts import TEXTS


FONT = Atlas("nuoyan:adrb_ui_font", *ATLAS_SIZE)
GLYPHS = {
    char: Region(FONT, int(u * FONT.width), int(v * FONT.height), CELL_SIZE, CELL_SIZE)
    for char, (u, v, _) in GLYPH_UVS.items()
}
SHADOWS = (
    (-2.0, -1.0, (1.0, 0.23, 0.30)),
    (2.0, 1.0, (0.24, 0.68, 1.0)),
)


class Label(object):
    """
    按既有设计矩形排版一行文字，同一字符始终使用同一 UV。
    """
    __slots__ = ("width", "height", "advance", "placements", "shadows")

    def __init__(self, text, width, height, size, align=0.5, shadow=False):
        self.width, self.height = width * 2, height * 2
        self.shadows = SHADOWS if shadow else ()
        text = text.decode("utf-8") if isinstance(text, bytes) else text
        scale = size / float(FONT_SIZE)
        advances = [GLYPH_UVS[char][2] * scale for char in text]
        span = sum(advances)
        if span > width:
            ellipsis = GLYPH_UVS[u"…"][2] * scale
            while advances and span + ellipsis > width:
                span -= advances.pop()
            text = text[:len(advances)] + u"…"
            advances.append(ellipsis)
            span += ellipsis

        self.advance = span
        left = (width - span) * align - LEFT * scale
        top = height * 0.5 - (BASELINE - 10.0) * scale
        cell = CELL_SIZE * scale
        self.placements = []
        for char, advance in zip(text, advances):
            if not char.isspace():
                self.placements.append((GLYPHS[char], left, top, left + cell, top + cell))
            left += advance

    def layout(self, bounds, tint, depth):
        """
        将图格投到控件的当前矩形，红蓝错色和主笔画使用独立深度。
        """
        left, top, right, bottom = bounds
        sx, sy = (right - left) * 2 / self.width, (bottom - top) * 2 / self.height
        for layer, (dx, dy, color) in enumerate(self.shadows + ((0.0, 0.0, tint),)):
            x, y = left + dx * sx, top + dy * sy
            z = depth - (len(self.shadows) - layer) * 0.25
            for index, (region, a, b, c, d) in enumerate(self.placements):
                yield (layer, index), region, (x + a * sx, y + b * sy, x + c * sx, y + d * sy), color, z


def label(key, width, height, size, align=0.5, shadow=False):
    """
    用登记的静态文字构建控件字形。
    """
    return Label(TEXTS[key], width, height, size, align, shadow)


SONG_SUBTITLES = {
    name: Label(name, 256, 16, 12)
    for charts in WORLD_CHARTS.values()
    for name, _ in charts
}
