# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
维护并绘制局内屏幕上中的连击数，呈现逐位弹性跳动、双星光效冲击、里程碑波环与断连消散动画。
"""


from .....common.constant import ScreenMode
from .. import animations
from ..atlas import GRAPHICS_GLOW, Region
from ..widgets.geometry import centered
from ..widgets.label import Label, label
from ..widgets.theme import BLUE, INK, MUTED, RED, SMALL_BODY_SIZE, TITLE_SIZE


WIDTH, HEIGHT = 768.0, 512.0
CENTER_X = 384.0
NUMBER_Y = 56.0
LABEL_Y = 85.0
DIGIT_WIDTH, DIGIT_HEIGHT = 36.0, 46.0
DIGIT_ADVANCE = 29.0 * (TITLE_SIZE / 64.0)
WHITE = (1.0, 1.0, 1.0)
MISS_INK = (217.0 / 255, 88.0 / 255, 1.0)
HALO = Region(GRAPHICS_GLOW, 4, 780, 120, 80)
DIAMOND = Region(GRAPHICS_GLOW, 132, 780, 48, 48)
BAR = Region(GRAPHICS_GLOW, 188, 780, 64, 16)
FLARE = Region(GRAPHICS_GLOW, 4, 868, 248, 32)
RING = Region(GRAPHICS_GLOW, 4, 908, 200, 88)
DIGITS = {glyph: Label(glyph, int(DIGIT_WIDTH), int(DIGIT_HEIGHT), TITLE_SIZE) for glyph in "0123456789"}
COMBO_LABEL = label("combo", 64, 18, SMALL_BODY_SIZE)


def _milestone_level(combo):
    """
    10、30、50 各为一级，100 及其后每 100 连击为第四级，其余连击数为 0。
    """
    if combo >= 100:
        return 4 if combo % 100 == 0 else 0
    return {10: 1, 30: 2, 50: 3}.get(combo, 0)


def _place(canvas, key, region, x, y, width, height, tint=WHITE, alpha=1.0, depth=4.0, scale_x=1.0, scale_y=1.0):
    """
    将 768×512 设计坐标投射到粒子画布，并按深度补偿正面机位的透视放大。
    """
    if alpha <= 0.005:
        return
    projection = 1.0 - (0.012 + 0.004 * depth) / 1.65
    bounds = centered(
        0.5 + (x / WIDTH - 0.5) * projection,
        0.5 + (y / HEIGHT - 0.5) * projection,
        width / WIDTH * projection * scale_x,
        height / HEIGHT * projection * scale_y,
    )
    canvas.image(key, region, bounds, tint, min(1.0, alpha), depth)


def _draw_digits(canvas, key, text, x, y, scale_x, scale_y, tint, alpha, depth):
    """
    按字号进位居中排布一串连击数字。
    """
    advance = DIGIT_ADVANCE * scale_x
    left = x - len(text) * advance * 0.5
    for index, glyph in enumerate(text):
        _place(
            canvas, (key, index), DIGITS[glyph], left + (index + 0.5) * advance, y,
            DIGIT_WIDTH, DIGIT_HEIGHT, tint, alpha, depth, scale_x, scale_y,
        )


class ComboHUD(object):
    """
    跟踪单块屏幕的连击变更时刻，驱动跳动、光效与断连残影。
    """
    def __init__(self):
        self.playing = False
        self.value = 0
        self.step = 0
        self.previous_text = ""
        self.hit_at = -10.0
        self.milestone = 0
        self.polarity = 0
        self.break_value = 0
        self.break_at = -10.0

    def reset(self):
        """
        清空连击与断连动画状态。
        """
        self.playing = False
        self.value = 0
        self.step = 0
        self.previous_text = ""
        self.hit_at = -10.0
        self.milestone = 0
        self.break_value = 0
        self.break_at = -10.0

    def sync(self, state, now, new_run=False):
        """
        同步共享状态中的连击数，识别新增命中与失误重置。
        """
        if new_run or state['mode'] != ScreenMode.PLAY or state['interrupted']:
            self.reset()
            if state['mode'] == ScreenMode.PLAY and not state['interrupted'] and 'combo' in state:
                self.playing = True
                self.value = state['combo']
                self.step = state['step']
                self.polarity = self.step % 2
            return

        combo = state['combo'] if 'combo' in state else 0
        step = state['step']
        if not self.playing:
            self.playing = True
            self.value = combo
            self.step = step
            self.polarity = step % 2
            return

        # 命中递增时按本拍落砖的绕行球决定红蓝闪光；失误归零时保留断连前的数值播放消散。
        if combo > self.value:
            self.polarity = 1 - self.step % 2 if combo == self.value + 1 else step % 2
            self.previous_text = str(self.value) if self.value >= 2 else ""
            self.value = combo
            self.hit_at = now
            self.break_value = 0
            self.milestone = _milestone_level(combo)
        elif combo == 0 and self.value >= 2:
            self.break_value = self.value
            self.break_at = now
            self.value = 0
            self.previous_text = ""
            self.milestone = 0
        elif combo < self.value:
            self.value = combo
        self.step = step

    def draw(self, canvas, now):
        """
        绘制屏幕上中的连击光效、逐位弹性数字和角标。
        """
        break_age = now - self.break_at
        if self.value < 2 and self.break_value >= 2 and 0.0 <= break_age < animations.BREAK_DURATION:
            self._draw_break(canvas, break_age)
            return
        if self.value < 2:
            return

        text = str(self.value)
        age = max(0.0, now - self.hit_at)
        tier = 4 if self.value >= 100 else (3 if self.value >= 50 else (2 if self.value >= 30 else int(self.value >= 10)))
        big = self.milestone >= 3
        mid = self.milestone in (1, 2)
        accent = RED if self.polarity == 0 else BLUE
        counter = BLUE if self.polarity == 0 else RED

        self._draw_effects(canvas, text, now, age, tier, self.milestone, mid, big, accent, counter)
        self._draw_active_digits(canvas, text, age, tier, mid, big)
        self._draw_caption(canvas, age, tier, big)

    def _draw_break(self, canvas, age):
        """
        绘制失误重置时的红蓝撕裂、高频震颤与下坠消散。
        """
        # 红蓝重影向两侧撕裂，主数字染为失误品红并伴随衰减抖动下沉。
        alpha, shake, drop, split, sx, sy = animations.impact_shatter(age)
        text = str(self.break_value)
        x, y = CENTER_X + shake, NUMBER_Y + drop

        _draw_digits(canvas, "combo_break_r", text, x - split, y - 1.0, sx, sy, RED, alpha * 0.75, 3.0)
        _draw_digits(canvas, "combo_break_b", text, x + split, y + 1.0, sx, sy, BLUE, alpha * 0.75, 3.5)
        _draw_digits(canvas, "combo_break", text, x, y, sx, sy, MISS_INK, alpha, 4.0)
        _place(
            canvas, "combo_label", COMBO_LABEL, CENTER_X, LABEL_Y + drop * 0.6,
            64.0, 18.0, MUTED, alpha * 0.7, 4.0,
        )

    def _draw_effects(self, canvas, text, now, age, tier, level, mid, big, accent, counter):
        """
        绘制红蓝交替背景闪光、横向拉丝光刃及仅在里程碑出现的扩散波环和双星飞芒。
        """
        # 背景高亮闪光：严格按本拍落砖球色红蓝交替，红球落砖闪红光，蓝球落砖闪蓝光。
        halo_w, halo_h, halo_alpha = animations.impact_halo(now, age, tier, mid, big, 144.0 + len(text) * 28.0)
        if halo_alpha > 0.01:
            _place(canvas, "combo_halo", HALO, CENTER_X, NUMBER_Y + 4.0, halo_w, halo_h, accent, halo_alpha, 1.0)

        # 横向拉丝光刃：10 连击以上随击打向左右展开。
        flare = animations.impact_flare(age, tier, mid, big)
        if flare:
            flare_w, flare_h, flare_alpha = flare
            _place(canvas, "combo_flare", FLARE, CENTER_X, NUMBER_Y, flare_w, flare_h, WHITE, flare_alpha, 2.0)

        # 里程碑爆发：仅在 10、30、50、100 及其后每 100 连击绘制切角波环与菱形飞芒，常规击打不显示框。
        if not level:
            return
        base_w = len(text) * DIGIT_ADVANCE + 38.0
        for ring, width, height, alpha in animations.impact_rings(age, level):
            if ring == 0:
                tint = accent if level < 3 else WHITE
            else:
                tint = counter if ring == 1 else WHITE
            _place(
                canvas, "combo_ring_{0}".format(ring + 1), RING, CENTER_X, NUMBER_Y + 2.0,
                base_w + width, 46.0 + height,
                tint, alpha, 2.2 - 0.1 * ring,
            )

        sparks = animations.impact_sparks(age, level)
        if sparks:
            spark_offset, size, spark_alpha, rise = sparks
            dist = len(text) * DIGIT_ADVANCE * 0.5 + 22.0 + spark_offset
            _place(
                canvas, ("combo_spark", 0), DIAMOND, CENTER_X - dist, NUMBER_Y,
                size * 1.35, size, RED, spark_alpha, 2.5,
            )
            _place(
                canvas, ("combo_spark", 1), DIAMOND, CENTER_X + dist, NUMBER_Y,
                size * 1.35, size, BLUE, spark_alpha, 2.5,
            )
            if level >= 3:
                sub_size = size * 0.78
                _place(
                    canvas, ("combo_spark", 2), DIAMOND, CENTER_X - dist * 0.72, NUMBER_Y + rise,
                    sub_size, sub_size, WHITE, spark_alpha * 0.85, 2.5,
                )
                _place(
                    canvas, ("combo_spark", 3), DIAMOND, CENTER_X + dist * 0.72, NUMBER_Y - rise,
                    sub_size, sub_size, WHITE, spark_alpha * 0.85, 2.5,
                )

    def _draw_active_digits(self, canvas, text, age, tier, mid, big):
        """
        逐位计算相位差、进位重音与红蓝错色分离，绘制主连击数字。
        """
        count = len(text)
        left = CENTER_X - count * DIGIT_ADVANCE * 0.5
        padded_prev = self.previous_text.rjust(count)
        # 从低位到高位施加微相位差，变化位满幅弹跳、新进位加重、未变高位轻幅共振。
        for index, glyph in enumerate(text):
            changed = padded_prev[index] != glyph
            carry_new = bool(self.previous_text) and count > len(self.previous_text) and index == 0
            dy, sx, sy, split_x, split_y, shadow_alpha, highlight = animations.impact_digit(
                age, count - 1 - index, changed, carry_new, tier, mid, big,
            )

            x = left + (index + 0.5) * DIGIT_ADVANCE
            y = NUMBER_Y + dy
            digit = DIGITS[glyph]
            _place(
                canvas, ("combo_r", index), digit, x - split_x, y - split_y,
                DIGIT_WIDTH, DIGIT_HEIGHT, RED, shadow_alpha, 3.0, sx, sy,
            )
            _place(
                canvas, ("combo_b", index), digit, x + split_x, y + split_y,
                DIGIT_WIDTH, DIGIT_HEIGHT, BLUE, shadow_alpha, 3.5, sx, sy,
            )
            main_tint = WHITE if highlight else INK
            _place(
                canvas, ("combo_d", index), digit, x, y,
                DIGIT_WIDTH, DIGIT_HEIGHT, main_tint, 1.0, 4.0, sx, sy,
            )

    def _draw_caption(self, canvas, age, tier, big):
        """
        绘制下方 COMBO 角标及 10 连击以上展开的左红右蓝脉冲标尺。
        """
        # 角标在击打瞬间轻微下沉亮起，与上跳数字形成张力对冲。
        lift, scale, highlight, length, bar_alpha = animations.impact_caption(age, tier, big)
        y = LABEL_Y + lift
        tint = INK if highlight else MUTED
        _place(canvas, "combo_label", COMBO_LABEL, CENTER_X, y, 64.0, 18.0, tint, 0.92, 4.0, scale, scale)

        if tier < 1:
            return
        gap = 32.0
        bar_y = y - 1.0
        _place(
            canvas, ("combo_bar", 0), BAR, CENTER_X - gap - length * 0.5, bar_y,
            length, 3.5, RED, bar_alpha, 2.5,
        )
        _place(
            canvas, ("combo_bar", 1), BAR, CENTER_X + gap + length * 0.5, bar_y,
            length, 3.5, BLUE, bar_alpha, 2.5,
        )
        _place(
            canvas, ("combo_cap", 0), DIAMOND, CENTER_X - gap - length - 3.0, bar_y,
            7.0, 7.0, RED, bar_alpha, 2.6,
        )
        _place(
            canvas, ("combo_cap", 1), DIAMOND, CENTER_X + gap + length + 3.0, bar_y,
            7.0, 7.0, BLUE, bar_alpha, 2.6,
        )
