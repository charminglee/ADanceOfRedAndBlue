# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-03
#  ⠀
# =================================================


"""
以离场页和目标页的渲染帧合成转场，并将双球的位置投影到街机屏面。
"""


from math import atan2, cos, hypot, pi, radians, sin

from ...common.constant import ScreenMode
from ..arcade.menu import ORBIT_PERIOD, orbit_heading
from ..arcade.page_transition import TILE_DOMINO
from .packing import WORD_BASE, pack_render_word


_SCREEN_ASPECT = 1.5
_REVOLUTION = 2.0 * pi
_MAP_ORIGIN = (0.5, 265.0 / 512.0)
_GRID_SCALE = (0.112 / _SCREEN_ASPECT, -0.112)
_WORLD_TILE_SIZE = 1.5
_FLIGHT_COORD_SCALE = WORD_BASE / 2.0
_FLIGHT_TIME_SCALE = 500.0


def map_point(tile, offset):
    """
    按开始地图的镜头偏移将地砖投影到屏面。
    """
    return tuple(
        origin + (value - camera) * scale
        for origin, value, camera, scale in zip(_MAP_ORIGIN, tile, offset, _GRID_SCALE)
    )


def map_balls(tile, offset, heading, extent, color):
    """
    按红球、蓝球的顺序返回地图球位，保留支点换色和入场半径。
    """
    radius = min(1.0, extent)
    moving_tile = (tile[0] + cos(heading) * radius, tile[1] + sin(heading) * radius)
    points = (map_point(tile, offset), map_point(moving_tile, offset))
    return points[::-1] if color else points


def board_balls(orbit, tile_size, rotation, zoom, authored, color):
    """
    逆向应用着色器的棋盘镜头，从世界位置得到红球和蓝球的屏面坐标。
    """
    origin = (0.5, 0.515) if authored else (0.39, 0.51)
    if zoom <= 0.0:
        return origin, origin
    angle = radians(rotation)
    cosine, sine = cos(angle), sin(angle)
    sx, sy = (value / (_WORLD_TILE_SIZE * zoom) for value in _GRID_SCALE)
    x, y = -orbit[2], -orbit[3]
    extent = max(1.0, hypot(*orbit[:2]) / tile_size)
    moving = (x + orbit[0] / extent, y + orbit[1] / extent)
    points = (moving, (x, y)) if color else ((x, y), moving)
    return tuple(
        (origin[0] + (cosine * px + sine * py) * sx, origin[1] + (cosine * py - sine * px) * sy)
        for px, py in points
    )


def _pair_pose(balls):
    """
    取双球的共同中心，以及红球绕中心的屏面半径和转角。
    """
    (rx, ry), (bx, by) = balls
    dx, dy = (rx - bx) * _SCREEN_ASPECT * 0.5, (ry - by) * 0.5
    return ((rx + bx) * 0.5, (ry + by) * 0.5), hypot(dx, dy), atan2(dy, dx)


def _pack_flight_point(point, radius=0.0):
    """
    编码双球中心和屏高半径，坐标范围向屏幕外扩展半屏。
    """
    x, y = (
        min(WORD_BASE - 1, max(0, int(round((value + 0.5) * _FLIGHT_COORD_SCALE))))
        for value in point
    )
    extent = min(WORD_BASE - 1, int(round(radius * _FLIGHT_COORD_SCALE)))
    return pack_render_word((x, y, extent))


class PageMotion(object):
    """
    保存已经绘制的离场帧，并用当前目标帧生成过渡的 uniform。
    """
    def __init__(self, timing, previous, state, departure):
        self.timing = timing
        self.departure, balls = departure
        self.from_map = previous['mode'] == ScreenMode.SELECT
        self.portal = (state if self.from_map else previous)['menu'][:2]
        if timing[0] == TILE_DOMINO:
            return

        self.flight_start, radius, angle = _pair_pose(balls)
        self.flight_origin = _pack_flight_point(self.flight_start, radius)
        duration = timing[2]
        sweep = _REVOLUTION * 0.85
        self.flight_flags = 0
        if self.from_map:
            self.flight_flags = 1 + 2 * (previous['menu'][3] % 2)
        else:
            # 预测落回地图时的球位，选定飞行圈数后始终同向转动。
            _, _, direction, turn = state['menu']
            map_angle = -orbit_heading(direction, state['menu_elapsed'] + duration) + (0.0 if turn % 2 else pi)
            if radius < 0.001:
                angle = map_angle - sweep
            else:
                sweep = (map_angle - angle) % _REVOLUTION
                if sweep < _REVOLUTION * 0.35:
                    sweep += _REVOLUTION

        self.flight_orbit = pack_render_word((
            int(round(angle / _REVOLUTION * WORD_BASE)) % WORD_BASE,
            int(round(sweep / _REVOLUTION * _FLIGHT_COORD_SCALE)),
            int(round(duration / ORBIT_PERIOD * _FLIGHT_TIME_SCALE)),
        ))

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

        (ex, ey), target_radius, _ = _pair_pose(balls)
        sx, sy = self.flight_start
        portal = map_point(self.portal, (map_frame[1][0], map_frame[2][2]))
        height = min(0.26, 0.12 + 0.17 * hypot((ex - sx) * _SCREEN_ASPECT, ey - sy))
        guide = (0.64 * portal[0] + 0.18 * (sx + ex), 0.64 * portal[1] + 0.18 * (sy + ey) - height)

        # (-1, 0) 是转场专用区间，避开原有拖尾用负号编码的高精度采样字。
        clock = -0.5 * pack_render_word((
            int(round(progress * (WORD_BASE - 1))),
            int(round(self.timing[2] * _FLIGHT_TIME_SCALE)),
            self.flight_flags,
        ))
        visible = self.departure if progress < 0.5 else frame
        session, scene = visible[:2]
        return (
            (session[0], clock, session[2], self.flight_orbit),
            (scene[0], self.flight_origin, _pack_flight_point((ex, ey), target_radius), _pack_flight_point(guide)),
        ) + visible[2:]
