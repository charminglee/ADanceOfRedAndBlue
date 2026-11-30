# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
定义粒子界面的图集、区域和精灵数据，并登记通用图形。
"""


from collections import namedtuple


Atlas = namedtuple("Atlas", "effect width height")
Region = namedtuple("Region", "atlas x y width height")
Sprite = namedtuple("Sprite", "region bounds color depth")


GRAPHICS = Atlas("nuoyan:adrb_ui_graphics", 512, 512)
GEAR = Region(GRAPHICS, 448, 0, 54, 48)
SOLID = Region(GRAPHICS, 511, 511, 1, 1)
