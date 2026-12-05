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
统一管理粒子 UI 的语义色板、排版层级、透明度与控件外观规格。
"""


from math import floor


# region Base Palette ==================================================


def _rgb(red, green, blue):
    """
    将 8 位 RGB 通道换算为归一化颜色元组。
    """
    return red / 255.0, green / 255.0, blue / 255.0


def mix_color(left, right, amount):
    """
    在两个 RGB 颜色之间按比例做线性插值。
    """
    t = max(0.0, min(1.0, amount))
    return (
        left[0] + (right[0] - left[0]) * t,
        left[1] + (right[1] - left[1]) * t,
        left[2] + (right[2] - left[2]) * t,
    )


def sample_palette(stops, phase):
    """
    在循环色板中按归一化相位采样平滑过渡的 RGB 颜色。
    """
    count = len(stops)
    scaled = (phase % 1.0) * count
    index = int(scaled) % count
    return mix_color(stops[index], stops[(index + 1) % count], scaled - floor(scaled))


WHITE = (1.0, 1.0, 1.0)
INK = _rgb(242, 242, 235)
MUTED = _rgb(158, 176, 191)
DIM = _rgb(94, 107, 125)

RED = _rgb(255, 59, 77)
BLUE = _rgb(61, 173, 255)
VIOLET = _rgb(173, 41, 250)
POLARITY = (RED, BLUE)

SUCCESS = _rgb(102, 219, 176)
ALERT = _rgb(255, 112, 125)
FAULT = _rgb(217, 88, 255)
RANK_HIGH = _rgb(128, 189, 235)

SURFACE_VOID = _rgb(11, 14, 22)
SURFACE_FACE = _rgb(24, 30, 41)
SURFACE_DISABLED = _rgb(23, 26, 33)
SURFACE_SLOT = _rgb(34, 41, 56)
TOGGLE_TRACK = _rgb(51, 71, 82)
BORDER_SUBTLE = _rgb(38, 46, 64)
BORDER_DISABLED = _rgb(71, 84, 102)
KEYCAP_BORDER = _rgb(101, 114, 135)
KEYCAP_FACE = SURFACE_FACE
_BUTTON_FACE_FOCUS = _rgb(31, 46, 66)

JUDGMENT_PERFECT = _rgb(96, 255, 78)
JUDGMENT_SLIGHT = _rgb(252, 255, 77)
JUDGMENT_FAR = _rgb(255, 111, 78)
JUDGMENT_EARLY = _rgb(255, 0, 0)

DISABLED_ALPHA = 0.38
INACTIVE_ICON_ALPHA = 0.62
GLOW_ALPHA_CAP = 0.96
OVERLOAD_MARK_ALPHA = 0.35
AXIS_ALPHA = 0.75
CAPTION_ALPHA = 0.92


# endregion


# region Glow Frame Styles ==================================================


class GlowVariant(object):
    """
    流光边框的成就语义变体。
    """
    PRISM = 'prism'
    GOLD = 'gold'


class GlowFrameStyle(object):
    """
    保存流光边框的色板、底板配色、双层柔晕强度与文字提亮色。
    """
    __slots__ = (
        'stops',
        'highlight',
        'plate_color',
        'plate_alpha',
        'halo_alpha',
        'halo_spread',
        'air_alpha',
        'air_spread',
        'radiant',
        'label_tint',
        'value_tint',
    )

    def __init__(
        self,
        stops,
        highlight,
        plate_color,
        plate_alpha,
        halo_alpha,
        halo_spread,
        air_alpha,
        air_spread,
        radiant,
        label_tint,
        value_tint,
    ):
        self.stops = stops
        self.highlight = highlight
        self.plate_color = plate_color
        self.plate_alpha = plate_alpha
        self.halo_alpha = halo_alpha
        self.halo_spread = halo_spread
        self.air_alpha = air_alpha
        self.air_spread = air_spread
        self.radiant = radiant
        self.label_tint = label_tint
        self.value_tint = value_tint


GLOW_FRAMES = {
    GlowVariant.PRISM: GlowFrameStyle(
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
        halo_alpha=0.20,
        halo_spread=4.5,
        air_alpha=0.095,
        air_spread=12.0,
        radiant=True,
        label_tint=_rgb(250, 249, 245),
        value_tint=_rgb(255, 233, 153),
    ),
    GlowVariant.GOLD: GlowFrameStyle(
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
        halo_alpha=0.14,
        halo_spread=3.5,
        air_alpha=0.065,
        air_spread=9.5,
        radiant=False,
        label_tint=_rgb(247, 237, 212),
        value_tint=_rgb(255, 218, 120),
    ),
}


def glow_frame_style(variant):
    """
    按成就语义变体获取对应的流光边框样式规格。
    """
    return GLOW_FRAMES[variant]


# endregion


# region Semantic Tokens ==================================================


class Tone(object):
    """
    控件与页面共用的语义色调标识。
    """
    WHITE = 'white'
    INK = 'ink'
    MUTED = 'muted'
    DIM = 'dim'
    PRIMARY = 'primary'
    RED = 'red'
    BLUE = 'blue'
    SUCCESS = 'success'
    ALERT = 'alert'
    FAULT = 'fault'
    RANK_HIGH = 'rank_high'
    JUDGMENT_PERFECT = 'judgment_perfect'
    JUDGMENT_SLIGHT = 'judgment_slight'
    JUDGMENT_FAR = 'judgment_far'
    JUDGMENT_EARLY = 'judgment_early'
    GLOW_PRISM_LABEL = 'glow_prism_label'
    GLOW_PRISM_VALUE = 'glow_prism_value'
    GLOW_GOLD_LABEL = 'glow_gold_label'
    GLOW_GOLD_VALUE = 'glow_gold_value'


TONE_COLORS = {
    Tone.WHITE: WHITE,
    Tone.INK: INK,
    Tone.MUTED: MUTED,
    Tone.DIM: DIM,
    Tone.PRIMARY: BLUE,
    Tone.RED: RED,
    Tone.BLUE: BLUE,
    Tone.SUCCESS: SUCCESS,
    Tone.ALERT: ALERT,
    Tone.FAULT: FAULT,
    Tone.RANK_HIGH: RANK_HIGH,
    Tone.JUDGMENT_PERFECT: JUDGMENT_PERFECT,
    Tone.JUDGMENT_SLIGHT: JUDGMENT_SLIGHT,
    Tone.JUDGMENT_FAR: JUDGMENT_FAR,
    Tone.JUDGMENT_EARLY: JUDGMENT_EARLY,
    Tone.GLOW_PRISM_LABEL: GLOW_FRAMES[GlowVariant.PRISM].label_tint,
    Tone.GLOW_PRISM_VALUE: GLOW_FRAMES[GlowVariant.PRISM].value_tint,
    Tone.GLOW_GOLD_LABEL: GLOW_FRAMES[GlowVariant.GOLD].label_tint,
    Tone.GLOW_GOLD_VALUE: GLOW_FRAMES[GlowVariant.GOLD].value_tint,
}


def tone_color(tone):
    """
    将语义色调标识解析为归一化 RGB 颜色元组。
    """
    return TONE_COLORS[tone]


def glow_text_tones(variant):
    """
    返回流光边框或常规边框对应的标签字色与数值字色语义标识。
    """
    if variant == GlowVariant.PRISM:
        return Tone.GLOW_PRISM_LABEL, Tone.GLOW_PRISM_VALUE
    if variant == GlowVariant.GOLD:
        return Tone.GLOW_GOLD_LABEL, Tone.GLOW_GOLD_VALUE
    return Tone.MUTED, Tone.MUTED


class Surface(object):
    """
    纯色面板与描边的语义表面标识。
    """
    VOID = 'void'
    FACE = 'face'
    SLOT = 'slot'
    SUBTLE_FRAME = 'subtle_frame'
    MUTED_OUTLINE = 'muted_outline'


SURFACE_COLORS = {
    Surface.VOID: SURFACE_VOID,
    Surface.FACE: SURFACE_FACE,
    Surface.SLOT: SURFACE_SLOT,
    Surface.SUBTLE_FRAME: BORDER_SUBTLE,
    Surface.MUTED_OUTLINE: MUTED,
}


def surface_color(surface):
    """
    将语义表面标识解析为归一化 RGB 颜色元组。
    """
    return SURFACE_COLORS[surface]


def warning_tint(flash):
    """
    返回底部提示警示闪光时的字色。
    """
    return mix_color(WHITE, ALERT, flash)


# endregion


# region Typography ==================================================


TITLE_SIZE = 40
SUBTITLE_SIZE = 24
BODY_SIZE = 18
SMALL_BODY_SIZE = 14
COUNTDOWN_SIZE = 54
COUNTDOWN_START_SIZE = 46

TITLE_SHADOWS = (
    (-2.0, -1.0, RED),
    (2.0, 1.0, BLUE),
)


class TextStyle(object):
    """
    绑定文字字号、默认字色与错色阴影规则。
    """
    __slots__ = ('size', 'tint', 'shadows')

    def __init__(self, size, tint, shadows=()):
        self.size = size
        self.tint = tint
        self.shadows = shadows


class TextRole(object):
    """
    界面文字的排版层级角色。
    """
    TITLE = 'title'
    HEADLINE = 'headline'
    SUBTITLE = 'subtitle'
    BODY = 'body'
    MUTED = 'muted'
    DIM = 'dim'
    CAPTION = 'caption'
    COUNTDOWN = 'countdown'
    COUNTDOWN_START = 'countdown_start'


TEXT_STYLES = {
    TextRole.TITLE: TextStyle(TITLE_SIZE, WHITE, TITLE_SHADOWS),
    TextRole.HEADLINE: TextStyle(TITLE_SIZE, INK),
    TextRole.SUBTITLE: TextStyle(SUBTITLE_SIZE, INK),
    TextRole.BODY: TextStyle(BODY_SIZE, INK),
    TextRole.MUTED: TextStyle(BODY_SIZE, MUTED),
    TextRole.DIM: TextStyle(BODY_SIZE, DIM),
    TextRole.CAPTION: TextStyle(SMALL_BODY_SIZE, MUTED),
    TextRole.COUNTDOWN: TextStyle(COUNTDOWN_SIZE, INK),
    TextRole.COUNTDOWN_START: TextStyle(COUNTDOWN_START_SIZE, SUCCESS),
}


def text_style(role, tone=None):
    """
    按排版角色获取文字样式，传入语义色调时覆盖默认字色。
    """
    base = TEXT_STYLES[role]
    if tone is None:
        return base
    return TextStyle(base.size, tone_color(tone), base.shadows)


# endregion


# region Component Styles ==================================================


def button_colors(tone, focus, enabled):
    """
    计算标准按钮在当前状态下的边框色、面板色与文字色。
    """
    if not enabled:
        return BORDER_DISABLED, SURFACE_DISABLED, MUTED
    accent = tone_color(tone)
    edge = tuple(channel * (0.57 + 0.43 * focus) for channel in accent)
    face = mix_color(SURFACE_FACE, _BUTTON_FACE_FOCUS, focus)
    return edge, face, INK


class MetricRingStyle(object):
    """
    保存指标圆环的渐变色带与各级文字色调。
    """
    __slots__ = ('gradient', 'value_tone', 'title_tint', 'caption_tint', 'percent_tone')

    def __init__(self, gradient, value_tone, title_tint, caption_tint, percent_tone):
        self.gradient = gradient
        self.value_tone = value_tone
        self.title_tint = title_tint
        self.caption_tint = caption_tint
        self.percent_tone = percent_tone


METRIC_RING_STYLE = MetricRingStyle(
    gradient=(RED, VIOLET, BLUE),
    value_tone=Tone.INK,
    title_tint=MUTED,
    caption_tint=DIM,
    percent_tone=Tone.MUTED,
)


class SegmentState(object):
    """
    进度格条的单格语义状态。
    """
    FILLED = 'filled'
    OUTLIER = 'outlier'
    EMPTY = 'empty'


SEGMENT_COLORS = {
    SegmentState.FILLED: INK,
    SegmentState.OUTLIER: WHITE,
    SegmentState.EMPTY: SURFACE_SLOT,
}


# endregion


# region Domain Palettes ==================================================


JUDGMENT_TONES = (
    Tone.JUDGMENT_SLIGHT,
    Tone.JUDGMENT_PERFECT,
    Tone.JUDGMENT_SLIGHT,
    Tone.JUDGMENT_EARLY,
    Tone.JUDGMENT_FAR,
    Tone.JUDGMENT_FAR,
)

CALIBRATION_RANK_TONES = (
    Tone.MUTED,
    Tone.MUTED,
    Tone.MUTED,
    Tone.INK,
    Tone.RANK_HIGH,
    Tone.INK,
    Tone.MUTED,
)


# endregion
