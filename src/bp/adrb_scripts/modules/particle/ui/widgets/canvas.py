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
from .label import Label
from .theme import INK


class Canvas(object):
    """
    收集当前帧的粒子精灵，统一展开文字和发光图层。
    """
    def __init__(self):
        self.sprites = {}

    def image(self, key, region, bounds, tint=INK, alpha=1.0, depth=1):
        """
        放置图集区域。
        """
        if isinstance(region, Label):
            for suffix, glyph, rect, ink, layer in region.layout(bounds, tint, depth):
                self.sprites[(key, suffix)] = Sprite(glyph, rect, ink + (alpha,), layer)
            return
        sprite = Sprite(region, bounds, tint + (alpha,), depth)
        self.sprites[key] = sprite
        if isinstance(region.atlas, GlowAtlas):
            core = region.with_atlas(region.atlas.core)
            self.sprites[(key, "glow_core")] = Sprite(core, bounds, sprite.color, depth)
