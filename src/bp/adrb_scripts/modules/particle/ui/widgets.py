# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
组合可重用的界面控件，并从共用字体图集排版静态文字和数字。
"""


from ....common.worlds import WORLD_CHARTS
from .atlas import Atlas, GlowAtlas, Region, SOLID, Sprite
from .font_layout import ATLAS_SIZE, BASELINE, CELL_SIZE, FONT_SIZE, GLYPH_UVS, LEFT
from .texts import TEXTS


INK = (0.97, 0.97, 0.94)
MUTED = (0.62, 0.69, 0.75)
RED = (1.0, 0.24, 0.31)
BLUE = (0.24, 0.62, 1.0)
TEAL = (0.40, 0.86, 0.69)
COPPER = (0.78, 0.54, 0.36)
TITLE_SIZE = 40
SUBTITLE_SIZE = 24
BODY_SIZE = 18
SMALL_BODY_SIZE = 14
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
        top = height * 0.5 + size * (10.0 / 32.0) - BASELINE * scale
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
    name: Label(name, 256, 22, BODY_SIZE)
    for charts in WORLD_CHARTS.values()
    for name, _ in charts
}
NUMBER_GLYPHS = {glyph: Label(glyph, 16, 22, BODY_SIZE) for glyph in "0123456789.%+-"}


def centered(x, y, width, height):
    """
    由中心点和尺寸生成绘制与命中共用的矩形。
    """
    return x - width / 2.0, y - height / 2.0, x + width / 2.0, y + height / 2.0


class Canvas(object):
    """
    组合矩形、图集文字和数字，各层共享一套坐标和透明度规则。
    """
    def __init__(self):
        self.sprites = {}

    def image(self, key, region, bounds, tint=INK, alpha=1.0, depth=1):
        """
        放置图集区域。
        """
        if isinstance(region, Label):
            for suffix, glyph, rect, ink, layer in region.layout(bounds, tint, depth):
                self.sprites[(key, suffix)] = Sprite(glyph, rect, ink + (alpha,), layer)
            return
        sprite = Sprite(region, bounds, tint + (alpha,), depth)
        self.sprites[key] = sprite
        if isinstance(region.atlas, GlowAtlas):
            core = region.with_atlas(region.atlas.core)
            self.sprites[(key, "glow_core")] = Sprite(core, bounds, sprite.color, depth)

    def panel(self, key, bounds, tint, alpha=1.0, depth=0):
        """
        放置纯色面板，alpha 可用于蒙层或淡入淡出。
        """
        self.image(key, SOLID, bounds, tint, alpha, depth)

    def number(self, key, value, x, y, glyph_width, height, tint=INK, alpha=1.0):
        """
        将数值或带单位的数字串居中排版。
        """
        text = str(value)
        start = x - (len(text) - 1) * glyph_width / 2.0
        for index, glyph in enumerate(text):
            self.image((key, index), NUMBER_GLYPHS[glyph], centered(start + index * glyph_width, y, glyph_width, height),
                       tint, alpha)


class Button(object):
    """
    可重用的按钮，绑定命中区域、图集文字和语义操作。
    """
    def __init__(self, key, bounds, label, action, value=None, accent=BLUE, enabled=True):
        self.key = key
        self.bounds = bounds
        self.label = label
        self.action = action
        self.value = value
        self.accent = accent
        self.enabled = enabled

    @property
    def center(self):
        left, top, right, bottom = self.bounds
        return (left + right) * 0.5, (top + bottom) * 0.5

    def hit(self, point):
        """
        判断当前输入是否落在按钮内，禁用的按钮仍可遮挡下方内容。
        """
        if not point:
            return False
        u, v = point
        left, top, right, bottom = self.bounds
        return left <= u <= right and top <= v <= bottom

    def draw(self, canvas, alpha=1.0, offset=0.0, scale=1.0, focus=0.0, depth=2):
        """
        绘制边框、按钮面和文字，统一应用入场、焦点与按压效果。
        """
        left, top, right, bottom = self.bounds
        x, y = (left + right) / 2.0, (top + bottom) / 2.0 + offset
        width, height = (right - left) * scale, (bottom - top) * scale
        edge = tuple(channel * (0.57 + 0.43 * focus) for channel in self.accent)
        face = (0.08 + 0.04 * focus, 0.11 + 0.07 * focus, 0.17 + 0.09 * focus)
        if not self.enabled:
            edge, face = (0.28, 0.33, 0.40), (0.09, 0.10, 0.13)
        canvas.panel((self.key, "edge"), centered(x, y, width, height), edge, alpha, depth)
        canvas.panel((self.key, "face"), centered(x, y, width - 0.006, height - 0.009), face, alpha, depth + 1)
        sprite, text_width, text_height = self.label
        canvas.image((self.key, "text"), sprite, centered(x, y, text_width * scale, text_height * scale),
                     INK if self.enabled else MUTED, alpha, depth + 2)


class ToggleButton(Button):
    """
    在通用按钮上显示开关轨道和当前位置。
    """
    def __init__(self, key, bounds, label, action, checked):
        self.checked = checked
        super(ToggleButton, self).__init__(key, bounds, label, action, accent=TEAL if checked else MUTED)

    def draw(self, canvas, alpha=1.0, offset=0.0, scale=1.0, focus=0.0, depth=2):
        """
        绘制可随按钮一起移动和缩放的开关。
        """
        super(ToggleButton, self).draw(canvas, alpha, offset, scale, focus, depth)
        left, top, right, bottom = self.bounds
        x = (left + right) / 2.0 + (right - left) * 0.38 * scale
        y = (top + bottom) / 2.0 + offset
        canvas.panel((self.key, "track"), centered(x, y, 0.031 * scale, 0.024 * scale),
                     (0.20, 0.28, 0.32), alpha, depth + 3)
        x += (0.009 if self.checked else -0.009) * scale
        canvas.panel((self.key, "knob"), centered(x, y, 0.011 * scale, 0.018 * scale), self.accent, alpha, depth + 4)
