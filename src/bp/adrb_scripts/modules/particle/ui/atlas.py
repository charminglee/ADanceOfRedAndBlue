# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
定义粒子界面的图集、区域和精灵数据，并登记通用图形。
"""


class Atlas(object):
    """
    保存图集的粒子效果和贴图尺寸。
    """
    __slots__ = ('effect', 'width', 'height')

    def __init__(self, effect, width, height):
        self.effect = effect
        self.width = width
        self.height = height

    def __eq__(self, other):
        return type(self) is type(other) and (self.effect, self.width, self.height) == (
            other.effect, other.width, other.height,
        )

    def __ne__(self, other):
        return not self == other

    __hash__ = None


class GlowAtlas(Atlas):
    """
    保存发光层图集及其不透明主体图集。
    """
    __slots__ = ('core',)

    def __init__(self, effect, width, height, core):
        Atlas.__init__(self, effect, width, height)
        self.core = core

    def __eq__(self, other):
        return Atlas.__eq__(self, other) and self.core == other.core


class Region(object):
    """
    保存图集内以像素计量的矩形区域。
    """
    __slots__ = ('atlas', 'x', 'y', 'width', 'height')

    def __init__(self, atlas, x, y, width, height):
        self.atlas = atlas
        self.x = x
        self.y = y
        self.width = width
        self.height = height

    def with_atlas(self, atlas):
        """
        在另一图集中取相同的像素区域。
        """
        return Region(atlas, self.x, self.y, self.width, self.height)


class Sprite(object):
    """
    保存画布中单个精灵的图块、边界、颜色与深度。
    """
    __slots__ = ('region', 'bounds', 'color', 'depth')

    def __init__(self, region, bounds, color, depth):
        self.region = region
        self.bounds = bounds
        self.color = color
        self.depth = depth

    def with_opacity(self, alpha):
        """
        返回应用透明度倍率的新精灵，保留原帧的颜色。
        """
        color = self.color[:3] + (self.color[3] * alpha,)
        return Sprite(self.region, self.bounds, color, self.depth)


# 与着色器共用 graphics_atlas.png，按整张贴图的尺寸换算 UV。
GRAPHICS = Atlas("nuoyan:adrb_ui_graphics", 2048, 1024)
GRAPHICS_GLOW = Atlas("nuoyan:adrb_ui_graphics_glow", 2048, 1024)
SOLID = Region(GRAPHICS, 511, 511, 1, 1)


def glow(region):
    """
    光边和不透明主体分别绑定混合材质和深度材质，两者共用同一块图集。
    """
    atlas = region.atlas
    core = Atlas(atlas.effect + "_glow_core", atlas.width, atlas.height)
    return region.with_atlas(GlowAtlas(atlas.effect + "_glow", atlas.width, atlas.height, core))


MENU_ATLAS = Atlas("nuoyan:adrb_ui_pause", 1024, 2048)
CALIBRATION_ATLAS = Atlas("nuoyan:adrb_ui_calibration", 1024, 512)


def calibration_region(x, y, width, height):
    """
    从校准图集读取两倍分辨率的区域。
    """
    return Region(CALIBRATION_ATLAS, x * 2, y * 2, width * 2, height * 2)
