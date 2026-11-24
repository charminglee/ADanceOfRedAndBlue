# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


import math
from struct import pack, unpack

from ...common.constant import ScreenMode
from ...common.config import COUNT_IN
from ..arcade.menu import DIRECTIONS, INTRO_DURATION, MAP_TILES, ORBIT_PERIOD, orbit_heading, title_heading
from ...common.worlds import WORLD_IDS
from .background import BackgroundLayer
from .board import (
    BoardLayer,
    ORBIT_DASHES_PER_SECOND,
    OrbitHandoff,
    SMOKE_ARC_LIMIT,
    SMOKE_LIFETIME,
    TEMPO_ICON_FPS,
    TEMPO_ICON_LOOP_FRAMES,
)
from .ui import overlay_frame


TEMPO_FRAME_STRIDE = 16 * (COUNT_IN + 2)


# 每列用 7 位记录固定镜头能显示的 y=-3 到 y=3。
MAP_TILE_COLUMNS = {
    x: sum(1 << (y + 3) for y in range(-3, 4) if (x, y) in MAP_TILES)
    for x in {tile[0] for tile in MAP_TILES}
}


class ScreenView(object):
    """
    组装三层画面，集中处理屏幕着色器的参数编码。
    """
    def __init__(self, state, screen, chart, now):
        self.background = BackgroundLayer(state['anchor'], screen['center'], state['dimension'], screen['yaw'])
        self.board = BoardLayer(chart)
        self.state = state
        self.start = screen['start']
        self.origin = screen['origin']
        self.menu_at = screen['menu_at']
        self.menu_orbit = OrbitHandoff(0 if state['menu_intro'] else state['menu'][3] % 2)
        self.feedback_at = now
        self.local = ()

    def apply(self, state, chart, screen, now):
        """
        对局切换时重置局内动画，记录同步到的反馈时刻。
        """
        if state['run'] != self.state['run'] or chart != self.board.chart:
            self.board = BoardLayer(chart)
            self.local = ()
        if state['grade']:
            self.feedback_at = now
        if state['mode'] != ScreenMode.PLAY:
            self.board.smoke = ()
            self.board.departing_smoke = ()
            self.local = ()
        if state['mode'] == ScreenMode.SELECT and self.state['mode'] != ScreenMode.SELECT:
            self.menu_orbit = OrbitHandoff(0 if state['menu_intro'] else state['menu'][3] % 2)
        self.state = state
        self.start = screen['start']
        self.origin = screen['origin']
        self.menu_at = screen['menu_at']

    def frame(self, now, active, reload_status):
        """
        将谱面位置与 UI 状态编码为现有的四组 uniform。
        """
        state = self.state
        mode = state['mode']
        progress_notice = 2.0 * reload_status
        dash_phase = (-now * ORBIT_DASHES_PER_SECOND) % 1.0
        if mode <= ScreenMode.SELECT:
            angular_speed = 2.0 * math.pi / ORBIT_PERIOD
            trail_span = -min(SMOKE_ARC_LIMIT, SMOKE_LIFETIME * angular_speed)
        if mode == ScreenMode.IDLE:
            return ((2.0 + dash_phase * 0.5, float(mode) + trail_span * 0.125, progress_notice, title_heading(now)),)
        if mode == ScreenMode.SELECT:
            x, y, direction, turn = state['menu']
            elapsed = max(0.0, now - self.menu_at)
            reveal = min(1.0, elapsed / INTRO_DURATION) if state['menu_intro'] else 1.0
            heading = orbit_heading(direction, elapsed)
            self.menu_orbit.switch(turn % 2, self.menu_at)
            departing = 1.0 - self.menu_orbit.radius(now)
            travel = min(1.0, elapsed / 0.18)
            easing = travel * travel * (3.0 - 2.0 * travel)
            camera_x = max(0.0, x - (1.0 - easing) * DIRECTIONS[direction][0] - 1.0) if turn else 0.0
            # 以着色器收到的单精度坐标计算窗口，避免在整数边界取到不同列。
            camera_x = unpack("f", pack("f", camera_x))[0]
            # 覆盖镜头可见的 12 列，每 3 列打包到一个着色器参数。
            first_column = int(camera_x) - 5
            masks = tuple(
                float(sum(MAP_TILE_COLUMNS.get(x + offset, 0) << (7 * offset) for offset in range(3)))
                for x in range(first_column, first_column + 12, 3)
            )
            return (
                (2.0 + dash_phase * 0.5, float(mode) + trail_span * 0.125, progress_notice, heading),
                (float(x), float(y), float(turn % 2), float(state['resume_world'])),
                (camera_x, reveal, float(len(WORLD_IDS)), masks[0]),
                (departing,) + masks[1:],
            )

        step = state['step']
        grade = state['grade']
        wrong_input = state['wrong_input']
        feedback_at = self.feedback_at
        playing = mode == ScreenMode.PLAY
        elapsed = now - self.start if playing else state['elapsed']
        finished = False
        if playing and active and self.local:
            step, grade, wrong_input, last_feedback_at, finished = self.local
            feedback_at = self.start + last_feedback_at
            if finished:
                elapsed = last_feedback_at

        first_step = state['first_step']
        track, orbit, color, span, old_heading, old_span, old_age = self.board.frame(
            now, step, first_step, elapsed, self.origin, self.start, playing and not finished, wrong_input,
        )
        opening_beat = self.board.chart.arcs[first_step].beat
        ui_grade, feedback = overlay_frame(mode, elapsed, opening_beat, now, grade, feedback_at, state['x_score'])
        tempo_frame = int(max(0.0, elapsed) * TEMPO_ICON_FPS) % TEMPO_ICON_LOOP_FRAMES
        return (
            (
                2.0 + self.board.orbit_dash_phase * 0.5,
                float(mode) + span * 0.125,
                float(step) / self.board.chart.length + progress_notice,
                color + old_span * 0.125,
            ),
            (
                ui_grade + TEMPO_FRAME_STRIDE * tempo_frame, feedback, -old_age,
                old_heading if playing else float(bool(state['checkpoint'])),
            ),
            track,
            orbit,
        )
