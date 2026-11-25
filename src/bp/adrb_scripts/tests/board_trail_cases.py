# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


import math

from ..common.constant import BeatGrade
from ..lib.chart import Chart
from ..modules.arcade.rhythm import RhythmRun
from ..modules.renderer.board import BoardChart, BoardLayer
from ..modules.renderer.planets import SMOKE_LIFETIME


def run_board_trail_cases():
    """
    开发期自检：验证两个公转方向在早按、准时和晚按换位时留下的拖尾。
    """
    start = 100.0
    frame_time = 0.005
    revolution = 2.0 * math.pi
    cases = (
        (120, -0.06, BeatGrade.PERFECT_MINUS),
        (120, 0.0, BeatGrade.X_PERFECT),
        (120, 0.14, BeatGrade.VERY_LATE),
        (900, 0.064, BeatGrade.VERY_LATE),
    )
    for clockwise in (1, -1):
        for bpm, delay, grade in cases:
            chart = Chart(__name__, {
                'angle_data': (0, 0, 0),
                'settings': {'bpm': bpm, 'countdown_ticks': 0, 'song_filename': "board_trail_cases.ogg"},
                'actions': ({'floor': 0, 'event_type': "Twirl"},) if clockwise == -1 else (),
            })
            board = BoardLayer(BoardChart(chart))
            run = RhythmRun(chart, chart.first_step)
            arc = chart.arcs[run.step]
            target = arc.target - run.origin
            before = target + delay - frame_time
            seed = target - min(0.17, arc.beat * 0.4)
            board.frame(start + seed, run.step, run.first_step, seed, run.origin, start, True, ())
            _, _, _, span, _, _, _, _ = board.frame(
                start + before, run.step, run.first_step, before, run.origin, start, True, (),
            )
            assert span * clockwise < 0.0

            # 以最后一帧的拖尾尾端为基准，只截去越过落点的一段。
            elapsed = target + delay
            assert run.update(elapsed, True) == grade, (clockwise, bpm, delay)
            _, _, color, new_span, old_heading, old_span, old_age, _ = board.frame(
                start + elapsed, run.step, run.first_step, elapsed, run.origin, start, True, (),
            )
            assert color == 1 and new_span == 0.0
            assert abs(old_age - frame_time / SMOKE_LIFETIME) < 1e-9
            live_heading = math.radians(arc.phase(before + run.origin)[0])
            head = math.radians(arc.exit_angle) if delay > 0.0 else live_heading
            assert abs((old_heading - head + math.pi) % revolution - math.pi) < 1e-9, (clockwise, bpm, delay)
            if bpm == 900:
                assert old_span == 0.0
            else:
                assert old_span * clockwise < 0.0
                assert abs((old_heading - old_span - live_heading + span + math.pi) % revolution - math.pi) < 1e-9

    return {'ok': True, 'cases': 2 * len(cases)}
