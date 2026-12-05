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
提供共享绘制矩形、输入命中和语义操作的按钮。
"""


from .geometry import centered
from .panel import draw_panel
from .theme import BLUE, INK, MUTED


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
        draw_panel(canvas, (self.key, "edge"), centered(x, y, width, height), edge, alpha, depth)
        draw_panel(canvas, (self.key, "face"), centered(x, y, width - 0.006, height - 0.009), face, alpha, depth + 1)
        sprite, text_width, text_height = self.label
        canvas.image((self.key, "text"), sprite, centered(x, y, text_width * scale, text_height * scale),
                     INK if self.enabled else MUTED, alpha, depth + 2)
