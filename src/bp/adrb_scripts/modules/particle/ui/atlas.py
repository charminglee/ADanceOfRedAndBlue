# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


from .sprites import Atlas, Region


GRAPHICS = Atlas("nuoyan:adrb_ui_graphics", 512, 512)
GEAR = Region(GRAPHICS, 448, 0, 54, 48)
SOLID = Region(GRAPHICS, 511, 511, 1, 1)
