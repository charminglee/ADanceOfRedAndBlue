# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
将小球运动、轨道、拖尾和镜头数据编码为街机屏幕的渲染帧。
"""


from math import atan2, cos, hypot, pi, radians, sin

from ...common.constant import ScreenMode
from ..arcade.calibration import BEAT, PI
from ..arcade.config import FAIL_ANIMATION_DURATION, FAIL_COLLISION_TIME
from ..arcade.menu import ORBIT_PERIOD, menu_jump_progress, orbit_heading, title_heading
from .board.planets import REVOLUTION, SMOKE_LIFETIME, SMOKE_MIN_TRAVEL, SMOKE_PERIOD, SMOKE_SAMPLES, opening_radius
from .camera.motion import menu_camera_offset
from .judgments import pack_board_flight_tail
from .packing import WORD_BASE, pack_camera_word, pack_render_word, pack_screen_word


__all__ = ("draw_planets",)


_SCREEN_ASPECT = 1.5
_MAP_ORIGIN = (0.5, 265.0 / 512.0)
_GRID_SCALE = (0.112 / _SCREEN_ASPECT, -0.112)
_SONG_COVER_CENTER = (156.0 / 768.0, 214.0 / 512.0)
_WORLD_TILE_SIZE = 1.5
_FLIGHT_COORD_SCALE = WORD_BASE / 2.0
_FLIGHT_TIME_SCALE = 500.0
_FLIGHT_LANDED_FLAG = 4


def _pack_circular_planets(mode, dash_phase, color, velocity, age):
    """
    编码定半径公转的单次采样转角和发射时钟，供着色器重建粒子历史。
    """
    turn = velocity * SMOKE_PERIOD
    separated = abs(turn) > pi
    if separated:
        # 快到无法连成短弧时，按八分之一采样间隔折叠转角，保留子帧内的球位。
        turn = (turn / SMOKE_SAMPLES + pi) % REVOLUTION - pi
    elif abs(turn) < SMOKE_MIN_TRAVEL:
        turn = 0.0
    half = WORD_BASE // 2
    angle_code = min(WORD_BASE - 1, half + int(round(turn * WORD_BASE / REVOLUTION)))

    # 采样环满后保留一位标记，时钟回绕时仍可画出存活的全部粒子。
    cursor = age / SMOKE_PERIOD
    clock = int(cursor * SMOKE_SAMPLES) % (SMOKE_SAMPLES ** 2)
    flags = int(cursor >= SMOKE_SAMPLES) + 2 * separated
    return pack_screen_word(mode, dash_phase, color, angle_code / float(WORD_BASE - 1), clock, flags)


def _map_point(tile, offset):
    """
    按开始地图的镜头偏移将地砖投影到屏面。
    """
    return tuple(
        origin + (value - camera) * scale
        for origin, value, camera, scale in zip(_MAP_ORIGIN, tile, offset, _GRID_SCALE)
    )


def _map_balls(tile, offset, heading, extent, color):
    """
    按红球、蓝球的顺序返回地图球位，保留支点换色和入场半径。
    """
    radius = min(1.0, extent)
    moving_tile = (tile[0] + cos(heading) * radius, tile[1] + sin(heading) * radius)
    points = (_map_point(tile, offset), _map_point(moving_tile, offset))
    return points[::-1] if color else points


def _board_balls(orbit, tile_size, color, rotation, zoom, authored):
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


def _flight_point_fields(point, radius=0.0):
    """
    编码双球中心和屏高半径，坐标范围向屏幕外扩展半屏。
    """
    x, y = (
        min(WORD_BASE - 1, max(0, int(round((value + 0.5) * _FLIGHT_COORD_SCALE))))
        for value in point
    )
    extent = min(WORD_BASE - 1, int(round(radius * _FLIGHT_COORD_SCALE)))
    return x, y, extent


def _menu_frame(mode, now, elapsed, menu, launch, motion, map_view, landing, menu_from=()):
    """
    编码标题和开始地图共用的公转、虚线交接与拖尾。
    """
    x, y, direction, turn = menu
    idle = mode == ScreenMode.IDLE
    color = turn % 2
    pivot = (float(x), float(y))
    flying = False
    start_heading = None
    pivot_at = None
    if not idle and len(menu_from) == 3:
        prev_x, prev_y, theta = menu_from
        start_x = prev_x + cos(theta)
        start_y = prev_y + sin(theta)

        def pivot_at(at_elapsed):
            """
            返回快捷飞行指定时刻的支点球世界坐标。
            """
            progress = menu_jump_progress(menu_from, (x, y), max(0.0, at_elapsed))
            return (
                start_x + (x - start_x) * progress,
                start_y + (y - start_y) * progress,
            )

        progress = menu_jump_progress(menu_from, (x, y), elapsed)
        flying = progress < 1.0
        pivot = pivot_at(elapsed)
        start_heading = theta + pi

    # 保留未取模的转角，采样跨过零度时仍可比较转动方向。
    launch_turn, launch_at = launch
    speed = REVOLUTION / ORBIT_PERIOD
    if idle:
        heading = title_heading(launch_at) - speed * (now - launch_at)
    elif start_heading is not None:
        heading = start_heading - speed * elapsed
    else:
        heading = orbit_heading(direction, 0.0) - speed * elapsed
    launch_elapsed = now - launch_at
    duration = ORBIT_PERIOD * 0.25

    def position_before(age):
        """
        回溯菜单球位的转角和展开半径。
        """
        radius = opening_radius(launch_elapsed - age, duration) if turn == launch_turn else 1.0
        past_heading = heading + speed * age
        if pivot_at is not None and age > 0.0:
            past_x, past_y = pivot_at(elapsed - age)
            dx = past_x - pivot[0] + cos(past_heading) * radius
            dy = past_y - pivot[1] + sin(past_heading) * radius
            return atan2(dy, dx), hypot(dx, dy)
        return past_heading, radius

    if landing:
        (land_x, land_y, land_direction, land_turn), land_elapsed, at = landing
        land_heading = orbit_heading(land_direction, 0.0) - speed * land_elapsed
        motion.smoke.seed(
            land_turn, at, (land_x, land_y), 1 - land_turn % 2, land_heading, opening_radius(land_elapsed, duration),
        )

    _, radius = position_before(0.0)
    extent, (smoke, clock, link) = motion.sample(
        turn, now, pivot, color, radius, 1, position_before, arc=not flying,
    )
    screen = pack_screen_word(mode, motion.dash_phase, color, heading % REVOLUTION / REVOLUTION, clock, link)
    if idle:
        return ((screen, smoke[0], extent, smoke[1]), (0.0, 0.0, smoke[2], smoke[3])), ()

    pivot_trail = (1.0, 1.0, 1.0, 1.0)
    if pivot_at is not None:
        def pivot_before(age):
            """
            回溯支点球在直线飞行中的相对位置，复用同一拖尾编码格式。
            """
            past_x, past_y = pivot_at(elapsed - age)
            dx, dy = past_x - pivot[0], past_y - pivot[1]
            return atan2(dy, dx), hypot(dx, dy)

        if not motion.pivot_smoke.last_frame and motion.smoke.last_frame:
            motion.pivot_smoke.clock_start = motion.smoke.clock_start
            motion.pivot_smoke.step_start = now
            motion.pivot_smoke.last_frame = (turn, motion.smoke.last_frame[1], now)
        pivot_trail = motion.pivot_smoke.frame(
            turn, now, pivot, color, pivot_before if flying else None, arc=False,
        )[0]
    elif motion.pivot_smoke.last_frame:
        motion.pivot_smoke.clear()

    offset, reveal, resume_world = map_view
    frame = (
        (screen, smoke[0], reveal, smoke[1]),
        (offset[0], smoke[2], smoke[3], extent),
        (pivot[0], pivot[1], offset[1], float(resume_world)),
        pivot_trail,
    )
    return frame, _map_balls(pivot, offset, heading, extent, color)


def _board_frame(
    mode, board, focus, tile_size, camera, tempo_frame, dash_phase, fail_age, clear_orbit, interrupted=False,
):
    """
    编码棋盘小球并投影可作为双球引路端点的球位。
    """
    orbit = board.orbit + tuple(round(value * tile_size - axis, 4) for value, axis in zip(focus, board.track[:2]))
    camera_word = pack_camera_word(*camera)
    tempo = float(tempo_frame)
    if mode == ScreenMode.PLAY:
        smoke, clock, link = board.trail
        screen = pack_screen_word(mode, dash_phase, board.color, smoke_clock=clock, smoke_link=link)
        balls = _board_balls(orbit, tile_size, board.color, *camera) if interrupted else ()
        return (
            (screen, smoke[0], camera_word, smoke[1]),
            (tempo, smoke[3], board.wrong, smoke[2]),
            board.track,
            orbit,
        ), balls

    ready = mode == ScreenMode.READY
    failed = mode == ScreenMode.FAIL
    color = board.color
    collapsed = ready or (failed and fail_age >= FAIL_COLLISION_TIME)
    pose = (0.0, 0.0) + orbit[2:] if collapsed else orbit
    balls = _board_balls(pose, tile_size, color, *camera)
    if failed:
        smoke, clock, link = board.trail
        # 向下量化失败时钟，爆炸只能在球位真正到达支点之后触发。
        phase_code = min(WORD_BASE - 1, int(fail_age * (WORD_BASE - 1) / FAIL_ANIMATION_DURATION))
        phase = phase_code / float(WORD_BASE - 1)
        screen = pack_screen_word(mode, dash_phase, color, phase, clock, link)
        history = (0.0,) * 4 if collapsed else smoke
        return (
            (screen, history[0], camera_word, history[1]),
            (tempo, 0.0) + history[2:],
            board.track,
            orbit,
        ), balls
    if ready:
        screen = pack_screen_word(mode, dash_phase, color)
    else:
        screen = _pack_circular_planets(mode, dash_phase, color, *clear_orbit)
    return (
        (screen, 0.0, camera_word, 0.0),
        (tempo, 0.0, min(0.0, board.wrong), 0.0),
        board.track,
        pose,
    ), balls


def _flight_frame(
    visible, origin, target, portal, map_offset, map_color, landing, progress, duration, tail_age, board_tail=False,
):
    """
    用两页的红蓝球位生成双球引路路径，落位后继续传递尚未消散的历史。
    """
    (sx, sy), radius, angle = _pair_pose(origin)
    sweep = REVOLUTION * 0.85
    if landing:
        # 落点取转场结束时刻的公转相位和镜头，飞行历史使用同一条轨迹。
        menu, elapsed, _ = landing
        map_offset = menu_camera_offset(menu, elapsed)
        heading = orbit_heading(menu[2], 0.0) - REVOLUTION / ORBIT_PERIOD * elapsed
        target = _map_balls(menu[:2], map_offset, heading, opening_radius(elapsed, ORBIT_PERIOD * 0.25), map_color)
        arrival_angle = -heading + (0.0 if map_color else pi)
        if radius < 0.001:
            angle = arrival_angle - sweep
        else:
            sweep = (arrival_angle - angle) % REVOLUTION
            if sweep < REVOLUTION * 0.35:
                sweep += REVOLUTION
    (ex, ey), target_radius, _ = _pair_pose(target)
    middle = ((sx + ex) * 0.5, (sy + ey) * 0.5)
    guide_point = _map_point(portal, map_offset) if portal else middle
    height = min(0.26, 0.12 + 0.17 * hypot((ex - sx) * _SCREEN_ASPECT, ey - sy))
    guide = (0.64 * guide_point[0] + 0.36 * middle[0], 0.64 * guide_point[1] + 0.36 * middle[1] - height)
    map_orbit_time = duration / ORBIT_PERIOD if portal else 0.0
    orbit = (
        int(round(angle / REVOLUTION * WORD_BASE)) % WORD_BASE,
        int(round(sweep / REVOLUTION * _FLIGHT_COORD_SCALE)),
        int(round(map_orbit_time * _FLIGHT_TIME_SCALE)),
    )

    path = (
        orbit, _flight_point_fields((sx, sy), radius), _flight_point_fields((ex, ey), target_radius),
        _flight_point_fields(guide),
    )
    flags = int(bool(portal) and not landing) + 2 * map_color
    if tail_age is not None:
        flags += _FLIGHT_LANDED_FLAG
        progress = tail_age / SMOKE_LIFETIME
    timing = (
        int(round(progress * (WORD_BASE - 1))), int(round(duration * _FLIGHT_TIME_SCALE)), flags,
    )
    if board_tail:
        return pack_board_flight_tail(visible, path, timing)
    # (-1, 0) 是转场专用区间，避开原有拖尾用负号编码的高精度采样字。
    clock = -0.5 * pack_render_word(timing)
    path = tuple(pack_render_word(fields) for fields in path)
    session, scene = visible[:2]
    if tail_age is not None and landing:
        # 地图已展开，用展开字标记余尾，第四组保留飞行路径，原公转和拖尾数据照常提交。
        return ((session[0], session[1], clock, session[3]),) + visible[1:3] + (path,)
    return ((session[0], clock, session[2], path[0]), (scene[0],) + path[1:]) + visible[2:]


def draw_planets(mode=None, flight_frame=None, **scene):
    """
    接收页面的运动与镜头数据，或双球引路的背景帧和路径数据。
    返回渲染帧与供转场使用的红蓝球屏面坐标。
    """
    if flight_frame:
        return _flight_frame(flight_frame, **scene), ()
    if mode in (ScreenMode.IDLE, ScreenMode.SELECT):
        return _menu_frame(mode, **scene)
    if mode == ScreenMode.CALIBRATION and scene['heading'] is not None:
        age = SMOKE_LIFETIME + scene['now'] % SMOKE_LIFETIME
        screen = _pack_circular_planets(mode, 0.0, 0, -PI / BEAT, age)
        return ((screen, 0.0, 1.0, scene['heading']),), ()
    if mode == ScreenMode.SONGS:
        # 选曲页的封面中心作为双球起点，球体在转场开始后出现。
        x, y = _SONG_COVER_CENTER
        half_spacing = _GRID_SCALE[0] * 0.5
        return (
            (pack_screen_word(mode), 0.0, 0.0, 0.0),
            (0.0, 0.0, 0.0, 0.0),
        ), ((x - half_spacing, y), (x + half_spacing, y))
    if mode == ScreenMode.CALIBRATION:
        return ((pack_screen_word(mode), 0.0, 0.0, 0.0),), ()
    return _board_frame(mode, **scene)
