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
组合偏移值和步长按钮，共用焦点与滚动反馈。
"""


from .. import animations
from .geometry import HEIGHT, WIDTH
from .milliseconds import draw_milliseconds


class OffsetAdjustment(object):
    """
    让偏移控件共用焦点过渡和数值变动动画。
    """
    def __init__(self, buttons, key, compact=False):
        self.buttons = buttons
        self.key = key
        self.compact = compact
        self.focus = tuple(animations.Transition(animations.FOCUS_DURATION) for _ in buttons)
        self.reset_value()

    def reset_value(self):
        """
        切换面板时从当前偏移值开始，清除上一面板的滚动状态。
        """
        self.last_value = None
        self.roll = (0, 0.0)

    def draw(self, canvas, value, now, point, pressed, alpha, shift):
        """
        以按钮高度为基准居中排版，并在数值变化时播放滚动。
        """
        if self.last_value is not None and value != self.last_value:
            self.roll = (1 if value > self.last_value else -1, now)
        self.last_value = value
        direction, at = self.roll
        roll = animations.roll_value(now - at, direction, 5.0 if self.compact else 10.0)
        draw_milliseconds(
            canvas, self.key, value, WIDTH * 0.5 + shift, self.buttons[0].center[1] * HEIGHT, alpha, roll, self.compact,
        )

        for button, focus in zip(self.buttons, self.focus):
            focus.set(float(button.hit(point)), now)
            button.draw(canvas, alpha, shift, focus.value(now), pressed, now)
