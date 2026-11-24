# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


import math
from struct import pack, unpack

from ...common.constant import ScreenMode
from ...common.worlds import SONG_LABEL_INDEX, SONG_LABEL_ROWS, WORLD_CHARTS
from ..arcade.config import SONG_PAGE_SIZE
from ..arcade.menu import DIRECTIONS, INTRO_DURATION, ORBIT_PERIOD, orbit_heading, title_heading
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
from .map_layout import MAP_HEIGHT, MAP_WIDTH, map_uniforms
from .ui import calibration_frame, overlay_frame


TEMPO_FRAME_STRIDE = 96


class ScreenView(object):
    """
    组装三层画面，集中处理屏幕着色器的参数编码。
    """
    def __init__(self, state, screen, chart, now):
        self.background = BackgroundLayer(state['anchor'], screen['center'], state['dimension'], screen['yaw'])
        self.board = BoardLayer(chart) if chart else None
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
        previous_chart = self.board.chart if self.board else None
        if state['run'] != self.state['run'] or chart != previous_chart:
            self.board = BoardLayer(chart) if chart else None
            self.local = ()
        if state['grade']:
            self.feedback_at = now
        if state['mode'] != ScreenMode.PLAY:
            if self.board:
                self.board.smoke = ()
                self.board.departing_smoke = ()
            self.local = ()
        if state['mode'] == ScreenMode.SELECT and self.state['mode'] != ScreenMode.SELECT:
            self.menu_orbit = OrbitHandoff(0 if state['menu_intro'] else state['menu'][3] % 2)
        self.state = state
        self.start = screen['start']
        self.origin = screen['origin']
        self.menu_at = screen['menu_at']

    def frame(self, now, active, reload_status, offsets, calibration):
        """
        将谱面位置与 UI 状态编码为现有的四组 uniform。
        """
        state = self.state
        mode = state['mode']
        progress_notice = 2.0 * reload_status
        if mode == ScreenMode.CALIBRATION:
            return calibration_frame(progress_notice, active, offsets, calibration)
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
            horizontal = x - (1.0 - easing) * DIRECTIONS[direction][0] if turn else x
            camera_x = horizontal - min(1.0, max(-3.0, horizontal))
            camera_y = y - min(2, max(-2, y))
            # 按着色器实际收到的镜头坐标选取窗口。
            camera_x = unpack("f", pack("f", camera_x))[0]
            first_column = int(math.floor(camera_x)) - 5
            first_row = camera_y - MAP_HEIGHT // 2
            lower_rows, upper_rows = map_uniforms(first_column, first_row)
            # 编码当前格、换色状态及继续游玩的世界序号。
            menu_cell = (y - first_row) * MAP_WIDTH + x - first_column
            menu = 2 * (menu_cell + MAP_HEIGHT * MAP_WIDTH * state['resume_world']) + turn % 2
            return (
                (2.0 + dash_phase * 0.5, float(mode) + trail_span * 0.125, progress_notice, heading),
                (camera_x, reveal, 2.0 * camera_y + departing, float(menu)),
                lower_rows,
                upper_rows,
            )

        if mode == ScreenMode.SONGS:
            songs = WORLD_CHARTS[state['world']]
            page = state['song_page']
            first = page * SONG_PAGE_SIZE
            labels = tuple(
                (SONG_LABEL_INDEX[name] + 0.5) / SONG_LABEL_ROWS
                for name, _ in songs[first:first + SONG_PAGE_SIZE]
            )
            return (
                (2.0, float(mode), progress_notice, 0.0),
                (1.0 / SONG_LABEL_ROWS, float(page > 0), float(first + SONG_PAGE_SIZE < len(songs)),
                 float(state['song_error'])),
                labels + (0.0,) * (SONG_PAGE_SIZE - len(labels)),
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
        input_offset, visual_offset = (offset / 1000.0 for offset in offsets)
        track, orbit, color, span, old_heading, old_span, old_age, wrong = self.board.frame(
            now, step, first_step, elapsed, self.origin - visual_offset, self.start, playing and not finished,
            wrong_input,
        )
        chart = self.board.chart
        opening = chart.arcs[first_step] if step == first_step and chart.count_in else None
        arc = chart.arcs[step] if step < chart.length else None
        ui_grade, feedback = overlay_frame(
            mode, elapsed + self.origin - input_offset, opening, chart.count_in, arc, now, grade, feedback_at,
            state['x_score'],
        )
        tempo_frame = int(max(0.0, elapsed - visual_offset) * TEMPO_ICON_FPS) % TEMPO_ICON_LOOP_FRAMES
        return (
            (
                2.0 + self.board.orbit_dash_phase * 0.5,
                float(mode) + span * 0.125,
                float(step) / self.board.chart.length + progress_notice,
                color + old_span * 0.125,
            ),
            (
                ui_grade + TEMPO_FRAME_STRIDE * tempo_frame, feedback, wrong or -old_age,
                old_heading if playing else float(state['checkpoint'] >= 0),
            ),
            track,
            orbit,
        )
