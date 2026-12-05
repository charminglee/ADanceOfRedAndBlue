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


from .....common.worlds import WORLD_CHARTS
from .. import animations
from ..atlas import Atlas, Region
from ..theme import JUDGMENT_TONES, TextRole, Tone
from ..widgets.divider import draw_divider
from ..widgets.image import draw_image
from ..widgets.label import Label, label
from ..widgets.metric_ring import MetricRing
from ..widgets.number import draw_baseline_number


SONG_SUBTITLES = {
    name: Label(name, 256, 22, TextRole.BODY)
    for charts in WORLD_CHARTS.values()
    for name, _ in charts
}


ATLAS = Atlas("nuoyan:adrb_ui_result", 1024, 1024)
CENTER, RING_Y = 384.0, 260.0
RING_OFFSET = 88.0


def _region(x, y, width, height):
    """
    按两倍分辨率截取设计稿中的图块。
    """
    return Region(ATLAS, x * 2, y * 2, width * 2, height * 2)


MASK = _region(0, 0, 364, 4)
CLEAR_TITLE = label("cleared", 144, 48, TextRole.TITLE)
ACCURACY_LABELS = (
    label("accuracy", 64, 22, TextRole.MUTED),
    label("accuracy_caption", 120, 22, TextRole.DIM),
)
COMBO_LABELS = (
    label("result_combo", 64, 22, TextRole.MUTED),
    label("combo", 120, 22, TextRole.DIM),
)
METRIC_RING = MetricRing(_region(0, 64, 144, 144), _region(152, 64, 28, 28))
JUDGMENT_KEYS = ("early", "perfect", "late", "too_early", "very_early", "very_late")
JUDGMENT_LABELS = tuple(
    label("result_" + key, 96, 26, TextRole.BODY, tone=tone)
    for key, tone in zip(JUDGMENT_KEYS, JUDGMENT_TONES)
)
CHECKPOINT_LABEL = label("result_checkpoints", 96, 26, TextRole.BODY)
MISS_LABEL = label("result_miss", 96, 26, TextRole.BODY, tone=Tone.FAULT)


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
    draw_image(canvas, "clear_song", SONG_SUBTITLES[name], CENTER, 146.5, song)


def _judgments(canvas, result, age):
    """
    按行绘制判定、检查点以及不死模式的失误次数。
    """
    for index, tone in enumerate(JUDGMENT_TONES):
        alpha, progress = animations.count_row(age, index)
        x = 256.0 + index % 3 * 128.0
        baseline = 380.0 + index // 3 * 30.0
        text = str(int(result[index] * progress + 0.5)) if result[6] >= 0 else "-"
        draw_image(canvas, ("clear_judgment_label", index), JUDGMENT_LABELS[index], x, baseline - 6.0, alpha)
        draw_baseline_number(canvas, ("clear_judgment_value", index), text, x + 24.8, baseline, tone=tone, alpha=alpha)

    alpha, scale = animations.statistics_pop(age)
    baseline = 436.0 + 4.0 * scale
    draw_image(
        canvas, "clear_checkpoint_label", CHECKPOINT_LABEL, CENTER, baseline - 6.0 * scale, alpha, scale=scale,
    )
    text = str(result[7]) if result[7] >= 0 else "-"
    draw_baseline_number(
        canvas, "clear_checkpoint_value", text, CENTER + 44.0 * scale, baseline, tone=Tone.INK, alpha=alpha, scale=scale,
    )
    if len(result) > 8:
        text = str(result[8]) if result[8] >= 0 else "-"
        draw_image(canvas, "clear_miss_label", MISS_LABEL, 256.0, baseline - 6.0 * scale, alpha, scale=scale)
        draw_baseline_number(
            canvas, "clear_miss_value", text, 256.0 + 24.8 * scale, baseline, tone=Tone.FAULT, alpha=alpha, scale=scale,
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
