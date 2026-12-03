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


from ...common.constant import ScreenMode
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
        self.destination_balls = ()
        if timing[0] == TILE_DOMINO:
            return

        self.portal = ()
        self.landed = False
        self.landing = ()
        self.map_offset = ()
        self.map_color = 0
        map_state = previous if self.from_map else state
        if map_state['mode'] != ScreenMode.SELECT:
            return
        self.portal = (state if self.from_map else previous)['menu'][:2]
        self.map_color = map_state['menu'][3] % 2
        if self.from_map:
            self.map_offset = (self.departure[1][0], self.departure[2][2])
        else:
            _, started, duration = timing
            self.landing = (tuple(state['menu']), state['menu_elapsed'] + duration, started + duration)

    def compose(self, frame, balls, progress, tail_age=None, playing=False):
        """
        多米诺按地砖选择画面。双球引路在背景最暗时交接两页。
        """
        # 游玩开始后继续使用准备页的落点，让旧拖尾留在原处。
        if not playing:
            self.destination_balls = balls
        if progress <= 0.0:
            return self.departure
        if self.timing[0] == TILE_DOMINO:
            map_frame = self.departure if self.from_map else frame
            other = frame[0] if self.from_map else self.departure[0]
            session = map_frame[0]
            # 地图展开量为 0–1，其上方的区间启用第四组 uniform 的翻砖数据。
            domino = (progress, float(self.from_map), other[0] if other[2] else 0.0, other[3])
            return ((session[0], session[1], 2.0 + session[2], session[3]),) + map_frame[1:3] + (domino,)

        visible = self.departure if progress < 0.5 else frame
        return draw_planets(
            flight_frame=visible, origin=self.departure_balls, target=self.destination_balls, portal=self.portal,
            map_offset=self.map_offset, map_color=self.map_color, landing=self.landing,
            progress=progress, duration=self.timing[2], tail_age=tail_age, board_tail=playing and tail_age is not None,
        )[0]
