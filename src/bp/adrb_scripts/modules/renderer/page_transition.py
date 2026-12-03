# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-03
#  ⠀
# =================================================


"""
以离场页和目标页的渲染帧合成转场。
"""


from math import pi

from ...common.constant import ScreenMode
from ..arcade.menu import orbit_heading
from ..arcade.page_transition import TILE_DOMINO
from .planets import draw_planets


class PageMotion(object):
    """
    保存已经绘制的离场帧，并用当前目标帧生成过渡的 uniform。
    """
    def __init__(self, timing, previous, state, departure):
        self.timing = timing
        self.departure, self.departure_balls = departure
        self.from_map = previous['mode'] == ScreenMode.SELECT
        if timing[0] == TILE_DOMINO:
            return

        self.portal = (state if self.from_map else previous)['menu'][:2]
        map_state = previous if self.from_map else state
        _, _, direction, turn = map_state['menu']
        self.map_color = turn % 2
        self.arrival_angle = None
        if not self.from_map:
            # 预测落回地图时的球位，整段飞行以同一个落点角度为准。
            self.arrival_angle = (
                -orbit_heading(direction, state['menu_elapsed'] + timing[2]) + (0.0 if self.map_color else pi)
            )

    def compose(self, frame, balls, progress):
        """
        多米诺按地砖选择画面。双球引路在背景最暗时交接两页。
        """
        if progress <= 0.0:
            return self.departure
        map_frame = self.departure if self.from_map else frame
        if self.timing[0] == TILE_DOMINO:
            other = frame[0] if self.from_map else self.departure[0]
            session = map_frame[0]
            # 地图展开量为 0–1，其上方的区间启用第四组 uniform 的翻砖数据。
            domino = (progress, float(self.from_map), other[0] if other[2] else 0.0, other[3])
            return ((session[0], session[1], 2.0 + session[2], session[3]),) + map_frame[1:3] + (domino,)

        visible = self.departure if progress < 0.5 else frame
        return draw_planets(
            flight_frame=visible, origin=self.departure_balls, target=balls, portal=self.portal, map_frame=map_frame,
            progress=progress, duration=self.timing[2], map_color=self.map_color, arrival_angle=self.arrival_angle,
        )[0]
