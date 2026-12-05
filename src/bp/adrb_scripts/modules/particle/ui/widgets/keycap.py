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
绘制与街机键位提示一致的按钮边框和键名。
"""


from ..atlas import SOLID
from ..theme import KEYCAP_BORDER, KEYCAP_FACE
from .image import draw_overlay_image


def draw_keycap(canvas, key, label, x, y, alpha, width, height):
    """
    用给定尺寸绘制键帽与略微上移的键面和文字。
    """
    draw_overlay_image(
        canvas, key + "_edge", SOLID, x, y, alpha, size=(width, height), tint=KEYCAP_BORDER,
    )
    draw_overlay_image(
        canvas, key + "_face", SOLID, x, y - 1.0, alpha, 10, size=(width - 4.0, height - 6.0),
        tint=KEYCAP_FACE,
    )
    draw_overlay_image(canvas, key, label, x, y - 1.0, alpha, 11)
