# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


import math

from ...common.constant import ScreenMode
from ...common.worlds import SONG_LABEL_INDEX, SONG_LABEL_ROWS, WORLD_CHARTS
from ..arcade.config import SONG_PAGE_SIZE
from ..arcade.menu import DIRECTIONS, INTRO_DURATION, ORBIT_PERIOD, orbit_heading, title_heading
from .background import BackgroundLayer
from .board import (
    BoardLayer,
    TEMPO_ICON_FPS,
    TEMPO_ICON_LOOP_FRAMES,
    WORD_BASE,
    pack_opening_trail,
    pack_render_word,
)
from .map_layout import MAP_HEIGHT, MAP_WIDTH, map_uniforms
from .planets import PlanetMotion, REVOLUTION, SMOKE_ARC_LIMIT, opening_radius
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
        self.menu_planets = PlanetMotion()
        self.menu_launch = (state['menu'][3], now if state['mode'] == ScreenMode.IDLE else self.menu_at)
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
        mode = state['mode']
        previous_mode = self.state['mode']
        if mode != ScreenMode.PLAY:
            if self.board:
                self.board.planets.smoke.clear()
            self.local = ()
        if mode != previous_mode and (previous_mode, mode) != (ScreenMode.IDLE, ScreenMode.SELECT):
            self.menu_planets.clear()
            if mode == ScreenMode.SELECT:
                self.menu_launch = (state['menu'][3], screen['menu_at'])
        self.state = state
        self.start = screen['start']
        self.origin = screen['origin']
        self.menu_at = screen['menu_at']

    def hide(self):
        """
        清除不可见屏幕的拖尾历史并重置关卡镜头。
        """
        self.menu_planets.clear()
        if self.board:
            self.board.focus = ()
            self.board.planets.clear()

    def frame(self, now, active, reload_status, input_offset_ms, calibration):
        """
        将谱面位置与 UI 状态编码为现有的四组 uniform。
        """
        state = self.state
        mode = state['mode']
        progress_notice = 2.0 * reload_status
        if mode == ScreenMode.CALIBRATION:
            return calibration_frame(progress_notice, active, input_offset_ms, calibration)
        if mode <= ScreenMode.SELECT:
            return self._menu_frame(now, progress_notice)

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
        # 公转和判定使用同一个输入偏移，反馈时间仍以本局起点为基准。
        input_offset = input_offset_ms / 1000.0
        origin = self.origin - input_offset
        track, orbit, color, span, trail_head, old_span, old_age, wrong = self.board.frame(
            now, step, first_step, elapsed, origin, self.start, playing and not finished, wrong_input,
        )
        chart = self.board.chart
        opening = chart.arcs[first_step] if step == first_step and chart.count_in else None
        arc = chart.arcs[step] if step < chart.length else None
        ui_grade, feedback = overlay_frame(
            mode, elapsed + origin, opening, chart.count_in, arc, now, grade, feedback_at, state['x_score'],
        )
        tempo_frame = int(max(0.0, elapsed - input_offset) * TEMPO_ICON_FPS) % TEMPO_ICON_LOOP_FRAMES
        return (
            (
                2.0 + self.board.planets.dash_phase * 0.5,
                float(mode) + span * 0.125,
                float(step) / self.board.chart.length + progress_notice,
                color + old_span * 0.125,
            ),
            (
                ui_grade + TEMPO_FRAME_STRIDE * tempo_frame, feedback, wrong or -old_age,
                trail_head if playing else float(state['checkpoint'] >= 0),
            ),
            track,
            orbit,
        )

    def _menu_frame(self, now, progress_notice):
        """
        组装标题与开始地图的公转效果、镜头和地砖窗口。
        """
        state = self.state
        mode = state['mode']
        x, y, direction, turn = state['menu']
        idle = mode == ScreenMode.IDLE
        elapsed = max(0.0, now - self.menu_at)
        heading = title_heading(now) if idle else orbit_heading(direction, elapsed)
        heading %= REVOLUTION
        color = turn % 2

        def heading_before(duration):
            """
            按开始地图的固定角速度回溯球位方向。
            """
            return heading + REVOLUTION * duration / ORBIT_PERIOD

        # 初次显示时从中心展开，标题进入地图的首步继续交接现有双球。
        launch_turn, launch_at = self.menu_launch
        radius = 1.0
        opening_trail = 0.0
        if turn == launch_turn:
            launch_elapsed = now - launch_at
            duration = ORBIT_PERIOD * 0.25
            radius = opening_radius(launch_elapsed, duration)
            opening_trail = pack_opening_trail(launch_elapsed, duration, heading_before)
        extent = self.menu_planets.extent(color, now, radius, 1)
        span, old_heading, old_span, old_age = self.menu_planets.smoke.frame(
            turn, now, heading, 1, ORBIT_PERIOD * 0.5, heading_before,
            radius, landing_heading=None if idle else direction * math.pi * 0.5,
        )
        dash_word = 2.0 + self.menu_planets.dash_phase * 0.5
        mode_word = float(mode) + span * 0.125
        if idle:
            return (dash_word, mode_word, progress_notice + extent, heading), (0.0, 0.0, 0.0, opening_trail)
        reveal = min(1.0, elapsed / INTRO_DURATION) if state['menu_intro'] else 1.0
        session = (dash_word, mode_word, progress_notice + reveal, heading)

        # 镜头横坐标保留四位小数，让窗口与着色器在同一列切换。
        travel = min(1.0, elapsed / 0.18)
        easing = travel * travel * (3.0 - 2.0 * travel)
        horizontal = x - (1.0 - easing) * DIRECTIONS[direction][0] if turn else x
        camera_x = round(horizontal - min(1.0, max(-3.0, horizontal)), 4)
        camera_y = y - min(2, max(-2, y))
        first_column = int(math.floor(camera_x)) - 5
        first_row = camera_y - MAP_HEIGHT // 2
        lower_rows, upper_rows = map_uniforms(first_column, first_row)

        # 展开拖尾与上一支点的拖尾共用一个浮点数，入段方向可定位旧支点。
        menu_cell = (y - first_row) * MAP_WIDTH + x - first_column
        menu = 8 * (menu_cell + MAP_HEIGHT * MAP_WIDTH * state['resume_world']) + 2 * direction + color
        precision = WORD_BASE - 1
        trail_word = opening_trail or pack_render_word((
            int(round(old_heading * precision / REVOLUTION)),
            int(round(-old_span * precision / SMOKE_ARC_LIMIT)),
            int(round(old_age * precision)),
        ))
        # 用四个单位隔开镜头行，为 0 至 2 的绕行距离留出空间。
        return session, (camera_x, trail_word, 4.0 * camera_y + extent, float(menu)), lower_rows, upper_rows
