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
绘制纯色面板与蒙层。
"""


from ..atlas import SOLID


def draw_panel(canvas, key, bounds, tint, alpha=1.0, depth=0):
    """
    放置纯色面板，alpha 可用于蒙层或淡入淡出。
    """
    canvas.image(key, SOLID, bounds, tint, alpha, depth)
