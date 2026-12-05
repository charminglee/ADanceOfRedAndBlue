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
收集粒子界面一帧中要提交给渲染器的精灵。
"""


from ..atlas import GlowAtlas, Sprite
from ..theme import WHITE
from .label import Label


class Canvas(object):
    """
    收集当前帧的粒子精灵，统一展开文字和发光图层。
    """
    def __init__(self):
        self.sprites = {}

    def image(self, key, region, bounds, tint=None, alpha=1.0, depth=1):
        """
        放置图集区域；未指定颜色时文字沿用主题色，贴图沿用纯白。
        """
        if isinstance(region, Label):
            for suffix, glyph, rect, ink, layer in region.layout(bounds, tint, depth):
                self.sprites[(key, suffix)] = Sprite(glyph, rect, ink + (alpha,), layer)
            return
        color = WHITE if tint is None else tint
        sprite = Sprite(region, bounds, color + (alpha,), depth)
        self.sprites[key] = sprite
        if isinstance(region.atlas, GlowAtlas):
            core = region.with_atlas(region.atlas.core)
            self.sprites[(key, "glow_core")] = Sprite(core, bounds, sprite.color, depth)
