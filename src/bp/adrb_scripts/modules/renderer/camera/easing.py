# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
实现镜头和地砖特效使用的常用缓动函数及名称到函数的映射。
"""


import math


EASE_NAMES = (
    "Unset", "Linear", "InSine", "OutSine", "InOutSine", "InQuad", "OutQuad", "InOutQuad",
    "InCubic", "OutCubic", "InOutCubic", "InQuart", "OutQuart", "InOutQuart",
    "InQuint", "OutQuint", "InOutQuint", "InExpo", "OutExpo", "InOutExpo",
    "InCirc", "OutCirc", "InOutCirc", "InElastic", "OutElastic", "InOutElastic",
    "InBack", "OutBack", "InOutBack", "InBounce", "OutBounce", "InOutBounce",
    "Flash", "InFlash", "OutFlash", "InOutFlash",
)
OVERSHOOT = 1.70158
ELASTIC_PHASE = math.asin(1.0 / OVERSHOOT)
FLASH_CURVES = {"Flash": "Linear", "InFlash": "InQuad", "OutFlash": "OutQuad", "InOutFlash": "InOutQuad"}


def _bounce_out(progress):
    """
    求带有四次高度衰减的抛物线反弹。
    """
    for edge, center, height in ((1, 0, 0), (2, 1.5, 0.75), (2.5, 2.25, 0.9375)):
        if progress < edge / 2.75:
            return (2.75 * progress - center) ** 2 + height
    return (2.75 * progress - 2.625) ** 2 + 0.984375


def _elastic_in(progress, period):
    """
    按 DOTween 的默认振幅求进入段。周期相对于整段时长。
    """
    shifted = progress - 1.0
    wave = math.sin(shifted * math.pi * 2.0 / period - ELASTIC_PHASE)
    return -OVERSHOOT * 2.0 ** (10.0 * shifted) * wave


def _back_in(progress, overshoot):
    """
    求起步时越过初值的三次曲线。
    """
    return progress * progress * ((overshoot + 1.0) * progress - overshoot)


def ease_value(name, progress):
    """
    求归一化的 DOTween 缓动值，保留回弹和弹性在中途的越界。
    """
    progress = max(0.0, min(1.0, progress))
    if progress in (0.0, 1.0):
        return progress
    # 未指定曲线的补间使用 OutQuad，Flash 的默认闪烁次数为 1。
    name = FLASH_CURVES.get(name, name)
    if name == "Unset":
        name = "OutQuad"
    if name == "Linear":
        return progress

    # Out 是 In 的反向曲线，InOut 在一半时切换。
    span = 1.0
    reverse = name.startswith("Out")
    if name.startswith("InOut"):
        shape = name[5:]
        span = 0.5
        reverse = progress >= span
        progress = progress / span if not reverse else (progress - span) / span
    else:
        shape = name[3:] if reverse else name[2:]
    fraction = 1.0 - progress if reverse else progress

    if shape == "Sine":
        value = 1.0 - math.cos(fraction * math.pi * 0.5)
    elif shape in ("Quad", "Cubic", "Quart", "Quint"):
        value = fraction ** (2 + ("Quad", "Cubic", "Quart", "Quint").index(shape))
    elif shape == "Expo":
        value = 2.0 ** (10.0 * (fraction - 1.0))
    elif shape == "Circ":
        value = 1.0 - math.sqrt(1.0 - fraction * fraction)
    elif shape == "Elastic":
        value = _elastic_in(fraction, 0.3 if span == 1.0 else 0.45)
        if reverse:
            # 振幅大于 1 时，DOTween 的回弹段采用独立相位。
            period = 0.3 if span == 1.0 else 0.45
            wave = math.sin(progress * math.pi * 2.0 / period - ELASTIC_PHASE)
            return 1.0 + span * OVERSHOOT * 2.0 ** (-10.0 * progress) * wave
    elif shape == "Back":
        value = _back_in(fraction, OVERSHOOT if span == 1.0 else 1.525 * OVERSHOOT)
    else:
        value = 1.0 - _bounce_out(1.0 - fraction)
    return 1.0 - span * value if reverse else span * value
