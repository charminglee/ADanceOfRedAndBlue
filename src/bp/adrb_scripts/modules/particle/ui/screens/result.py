# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
绘制通关结算页，包括标题、精准度与连击圆环、判定统计和入场动画。
"""


from .. import animations
from ..atlas import Atlas, Region
from ..widgets.divider import draw_divider
from ..widgets.image import draw_image
from ..widgets.label import label, Label
from ..widgets.metric_ring import MetricRing
from ..widgets.number import draw_baseline_number
from ..widgets.theme import BODY_SIZE, TITLE_SIZE
from .....common.worlds import WORLD_CHARTS


SONG_SUBTITLES = {
    name: Label(name, 256, 22, BODY_SIZE)
    for charts in WORLD_CHARTS.values()
    for name, _ in charts
}


ATLAS = Atlas("nuoyan:adrb_ui_result", 1024, 1024)
CENTER, RING_Y = 384.0, 260.0
RING_OFFSET = 88.0
INK = (242 / 255.0, 242 / 255.0, 235 / 255.0)
MUTED = (158 / 255.0, 176 / 255.0, 191 / 255.0)
CAPTION_INK = (94 / 255.0, 107 / 255.0, 125 / 255.0)
MISS_INK = (217 / 255.0, 88 / 255.0, 1.0)
JUDGMENT_COLORS = tuple(
    tuple(channel / 255.0 for channel in color)
    for color in ((252, 255, 77), (96, 255, 78), (252, 255, 77), (255, 0, 0), (255, 111, 78), (255, 111, 78))
)
GRADIENT = ((255, 59, 77), (173, 41, 250), (61, 173, 255))


def _region(x, y, width, height):
    """
    按两倍分辨率截取设计稿中的图块。
    """
    return Region(ATLAS, x * 2, y * 2, width * 2, height * 2)


MASK = _region(0, 0, 364, 4)
CLEAR_TITLE = label("cleared", 144, 48, TITLE_SIZE, shadow=True)
ACCURACY_LABELS = (
    label("accuracy", 64, 22, BODY_SIZE), label("accuracy_caption", 120, 22, BODY_SIZE),
)
COMBO_LABELS = (
    label("result_combo", 64, 22, BODY_SIZE), label("combo", 120, 22, BODY_SIZE),
)
METRIC_RING = MetricRing(_region(0, 64, 144, 144), _region(152, 64, 28, 28), GRADIENT, INK, MUTED, CAPTION_INK)
JUDGMENT_LABELS = tuple(
    label("result_" + key, 96, 26, BODY_SIZE)
    for key in ("early", "perfect", "late", "too_early", "very_early", "very_late", "checkpoints")
)
MISS_LABEL = label("result_miss", 96, 26, BODY_SIZE)


def _heading(canvas, name, age):
    """
    绘制下降的通关标题、暂停页同款分割线和淡入的曲名。
    """
    drop, title_offset, spread, diamond, song = animations.RESULT_HEADING(age)
    draw_image(canvas, "clear_title", CLEAR_TITLE, CENTER, 89.0 + title_offset, drop)
    draw_divider(
        draw_image, canvas, ("clear_divider", ("clear_divider_cap",), "clear_divider_diamond"),
        CENTER, 125.0, 1.0, spread, diamond, 3,
    )
    draw_image(canvas, "clear_song", SONG_SUBTITLES[name], CENTER, 146.5, song, tint=INK)


def _judgments(canvas, result, age):
    """
    按行绘制判定、检查点以及不死模式的失误次数。
    """
    for index, tint in enumerate(JUDGMENT_COLORS):
        alpha, progress = animations.count_row(age, index)
        x = 256.0 + index % 3 * 128.0
        baseline = 380.0 + index // 3 * 30.0
        text = str(int(result[index] * progress + 0.5)) if result[6] >= 0 else "-"
        draw_image(canvas, ("clear_judgment_label", index), JUDGMENT_LABELS[index], x, baseline - 6.0, alpha, tint=tint)
        draw_baseline_number(canvas, ("clear_judgment_value", index), text, x + 24.8, baseline, BODY_SIZE, tint, alpha)

    alpha, scale = animations.statistics_pop(age)
    baseline = 436.0 + 4.0 * scale
    draw_image(
        canvas, "clear_checkpoint_label", JUDGMENT_LABELS[6], CENTER, baseline - 6.0 * scale, alpha, scale=scale, tint=INK,
    )
    text = str(result[7]) if result[7] >= 0 else "-"
    draw_baseline_number(
        canvas, "clear_checkpoint_value", text, CENTER + 44.0 * scale, baseline, BODY_SIZE, INK, alpha, scale,
    )
    if len(result) > 8:
        text = str(result[8]) if result[8] >= 0 else "-"
        draw_image(canvas, "clear_miss_label", MISS_LABEL, 256.0, baseline - 6.0 * scale, alpha, scale=scale, tint=MISS_INK)
        draw_baseline_number(
            canvas, "clear_miss_value", text, 256.0 + 24.8 * scale, baseline, BODY_SIZE, MISS_INK, alpha, scale,
        )


def clear_result(canvas, name, result, age, combo_result=()):
    """
    按通关时钟绘制屏内结算及其入场动画。
    """
    # 遮罩放在屏面前，覆盖发光外框以内的 728×472 区域。
    draw_image(canvas, "clear_mask", MASK, CENTER, 256.0, animations.RESULT_MASK(age), depth=1, size=(728, 472))
    _heading(canvas, name, age)
    title, caption = ACCURACY_LABELS
    METRIC_RING.draw(
        canvas, "clear_accuracy", (CENTER - RING_OFFSET, RING_Y), title, caption, result[6], 10000, age, percent=True,
    )
    combo, note_count = combo_result or (-1, 1)
    title, caption = COMBO_LABELS
    METRIC_RING.draw(canvas, "clear_combo", (CENTER + RING_OFFSET, RING_Y), title, caption, combo, note_count, age)
    _judgments(canvas, result, age)
