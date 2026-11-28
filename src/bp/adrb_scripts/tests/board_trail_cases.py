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
from ..modules.renderer.board.board import BoardChart, BoardLayer
from ..modules.renderer.packing import MANTISSA_SIZE
from ..modules.renderer.board.planets import (
    SMOKE_COORD_BASE,
    SMOKE_COORD_SCALE,
    SMOKE_LAUNCH_SCALE,
    SMOKE_LIFETIME,
    SMOKE_PERIOD,
    SMOKE_SAMPLE_BASE,
)


def unpack_word(word):
    fraction, exponent = math.frexp(abs(word))
    return int((fraction * 2.0 - 1.0) * MANTISSA_SIZE) + (exponent - 1) * MANTISSA_SIZE


def unpack_smoke(words):
    points = []
    for word in words:
        scale = float(SMOKE_LAUNCH_SCALE if word < 0.0 else SMOKE_COORD_SCALE)
        number = unpack_word(word)
        for code in (number % SMOKE_SAMPLE_BASE, number // SMOKE_SAMPLE_BASE):
            if not code:
                continue
            x, rest = code % SMOKE_COORD_BASE, code // SMOKE_COORD_BASE
            y, flags = rest % SMOKE_COORD_BASE, rest // SMOKE_COORD_BASE
            half = SMOKE_COORD_BASE // 2
            points.append((
                (x - half) / scale,
                (y - half) / scale,
                flags % 2,
                flags // 2,
            ))
    return points


def run_board_trail_cases():
    """
    开发期自检：验证早、准、晚按换位、连续落砖和静止后的粒子寿命。
    """
    start = 100.0
    frame_time = 0.005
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
            elapsed = arc.target - run.origin + delay
            before = elapsed - frame_time
            seed = before - 3.5 * SMOKE_PERIOD
            board.frame(start + seed, run.step, run.first_step, seed, run.origin, start, True, ())
            frame = board.frame(
                start + before, run.step, run.first_step, before, run.origin, start, True, (),
            )
            points = unpack_smoke(frame.trail[0])
            assert frame.color == 0 and points and all(point[2] == 1 for point in points)
            history = sorted(sample for sample in board.planets.smoke.samples if sample)
            if delay > 0.0:
                # 最晚出生的蓝色粒子已超出落点，吸附时仍保留在原位置。
                x, y = points[-1][:2]
                heading = math.atan2(y, x)
                excess = (math.radians(arc.exit_angle) - heading) * clockwise
                assert 0.0 < excess % (2.0 * math.pi) < math.pi

            assert run.update(elapsed, True) == grade, (clockwise, bpm, delay)
            frame = board.frame(
                start + elapsed, run.step, run.first_step, elapsed, run.origin, start, True, (),
            )
            assert frame.color == 1 and frame.trail[2] == 0
            scale = float(SMOKE_COORD_SCALE)
            tile_size = board.chart.layout.tile_size
            assert unpack_smoke(frame.trail[0]) == [
                (round((x / tile_size - 1.0) * scale) / scale, round(y / tile_size * scale) / scale, c, link)
                for _, _, _, _, x, y, c, link in history
            ]

    chart = Chart(__name__, {
        'angle_data': (0,) * 8,
        'settings': {'bpm': 600, 'countdown_ticks': 0, 'song_filename': "board_trail_cases.ogg"},
        'actions': ({'floor': 3, 'event_type': "Pause", 'duration': 6},),
    })
    board = BoardLayer(BoardChart(chart))
    run = RhythmRun(chart, chart.first_step)
    for _ in range(3):
        target = chart.arcs[run.step].target - run.origin
        for frame in range(6, 0, -1):
            at = target - frame * 0.015
            board.frame(start + at, run.step, run.first_step, at, run.origin, start, True, ())
        assert run.update(target, True) == BeatGrade.X_PERFECT
        trail = board.frame(start + target, run.step, run.first_step, target, run.origin, start, True, ()).trail

    # 快速落三砖后仍可看到更早支点的粒子。当前砖停顿时让它们按出生顺序消散。
    points = unpack_smoke(trail[0])
    assert set(point[2] for point in points) == {0, 1}
    assert any(x < -2.0 for x, _, _, _ in points)
    at = target + SMOKE_PERIOD * 2
    trail = board.frame(start + at, run.step, run.first_step, at, run.origin, start, True, ()).trail
    assert len(unpack_smoke(trail[0])) <= len(points)
    at = target + SMOKE_LIFETIME + SMOKE_PERIOD
    trail = board.frame(start + at, run.step, run.first_step, at, run.origin, start, True, ()).trail
    assert trail[0] == (1.0,) * 4 and trail[2] == 0

    return {'ok': True, 'cases': 2 * len(cases) + 1}
