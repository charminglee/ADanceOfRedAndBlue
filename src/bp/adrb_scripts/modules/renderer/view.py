# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


import math

from ...common.constant import ScreenMode
from ...common.config import COUNT_IN
from ..world.menu import (
    DIRECTIONS, FIRST_LANDING_DURATION, ORBIT_PERIOD, REVEAL_DURATION, orbit_heading, title_heading,
)
from ..world.worlds import WORLD_IDS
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
            intro = state['menu_intro']
            radius = 1.0
            departing = 0.0
            reveal = 1.0
            if intro and elapsed < FIRST_LANDING_DURATION:
                # 先沿标题页已有的轨道落脚，落地前保持九宫格和标题不动。
                progress = elapsed / FIRST_LANDING_DURATION
                target = direction * math.pi / 2.0
                delta = (target - intro[0] + math.pi) % (2.0 * math.pi) - math.pi
                heading = intro[0] + delta * progress
                radius += (76.0 / 71.0 - 1.0) * progress
                x, y, turn = 0, 0, 0
                reveal = 0.0
            else:
                switched_at = self.menu_at
                if intro:
                    switched_at += FIRST_LANDING_DURATION
                    elapsed -= FIRST_LANDING_DURATION
                    reveal = min(1.0, elapsed / REVEAL_DURATION)
                    trail_span = -min(-trail_span, elapsed * angular_speed)
                    radius += (76.0 / 71.0 - 1.0) * (1.0 - reveal)
                heading = orbit_heading(direction, elapsed)
                self.menu_orbit.switch(turn % 2, switched_at)
                departing = 1.0 - self.menu_orbit.radius(now)
            travel = min(1.0, elapsed / 0.18)
            easing = travel * travel * (3.0 - 2.0 * travel)
            camera_x = max(0.0, x - (1.0 - easing) * DIRECTIONS[direction][0] - 1.0) if turn else 0.0
            return (
                (2.0 + dash_phase * 0.5, float(mode) + trail_span * 0.125, progress_notice, heading),
                (float(x), float(y), float(turn % 2), float(state['resume_world'])),
                (camera_x, reveal, float(len(WORLD_IDS)), radius),
                (departing, 0.0, 0.0, 0.0),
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
