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
from .background import BackgroundLayer
from .board import (
    BoardLayer,
    ORBIT_DASHES_PER_SECOND,
    SMOKE_ARC_LIMIT,
    SMOKE_LIFETIME,
    TEMPO_ICON_FPS,
    TEMPO_ICON_LOOP_FRAMES,
)
from .ui import overlay_frame


# 原版主场景的 150 BPM 以 0.8 倍速播放，每两个有效拍转一圈。
TITLE_ORBIT_PERIOD = 120.0 / (150.0 * 0.8)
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
        self.feedback_at = now
        self.local = ()

    def apply(self, state, chart, start, origin, now):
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
        self.state = state
        self.start = start
        self.origin = origin

    def frame(self, now, active, reload_status):
        """
        将谱面位置与 UI 状态编码为现有的四组 uniform。
        """
        state = self.state
        mode = state['mode']
        progress_notice = 2.0 * reload_status
        if mode == ScreenMode.IDLE:
            orbit_phase = (now % TITLE_ORBIT_PERIOD) / TITLE_ORBIT_PERIOD
            dash_phase = (-now * ORBIT_DASHES_PER_SECOND) % 1.0
            trail_span = -min(SMOKE_ARC_LIMIT, SMOKE_LIFETIME * 2.0 * math.pi / TITLE_ORBIT_PERIOD)
            return ((2.0 + dash_phase * 0.5, float(mode) + trail_span * 0.125, progress_notice, orbit_phase),)
        if mode == ScreenMode.SELECT:
            return ((2.0, float(mode), progress_notice, 0.0),)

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
