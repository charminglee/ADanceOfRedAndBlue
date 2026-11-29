# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


from .sprites import Atlas, Region


ATLAS = Atlas("nuoyan:adrb_ui_pause", 1024, 2048)
ICON_FRAME_DURATION = 0.05
ICON_FRAME_COUNT = 6


def _region(x, y, width, height):
    """
    按 2 倍分辨率的图集取出设计稿像素区域。
    """
    return Region(ATLAS, x * 2, y * 2, width * 2, height * 2)


CARD_ART = tuple(_region(index % 3 * 148, index // 3 * 140, 146, 138) for index in range(8))
BACK_ART = tuple(_region(index * 148, 914, 147, 101) for index in range(3))
# 每行是一枚图标的六帧，依次为返回、自动模式、多人对战、设置和退出。
ICONS = tuple(
    tuple(_region(frame * 34, 424 + row * 34, 32, 32) for frame in range(ICON_FRAME_COUNT))
    for row in range(5)
)
LOCK = _region(232, 424, 14, 16)
CARD_LABELS = tuple(_region(256, 424 + row * 24, 96, 20) for row in range(5))
BACK_LABEL = _region(256, 552, 96, 24)
TITLES = tuple(_region(376, 424 + row * 52, 104, 48) for row in range(3))
DIVIDER = _region(0, 652, 224, 2)
LIGHTS = tuple(_region(232 + index * 36, 638, 32, 32) for index in range(5))
MASK = _region(0, 680, 364, 6)
FOOTERS = tuple(_region(0, 692 + index * 20, 384, 18) for index in range(5))
CONTEXTS = tuple(_region(0, 794 + index * 20, 224, 16) for index in range(3))
PROGRESS_PREFIX = _region(232, 794, 42, 16)
PROGRESS_SUFFIX = _region(280, 794, 85, 16)
PROGRESS_DIGITS = {
    glyph: _region(232 + index * 11, 814, 9, 16)
    for index, glyph in enumerate("0123456789%")
}
VERSUS_TOAST = _region(0, 865, 204, 36)
