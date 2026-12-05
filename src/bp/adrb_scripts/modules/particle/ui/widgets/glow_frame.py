# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
绘制满成绩标签使用的全周光谱流光边框，内置光谱滚动、极光底纹、四角星芒与外缘星尘采样。
"""


from math import floor, pi, sin

from ..atlas import GRAPHICS_GLOW, Region, SOLID
from .theme import WHITE


# region Style and Sampling ==================================================


GLOW_FRAME_PHASE_STEP = 0.37

_FRAME_SPEED = 0.24
_RADIANT_SPEED = 0.34
_SOLID_GLOW = SOLID.with_atlas(GRAPHICS_GLOW)
_HALO = Region(GRAPHICS_GLOW, 4, 780, 120, 80)
_DIAMOND = Region(GRAPHICS_GLOW, 132, 780, 48, 48)
_GLOW_ALPHA_CAP = 0.96
_HORIZONTAL_SEGMENTS = 10
_VERTICAL_SEGMENTS = 2
_BEVEL_SEGMENTS = 4
_AURORA_BANDS = 4
_HALO_EDGE_SLOTS = (0.18, 0.50, 0.82)
_CORNER_PHASES = (0.0, 1.5, 3.0, 4.5)
_MOTE_SPECS = (
    (0.18, -1.0, 2.3, 0.1),
    (0.76, -1.0, 2.7, 1.2),
    (0.52, 1.0, 2.5, 2.0),
    (0.90, 1.0, 2.9, 0.6),
)


def _rgb(red, green, blue):
    """
    将 8 位 RGB 通道换算为归一化颜色元组。
    """
    return red / 255.0, green / 255.0, blue / 255.0


class GlowFrameStyle(object):
    """
    保存流光边框的色板、底板配色、柔晕强度与文字提亮色。
    """
    __slots__ = (
        'stops', 'highlight', 'plate_color', 'plate_alpha', 'halo_alpha',
        'radiant', 'label_tint', 'value_tint',
    )

    def __init__(
        self,
        stops,
        highlight,
        plate_color,
        plate_alpha,
        halo_alpha,
        radiant,
        label_tint,
        value_tint,
    ):
        self.stops = stops
        self.highlight = highlight
        self.plate_color = plate_color
        self.plate_alpha = plate_alpha
        self.halo_alpha = halo_alpha
        self.radiant = radiant
        self.label_tint = label_tint
        self.value_tint = value_tint


PRISM_FRAME = GlowFrameStyle(
    stops=(
        _rgb(255, 226, 98),
        _rgb(255, 76, 146),
        _rgb(188, 78, 255),
        _rgb(58, 200, 255),
        _rgb(86, 255, 212),
    ),
    highlight=_rgb(255, 253, 240),
    plate_color=_rgb(18, 12, 26),
    plate_alpha=0.84,
    halo_alpha=0.30,
    radiant=True,
    label_tint=_rgb(250, 249, 245),
    value_tint=_rgb(255, 233, 153),
)

GOLD_FRAME = GlowFrameStyle(
    stops=(
        _rgb(255, 224, 128),
        _rgb(248, 174, 62),
        _rgb(242, 102, 118),
        _rgb(255, 196, 88),
        _rgb(255, 238, 170),
    ),
    highlight=_rgb(255, 250, 224),
    plate_color=_rgb(38, 26, 14),
    plate_alpha=0.82,
    halo_alpha=0.18,
    radiant=False,
    label_tint=_rgb(247, 237, 212),
    value_tint=_rgb(255, 218, 120),
)


def _mix_color(left, right, amount):
    """
    在两个 RGB 颜色之间按比例做线性插值。
    """
    t = max(0.0, min(1.0, amount))
    return (
        left[0] + (right[0] - left[0]) * t,
        left[1] + (right[1] - left[1]) * t,
        left[2] + (right[2] - left[2]) * t,
    )


def _sample_palette(stops, phase):
    """
    在循环色板中按归一化相位采样平滑过渡的 RGB 颜色。
    """
    count = len(stops)
    scaled = (phase % 1.0) * count
    index = int(scaled) % count
    return _mix_color(stops[index], stops[(index + 1) % count], scaled - floor(scaled))


def _frame_shift(now, radiant, phase_offset):
    """
    计算流光边框当前时刻的色板滚动相位。
    """
    speed = _RADIANT_SPEED if radiant else _FRAME_SPEED
    return now * speed + phase_offset


def _frame_color(now, stops, ratio, radiant, phase_offset):
    """
    采样流光边框指定周长比例处的实时光谱颜色。
    """
    shift = _frame_shift(now, radiant, phase_offset)
    return _sample_palette(stops, ratio - shift)


def _aurora_colors(now, stops, count, phase_offset):
    """
    采样满准度框内部流动极光底纹各分区的实时颜色。
    """
    shift = _frame_shift(now, True, phase_offset)
    step = 0.65 / float(count)
    return tuple(_sample_palette(stops, (index + 0.5) * step - shift * 0.85) for index in range(count))


def _corner_samples(now, stops, corner_ratios, highlight, radiant, phase_offset):
    """
    采样四个顶点的呼吸光晕与随动十字星芒参数。
    """
    shift = _frame_shift(now, radiant, phase_offset)
    if not radiant:
        breathe = 0.35 + 0.65 * (0.5 + 0.5 * sin(now * 2.4 + phase_offset * 6.0))
        alpha = 0.52 * breathe
        return tuple((alpha, highlight, 0.0, 0.0, highlight) for _ in corner_ratios)

    result = []
    for ratio, phase in zip(corner_ratios, _CORNER_PHASES):
        breathe = 0.25 + 0.75 * (0.5 + 0.5 * sin(now * 3.1 + phase))
        color = _sample_palette(stops, ratio - shift)
        star_arm, star_alpha = 0.0, 0.0
        star_color = _mix_color(color, WHITE, 0.55)
        if breathe > 0.58:
            strength = (breathe - 0.58) / 0.42
            star_arm = 2.0 if strength > 0.45 else 1.0
            star_alpha = strength * 0.85
        result.append((0.75 * breathe, color, star_arm, star_alpha, star_color))
    return tuple(result)


def _mote_samples(now, stops, phase_offset):
    """
    采样满准度框上下外缘漂浮虹彩星尘的偏移、透明度与颜色。
    """
    shift = _frame_shift(now, True, phase_offset)
    motes = []
    for index, (rx, side, period, offset) in enumerate(_MOTE_SPECS):
        progress = (now / period + offset) % 1.0
        life = sin(progress * pi)
        if life <= 0.08:
            continue
        color = _sample_palette(stops, rx - shift)
        core_color = _mix_color(color, WHITE, 0.5)
        drift_x = sin(progress * 4.0 + offset) * 1.5
        drift_y = side * (progress * 3.5)
        motes.append((index, rx, side, drift_x, drift_y, life, core_color, color))
    return tuple(motes)


# endregion


# region Rendering ==================================================


def _centered_rect(cx, cy, width, height):
    """
    由中心点与宽高生成左上角矩形。
    """
    return cx - width * 0.5, cy - height * 0.5, width, height


def _draw_aurora(place, key, rect, now, style, phase_offset, depth):
    """
    在满准度框内部叠加随动极光底纹与上下内侧倒角光边。
    """
    left, top, width, height = rect
    inner_w = width - 2.0
    inner_h = height - 2.0
    perimeter = 2.0 * (width + height - 2.0)

    # 框内横向柔光分区形成低明度流动极光底纹，不干扰前景文字对比度。
    colors = _aurora_colors(now, style.stops, _AURORA_BANDS, phase_offset)
    band_w = inner_w * 0.46
    for index, color in enumerate(colors):
        cx = left + 1.0 + inner_w * (index + 0.5) / float(_AURORA_BANDS)
        place(
            (key, "aurora", index), _HALO, _centered_rect(cx, top + height * 0.5, band_w, inner_h),
            color, 0.24, depth,
        )

    # 紧贴上下边内侧的细倒角反光，强化棱镜水晶边缘感。
    for index in range(_BEVEL_SEGMENTS):
        start = inner_w * index / float(_BEVEL_SEGMENTS)
        end = inner_w * (index + 1) / float(_BEVEL_SEGMENTS)
        mid = (start + end) * 0.5 + 1.0
        top_ratio = mid / perimeter
        bottom_ratio = ((width - 1.0) + (height - 1.0) + (width - 1.0 - mid)) / perimeter
        top_color = _frame_color(now, style.stops, top_ratio, True, phase_offset)
        bottom_color = _frame_color(now, style.stops, bottom_ratio, True, phase_offset)
        place(
            (key, "bevel_t", index), _SOLID_GLOW, (left + 1.0 + start, top + 1.0, end - start, 1.0),
            top_color, 0.22, depth,
        )
        place(
            (key, "bevel_b", index), _SOLID_GLOW, (left + 1.0 + start, top + height - 2.0, end - start, 1.0),
            bottom_color, 0.22, depth,
        )


def _draw_halos(place, key, rect, now, style, phase_offset, depth):
    """
    沿四条边铺设随动光谱柔晕，满准度额外叠加外层宽幅霓虹扩散。
    """
    left, top, width, height = rect
    top_span = width - 1.0
    side_span = height - 1.0
    perimeter = 2.0 * (top_span + side_span)
    alpha = min(_GLOW_ALPHA_CAP, style.halo_alpha)

    # 满准度外层宽幅柔扩散晕，模拟双层霓虹辉光。
    if style.radiant:
        spread_w = width * 0.72
        spread_h = height + 16.0
        for index, anchor in enumerate((0.28, 0.72)):
            ratio = (top_span * anchor) / perimeter
            color = _frame_color(now, style.stops, ratio, True, phase_offset)
            place(
                (key, "halo_wide", index), _HALO,
                _centered_rect(left + width * anchor, top + height * 0.5, spread_w, spread_h),
                color, 0.14, depth - 0.05,
            )

    # 贴边柔光按周长采样，随边框色带同步流动。
    edge_w = width * 0.46
    for index, slot in enumerate(_HALO_EDGE_SLOTS):
        cx = left + width * slot
        top_ratio = (top_span * slot) / perimeter
        bottom_ratio = (top_span + side_span + top_span * (1.0 - slot)) / perimeter
        top_color = _frame_color(now, style.stops, top_ratio, style.radiant, phase_offset)
        bottom_color = _frame_color(now, style.stops, bottom_ratio, style.radiant, phase_offset)
        place((key, "halo_t", index), _HALO, _centered_rect(cx, top + 0.5, edge_w, 10.0), top_color, alpha, depth)
        place(
            (key, "halo_b", index), _HALO, _centered_rect(cx, top + height - 0.5, edge_w, 10.0),
            bottom_color, alpha, depth,
        )

    right_ratio = (top_span + side_span * 0.5) / perimeter
    left_ratio = (2.0 * top_span + side_span * 1.5) / perimeter
    right_color = _frame_color(now, style.stops, right_ratio, style.radiant, phase_offset)
    left_color = _frame_color(now, style.stops, left_ratio, style.radiant, phase_offset)
    place(
        (key, "halo_r"), _HALO, _centered_rect(left + width - 0.5, top + height * 0.5, 10.0, height + 6.0),
        right_color, alpha, depth,
    )
    place(
        (key, "halo_l"), _HALO, _centered_rect(left + 0.5, top + height * 0.5, 10.0, height + 6.0),
        left_color, alpha, depth,
    )


def _draw_border(place, key, rect, now, style, phase_offset, depth):
    """
    将四条 1 像素边框离散为连续分段，沿顺时针周长采样全周光谱色。
    """
    left, top, width, height = rect
    top_span = width - 1.0
    side_span = height - 1.0
    perimeter = 2.0 * (top_span + side_span)

    # 上边与下边各分为 10 段，保证色彩过渡平滑且严丝合缝。
    for index in range(_HORIZONTAL_SEGMENTS):
        start = width * index / float(_HORIZONTAL_SEGMENTS)
        end = width * (index + 1) / float(_HORIZONTAL_SEGMENTS)
        mid = (start + end) * 0.5
        top_ratio = mid / perimeter
        bottom_ratio = (top_span + side_span + (width - mid)) / perimeter
        top_color = _frame_color(now, style.stops, top_ratio, style.radiant, phase_offset)
        bottom_color = _frame_color(now, style.stops, bottom_ratio, style.radiant, phase_offset)
        place((key, "edge_t", index), SOLID, (left + start, top, end - start, 1.0), top_color, 1.0, depth)
        place(
            (key, "edge_b", index), SOLID, (left + start, top + height - 1.0, end - start, 1.0),
            bottom_color, 1.0, depth,
        )

    # 左右短边各分为 2 段衔接上下拐角。
    inner_h = height - 2.0
    for index in range(_VERTICAL_SEGMENTS):
        start = inner_h * index / float(_VERTICAL_SEGMENTS)
        end = inner_h * (index + 1) / float(_VERTICAL_SEGMENTS)
        mid = (start + end) * 0.5 + 1.0
        right_ratio = (top_span + mid) / perimeter
        left_ratio = (2.0 * top_span + side_span + (side_span - mid)) / perimeter
        right_color = _frame_color(now, style.stops, right_ratio, style.radiant, phase_offset)
        left_color = _frame_color(now, style.stops, left_ratio, style.radiant, phase_offset)
        place(
            (key, "edge_r", index), SOLID, (left + width - 1.0, top + 1.0 + start, 1.0, end - start),
            right_color, 1.0, depth,
        )
        place((key, "edge_l", index), SOLID, (left, top + 1.0 + start, 1.0, end - start), left_color, 1.0, depth)


def _draw_corners(place, key, rect, now, style, phase_offset, depth):
    """
    绘制四个顶点的呼吸光点，满准度额外绽放随动光谱十字星芒。
    """
    left, top, width, height = rect
    top_span = width - 1.0
    side_span = height - 1.0
    perimeter = 2.0 * (top_span + side_span)
    corners = (
        (left + 0.5, top + 0.5),
        (left + width - 0.5, top + 0.5),
        (left + width - 0.5, top + height - 0.5),
        (left + 0.5, top + height - 0.5),
    )
    ratios = (
        0.0,
        top_span / perimeter,
        (top_span + side_span) / perimeter,
        (2.0 * top_span + side_span) / perimeter,
    )
    samples = _corner_samples(now, style.stops, ratios, style.highlight, style.radiant, phase_offset)
    for index, (center, sample) in enumerate(zip(corners, samples)):
        cx, cy = center
        halo_alpha, halo_color, star_arm, star_alpha, star_color = sample
        if not style.radiant:
            place(
                (key, "corner", index), _DIAMOND, _centered_rect(cx, cy, 7.0, 7.0),
                halo_color, min(_GLOW_ALPHA_CAP, halo_alpha), depth,
            )
            continue

        place(
            (key, "corner_halo", index), _HALO, _centered_rect(cx, cy, 9.0, 9.0),
            halo_color, min(_GLOW_ALPHA_CAP, halo_alpha), depth,
        )
        if star_arm > 0.0:
            span = star_arm * 2.0 + 1.0
            clamped = min(_GLOW_ALPHA_CAP, star_alpha)
            place((key, "corner_hx", index), _SOLID_GLOW, _centered_rect(cx, cy, span, 1.0), star_color, clamped, depth)
            place((key, "corner_hy", index), _SOLID_GLOW, _centered_rect(cx, cy, 1.0, span), star_color, clamped, depth)
            place((key, "corner_core", index), _SOLID_GLOW, _centered_rect(cx, cy, 1.0, 1.0), WHITE, clamped, depth + 0.05)


def _draw_motes(place, key, rect, now, style, phase_offset, depth):
    """
    在满准度框上下外缘绘制浮现消散的 1 像素虹彩星尘。
    """
    left, top, width, height = rect
    for index, rx, side, drift_x, drift_y, life, core_color, halo_color in _mote_samples(
        now, style.stops, phase_offset,
    ):
        cx = left + rx * width + drift_x
        cy = (top - 2.0 if side < 0.0 else top + height + 1.5) + drift_y
        if life > 0.65:
            halo_alpha = min(_GLOW_ALPHA_CAP, (life - 0.65) * 0.55)
            place((key, "mote_halo", index), _HALO, _centered_rect(cx, cy, 5.0, 5.0), halo_color, halo_alpha, depth)
        place(
            (key, "mote", index), _SOLID_GLOW, _centered_rect(cx, cy, 1.0, 1.0),
            core_color, min(_GLOW_ALPHA_CAP, life * 0.90), depth + 0.05,
        )


def draw_glow_frame(place, key, rect, now, style, phase_offset=0.0, depth=6.0):
    """
    在指定矩形绘制流光边框，所有前景文字可放置在 depth 所在层之上。
    """
    left, top, width, height = rect
    # 暗色半透明底板压暗背景星点，抬高高亮标签与数值的可读性。
    place(
        (key, "plate"), _SOLID_GLOW, (left + 1.0, top + 1.0, width - 2.0, height - 2.0),
        style.plate_color, min(_GLOW_ALPHA_CAP, style.plate_alpha), depth - 0.7,
    )
    if style.radiant:
        _draw_aurora(place, key, rect, now, style, phase_offset, depth - 0.55)
    _draw_halos(place, key, rect, now, style, phase_offset, depth - 0.4)
    _draw_border(place, key, rect, now, style, phase_offset, depth - 0.2)
    _draw_corners(place, key, rect, now, style, phase_offset, depth + 0.3)
    if style.radiant:
        _draw_motes(place, key, rect, now, style, phase_offset, depth + 0.4)


# endregion
