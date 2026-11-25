# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


import math

from ..common.constant import BeatGrade, ScreenMode
from ..lib.chart import Chart, START_LEAD
from ..modules.arcade.menu import DIRECTIONS, MENU_SPAWN
from ..modules.arcade.rhythm import RhythmRun
from ..modules.renderer.board import BoardChart, BoardLayer, MANTISSA_SIZE, SMOKE_ARC_LIMIT, SMOKE_LIFETIME, WORD_BASE
from ..modules.renderer.view import ScreenView


def run_map_planet_cases():
    """
    开发期自检：验证从标题展开、连续移动及离开可见范围时的双球换位。
    """
    started_at = 100.0
    move_at = started_at + 0.25
    revolution = 2.0 * math.pi
    precision = WORD_BASE - 1
    idle = {
        'anchor': (0, 0, 0), 'dimension': 0, 'menu': MENU_SPAWN, 'mode': ScreenMode.IDLE,
        'menu_intro': False, 'resume_world': 0, 'run': 0, 'grade': 0,
    }
    clock = {'center': (0.0, 0.0, 0.0), 'yaw': 0, 'start': 0.0, 'origin': 0.0, 'menu_at': started_at}

    for direction, (dx, dy) in enumerate(DIRECTIONS):
        view = ScreenView(idle, clock, None, started_at)
        assert view.frame(started_at, True, 0, 0, ())[0][1] == ScreenMode.IDLE
        before, = view.frame(move_at - 0.01, True, 0, 0, ())
        assert before[1] < ScreenMode.IDLE

        # 首帧的当前拖尾从零生长，旧角度和弧长仍在原地消散。
        state = dict(idle, mode=ScreenMode.SELECT, menu=(dx, dy, direction, 1), menu_intro=True, resume_world=1)
        view.apply(state, None, dict(clock, menu_at=move_at), move_at)
        session, map_view, _, _ = view.frame(move_at, True, 2, 0, ())
        assert session[1] == ScreenMode.SELECT and session[2] == 4.0
        assert map_view[2] == 1.0 and int(map_view[3]) % 8 == 2 * direction + 1
        assert abs(math.cos(session[3]) + dx) < 1e-9 and abs(math.sin(session[3]) + dy) < 1e-9
        fraction, exponent = math.frexp(map_view[1])
        data = int((fraction * 2.0 - 1.0) * MANTISSA_SIZE) + (exponent - 1) * MANTISSA_SIZE
        assert data % WORD_BASE == int(round(before[3] * precision / revolution))
        assert data // WORD_BASE % WORD_BASE == int(round((1.0 - before[1]) * 8.0 * precision / SMOKE_ARC_LIMIT))
        assert data // (WORD_BASE ** 2) == int(round(0.01 * precision / SMOKE_LIFETIME))

        # 在同速的关卡上换位，比较新拖尾、公转方向与两只虚线环的半径。
        chart = Chart(__name__, {
            'angle_data': (direction * 90, direction * 90),
            'settings': {'bpm': 120, 'countdown_ticks': 0, 'song_filename': "map_planet_cases.ogg"},
        })
        board = BoardLayer(BoardChart(chart))
        board.frame(move_at - 0.01, 0, 0, -0.01, 0.0, move_at, True, ())
        board.frame(move_at, 1, 0, 0.0, 0.0, move_at, True, ())
        _, orbit, color, span, _, _, _, _ = board.frame(move_at + 0.05, 1, 0, 0.05, 0.0, move_at, True, ())
        session, map_view, _, _ = view.frame(move_at + 0.05, True, 0, 0, ())
        assert color == 1 and abs((session[1] - 2.0) * 8.0 - span) < 1e-9
        assert abs(math.hypot(*orbit[:2]) - 1.0 - map_view[2]) < 1e-4
        assert abs((session[3] - math.atan2(orbit[1], orbit[0]) + math.pi) % revolution - math.pi) < 1e-4

        # 第二次移动同样保留原拖尾并交换球色，隐去屏幕后清空历史。
        ready_at = move_at + 0.5
        session, map_view, _, _ = view.frame(ready_at, True, 2, 0, ())
        assert session[1] < ScreenMode.SELECT and session[2] == 5.0
        assert map_view[1] == 1.0 and map_view[2] == 0.0
        back = (direction + 2) % 4
        state = dict(state, menu=(0, 0, back, 2), menu_intro=False)
        view.apply(state, None, dict(clock, menu_at=ready_at), ready_at)
        session, map_view, _, _ = view.frame(ready_at, True, 0, 0, ())
        assert session[1] == ScreenMode.SELECT and map_view[1] > 1.0
        assert map_view[2] == 1.0 and int(map_view[3]) % 8 == 2 * back
        view.hide()
        session, map_view, _, _ = view.frame(ready_at + 0.02, True, 0, 0, ())
        assert session[1] == ScreenMode.SELECT and map_view[1:3] == (1.0, 0.0)

    return {'ok': True, 'directions': len(DIRECTIONS), 'handoffs': 2 * len(DIRECTIONS)}


def run_planet_opening_cases():
    """
    开发期自检：验证起转半径、拖尾出现时机和首个落点。
    """
    cases = 0
    for count_in in (0, 1, 4):
        chart = Chart(__name__, {
            'angle_data': (0, 0, 0),
            'settings': {'bpm': 120, 'countdown_ticks': count_in, 'song_filename': "map_planet_cases.ogg"},
            'actions': ({'floor': 1, 'event_type': "Checkpoint"},),
        })
        cached = BoardChart(chart)
        for first_step in (chart.first_step, 1):
            board = BoardLayer(cached)
            start = 100.0
            arc = chart.arcs[first_step]
            origin = chart.song_origin(first_step)
            launch = -START_LEAD if count_in == 0 and first_step == chart.first_step else 0.0

            for delta, expected_radius in ((-0.01, 0.0), (0.0, 0.0), (0.125, 0.5), (0.251, 1.0)):
                elapsed = launch + delta
                _, orbit, color, span, _, _, _, _ = board.frame(
                    start + elapsed, first_step, first_step, elapsed, origin, start, True, (),
                )
                assert abs(math.hypot(*orbit[:2]) - expected_radius) < 1e-4
                assert color == first_step % 2 and span == 0.0

            elapsed = launch + 0.28
            _, _, _, span, _, _, _, _ = board.frame(
                start + elapsed, first_step, first_step, elapsed, origin, start, True, (),
            )
            assert span < 0.0
            elapsed = arc.target - origin
            _, orbit, _, _, _, _, _, _ = board.frame(
                start + elapsed, first_step, first_step, elapsed, origin, start, True, (),
            )
            assert orbit[:2] == (1.0, 0.0)
            assert RhythmRun(chart, first_step).update(elapsed, True) == BeatGrade.X_PERFECT
            cases += 1

    return {'ok': True, 'cases': cases}
