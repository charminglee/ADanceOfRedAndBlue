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
在基础按钮上绘制开关的开闭状态。
"""


from ..theme import TOGGLE_TRACK, Tone, tone_color
from .button import Button
from .geometry import centered
from .panel import draw_panel


class ToggleButton(Button):
    """
    在通用按钮上显示开关轨道和当前位置。
    """
    def __init__(self, key, bounds, label, action, checked):
        self.checked = checked
        super(ToggleButton, self).__init__(
            key, bounds, label, action, tone=Tone.SUCCESS if checked else Tone.MUTED,
        )

    def draw(self, canvas, alpha=1.0, offset=0.0, scale=1.0, focus=0.0, depth=2):
        """
        绘制可随按钮一起移动和缩放的开关。
        """
        super(ToggleButton, self).draw(canvas, alpha, offset, scale, focus, depth)
        left, top, right, bottom = self.bounds
        x = (left + right) / 2.0 + (right - left) * 0.38 * scale
        y = (top + bottom) / 2.0 + offset
        draw_panel(
            canvas, (self.key, "track"), centered(x, y, 0.031 * scale, 0.024 * scale),
            TOGGLE_TRACK, alpha, depth + 3,
        )
        x += (0.009 if self.checked else -0.009) * scale
        draw_panel(
            canvas, (self.key, "knob"), centered(x, y, 0.011 * scale, 0.018 * scale),
            tone_color(self.tone), alpha, depth + 4,
        )
