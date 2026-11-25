# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


import math


WORD_BASE = 1024
MANTISSA_SIZE = 1 << 23
DASH_PHASE_STEPS = 256


def pack_render_word(values, base=WORD_BASE):
    """
    将最多三十位的整数写入 float32 的尾数和指数。
    """
    number = 0
    for value in reversed(values):
        number = number * base + value
    exponent, mantissa = divmod(number, MANTISSA_SIZE)
    return math.ldexp(1.0 + float(mantissa) / MANTISSA_SIZE, exponent)


def pack_screen_word(mode, dash_phase=0.0, color=0, phase=0.0, smoke_clock=0, smoke_link=0):
    """
    用负值标记启用的屏幕，并编码模式、球色、轨道相位和粒子时钟。
    phase 为菜单球角或局内判定亮度的比例。
    """
    return -pack_render_word((
        int(round(dash_phase * DASH_PHASE_STEPS)) % DASH_PHASE_STEPS + DASH_PHASE_STEPS * smoke_link,
        int(round(phase * (WORD_BASE - 1))),
        int(mode) + 8 * color + 16 * smoke_clock,
    ))
