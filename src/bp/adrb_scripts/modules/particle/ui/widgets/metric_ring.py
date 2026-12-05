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
绘制由数值驱动的渐变圆环、标题和说明。
"""


from math import cos, pi, sin

from .. import animations
from .image import draw_image
from .number import LARGE_DIGITS, draw_baseline_number
from .theme import BODY_SIZE, TITLE_SIZE


def _ring_cell(index, gradient):
    """
    在圆环上按顺时针方向定位方格，并取红紫蓝之间的渐变色。
    """
    angle = (index / 12.0 - 0.5) * pi
    fraction = index * 2.0 / 23.0
    segment = min(1, int(fraction))
    color = tuple(
        int(left + (right - left) * (fraction - segment) + 0.5) / 255.0
        for left, right in zip(gradient[segment], gradient[segment + 1])
    )
    return round(66.0 * cos(angle), 1), round(66.0 * sin(angle), 1), color



class MetricRing(object):
    """
    同一皮肤可用于不同指标，调用方提供标签、数值和上限。
    """
    def __init__(self, base, pip, gradient, value_ink, title_ink, caption_ink):
        self.base = base
        self.pip = pip
        self.value_ink = value_ink
        self.title_ink = title_ink
        self.caption_ink = caption_ink
        self.cells = tuple(_ring_cell(index, gradient) for index in range(24))

    def draw(self, canvas, key, center, title, caption, value, limit, age, percent=False):
        """
        按上限计算圆环占比，可展示递增整数或百分比。
        """
        x, y = center
        fraction = value / float(limit)
        title_alpha, caption_alpha, progress = animations.metric_pose(age)
        draw_image(canvas, (key, "base"), self.base, x, y, depth=2)
        draw_image(canvas, (key, "label"), title, x, y - 33.0, title_alpha, tint=self.title_ink)
        draw_image(canvas, (key, "caption"), caption, x, y + 34.0, caption_alpha, tint=self.caption_ink)
        if value < 0:
            text = "-"
        elif percent:
            amount = value * progress * 100.0 / limit
            text = "100" if amount == 100.0 else "{0:.2f}".format(amount)
        else:
            text = str(int(value * progress + 0.5))
        width = sum(LARGE_DIGITS[glyph].advance for glyph in text)
        baseline = y + 9.6
        draw_baseline_number(canvas, (key, "value"), text, x - width * 0.5, baseline, TITLE_SIZE, self.value_ink)
        if percent and value >= 0:
            draw_baseline_number(
                canvas, (key, "percent"), "%", x + width * 0.5 + 2.0, baseline, BODY_SIZE, self.title_ink,
            )

        for index, alpha in animations.ring_cells(age, fraction, len(self.cells), progress):
            dx, dy, tint = self.cells[index]
            draw_image(canvas, (key, "pip", index), self.pip, x + dx, y + dy, alpha, tint=tint)
