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
计算粒子控件的设计矩形。
"""


WIDTH, HEIGHT = 768.0, 512.0


def centered(x, y, width, height):
    """
    由中心点和尺寸生成绘制与命中共用的矩形。
    """
    return x - width / 2.0, y - height / 2.0, x + width / 2.0, y + height / 2.0
