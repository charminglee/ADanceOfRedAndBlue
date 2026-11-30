# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-30
#  ⠀
# =================================================


"""
选曲图集、设计坐标与刻角卡片的绘制。
"""


from ....common.worlds import (
    SONG_COVER_EFFECT_PREFIX, SONG_UI_DETAIL_HEIGHT, SONG_UI_LABEL_HEIGHT, SONG_UI_LABEL_WIDTH, SONG_UI_ORDER,
    SONG_UI_WORLD_HEIGHT, WORLD_IDS,
)
from .pause import LIGHTS, _perimeter
from .sprites import Atlas, Region
from .widgets import Button


WIDTH, HEIGHT = 768.0, 512.0
# 选曲背景要越过屏面着色器略微提前写入的深度。
LAYER_OFFSET = 2
WHITE = (1.0, 1.0, 1.0)
MUTED = (158 / 255.0, 176 / 255.0, 191 / 255.0)
DIM = (94 / 255.0, 107 / 255.0, 125 / 255.0)
MINI_FRAME = (38 / 255.0, 46 / 255.0, 64 / 255.0)
EMPTY_COVER = (11 / 255.0, 14 / 255.0, 22 / 255.0)
ART = Atlas("nuoyan:adrb_ui_song_select", 2048, 1024)

SKY = Region(ART, 0, 0, 728, 472)
SKY_PULSE = Region(ART, 0, 480, 728, 472)
FEATURE = tuple(Region(ART, 736 + variant * 268, 0, 264, 410) for variant in range(3))
ROW = tuple(
    tuple(Region(ART, 736 + color * 464, 416 + variant * 100, 460, 96) for variant in range(3))
    for color in range(2)
)
PAGER = tuple(Region(ART, 736 + variant * 120, 716, 116, 64) for variant in range(4))
SWITCH = tuple(Region(ART, 1220 + variant * 164, 716, 160, 64) for variant in range(3))
PAGER_LABELS = (Region(ART, 1544, 0, 184, 80), Region(ART, 1732, 0, 184, 80))
SWITCH_LABEL = Region(ART, 1544, 84, 144, 80)
ROW_NEW = Region(ART, 1692, 92, 60, 32)
ROW_CLEARED = Region(ART, 1756, 92, 76, 32)
ROW_AUTO = Region(ART, 1836, 92, 64, 32)
SWITCH_STATES = (Region(ART, 1544, 168, 112, 48), Region(ART, 1660, 168, 112, 48))
AUTO_NOTE = Region(ART, 1544, 220, 424, 44)
NEW = Region(ART, 1544, 268, 68, 38)
CLEARED = Region(ART, 1616, 268, 88, 38)
LAST_PLAYED = Region(ART, 1784, 268, 104, 32)
SONG_ENTRY = (Region(ART, 1888, 268, 53, 53), Region(ART, 1948, 268, 53, 53))
EMPTY = Region(ART, 1664, 324, 368, 202)
EMPTY_DETAILS = Region(ART, 1900, 666, 132, 100)
BEST_LABEL = Region(ART, 1792, 724, 100, 38)
SHEEN = Region(ART, 736, 788, 624, 208)
TOASTS = tuple(Region(ART, 1372, 788 + index * 59, 448, 58) for index in range(4))
COVER_FRAME = Region(ART, 1832, 788, 214, 214)
GLYPHS = "0123456789/.%"
GLYPH_ADVANCES = {' ': 0.2, '.': 0.3}
DIGITS = {
    size: {glyph: Region(ART, 1664 + index * 26, top, 24, 40) for index, glyph in enumerate(GLYPHS)}
    for size, top in ((9, 534), (10, 578), (16, 622))
}

SONG_INDEX = {entry: index for index, entry in enumerate(SONG_UI_ORDER)}
LABELS = Atlas("nuoyan:adrb_ui_song_select_labels", SONG_UI_LABEL_WIDTH, SONG_UI_LABEL_HEIGHT)


def world_title(world):
    """
    读取世界名和同一字图中的红蓝错色。
    """
    top = len(SONG_UI_ORDER) * SONG_UI_DETAIL_HEIGHT + WORLD_IDS.index(world) * SONG_UI_WORLD_HEIGHT
    return Region(LABELS, 0, top, SONG_UI_LABEL_WIDTH, SONG_UI_WORLD_HEIGHT)


def song_details(world, index):
    """
    分别读取列表文字和封面下方的标题、作者及 BPM。
    """
    top = SONG_INDEX[world, index] * SONG_UI_DETAIL_HEIGHT
    return Region(LABELS, 0, top, 516, 80), Region(LABELS, 524, top, 440, SONG_UI_DETAIL_HEIGHT)


def cover(chart_id):
    """
    用谱面 ID 定位独立封面粒子，大封面和缩略图采样整张贴图。
    """
    atlas = Atlas(SONG_COVER_EFFECT_PREFIX + chart_id, 208, 208)
    return Region(atlas, 0, 0, atlas.width, atlas.height)


def image(canvas, key, region, rect, alpha=1.0, depth=5, tint=WHITE):
    """
    从设计像素定位粒子，抵消粒子层相对屏面的透视放大。
    """
    if alpha <= 0.0:
        return
    depth += LAYER_OFFSET
    x, y, width, height = rect
    # 镜头正对屏幕时，过场中的滑动图块也要裁剪到外框内侧。
    left, top = max(20.0, x), max(20.0, y)
    right, bottom = min(748.0, x + width), min(492.0, y + height)
    if left >= right or top >= bottom:
        return
    if left > x or top > y or right < x + width or bottom < y + height:
        du, dv = (region.width - 1.0) / width, (region.height - 1.0) / height
        region = Region(
            region.atlas, region.x + (left - x) * du, region.y + (top - y) * dv,
            1.0 + (right - left) * du, 1.0 + (bottom - top) * dv,
        )
    projection = 1.0 - (0.012 + 0.004 * depth) / 1.65
    bounds = (
        0.5 + (left / WIDTH - 0.5) * projection,
        0.5 + (top / HEIGHT - 0.5) * projection,
        0.5 + (right / WIDTH - 0.5) * projection,
        0.5 + (bottom / HEIGHT - 0.5) * projection,
    )
    canvas.image(key, region, bounds, tint, alpha, depth)


def glyph_advance(glyph, size):
    """
    使用设计稿数字的字宽来排列页码、序号和准度。
    """
    return size * GLYPH_ADVANCES.get(glyph, 0.45)


def digits(place, key, text, left, top, size, tint):
    """
    沿同一行排版数字和标点。
    """
    for index, glyph in enumerate(text):
        advance = glyph_advance(glyph, size)
        if glyph != " ":
            place((key, index), DIGITS[size][glyph], (left + (advance - 12.0) * 0.5, top, 12, 20), tint=tint)
        left += advance


class SongButton(Button):
    """
    以同一份设计矩形定位控件的命中区域和卡面。
    """
    def __init__(self, key, rect, skin, action, value=None, enabled=True):
        x, y, width, height = rect
        bounds = x / WIDTH, y / HEIGHT, (x + width) / WIDTH, (y + height) / HEIGHT
        super(SongButton, self).__init__(key, bounds, None, action, value, enabled=enabled)
        self.rect = rect
        self.skin = skin


class CardPose(object):
    """
    让卡面与卡片内部的图块共用同一组动画变换。
    """
    def __init__(self, canvas, button, alpha, offset, scale, focus, flash, now):
        self.canvas = canvas
        self.key = button.key
        self.alpha = alpha
        self.scale = scale
        left, top, width, height = button.rect
        self.left = left + offset + width * (1.0 - scale) * 0.5
        self.top = top - 4.0 * focus + height * (1.0 - scale) * 0.5

        skin = button.skin
        face = (-12, -12, width + 24, height + 24)
        variant = 3 if not button.enabled and button.action == "song_page" else 0
        self.image("face", skin[variant], face, depth=2)
        self.image("hover", skin[1], face, focus, depth=3)
        self.image("flash", skin[2], face, flash, depth=4)
        if focus:
            cycle = now % 1.6 / 1.6 * 2.0 * (width + height)
            for index, phase in enumerate((width * 2 + height, width)):
                x, y = _perimeter(width, height, cycle + phase)
                self.image(("light", index), LIGHTS[3 + index], (x - 16, y - 16, 32, 32), focus, depth=8)

    def image(self, key, region, rect, alpha=1.0, depth=5, tint=WHITE):
        """
        在卡片相对坐标中放置一个图块。
        """
        x, y, width, height = rect
        bounds = self.left + x * self.scale, self.top + y * self.scale, width * self.scale, height * self.scale
        image(self.canvas, (self.key, key), region, bounds, self.alpha * alpha, depth, tint)
