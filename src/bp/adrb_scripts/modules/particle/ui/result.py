# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
绘制通关结算页，包括标题、精准度与连击圆环、判定统计和入场动画。
"""


from math import cos, pi, sin

from .atlas import Atlas, Region
from .pause import DIVIDER, LIGHTS
from .timeline import unit
from .widgets import BODY_SIZE, TITLE_SIZE, Label, SONG_SUBTITLES, centered, label


ATLAS = Atlas("nuoyan:adrb_ui_result", 1024, 1024)
WIDTH, HEIGHT = 768.0, 512.0
CENTER, RING_Y = 384.0, 260.0
RING_OFFSET = 88.0
WHITE = (1.0, 1.0, 1.0)
INK = (242 / 255.0, 242 / 255.0, 235 / 255.0)
MUTED = (158 / 255.0, 176 / 255.0, 191 / 255.0)
CAPTION_INK = (94 / 255.0, 107 / 255.0, 125 / 255.0)
MISS_INK = (217 / 255.0, 88 / 255.0, 1.0)
JUDGMENT_COLORS = tuple(
    tuple(channel / 255.0 for channel in color)
    for color in ((252, 255, 77), (96, 255, 78), (252, 255, 77), (255, 0, 0), (255, 111, 78), (255, 111, 78))
)
GRADIENT = ((255, 59, 77), (173, 41, 250), (61, 173, 255))
FADE = (0.45, 0.0, 0.55, 1.0)
SLIDE = (0.22, 1.0, 0.36, 1.0)
GLOW = (0.25, 0.1, 0.25, 1.0)
POP = (0.34, 1.56, 0.64, 1.0)
GLYPHS = "0123456789.-%"


def _format_accuracy(value):
    """
    精准度为 100% 时省略小数，其余值保留两位小数。
    """
    if value == 100.0:
        return "100"
    return "{0:.2f}".format(value)


def _region(x, y, width, height):
    """
    按两倍分辨率截取设计稿中的图块。
    """
    return Region(ATLAS, x * 2, y * 2, width * 2, height * 2)


MASK = _region(0, 0, 364, 4)
CLEAR_TITLE = label("cleared", 144, 48, TITLE_SIZE, shadow=True)
ACCURACY_RING = (
    "clear_accuracy", CENTER - RING_OFFSET,
    label("accuracy", 64, 22, BODY_SIZE), label("accuracy_caption", 120, 22, BODY_SIZE),
)
COMBO_RING = (
    "clear_combo", CENTER + RING_OFFSET,
    label("result_combo", 64, 22, BODY_SIZE), label("combo", 120, 22, BODY_SIZE),
)
RING_BASE = _region(0, 64, 144, 144)
PIP = _region(152, 64, 28, 28)
JUDGMENT_LABELS = tuple(
    label("result_" + key, 96, 26, BODY_SIZE)
    for key in ("early", "perfect", "late", "too_early", "very_early", "very_late", "checkpoints")
)
MISS_LABEL = label("result_miss", 96, 26, BODY_SIZE)
LARGE_DIGITS = {glyph: Label(glyph, 36, 46, TITLE_SIZE) for glyph in GLYPHS}
SMALL_DIGITS = {glyph: Label(glyph, 24, 26, BODY_SIZE) for glyph in GLYPHS}


def _ring_cell(index):
    """
    在圆环上按顺时针方向定位方格，并取红紫蓝之间的渐变色。
    """
    angle = (index / 12.0 - 0.5) * pi
    fraction = index * 2.0 / 23.0
    segment = min(1, int(fraction))
    color = tuple(
        int(left + (right - left) * (fraction - segment) + 0.5) / 255.0
        for left, right in zip(GRADIENT[segment], GRADIENT[segment + 1])
    )
    return round(66.0 * cos(angle), 1), round(66.0 * sin(angle), 1), color


RING_CELLS = tuple(_ring_cell(index) for index in range(24))


def _ease(progress, controls):
    """
    将设计稿的 CSS 三次贝塞尔时间曲线换算为插值。
    """
    progress = unit(progress)
    if progress == 0.0 or progress == 1.0:
        return progress
    x1, y1, x2, y2 = controls
    left, right = 0.0, 1.0
    for _ in range(12):
        t = (left + right) * 0.5
        u = 1.0 - t
        x = 3.0 * t * u * (u * x1 + t * x2) + t ** 3
        if x < progress:
            left = t
        else:
            right = t
    return 3.0 * t * u * (u * y1 + t * y2) + t ** 3


def _count_up(progress):
    """
    以与设计稿相同的三次减速曲线递增数字。
    """
    return 1.0 - (1.0 - unit(progress)) ** 3


def _image(canvas, key, region, x, y, alpha=1.0, depth=3, scale=1.0, tint=WHITE, size=None):
    """
    将 768×512 的设计坐标投到街机画布，并补偿粒子面相对屏面的透视放大。
    """
    width, height = size or (region.width * 0.5, region.height * 0.5)
    # 正面游玩机位距离屏面 1.65 格，粒子每层再向相机靠近 0.004 格。
    projection = 1.0 - (0.012 + 0.004 * depth) / 1.65
    bounds = centered(
        0.5 + (x / WIDTH - 0.5) * projection,
        0.5 + (y / HEIGHT - 0.5) * projection,
        width / WIDTH * projection * scale,
        height / HEIGHT * projection * scale,
    )
    canvas.image(key, region, bounds, tint, alpha, depth)


def _number(canvas, key, text, left, baseline, size, tint, alpha=1.0, scale=1.0):
    """
    沿共同基线逐字排数字，按字号和实际字宽推进。
    """
    digits = LARGE_DIGITS if size == TITLE_SIZE else SMALL_DIGITS
    offset = -size * (10.0 / 32.0)
    for index, glyph in enumerate(text):
        width = digits[glyph].advance * scale
        _image(canvas, (key, index), digits[glyph], left + width * 0.5, baseline + offset * scale,
               alpha, scale=scale, tint=tint)
        left += width


def _heading(canvas, name, age):
    """
    绘制下降的通关标题、暂停页同款分割线和淡入的曲名。
    """
    drop = _ease((age - 0.04) / 0.30, SLIDE)
    _image(canvas, "clear_title", CLEAR_TITLE, CENTER, 89.0 - 12.0 * (1.0 - drop), drop)
    spread = _ease((age - 0.08) / 0.32, SLIDE)
    if spread:
        _image(canvas, "clear_divider", DIVIDER, CENTER, 125.0, size=(224.0 * spread, 2.0))
        for index, direction in enumerate((-1.0, 1.0)):
            _image(canvas, ("clear_divider_cap", index), LIGHTS[index], CENTER + direction * 115.0 * spread,
                   125.0, spread, depth=4)
    _image(canvas, "clear_divider_diamond", LIGHTS[2], CENTER, 125.0, _ease((age - 0.26) / 0.20, FADE), depth=5)
    _image(canvas, "clear_song", SONG_SUBTITLES[name], CENTER, 146.5, _ease((age - 0.14) / 0.26, FADE), tint=INK)


def _metric_ring(canvas, ring, value, limit, age, percent=False):
    """
    用同一个圆环排版居中数值，并按占比点亮渐变方格。
    """
    key, x, title, caption = ring
    _image(canvas, (key, "base"), RING_BASE, x, RING_Y, depth=2)
    _image(canvas, (key, "label"), title, x, 227.0,
           _ease((age - 0.55) / 0.26, FADE), tint=MUTED)
    _image(canvas, (key, "caption"), caption, x, 294.0,
           _ease((age - 0.60) / 0.26, FADE), tint=CAPTION_INK)
    progress = _count_up((age - 0.60) / 0.90)
    if value < 0:
        text = "-"
    elif percent:
        text = _format_accuracy(value * progress * 100.0 / limit)
    else:
        text = str(int(value * progress + 0.5))
    width = sum(LARGE_DIGITS[glyph].advance for glyph in text)
    _number(canvas, (key, "value"), text, x - width * 0.5, 269.6, TITLE_SIZE, INK)
    if percent and value >= 0:
        _number(canvas, (key, "percent"), "%", x + width * 0.5 + 2.0, 269.6, BODY_SIZE, MUTED)

    # 每格达到四舍五入的阈值后，在 0.1 秒内完成填色和泛光。
    goal = unit(value / float(limit)) * len(RING_CELLS)
    for index in range(int(goal * progress + 0.5)):
        dx, dy, tint = RING_CELLS[index]
        threshold = (index + 0.5) / goal
        activated = 0.60 + 0.90 * (1.0 - (1.0 - threshold) ** (1.0 / 3.0))
        _image(canvas, (key, "pip", index), PIP, x + dx, RING_Y + dy,
               _ease((age - activated) / 0.10, GLOW), tint=tint)


def _judgments(canvas, result, age):
    """
    按行绘制判定、检查点以及不死模式的失误次数。
    """
    for index, tint in enumerate(JUDGMENT_COLORS):
        delay = 0.70 + index * 0.06
        alpha = _ease((age - delay) / 0.26, FADE)
        x = 256.0 + index % 3 * 128.0
        baseline = 380.0 + index // 3 * 30.0
        text = str(int(result[index] * _count_up((age - delay) / 0.45) + 0.5)) if result[6] >= 0 else "-"
        _image(canvas, ("clear_judgment_label", index), JUDGMENT_LABELS[index], x, baseline - 6.0, alpha, tint=tint)
        _number(canvas, ("clear_judgment_value", index), text, x + 24.8, baseline, BODY_SIZE, tint, alpha)

    pop = _ease((age - 1.55) / 0.24, POP)
    alpha, scale = unit(pop), 0.6 + 0.4 * pop
    baseline = 436.0 + 4.0 * scale
    _image(canvas, "clear_checkpoint_label", JUDGMENT_LABELS[6], CENTER, baseline - 6.0 * scale,
           alpha, scale=scale, tint=INK)
    text = str(result[7]) if result[7] >= 0 else "-"
    _number(canvas, "clear_checkpoint_value", text, CENTER + 44.0 * scale, baseline, BODY_SIZE, INK, alpha, scale)
    if len(result) > 8:
        text = str(result[8]) if result[8] >= 0 else "-"
        _image(canvas, "clear_miss_label", MISS_LABEL, 256.0, baseline - 6.0 * scale, alpha, scale=scale, tint=MISS_INK)
        _number(canvas, "clear_miss_value", text, 256.0 + 24.8 * scale, baseline, BODY_SIZE, MISS_INK, alpha, scale)


def clear_result(canvas, name, result, age, combo_result=()):
    """
    按通关时钟绘制屏内结算及其入场动画。
    """
    # 遮罩放在屏面前，覆盖发光外框以内的 728×472 区域。
    _image(canvas, "clear_mask", MASK, CENTER, 256.0, _ease(age / 0.26, FADE), depth=1, size=(728, 472))
    _heading(canvas, name, age)
    _metric_ring(canvas, ACCURACY_RING, result[6], 10000, age, percent=True)
    combo, note_count = combo_result or (-1, 1)
    _metric_ring(canvas, COMBO_RING, combo, note_count, age)
    _judgments(canvas, result, age)
