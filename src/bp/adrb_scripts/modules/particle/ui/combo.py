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


from math import pi, sin

from ....common.constant import ScreenMode
from .atlas import GRAPHICS_GLOW, Region
from .timeline import smooth, unit
from .widgets import BLUE, INK, MUTED, RED, SMALL_BODY_SIZE, TITLE_SIZE, Label, centered, label


WIDTH, HEIGHT = 768.0, 512.0
CENTER_X = 384.0
NUMBER_Y = 56.0
LABEL_Y = 85.0
DIGIT_WIDTH, DIGIT_HEIGHT = 36.0, 46.0
DIGIT_ADVANCE = 29.0 * (TITLE_SIZE / 64.0)
BREAK_DURATION = 0.34
WHITE = (1.0, 1.0, 1.0)
MISS_INK = (217.0 / 255, 88.0 / 255, 1.0)
HALO = Region(GRAPHICS_GLOW, 4, 780, 120, 80)
DIAMOND = Region(GRAPHICS_GLOW, 132, 780, 48, 48)
BAR = Region(GRAPHICS_GLOW, 188, 780, 64, 16)
FLARE = Region(GRAPHICS_GLOW, 4, 868, 248, 32)
RING = Region(GRAPHICS_GLOW, 4, 908, 200, 88)
DIGITS = {glyph: Label(glyph, int(DIGIT_WIDTH), int(DIGIT_HEIGHT), TITLE_SIZE) for glyph in "0123456789"}
COMBO_LABEL = label("combo", 64, 18, SMALL_BODY_SIZE)
# 里程碑等级 1–4 的表现参数，逐级递增：波环圈数、扩散量、时长、透明度和飞芒尺寸。
RING_COUNTS = (1, 2, 2, 3)
RING_GROWTH = ((60.0, 20.0), (84.0, 28.0), (130.0, 46.0), (190.0, 64.0))
RING_DURATIONS = (0.22, 0.26, 0.34, 0.44)
RING_ALPHAS = (0.55, 0.68, 0.85, 0.95)
SPARK_DISTANCES = (30.0, 42.0, 64.0, 90.0)
SPARK_SIZES = (10.0, 13.0, 17.0, 22.0)


def _milestone_level(combo):
    """
    10、30、50 各为一级，100 及其后每 100 连击为第四级，其余连击数为 0。
    """
    if combo >= 100:
        return 4 if combo % 100 == 0 else 0
    return {10: 1, 30: 2, 50: 3}.get(combo, 0)


def _out_cubic(progress):
    """
    计算三次减速插值。
    """
    t = unit(progress)
    return 1.0 - (1.0 - t) ** 3


def _out_expo(progress):
    """
    计算指数快速展开插值。
    """
    t = unit(progress)
    return 1.0 if t == 1.0 else 1.0 - 2.0 ** (-10.0 * t)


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


def _digit_pose(age, duration, amplitude):
    """
    计算单个数字位的纵向起跳、落地微压与非等比拉伸回弹。
    """
    # 三段式弹性曲线：纵向拔高起跳 -> 落地微压展宽 -> 阻尼归位。
    u = unit(age / duration)
    if u < 0.22:
        k = _out_cubic(u / 0.22)
        return -8.0 * amplitude * k, 1.0 - 0.10 * amplitude * k, 1.0 + 0.30 * amplitude * k
    if u < 0.62:
        k = smooth((u - 0.22) / 0.40)
        dy = -8.0 * amplitude * (1.0 - k) + 1.6 * amplitude * k
        sx = (1.0 - 0.10 * amplitude) * (1.0 - k) + (1.0 + 0.07 * amplitude) * k
        sy = (1.0 + 0.30 * amplitude) * (1.0 - k) + (1.0 - 0.06 * amplitude) * k
        return dy, sx, sy
    k = smooth((u - 0.62) / 0.38)
    return 1.6 * amplitude * (1.0 - k), 1.0 + 0.07 * amplitude * (1.0 - k), 1.0 - 0.06 * amplitude * (1.0 - k)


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
        if self.value < 2 and self.break_value >= 2 and 0.0 <= break_age < BREAK_DURATION:
            self._draw_break(canvas, break_age / BREAK_DURATION)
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

    def _draw_break(self, canvas, progress):
        """
        绘制失误重置时的红蓝撕裂、高频震颤与下坠消散。
        """
        # 红蓝重影向两侧撕裂，主数字染为失误品红并伴随衰减抖动下沉。
        alpha = 1.0 - _out_cubic(progress)
        shake = sin(progress * pi * 7.0) * (1.0 - progress) * 6.0
        drop = progress * progress * 12.0
        split = 2.0 + _out_expo(progress) * 11.0
        sx, sy = 1.0 + 0.10 * progress, 1.0 - 0.28 * progress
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
        flash_progress = unit(age / (0.22 if big else 0.14))
        flash_alpha = (1.0 - _out_cubic(flash_progress)) * (0.88 if big else (0.68 if mid else 0.48 + tier * 0.06))
        idle_halo = (0.06 + tier * 0.025 + 0.02 * sin(now * 5.2)) if tier >= 2 else 0.0
        halo_alpha = min(0.92, idle_halo + flash_alpha)
        if halo_alpha > 0.01:
            halo_w = (144.0 + len(text) * 28.0) * (1.0 + (1.0 - flash_progress) * 0.25)
            halo_h = 72.0 * (1.0 + (1.0 - flash_progress) * 0.20)
            _place(canvas, "combo_halo", HALO, CENTER_X, NUMBER_Y + 4.0, halo_w, halo_h, accent, halo_alpha, 1.0)

        # 横向拉丝光刃：10 连击以上随击打向左右展开。
        flare_duration = 0.28 if big else (0.22 if mid else 0.16)
        if age < flare_duration and (tier >= 1 or mid or big):
            fp = age / flare_duration
            spread = _out_expo(fp)
            flare_alpha = (1.0 - _out_cubic(fp)) * (0.95 if big else (0.78 if mid else 0.55))
            flare_w = (420.0 if big else (300.0 if mid else 190.0 + tier * 32.0)) * (0.28 + 0.72 * spread)
            flare_h = (16.0 if big else 10.0) * (1.0 - 0.75 * fp)
            _place(canvas, "combo_flare", FLARE, CENTER_X, NUMBER_Y, flare_w, flare_h, WHITE, flare_alpha, 2.0)

        # 里程碑爆发：仅在 10、30、50、100 及其后每 100 连击绘制切角波环与菱形飞芒，常规击打不显示框。
        if not level:
            return
        index = level - 1
        ring_duration = RING_DURATIONS[index]
        base_w = len(text) * DIGIT_ADVANCE + 38.0
        ring_width, ring_height = RING_GROWTH[index]
        ring_alpha = RING_ALPHAS[index]
        # 每圈波环依次延迟 0.04 秒扩散，高等级叠加更多圈数，第三圈为白色外环。
        for ring in range(RING_COUNTS[index]):
            progress = unit((age - 0.04 * ring) / ring_duration)
            if progress <= 0.0 or progress >= 1.0:
                continue
            ease_r = _out_expo(progress)
            if ring == 0:
                tint = accent if level < 3 else WHITE
            else:
                tint = counter if ring == 1 else WHITE
            scale = 1.0 + 0.4 * ring
            _place(
                canvas, "combo_ring_{0}".format(ring + 1), RING, CENTER_X, NUMBER_Y + 2.0,
                base_w + ease_r * ring_width * scale, 46.0 + ease_r * ring_height * scale,
                tint, (1.0 - progress) * ring_alpha * (1.0 - 0.3 * ring), 2.2 - 0.1 * ring,
            )

        if age < 0.36:
            sp = age / 0.36
            dist = len(text) * DIGIT_ADVANCE * 0.5 + 22.0 + _out_expo(sp) * SPARK_DISTANCES[index]
            spark_alpha = 1.0 - _out_cubic(sp)
            size = SPARK_SIZES[index] * (1.0 - 0.40 * sp)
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
                    canvas, ("combo_spark", 2), DIAMOND, CENTER_X - dist * 0.72, NUMBER_Y - 12.0 * sp,
                    sub_size, sub_size, WHITE, spark_alpha * 0.85, 2.5,
                )
                _place(
                    canvas, ("combo_spark", 3), DIAMOND, CENTER_X + dist * 0.72, NUMBER_Y + 12.0 * sp,
                    sub_size, sub_size, WHITE, spark_alpha * 0.85, 2.5,
                )

    def _draw_active_digits(self, canvas, text, age, tier, mid, big):
        """
        逐位计算相位差、进位重音与红蓝错色分离，绘制主连击数字。
        """
        count = len(text)
        left = CENTER_X - count * DIGIT_ADVANCE * 0.5
        padded_prev = self.previous_text.rjust(count)
        duration = 0.26 if big else 0.20
        boost = 1.35 if big else (1.15 if mid else 1.0)
        base_split = 1.6 if tier >= 2 else 1.0

        # 从低位到高位施加微相位差，变化位满幅弹跳、新进位加重、未变高位轻幅共振。
        for index, glyph in enumerate(text):
            changed = padded_prev[index] != glyph
            carry_new = bool(self.previous_text) and count > len(self.previous_text) and index == 0
            local_age = max(0.0, age - (count - 1 - index) * 0.014)
            amplitude = (1.32 if carry_new else (1.0 if changed else 0.48)) * boost
            dy, sx, sy = _digit_pose(local_age, duration, amplitude)

            burst_split = (1.0 - _out_cubic(unit(local_age / 0.16))) * (6.5 if big else 3.8) * amplitude
            split_x = base_split + burst_split
            split_y = split_x * 0.45
            u = unit(local_age / duration)
            shadow_alpha = min(0.92, (0.55 if tier >= 1 else 0.28) + (1.0 - u) * 0.45)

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
            main_tint = WHITE if (big and u < 0.35) else INK
            _place(
                canvas, ("combo_d", index), digit, x, y,
                DIGIT_WIDTH, DIGIT_HEIGHT, main_tint, 1.0, 4.0, sx, sy,
            )

    def _draw_caption(self, canvas, age, tier, big):
        """
        绘制下方 COMBO 角标及 10 连击以上展开的左红右蓝脉冲标尺。
        """
        # 角标在击打瞬间轻微下沉亮起，与上跳数字形成张力对冲。
        pulse = 1.0 - _out_cubic(unit(age / 0.16))
        y = LABEL_Y + pulse * 1.8
        scale = 1.0 + pulse * 0.05
        tint = INK if pulse > 0.35 else MUTED
        _place(canvas, "combo_label", COMBO_LABEL, CENTER_X, y, 64.0, 18.0, tint, 0.92, 4.0, scale, scale)

        if tier < 1:
            return
        gap = 32.0
        length = 16.0 + tier * 7.0 + pulse * (28.0 if big else 10.0)
        bar_alpha = min(0.95, 0.42 + tier * 0.10 + pulse * 0.40)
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
