# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
粒子 UI 的动画库。通用接口按时间返回透明度、位移、缩放、数值或贴图帧。
已有界面的时序与复合效果在此组合，调用方只触发、采样和绘制。
"""


from functools import partial
from math import cos, exp, floor, hypot, pi, sin

from ...arcade.config import FAIL_ANIMATION_DURATION, FAIL_RESULT_TIME
from ...arcade.page_transition import TILE_DOMINO


# region Base ==================================================


PRESS_DURATION = 0.14
_PRESS_FLASH_RISE = 0.06
_PRESS_FLASH_FALL = 0.14
PRESS_FLASH_DURATION = _PRESS_FLASH_RISE + _PRESS_FLASH_FALL
FOCUS_DURATION = 0.12


def linear(value):
    """
    将进度限制在零到一之间。
    """
    return max(0.0, min(1.0, value))


def smooth(value):
    """
    首尾速度为零的三次缓动。
    """
    t = linear(value)
    return t * t * (3.0 - 2.0 * t)


def ease_out_cubic(value):
    """
    快速起步，到终点前逐渐减速。
    """
    return 1.0 - (1.0 - linear(value)) ** 3


def _lerp(start, end, amount):
    """
    取两端点之间的插值，允许回弹曲线越过端点。
    """
    return start + (end - start) * amount


class Transition(object):
    """
    允许中途转向的标量过渡，供页面显隐和控件焦点使用。
    """
    def __init__(self, duration):
        self.duration = float(duration)
        self.start = 0.0
        self.target = 0.0
        self.changed_at = 0.0

    def value(self, now):
        """
        返回当前插值。
        """
        progress = smooth((now - self.changed_at) / self.duration)
        return _lerp(self.start, self.target, progress)

    def set(self, target, now):
        """
        从当前值开始趋向新目标。
        """
        if target != self.target:
            self.start = self.value(now)
            self.target = target
            self.changed_at = now


def press_pose(pressed, now):
    """
    返回按压缩放和闪光亮度。未按压时传入 None。
    """
    if pressed is None:
        return 1.0, 0.0
    age = now - pressed
    flash = fade_window(age, _PRESS_FLASH_RISE, _PRESS_FLASH_RISE, _PRESS_FLASH_FALL)
    progress = linear(age / PRESS_DURATION)
    scale = 1.0 - 0.09 * (1.0 - smooth(abs(2.0 * progress - 1.0)))
    return scale, flash


def focus_pose(focus):
    """
    返回控件的上浮位移和图标缩放。
    """
    return -4.0 * focus, 1.0 + 0.08 * focus


class Tween(object):
    """
    对任意标量做有界插值。调用时传入经过的秒数，可用额外延迟错峰播放。
    """
    def __init__(self, duration, start=0.0, end=1.0, delay=0.0, curve=linear):
        self.duration = float(duration)
        self.start = start
        self.end = end
        self.delay = delay
        self.curve = curve

    def __call__(self, age, delay=0.0):
        amount = self.curve((age - self.delay - delay) / self.duration)
        return _lerp(self.start, self.end, amount)


class Slide(object):
    """
    采样沿任意轴的滑动与淡入淡出，距离使用调用方的布局单位。
    """
    def __init__(self, duration, distance, delay=0.0, curve=linear, leaving=False):
        self.tween = Tween(duration, delay=delay, curve=curve)
        self.distance = distance
        self.leaving = leaving

    def __call__(self, age, delay=0.0):
        progress = self.tween(age, delay)
        if self.leaving:
            return 1.0 - progress, self.distance * progress
        return progress, self.distance * (1.0 - progress)


class Keyframes(object):
    """
    在等间隔标量关键帧间插值，结束后保持最后一帧。
    """
    def __init__(self, duration, values):
        self.duration = float(duration)
        self.values = tuple(values)
        if not self.values:
            raise ValueError("keyframes require at least one value")

    def __call__(self, age):
        intervals = len(self.values) - 1
        if not intervals:
            return self.values[0]
        progress = linear(age / self.duration) * intervals
        index = min(intervals - 1, int(progress))
        left, right = self.values[index:index + 2]
        return _lerp(left, right, progress - index)


class FrameSequence(object):
    """
    按固定间隔播放贴图序列，结束后恢复到首帧。
    """
    def __init__(self, frame_count, interval):
        self.frame_count = frame_count
        self.interval = float(interval)
        self.duration = frame_count * self.interval

    def __call__(self, age):
        frame = int(age / self.interval + 1e-8)
        return frame if 0 <= frame < self.frame_count else 0


def fade_window(age, hold, rise, fall):
    """
    先淡入并保持可见，到指定时刻后淡出。
    """
    return min(smooth(age / float(rise)), 1.0 - smooth((age - hold) / float(fall)))


def oscillate(now, speed, low=0.0, high=1.0):
    """
    在两个值之间循环往返，从最低点起步。
    """
    return low + (high - low) * (1.0 - cos(now * speed)) / 2.0


def follow(current, target, elapsed, response):
    """
    按实际帧间隔趋近目标，适用于移动、旋转等连续追踪。
    """
    return current + (target - current) * (1.0 - exp(-elapsed / float(response)))


# endregion


# region Panel and Button Motion ==================================================


CLOSE_DURATION = 0.36
DETAILS_DURATION = 0.20
MENU_ICONS = FrameSequence(6, 0.05)
MENU_FOOTER = Tween(0.26, delay=0.50, curve=smooth)
REJECTION_SHAKE = Keyframes(0.28, (0.0, -3.0, 3.0, -2.0, 2.0, 0.0))
_CARD_ENTRANCE = Tween(0.26, delay=0.06, curve=smooth)
_MASK_IN = Tween(0.26, curve=smooth)
_MASK_OUT = Tween(0.22, start=1.0, end=0.0, delay=0.10, curve=smooth)


def staggered_card_pose(index, count, opened, closing):
    """
    入场按从左到右的顺序上浮，退场从右到左下沉。
    """
    arrival = _CARD_ENTRANCE(opened, index * 0.08)
    fade = 0.20
    stagger = min(0.04, (CLOSE_DURATION - fade) / max(1, count - 1))
    departure = smooth((closing - (count - 1 - index) * stagger) / fade)
    return (
        arrival * (1.0 - departure),
        16.0 * (1.0 - arrival) + 12.0 * departure,
        (0.96 + 0.04 * arrival) * (1.0 - 0.04 * departure),
    )


def mask_opacity(opened, closing):
    """
    返回遮罩先淡入、延迟淡出的透明度。
    """
    return _MASK_IN(opened) * _MASK_OUT(closing)


def panel_departure(detail, closing):
    """
    首页随详情页切换向左淡出，关闭菜单时再淡出文字。
    """
    opacity = 1.0 - 2.0 * detail
    return -40.0 * detail, opacity, opacity * (1.0 - smooth(closing / 0.22))


def panel_arrival(detail):
    """
    详情页从右侧进入并淡入。
    """
    return 2.0 * detail - 1.0, 40.0 * (1.0 - detail)


def footer_warning(now, requested, opened):
    """
    提示亮起后播放抖动和闪光，结束后返回 None。
    """
    age = now - max(requested, opened + MENU_FOOTER.delay + MENU_FOOTER.duration)
    if age < 0.50:
        return REJECTION_SHAKE(age), 1.0 - abs(2.0 * linear(age / 0.50) - 1.0)
    return None


def warning_tint(flash):
    """
    返回底部提示闪光时的字色。
    """
    return 1.0, 1.0 - 0.42 * flash, 1.0 - 0.35 * flash


def roll_value(age, direction, distance):
    """
    返回数值滚动的位置和透明度。
    """
    progress = ease_out_cubic(age / 0.15) if direction else 1.0
    return direction * distance * (1.0 - progress), progress


def sequence_focus(focuses, starts, key, hovered, now, frames):
    """
    过渡焦点亮度，并在再次悬停时按序播放图标帧。
    """
    if key not in focuses:
        focuses[key] = Transition(FOCUS_DURATION)
    focus = focuses[key]
    started = starts.get(key, now - frames.duration)
    if hovered and not focus.target and now >= started + frames.duration:
        started = now
        starts[key] = started
    focus.set(float(hovered), now)
    return focus.value(now), frames(now - started)


PANEL_FADE_OUT = Tween(0.12)
PANEL_SLIDE_IN = Slide(0.20, 12.0, curve=ease_out_cubic)


AXIS_RESPONSE = 0.08


def rebound_scale(age, duration=0.18, overshoot=0.35):
    """
    从零放大到峰值，再缓动回正常尺寸。
    """
    progress = linear(age / float(duration))
    peak = 1.0 + overshoot
    if progress < 0.60:
        return peak * ease_out_cubic(progress / 0.60)
    return peak - overshoot * smooth((progress - 0.60) / 0.40)


# endregion


# region List and Cards ==================================================


PAGE_EXIT = 0.24
SONG_EXIT = 0.46
AUTO_DURATION = 0.16
STARS_SPEED = 1.8
FEATURE_EXIT = 0.09


_PAGER_ENTER = Tween(0.26, curve=smooth)
_PAGER_LEAVE = Tween(0.22, start=1.0, end=0.0)
EMPTY_LIST_FADE = Tween(0.26, delay=0.15, curve=smooth)
PAGER_FOOTER = Tween(0.26, delay=0.35, curve=smooth)
COVER_ENTRANCE = Slide(0.32, -24.0, delay=0.05, curve=ease_out_cubic)
TITLE_ENTRANCE = Slide(0.30, -12.0, curve=ease_out_cubic)
_ROW_IN = Slide(0.26, 24.0, curve=ease_out_cubic)
_ROW_OUT = Slide(0.16, -24.0, curve=smooth, leaving=True)


def menu_entry_opacity(now, opened, closed):
    """
    菜单入口复用翻页淡出，关闭菜单后再淡入。
    """
    if opened is None:
        return 1.0
    if closed is None:
        return _PAGER_LEAVE(now - opened)
    return max(_PAGER_LEAVE(closed - opened), _PAGER_ENTER(now - closed - CLOSE_DURATION))


def feature_swap(age, leaving):
    """
    返回封面切换时的横向位移和透明度。
    """
    if leaving:
        progress = linear(age / FEATURE_EXIT) ** 2
        return -14.0 * progress, 1.0 - progress
    remaining = (1.0 - linear((age - FEATURE_EXIT) / 0.14)) ** 3
    return 14.0 * remaining, 1.0 - remaining


def staggered_row_pose(now, entered, flipped, index):
    """
    列表行错峰滑入，翻页时依次向左淡出。
    """
    if flipped is None:
        return _ROW_IN(now - entered, index * 0.06)
    return _ROW_OUT(now - flipped, index * 0.03)


def launch_pose(now, launched):
    """
    启动歌曲时让列表淡出，封面缩放并淡出。
    """
    if launched is None:
        return 1.0, 1.0, 1.0
    age = now - launched - 0.16
    cover = 1.0 - smooth(age / 0.30)
    return _PAGER_LEAVE(age), cover, 1.0 + 0.06 * (1.0 - cover)


def toast_pose(age, duration):
    """
    返回提示气泡升起和消失时的透明度与纵向偏移。
    """
    alpha = fade_window(age, duration, 0.18, 0.18)
    return alpha, 8.0 * (1 - alpha)


def auto_badges(amount):
    """
    自动模式提示上浮，列表状态徽标同步淡出。
    """
    return 1.0 - amount, 2 * amount, 4 * amount


# endregion


# region Heading and Count-up ==================================================


_FADE = (0.45, 0.0, 0.55, 1.0)
_SLIDE = (0.22, 1.0, 0.36, 1.0)
_GLOW = (0.25, 0.1, 0.25, 1.0)
_POP = (0.34, 1.56, 0.64, 1.0)


def _bezier(progress, controls):
    """
    将设计稿的 CSS 三次贝塞尔时间曲线换算为插值。
    """
    progress = linear(progress)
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



def cubic_bezier(controls):
    """
    将贝塞尔控制点绑定为 Tween 可使用的曲线。
    """
    return partial(_bezier, controls=controls)


class HeadingEntrance(object):
    """
    复用标题落下、分隔线展开和文字淡入的时间轴，可替换两种曲线。
    """
    def __init__(self, movement, fade):
        self.title = Slide(0.30, -12.0, delay=0.04, curve=movement)
        self.divider = Tween(0.32, delay=0.08, curve=movement)
        self.accent = Tween(0.20, delay=0.26, curve=fade)
        self.subtitle = Tween(0.26, delay=0.14, curve=fade)

    def __call__(self, age):
        alpha, offset = self.title(age)
        return alpha, offset, self.divider(age), self.accent(age), self.subtitle(age)


_BEZIER_FADE = cubic_bezier(_FADE)
MENU_HEADING = HeadingEntrance(ease_out_cubic, smooth)
RESULT_HEADING = HeadingEntrance(cubic_bezier(_SLIDE), _BEZIER_FADE)
RESULT_MASK = Tween(0.26, curve=_BEZIER_FADE)
_METRIC_TITLE = Tween(0.26, delay=0.55, curve=_BEZIER_FADE)
_METRIC_CAPTION = Tween(0.26, delay=0.60, curve=_BEZIER_FADE)
_METRIC_COUNT = Tween(0.90, delay=0.60, curve=ease_out_cubic)
_CELL_GLOW = Tween(0.10, curve=cubic_bezier(_GLOW))
_ROW_LABEL = Tween(0.26, curve=_BEZIER_FADE)
_ROW_COUNT = Tween(0.45, curve=ease_out_cubic)
_STATS_POP = Tween(0.24, delay=1.55, curve=cubic_bezier(_POP))


def metric_pose(age):
    """
    依次淡入圆环标签、说明和递增数值。
    """
    return _METRIC_TITLE(age), _METRIC_CAPTION(age), _METRIC_COUNT(age)


def ring_cells(age, fraction, count, progress):
    """
    数值经过每格阈值时点亮方格，以贝塞尔曲线渐亮。
    """
    goal = linear(fraction) * count
    for index in range(int(goal * progress + 0.5)):
        threshold = (index + 0.5) / goal
        activated = _METRIC_COUNT.delay + _METRIC_COUNT.duration * (1.0 - (1.0 - threshold) ** (1.0 / 3.0))
        yield index, _CELL_GLOW(age, activated)


def count_row(age, index):
    """
    逐项显示标签并滚动数值。
    """
    delay = 0.70 + index * 0.06
    return _ROW_LABEL(age, delay), _ROW_COUNT(age, delay)


def statistics_pop(age):
    """
    统计脚注弹入后停在基准尺寸。
    """
    pop = _STATS_POP(age)
    return linear(pop), 0.6 + 0.4 * pop


# endregion


# region Impact Feedback ==================================================


BREAK_DURATION = 0.34
# 里程碑等级 1–4 的表现参数，逐级递增：波环圈数、扩散量、时长、透明度和飞芒尺寸。
_RING_COUNTS = (1, 2, 2, 3)
_RING_GROWTH = ((60.0, 20.0), (84.0, 28.0), (130.0, 46.0), (190.0, 64.0))
_RING_DURATIONS = (0.22, 0.26, 0.34, 0.44)
_RING_ALPHAS = (0.55, 0.68, 0.85, 0.95)
_SPARK_DISTANCES = (30.0, 42.0, 64.0, 90.0)
_SPARK_SIZES = (10.0, 13.0, 17.0, 22.0)


def _out_expo(progress):
    """
    计算指数快速展开插值。
    """
    t = linear(progress)
    return 1.0 if t == 1.0 else 1.0 - 2.0 ** (-10.0 * t)


def elastic_jump(age, duration, amplitude=1.0):
    """
    返回起跳位移、着地挤压和回弹时的横纵缩放。
    """
    # 三段式弹性曲线：纵向拔高起跳 -> 落地微压展宽 -> 阻尼归位。
    progress = linear(age / float(duration))
    if progress < 0.22:
        k = ease_out_cubic(progress / 0.22)
        return -8.0 * amplitude * k, 1.0 - 0.10 * amplitude * k, 1.0 + 0.30 * amplitude * k
    if progress < 0.62:
        k = smooth((progress - 0.22) / 0.40)
        dy = -8.0 * amplitude * (1.0 - k) + 1.6 * amplitude * k
        sx = (1.0 - 0.10 * amplitude) * (1.0 - k) + (1.0 + 0.07 * amplitude) * k
        sy = (1.0 + 0.30 * amplitude) * (1.0 - k) + (1.0 - 0.06 * amplitude) * k
        return dy, sx, sy
    k = smooth((progress - 0.62) / 0.38)
    return 1.6 * amplitude * (1.0 - k), 1.0 + 0.07 * amplitude * (1.0 - k), 1.0 - 0.06 * amplitude * (1.0 - k)



def impact_shatter(age, duration=BREAK_DURATION):
    """
    在一次断连周期内返回消散、抖动、下坠、错色和拉伸姿态。
    """
    progress = linear(age / float(duration))
    alpha = 1.0 - ease_out_cubic(progress)
    shake = sin(progress * pi * 7.0) * (1.0 - progress) * 6.0
    drop = progress * progress * 12.0
    split = 2.0 + _out_expo(progress) * 11.0
    sx, sy = 1.0 + 0.10 * progress, 1.0 - 0.28 * progress
    return alpha, shake, drop, split, sx, sy


def impact_halo(now, age, tier, mid, big, width):
    """
    叠加随击打衰减的光晕和高连击时的呼吸。
    """
    flash_progress = linear(age / (0.22 if big else 0.14))
    flash_alpha = (1.0 - ease_out_cubic(flash_progress)) * (0.88 if big else (0.68 if mid else 0.48 + tier * 0.06))
    idle_halo = (0.06 + tier * 0.025 + 0.02 * sin(now * 5.2)) if tier >= 2 else 0.0
    halo_alpha = min(0.92, idle_halo + flash_alpha)
    halo_w = width * (1.0 + (1.0 - flash_progress) * 0.25)
    halo_h = 72.0 * (1.0 + (1.0 - flash_progress) * 0.20)
    return halo_w, halo_h, halo_alpha


def impact_flare(age, tier, mid, big):
    """
    采样横向拉开的光刃，播放结束后返回 None。
    """
    flare_duration = 0.28 if big else (0.22 if mid else 0.16)
    if age < flare_duration and (tier >= 1 or mid or big):
        fp = age / flare_duration
        spread = _out_expo(fp)
        flare_alpha = (1.0 - ease_out_cubic(fp)) * (0.95 if big else (0.78 if mid else 0.55))
        flare_w = (420.0 if big else (300.0 if mid else 190.0 + tier * 32.0)) * (0.28 + 0.72 * spread)
        flare_h = (16.0 if big else 10.0) * (1.0 - 0.75 * fp)
        return flare_w, flare_h, flare_alpha
    return None


def impact_rings(age, level):
    """
    依次采样各圈扩散波环的尺寸增量和亮度。
    """
    index = level - 1
    ring_duration = _RING_DURATIONS[index]
    ring_width, ring_height = _RING_GROWTH[index]
    ring_alpha = _RING_ALPHAS[index]
    for ring in range(_RING_COUNTS[index]):
        progress = linear((age - 0.04 * ring) / ring_duration)
        if progress <= 0.0 or progress >= 1.0:
            continue
        ease_r = _out_expo(progress)
        scale = 1.0 + 0.4 * ring
        alpha = (1.0 - progress) * ring_alpha * (1.0 - 0.3 * ring)
        yield ring, ease_r * ring_width * scale, ease_r * ring_height * scale, alpha


def impact_sparks(age, level):
    """
    采样菱形飞芒的扩散距离、大小、亮度和次级飞芒的上移。
    """
    if age >= 0.36:
        return None
    index = level - 1
    sp = age / 0.36
    dist = _out_expo(sp) * _SPARK_DISTANCES[index]
    spark_alpha = 1.0 - ease_out_cubic(sp)
    size = _SPARK_SIZES[index] * (1.0 - 0.40 * sp)
    return dist, size, spark_alpha, -12.0 * sp


def impact_digit(age, order, changed, carry_new, tier, mid, big):
    """
    逐位错峰弹跳，并加强新进位的形变和错色。
    """
    duration = 0.26 if big else 0.20
    boost = 1.35 if big else (1.15 if mid else 1.0)
    base_split = 1.6 if tier >= 2 else 1.0
    local_age = max(0.0, age - order * 0.014)
    amplitude = (1.32 if carry_new else (1.0 if changed else 0.48)) * boost
    dy, sx, sy = elastic_jump(local_age, duration, amplitude)
    burst_split = (1.0 - ease_out_cubic(local_age / 0.16)) * (6.5 if big else 3.8) * amplitude
    split_x = base_split + burst_split
    progress = linear(local_age / duration)
    shadow_alpha = min(0.92, (0.55 if tier >= 1 else 0.28) + (1.0 - progress) * 0.45)
    return dy, sx, sy, split_x, split_x * 0.45, shadow_alpha, big and progress < 0.35


def impact_caption(age, tier, big):
    """
    角标轻压，脉冲标尺向两侧伸展。
    """
    pulse = 1.0 - ease_out_cubic(age / 0.16)
    length = 16.0 + tier * 7.0 + pulse * (28.0 if big else 10.0)
    bar_alpha = min(0.95, 0.42 + tier * 0.10 + pulse * 0.40)
    return pulse * 1.8, 1.0 + pulse * 0.05, pulse > 0.35, length, bar_alpha


# endregion


# region Page Transitions ==================================================


_TILE_ROTATION = 0.70710678 / 64.0
_STAGGER = 0.62
_FLIP = 0.34
_HALF_FLIP = _FLIP * 0.5


def _face_opacities(bounds, progress, tiles):
    """
    按 adrb_page_transition.h 中的 768×512 菱形网格计算控件处两面的可见度。
    """
    left, top, right, bottom = bounds
    if right - left > 0.8 and bottom - top > 0.8:
        # 跨越整屏的星空底图随整波渐变，避免盖住仍在翻动的边缘砖。
        return 1.0 - smooth(progress / _FLIP), smooth((progress - _HALF_FLIP) / (_STAGGER + _HALF_FLIP))

    x, y = (left + right - 1.0) * 384.0, (top + bottom - 1.0) * 256.0
    column = floor((x + y) * _TILE_ROTATION + 0.5)
    row = floor((y - x) * _TILE_ROTATION + 0.5)
    tile = (column, row)
    if tile not in tiles:
        order = row * 0.4 + sin(column * 0.7) * 1.5 + hypot(column, row) * 0.83205
        start = _STAGGER * smooth((order + 0.35) / 9.7)
        turn = (progress - start) / _HALF_FLIP
        tiles[tile] = (sin((1.0 - linear(turn)) * pi * 0.5), sin(linear(turn - 1.0) * pi * 0.5))
    return tiles[tile]


def _domino_sprites(departure, arrival, progress):
    """
    同一帧可绘制尚未翻走的旧控件和已经展开的新控件。
    """
    tiles, visible = {}, {}
    for side, sprites in enumerate((departure, arrival)):
        for key, sprite in sprites.iteritems():
            if sprite.color[3] <= 0.0:
                continue
            alpha = _face_opacities(sprite.bounds, progress, tiles)[side]
            if alpha > 0.0:
                visible[key] = sprite.with_opacity(alpha)
    return visible


def transition_sprites(departure, arrival, effect, progress):
    """
    使用街机传入的转场进度合成新旧两页的粒子。
    """
    if effect == TILE_DOMINO:
        return _domino_sprites(departure, arrival, progress)
    if progress < 0.5:
        sprites = departure
        alpha = 1.0 - smooth(progress / 0.44)
    else:
        sprites = arrival
        alpha = smooth((progress - 0.56) / (1.0 - 0.56))
    if alpha <= 0.0:
        return {}
    return {key: sprite.with_opacity(alpha) for key, sprite in sprites.iteritems()}


FAILURE_FADE = Tween(FAIL_ANIMATION_DURATION - FAIL_RESULT_TIME, delay=FAIL_RESULT_TIME, curve=smooth)


# endregion
