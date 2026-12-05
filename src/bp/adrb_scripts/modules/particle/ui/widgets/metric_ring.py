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
from ..theme import METRIC_RING_STYLE, mix_color
from .image import draw_image
from .number import LARGE_DIGITS, draw_baseline_number


def _ring_cell(index, gradient):
    """
    在圆环上按顺时针方向定位方格，并按主题渐变采样红紫蓝颜色。
    """
    angle = (index / 12.0 - 0.5) * pi
    fraction = index * 2.0 / 23.0
    segment = min(1, int(fraction))
    color = mix_color(gradient[segment], gradient[segment + 1], fraction - segment)
    return round(66.0 * cos(angle), 1), round(66.0 * sin(angle), 1), color


class MetricRing(object):
    """
    同一圆环皮肤可用于不同指标，配色与字号统一由主题提供。
    """
    def __init__(self, base, pip):
        self.base = base
        self.pip = pip
        self.cells = tuple(_ring_cell(index, METRIC_RING_STYLE.gradient) for index in range(24))

    def draw(self, canvas, key, center, title, caption, value, limit, age, percent=False):
        """
        按上限计算圆环占比，可展示递增整数或百分比。
        """
        x, y = center
        fraction = value / float(limit)
        title_alpha, caption_alpha, progress = animations.metric_pose(age)
        draw_image(canvas, (key, "base"), self.base, x, y, depth=2)
        draw_image(canvas, (key, "label"), title, x, y - 33.0, title_alpha, tint=METRIC_RING_STYLE.title_tint)
        draw_image(canvas, (key, "caption"), caption, x, y + 34.0, caption_alpha, tint=METRIC_RING_STYLE.caption_tint)
        if value < 0:
            text = "-"
        elif percent:
            amount = value * progress * 100.0 / limit
            text = "100" if amount == 100.0 else "{0:.2f}".format(amount)
        else:
            text = str(int(value * progress + 0.5))
        width = sum(LARGE_DIGITS[glyph].advance for glyph in text)
        baseline = y + 9.6
        draw_baseline_number(
            canvas, (key, "value"), text, x - width * 0.5, baseline, large=True, tone=METRIC_RING_STYLE.value_tone,
        )
        if percent and value >= 0:
            draw_baseline_number(
                canvas, (key, "percent"), "%", x + width * 0.5 + 2.0, baseline,
                large=False, tone=METRIC_RING_STYLE.percent_tone,
            )

        for index, alpha in animations.ring_cells(age, fraction, len(self.cells), progress):
            dx, dy, tint = self.cells[index]
            draw_image(canvas, (key, "pip", index), self.pip, x + dx, y + dy, alpha, tint=tint)
