# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
将画面状态编码进 float32 uniform word，为着色器传递模式、颜色、相位、镜头和整数数据。
"""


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


def replace_render_bits(word, offset, width, value):
    """
    替换浮点字中指定的整数位，保留其他字段和符号。
    """
    fraction, exponent = math.frexp(abs(word))
    number = (exponent - 1) * MANTISSA_SIZE + int((2.0 * fraction - 1.0) * MANTISSA_SIZE)
    mask = ((1 << width) - 1) << offset
    return math.copysign(pack_render_word(((number & ~mask) | (value << offset),)), word)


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


def pack_camera_word(rotation, zoom, authored):
    """
    将整圈角度、正交倍率和居中标志写入局内 uniform。
    """
    angle = int(round((rotation % 360.0) * (16384.0 / 360.0))) % 16384
    # 缩放用五位指数和八位有效数字，0 专用于关闭棋盘视图。
    scale = 0
    if zoom > 0.0:
        fraction, exponent = math.frexp(zoom)
        scale = (exponent + 15) * 256 + int(round((2.0 * fraction - 1.0) * 256.0))
        scale = min(8191, max(1, scale))
    return pack_render_word((angle % WORD_BASE, angle // WORD_BASE + 16 * (scale % 64), scale // 64 + 128 * int(authored)))
