# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
登记选曲页使用的图集、文案和徽标。
"""


from .....common.worlds import SONG_COVER_EFFECT_PREFIX, WORLDS
from ..atlas import Atlas, Region
from ..font_layout import SONG_CREDITS
from ..widgets.badge import Badge
from ..widgets.label import Label, label
from ..widgets.theme import BODY_SIZE, SUBTITLE_SIZE, TITLE_SIZE


ROW_RIGHT = 732
BUTTON_HEIGHT = 40
MODE_BUTTON_WIDTH = 52
MODE_ICON_SIZE = 25
NO_FAIL_RECT = (ROW_RIGHT - MODE_BUTTON_WIDTH, 38, MODE_BUTTON_WIDTH, BUTTON_HEIGHT)
MODE_ICON_RECT = (
    (MODE_BUTTON_WIDTH - MODE_ICON_SIZE) * 0.5, (BUTTON_HEIGHT - MODE_ICON_SIZE) * 0.5, MODE_ICON_SIZE, MODE_ICON_SIZE,
)

INK = (242 / 255.0, 242 / 255.0, 235 / 255.0)
MUTED = (158 / 255.0, 176 / 255.0, 191 / 255.0)
DIM = (94 / 255.0, 107 / 255.0, 125 / 255.0)
NEW_INK = (1.0, 0.44, 0.49)
CLEARED_INK = (0.40, 0.86, 0.69)
AUTO_INK = (0.63, 0.82, 1.0)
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
# 模式按钮使用整块卡面，避免按压缩放时出现切片接缝。
MODE_BUTTON = tuple(Region(ART, 1720 + variant * 80, 716, 76, 64) for variant in range(3))
MODE_ACTIVE = Region(ART, 1960, 716, 76, 64)
PAGER_ARROWS = (Region(ART, 1544, 0, 184, 80), Region(ART, 1732, 0, 184, 80))
PAGER_LABELS = tuple(label(key, 92, 40, BODY_SIZE) for key in ("previous_page", "next_page"))
MENU_ICON = Region(ART, 1888, 144, 64, 64)
ROW_NEW = Badge(Region(ART, 1692, 92, 60, 32), label("new_song", 36, 22, BODY_SIZE), NEW_INK)
ROW_CLEARED = Badge(Region(ART, 1756, 92, 76, 32), label("cleared_song", 52, 22, BODY_SIZE), CLEARED_INK)
ROW_AUTO = Badge(Region(ART, 1836, 92, 64, 32), label("auto_badge", 44, 22, BODY_SIZE), AUTO_INK)
AUTO_NOTE = Badge(Region(ART, 1544, 220, 424, 44), label("auto_note", 212, 24, BODY_SIZE), AUTO_INK)
LAST_PLAYED = Badge(Region(ART, 1784, 268, 88, 32), label("last_played", 68, 22, BODY_SIZE), MUTED)
EMPTY = Region(ART, 1664, 324, 368, 202)
EMPTY_LABEL = label("empty_songs", 208, 28, SUBTITLE_SIZE)
EMPTY_HINT = label("empty_songs_hint", 208, 22, BODY_SIZE)
EMPTY_DETAILS = (Label(u"—", 84, 28, SUBTITLE_SIZE), label("empty_song", 84, 24, BODY_SIZE))
BEST_LABELS = tuple(label(key, 64, 24, BODY_SIZE) for key in ("best_accuracy", "max_combo"))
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
WORLD_TITLES = {world['id']: Label(world['name'], 512, 44, TITLE_SIZE, align=0.0, shadow=True) for world in WORLDS}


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
