# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
选曲图集、设计坐标与刻角卡片的绘制。
"""


from collections import namedtuple

from ....common.worlds import SONG_COVER_EFFECT_PREFIX, WORLDS
from .atlas import Atlas, Region, glow
from .font_layout import SONG_CREDITS
from .timeline import press_scale, smooth
from .widgets import BODY_SIZE, SUBTITLE_SIZE, TITLE_SIZE, Button, Label, label


WIDTH, HEIGHT = 768.0, 512.0
ROW_RIGHT = 732
BUTTON_HEIGHT = 40
MODE_BUTTON_WIDTH = 52
MODE_ICON_SIZE = 25
NO_FAIL_RECT = (ROW_RIGHT - MODE_BUTTON_WIDTH, 38, MODE_BUTTON_WIDTH, BUTTON_HEIGHT)
MODE_ICON_RECT = (
    (MODE_BUTTON_WIDTH - MODE_ICON_SIZE) * 0.5, (BUTTON_HEIGHT - MODE_ICON_SIZE) * 0.5, MODE_ICON_SIZE, MODE_ICON_SIZE,
)
COMPACT_FRAME_CAP = 24
CARD_FOCUS_DURATION = 0.12
PAGER_ENTER_DURATION = 0.26
PAGER_LEAVE_DELAY = 0.16
PAGER_LEAVE_DURATION = 0.22
# 选曲背景要越过屏面着色器略微提前写入的深度。
LAYER_OFFSET = 2
WHITE = (1.0, 1.0, 1.0)
INK = (242 / 255.0, 242 / 255.0, 235 / 255.0)
MUTED = (158 / 255.0, 176 / 255.0, 191 / 255.0)
DIM = (94 / 255.0, 107 / 255.0, 125 / 255.0)
NEW_INK = (1.0, 0.44, 0.49)
CLEARED_INK = (0.40, 0.86, 0.69)
AUTO_INK = (0.63, 0.82, 1.0)
MINI_FRAME = (38 / 255.0, 46 / 255.0, 64 / 255.0)
EMPTY_COVER = (11 / 255.0, 14 / 255.0, 22 / 255.0)
ART = Atlas("nuoyan:adrb_ui_song_select", 2048, 1024)
Badge = namedtuple("Badge", "region label tint")

SKY = Region(ART, 0, 0, 728, 472)
SKY_PULSE = Region(ART, 0, 480, 728, 472)
FEATURE = tuple(Region(ART, 736 + variant * 268, 0, 264, 410) for variant in range(3))
ROW = tuple(
    tuple(Region(ART, 736 + color * 464, 416 + variant * 100, 460, 96) for variant in range(3))
    for color in range(2)
)
PAGER = tuple(Region(ART, 736 + variant * 120, 716, 116, 64) for variant in range(4))
# 模式按钮使用整块卡面，避免按压缩放时出现切片接缝。
MODE_BUTTON = tuple(Region(ART, 1720 + variant * 80, 716, 76, 64) for variant in range(3))
MODE_ACTIVE = Region(ART, 1960, 716, 76, 64)
PAGER_ARROWS = (Region(ART, 1544, 0, 184, 80), Region(ART, 1732, 0, 184, 80))
PAGER_LABELS = tuple(label(key, 92, 40, BODY_SIZE) for key in ("previous_page", "next_page"))
MENU_ICON = Region(ART, 1888, 144, 64, 64)
ROW_NEW = Badge(Region(ART, 1692, 92, 60, 32), label("new_song", 36, 22, BODY_SIZE), NEW_INK)
ROW_CLEARED = Badge(Region(ART, 1756, 92, 76, 32), label("cleared_song", 52, 22, BODY_SIZE), CLEARED_INK)
ROW_AUTO = Badge(Region(ART, 1836, 92, 64, 32), label("auto_badge", 44, 22, BODY_SIZE), AUTO_INK)
AUTO_NOTE = Badge(Region(ART, 1544, 220, 424, 44), label("auto_note", 212, 26, BODY_SIZE), AUTO_INK)
NEW = Badge(Region(ART, 1544, 268, 68, 38), label("new_song", 42, 24, BODY_SIZE), NEW_INK)
CLEARED = Badge(Region(ART, 1616, 268, 88, 38), label("cleared_song", 56, 24, BODY_SIZE), CLEARED_INK)
LAST_PLAYED = Badge(Region(ART, 1784, 268, 88, 32), label("last_played", 68, 22, BODY_SIZE), MUTED)
EMPTY = Region(ART, 1664, 324, 368, 202)
EMPTY_LABEL = label("empty_songs", 208, 28, SUBTITLE_SIZE)
EMPTY_HINT = label("empty_songs_hint", 208, 22, BODY_SIZE)
EMPTY_DETAILS = (Label(u"—", 84, 28, SUBTITLE_SIZE), label("empty_song", 84, 24, BODY_SIZE))
BEST_LABEL = label("best_accuracy", 64, 24, BODY_SIZE)
TOASTS = tuple(
    Badge(Region(ART, 1372, 788 + index * 59, 448, 58), label(key, 264, 29, BODY_SIZE), NEW_INK)
    for index, key in enumerate(("song_error", "empty_songs", "first_page", "last_page"))
)
MODE_TOASTS = {
    'auto_play': tuple(
        Badge(TOASTS[-1].region, label(key, 264, 29, BODY_SIZE), NEW_INK) for key in ("auto_off", "auto_on")
    ),
    'no_fail': tuple(
        Badge(TOASTS[-1].region, label(key, 264, 29, BODY_SIZE), NEW_INK) for key in ("no_fail_off", "no_fail_on")
    ),
}
COVER_FRAME = Region(ART, 1832, 788, 214, 214)
GLYPHS = u"0123456789/.%—"
WORLD_TITLES = {world['id']: Label(world['name'], 512, 44, TITLE_SIZE, align=0.0, shadow=True) for world in WORLDS}
DIGITS = {glyph: Label(glyph, 14, 22, BODY_SIZE) for glyph in GLYPHS + " "}


def song_details(name, path):
    """
    分别排版列表文字和封面下方的标题、作者及 BPM。
    """
    artist, bpm = SONG_CREDITS[path]
    row = (Label(name, 258, 28, SUBTITLE_SIZE, align=0.0), Label(artist, 258, 22, BODY_SIZE, align=0.0))
    feature = (Label(name, 220, 28, SUBTITLE_SIZE), Label(artist, 220, 22, BODY_SIZE), Label(bpm, 220, 22, BODY_SIZE))
    return row, feature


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
    bounds = (x, y, x + width, y + height)
    if isinstance(region, Label):
        for suffix, glyph, box, ink, layer in region.layout(bounds, tint, depth):
            _draw_image(canvas, (key, suffix), glyph, box, alpha, layer, ink)
        return
    _draw_image(canvas, key, region, bounds, alpha, depth, tint)


def _draw_image(canvas, key, region, bounds, alpha, depth, tint):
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
    projection = 1.0 - (0.012 + 0.004 * depth) / 1.65
    bounds = (
        0.5 + (left / WIDTH - 0.5) * projection,
        0.5 + (top / HEIGHT - 0.5) * projection,
        0.5 + (right / WIDTH - 0.5) * projection,
        0.5 + (bottom / HEIGHT - 0.5) * projection,
    )
    canvas.image(key, region, bounds, tint, alpha, depth)


def glyph_advance(glyph):
    """
    使用设计稿数字的字宽来排列页码、序号和准度。
    """
    return DIGITS[glyph].advance


def digits(place, key, text, left, top, tint):
    """
    沿同一行排版数字和标点。
    """
    for index, glyph in enumerate(text):
        advance = glyph_advance(glyph)
        if glyph != " ":
            place((key, index), DIGITS[glyph], (left + (advance - 14.0) * 0.5, top, 14, 22), tint=tint)
        left += advance


class SongButton(Button):
    """
    以同一份设计矩形定位控件的命中区域和卡面。
    """
    def __init__(self, key, rect, skin, action, value=None, enabled=True, frame_cap=0):
        x, y, width, height = rect
        bounds = x / WIDTH, y / HEIGHT, (x + width) / WIDTH, (y + height) / HEIGHT
        super(SongButton, self).__init__(key, bounds, None, action, value, enabled=enabled)
        self.rect = rect
        self.frame_cap = frame_cap
        self.skin = (skin[0], glow(skin[1]), glow(skin[2])) + skin[3:]

    def pose(self, canvas, point, now, alpha, focus, pressed, offset=0.0, scale=1.0):
        """
        将悬停、按压回弹和闪光应用到卡面及其内容。
        """
        focus.set(float(self.enabled and self.hit(point)), now)
        flash = 0.0
        if pressed[0] == self.key:
            at = pressed[1]
            scale *= press_scale(now, at)
            flash = min(smooth((now - at) / 0.06), 1.0 - smooth((now - at - 0.06) / 0.14))
        return CardPose(canvas, self, alpha, offset, scale, focus.value(now), flash)


class CardPose(object):
    """
    让卡面与卡片内部的图块共用同一组动画变换。
    """
    def __init__(self, canvas, button, alpha, offset, scale, focus, flash):
        self.canvas = canvas
        self.key = button.key
        self.alpha = alpha
        self.scale = scale
        left, top, width, height = button.rect
        self.left = left + offset + width * (1.0 - scale) * 0.5
        self.top = top - 4.0 * focus + height * (1.0 - scale) * 0.5

        skin = button.skin
        self.frame_rect = (-12, -12, width + 24, height + 24)
        self.frame_cap = button.frame_cap
        variant = 3 if not button.enabled and button.action == "song_page" else 0
        self.frame("face", skin[variant], depth=2)
        self.frame("hover", skin[1], focus, depth=3)
        self.frame("flash", skin[2], flash, depth=4)

    def frame(self, key, region, alpha=1.0, depth=2):
        """
        按图集原高绘制时保留两端切角，只拉伸九宫格中间的列。
        """
        if alpha * self.alpha <= 0.0:
            return
        cap = self.frame_cap
        if not cap:
            self.image(key, region, self.frame_rect, alpha, depth)
            return
        x, y, width, height = self.frame_rect
        # 粒子 UV 从像素中心开始采样，相邻切片共享一列像素的中心。
        columns = (
            (0, cap + 1, 0, cap),
            (cap, region.width - 2 * cap, cap, width - 2 * cap),
            (region.width - cap - 1, cap + 1, width - cap, cap),
        )
        for index, (source_x, source_width, target_x, target_width) in enumerate(columns):
            patch = region._replace(x=region.x + source_x, width=source_width)
            self.image((key, index), patch, (x + target_x, y, target_width, height), alpha, depth)

    def image(self, key, region, rect, alpha=1.0, depth=5, tint=WHITE):
        """
        在卡片相对坐标中放置一个图块。
        """
        x, y, width, height = rect
        bounds = self.left + x * self.scale, self.top + y * self.scale, width * self.scale, height * self.scale
        image(self.canvas, (self.key, key), region, bounds, self.alpha * alpha, depth, tint)

    def badge(self, key, badge, rect, alpha, depth):
        """
        为徽标底板叠加共用字形。
        """
        self.image(key, badge.region, rect, alpha, depth)
        self.image((key, "text"), badge.label, rect, alpha, depth + 0.5, badge.tint)
