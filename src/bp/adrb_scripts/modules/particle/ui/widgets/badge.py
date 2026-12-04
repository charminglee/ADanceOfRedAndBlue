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
在图集底板上绘制带颜色的徽标文字。
"""


class Badge(object):
    """
    保存徽标的底图、文字与文字颜色。
    """
    __slots__ = ('region', 'label', 'tint')

    def __init__(self, region, label, tint):
        self.region = region
        self.label = label
        self.tint = tint

    def draw(self, place, key, rect, alpha, depth, text_key=None, text_depth=0.5):
        """
        在同一矩形中绘制底板和文字，允许调用方沿用既有图层键。
        """
        place(key, self.region, rect, alpha, depth)
        if text_key is None:
            text_key = (key, "text")
        place(text_key, self.label, rect, alpha, depth + text_depth, self.tint)
