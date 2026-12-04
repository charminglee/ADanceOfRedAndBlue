# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
定义粒子界面的图集、区域和精灵数据，并登记通用图形。
"""


from collections import namedtuple


Atlas = namedtuple("Atlas", "effect width height")
GlowAtlas = namedtuple("GlowAtlas", "effect width height core")
Region = namedtuple("Region", "atlas x y width height")
Sprite = namedtuple("Sprite", "region bounds color depth")


# 与着色器共用 graphics_atlas.png，按整张贴图的尺寸换算 UV。
GRAPHICS = Atlas("nuoyan:adrb_ui_graphics", 2048, 1024)
GRAPHICS_GLOW = Atlas("nuoyan:adrb_ui_graphics_glow", 2048, 1024)
MENU_ICON = Region(GRAPHICS, 448, 0, 64, 64)
SOLID = Region(GRAPHICS, 511, 511, 1, 1)


def glow(region):
    """
    光边和不透明主体分别绑定混合材质和深度材质，两者共用同一块图集。
    """
    atlas = region.atlas
    core = atlas._replace(effect=atlas.effect + "_glow_core")
    return region._replace(atlas=GlowAtlas(atlas.effect + "_glow", atlas.width, atlas.height, core))
