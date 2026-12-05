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
以单粒子着色器绘制满成绩标签使用的全周光谱流光边框，由片元着色器统一渲染底板、极光、双层外晕、四角星芒与星尘。
"""


from ..atlas import Atlas, Region
from ..theme import glow_frame_style


GLOW_FRAME_PHASE_STEP = 0.37

# 外扩边距与 adrb_ui_glow_frame.fragment 中的 PAD 保持一致，供外发光与外缘星尘绘制。
_PADDING = 14.0
_ATLAS = Atlas("nuoyan:adrb_ui_glow_frame", 1024, 1024)
# 预留半像素抵消渲染层 UV 缩进，使未裁剪时精确对应 [0, 1] 局部坐标，裁剪后仍对齐原框。
_QUAD = Region(_ATLAS, -0.5, -0.5, 1025.0, 1025.0)


def draw_glow_frame(place, key, rect, now, variant, phase_offset=0.0, depth=6.0):
    """
    按成就语义变体提交单个流光边框粒子，将内框尺寸、变体编号与滚动相位编码到粒子颜色通道。
    """
    style = glow_frame_style(variant)
    left, top, width, height = rect
    packed_w = max(1, min(255, int(round(width))))
    packed_h = max(1, min(127, int(round(height))))
    phase = (now * style.speed + phase_offset) % 1.0
    params = (packed_w / 255.0, (packed_h + 128 * style.variant_id) / 255.0, phase)
    padded = (left - _PADDING, top - _PADDING, width + _PADDING * 2.0, height + _PADDING * 2.0)
    place(key, _QUAD, padded, params, 1.0, depth - 0.3)
