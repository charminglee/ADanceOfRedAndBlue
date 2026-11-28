# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


from ....common.worlds import SONG_LABEL_INDEX
from .sprites import Atlas, Region


PLACEHOLDER = Atlas("nuoyan:adrb_ui_placeholder", 256, 512)
LABELS = Atlas("nuoyan:adrb_ui_labels", 512, 2048)
SONGS = Atlas("nuoyan:adrb_ui_songs", 512, 2048)
TITLE = Atlas("nuoyan:adrb_ui_title", 1024, 512)
SOLID = Region(PLACEHOLDER, 0, 0, 1, 1)
TITLE_WORDMARK = Region(TITLE, 214, 50, 340, 72)
PLACEHOLDER_WIDTHS = (168, 94, 168, 168, 94, 94, 54, 54, 54, 54)
SONG_ROW_HEIGHT = 32


def placeholder(row):
    """
    读取菜单的临时文字及符号图块，行高为 48 像素。
    """
    width = PLACEHOLDER_WIDTHS[row]
    return Region(PLACEHOLDER, (256 - width) // 2, 16 + row * 48, width, 48)


def song_label(name):
    """
    复用曲目图集顶部现有的字图行。
    """
    return Region(SONGS, 0, SONG_LABEL_INDEX[name] * SONG_ROW_HEIGHT, 512, SONG_ROW_HEIGHT)


def map_label(row):
    """
    读取地图铭牌或旧版返回地图按钮的文字。
    """
    return Region(LABELS, 384, 1904 + row * 16, 128, 16)


def screen_label(row):
    """
    读取普通字图行，避开左右两端存放的其他字块。
    """
    left = 112 if row < 15 else 224 if row == 23 else 0
    right = 384 if 17 <= row <= 22 else 512
    return Region(LABELS, left, row * 64, right - left, 64)


def digit(glyph):
    """
    对齐原数字字图中的十等分及结算用的标点。
    """
    if glyph in ".%-":
        return Region(LABELS, 384 + ".%-".index(glyph) * 32, 1408, 32, 32)
    index = int(glyph)
    left = int(round(index * 51.2))
    return Region(LABELS, left, 1728, int(round((index + 1) * 51.2)) - left, 64)
