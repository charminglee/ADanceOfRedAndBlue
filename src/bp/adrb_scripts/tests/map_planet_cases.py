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
from ..modules.arcade.menu import (
    CALIBRATION_TILE, CONTINUE_TILE, DIRECTIONS, EXIT_TILE, MAP_TILES, MENU_SPAWN, ORBIT_PERIOD, TITLE_HEADING,
    _parse_layout,
)
from ..modules.arcade.rhythm import RhythmRun
from ..modules.arcade.session import initial_run, start_run
from ..modules.renderer.board import BoardChart, BoardLayer
from ..modules.renderer.map_layout import MAP_HEIGHT, MAP_WIDTH, SPECIAL_BASE, map_uniforms
from ..modules.renderer.packing import DASH_PHASE_STEPS, WORD_BASE
from ..modules.renderer.planets import REVOLUTION, SMOKE_LAUNCH_SCALE
from ..modules.renderer.view import ScreenView, TEMPO_FRAME_STRIDE
from .board_trail_cases import unpack_smoke, unpack_word


def run_map_layout_cases():
    """
    开发期自检：验证退出格解析及其与其他功能格的编码。
    """
    assert EXIT_TILE == (0, -3) and EXIT_TILE in MAP_TILES
    tiles, _, resume, calibration, exit_tile = _parse_layout((">x#", " < "), ())
    assert resume == (-1, 0) and calibration == (1, 0) and exit_tile == (0, -1)
    assert exit_tile in tiles
    assert _parse_layout(("x",), ())[4] is None
    try:
        _parse_layout(("x<<",), ())
    except ValueError:
        pass
    else:
        raise AssertionError("duplicate exit tiles must be rejected")

    for first_column, first_row in ((-5, -4), (10, 10)):
        _, upper = map_uniforms(first_column, first_row)
        markers = int(upper[3])
        for tile, place in (
            (CONTINUE_TILE, 1), (CALIBRATION_TILE, SPECIAL_BASE), (EXIT_TILE, SPECIAL_BASE ** 2),
        ):
            x, y = tile[0] - first_column, tile[1] - first_row
            expected = y * MAP_WIDTH + x + 1 if 0 <= x < MAP_WIDTH and 0 <= y < MAP_HEIGHT else 0
            assert markers // place % SPECIAL_BASE == expected
    return {'ok': True}


def unpack_menu(frame):
    session, data = frame[:2]
    header = unpack_word(session[0])
    flags = header // (WORD_BASE ** 2)
    mode = flags % 8
    color = flags // 8 % 2
    angle = header // WORD_BASE % WORD_BASE * REVOLUTION / (WORD_BASE - 1)
    dash = header % DASH_PHASE_STEPS
    if mode == ScreenMode.IDLE:
        extent = session[2] % 2.0
        points = unpack_smoke((session[1], session[3], data[2], data[3]))
    else:
        state = unpack_word(data[3])
        extent = (state % WORD_BASE) / 511.0
        points = unpack_smoke((session[1], session[3], data[1], data[2]))
    return mode, color, angle, dash, extent, points


def run_map_planet_cases():
    """
    开发期自检：验证标题展开、落砖后的颜色和位置、后续移动与隐屏重置。
    """
    started_at = 100.0
    idle = {
        'anchor': (0, 0, 0), 'dimension': 0, 'menu': MENU_SPAWN, 'mode': ScreenMode.IDLE,
        'menu_intro': False, 'resume_world': 0, 'run': 0, 'grade': 0,
    }
    clock = {'center': (0.0, 0.0, 0.0), 'yaw': 0, 'start': 0.0, 'origin': 0.0, 'menu_at': started_at}

    for direction, (dx, dy) in enumerate(DIRECTIONS):
        landing_heading = direction * math.pi * 0.5
        landing_at = started_at + ORBIT_PERIOD * (1.0 + (TITLE_HEADING - landing_heading) % REVOLUTION / REVOLUTION)
        move_at = landing_at + 0.025
        view = ScreenView(idle, clock, None, started_at)
        centered = view.frame(started_at, True, 2, 0, ())
        half = view.frame(started_at + 0.125, True, 0, 0, ())
        assert centered[0][2] == 4.0
        assert unpack_menu(centered)[4:] == (0.0, [])
        half_extent, half_points = unpack_menu(half)[4:]
        assert half_extent == 0.5 and half_points
        assert all(math.hypot(x, y) <= 0.5 for x, y, _, _ in half_points)
        view.frame(started_at + 0.26, True, 0, 0, ())
        before = view.frame(move_at - 0.01, True, 0, 0, ())
        previous = unpack_menu(before)[5]
        assert previous and all(point[2] == 1 for point in previous)

        # 换位只改变投影坐标和绕行球，寿命中的蓝色粒子仍留在上一段。
        state = dict(idle, mode=ScreenMode.SELECT, menu=(dx, dy, direction, 1), menu_intro=True, resume_world=1)
        view.apply(state, None, dict(clock, menu_at=move_at), move_at)
        after = view.frame(move_at, True, 2, 0, ())
        mode, color, heading, _, extent, points = unpack_menu(after)
        assert mode == ScreenMode.SELECT and color == 1 and after[0][2] == 4.0
        assert extent == 2.0 and unpack_word(after[1][3]) // (8 * WORD_BASE ** 2) == 1
        assert abs(math.cos(heading) + dx) < 0.004 and abs(math.sin(heading) + dy) < 0.004
        translated = [(x - dx, y - dy, c, link) for x, y, c, link in previous]
        assert points == translated or points == translated[1:]

        chart = Chart(__name__, {
            'angle_data': (direction * 90, direction * 90),
            'settings': {'bpm': 120, 'countdown_ticks': 0, 'song_filename': "map_planet_cases.ogg"},
        })
        board = BoardLayer(BoardChart(chart))
        for now in (started_at, started_at + 0.125, started_at + 0.26, move_at - 0.01):
            board.frame(now, 0, 0, now - landing_at, 0.0, landing_at, True, ())
        board.frame(move_at, 1, 0, 0.0, 0.0, move_at, True, ())
        frame = board.frame(move_at + 0.05, 1, 0, 0.05, 0.0, move_at, True, ())
        orbit, color = frame.orbit, frame.color
        _, map_color, heading, dash, extent, points = unpack_menu(view.frame(move_at + 0.05, True, 0, 0, ()))
        assert color == map_color == 1 and abs(math.hypot(*orbit[:2]) - extent) < 0.002
        assert abs((heading - math.atan2(orbit[1], orbit[0]) + math.pi) % REVOLUTION - math.pi) < 0.004
        assert dash == int(round(board.planets.dash_phase * DASH_PHASE_STEPS)) % DASH_PHASE_STEPS

        ready_at = move_at + 0.99
        steady = view.frame(ready_at, True, 2, 0, ())
        assert steady[0][2] == 5.0 and unpack_menu(steady)[4] == 1.0
        back = (direction + 2) % 4
        state = dict(state, menu=(0, 0, back, 2), menu_intro=False)
        view.apply(state, None, dict(clock, menu_at=ready_at), ready_at)
        _, color, _, _, extent, points = unpack_menu(view.frame(ready_at, True, 0, 0, ()))
        assert color == 0 and extent == 2.0 and points and all(point[2] == 0 for point in points)
        view.hide()
        assert unpack_menu(view.frame(ready_at + 0.02, True, 0, 0, ()))[4:] == (1.0, [])

        songs = dict(state, mode=ScreenMode.SONGS)
        view.apply(songs, None, clock, ready_at)
        reopened_at = ready_at + 1.0
        view.apply(state, None, dict(clock, menu_at=reopened_at), reopened_at)
        for delta, expected in ((0.0, 0.0), (0.125, 0.5), (0.251, 1.0)):
            _, _, _, _, extent, points = unpack_menu(view.frame(reopened_at + delta, True, 0, 0, ()))
            assert abs(extent - expected) < 0.002
            assert bool(points) == (delta > 0.0)

    # 向下移动时镜头逐格跟随，保持地图窗口和功能格编码一致。
    for y, camera_y in ((0, 0), (-1, -1), (-2, -2), (-3, -3), (1, 0), (2, 0), (3, 1)):
        state = dict(idle, mode=ScreenMode.SELECT, menu=(0, y, 3, 2))
        view = ScreenView(state, clock, None, started_at)
        frame = view.frame(started_at + 1.0, True, 0, 0, ())
        word = unpack_word(frame[1][3])
        location = word // WORD_BASE % WORD_BASE + WORD_BASE * (word // WORD_BASE ** 2 % 8)
        assert location // 128 - 32 == camera_y
        assert location % 128 == (y - camera_y + MAP_HEIGHT // 2) * MAP_WIDTH + 5
        lower, upper = map_uniforms(-5, camera_y - MAP_HEIGHT // 2)
        assert frame[2] == lower and frame[3][:3] == upper[:3]
        assert unpack_word(frame[3][3]) == int(upper[3]) * WORD_BASE

    # 横向、向下及向上返回均使用同一缓动；越过行边界时仍以整行定位地图。
    camera_cases = (
        ((2, 0, 0, 2), (0.0, 0.0), (1.0, 0.0)),
        ((0, -1, 3, 2), (0.0, 0.0), (0.0, -1.0)),
        ((0, -2, 3, 3), (0.0, -1.0), (0.0, -2.0)),
        ((0, -1, 1, 4), (0.0, -2.0), (0.0, -1.0)),
        ((0, 2, 1, 2), (0.0, 0.0), (0.0, 0.0)),
        ((0, 3, 1, 2), (0.0, 0.0), (0.0, 1.0)),
    )
    for menu, start, end in camera_cases:
        x, y = menu[:2]
        state = dict(idle, mode=ScreenMode.SELECT, menu=menu)
        view = ScreenView(state, clock, None, started_at)
        for elapsed, progress in ((0.0, 0.0), (0.045, 0.15625), (0.09, 0.5), (0.135, 0.84375), (0.18, 1.0)):
            frame = view.frame(started_at + elapsed, True, 2, 0, ())
            word = unpack_word(frame[1][3])
            location = word // WORD_BASE % WORD_BASE + WORD_BASE * (word // WORD_BASE ** 2 % 8)
            row = location // 128 - 32
            decorations = unpack_word(frame[3][3])
            camera_y = row - (decorations % WORD_BASE) / float(WORD_BASE)
            expected_x, expected_y = (a + (b - a) * progress for a, b in zip(start, end))
            assert abs(frame[1][0] - expected_x) < 0.0001 and camera_y == expected_y
            assert row == math.ceil(camera_y) and frame[0][2] == 5.0
            first_column = int(math.floor(frame[1][0])) - 5
            first_row = row - MAP_HEIGHT // 2
            assert location % 128 == (y - first_row) * MAP_WIDTH + x - first_column
            lower, upper = map_uniforms(first_column, first_row)
            assert frame[2] == lower and frame[3][:3] == upper[:3]
            assert decorations // WORD_BASE == int(upper[3])

    return {'ok': True, 'directions': len(DIRECTIONS), 'handoffs': 2 * len(DIRECTIONS), 'camera_moves': len(camera_cases)}


def run_planet_opening_cases():
    """
    开发期自检：验证半径展开、回包前后持续公转、拖尾和首个落点。
    """
    cases_by_tempo = (
        (0, 120, 5.0 / 12.0, ()),
        (1, 120, 5.0 / 12.0, ({'floor': 0, 'event_type': "Hold", 'duration': 1},)),
        (4, 80, 0.5, (
            {'floor': 0, 'event_type': "Twirl"},
            {'floor': 0, 'event_type': "Pause", 'duration': 1},
        )),
    )
    cases = 0
    for count_in, bpm, duration, actions in cases_by_tempo:
        chart = Chart(__name__, {
            'angle_data': (0, 0, 0),
            'settings': {'bpm': bpm, 'countdown_ticks': count_in, 'song_filename': "map_planet_cases.ogg"},
            'actions': actions + ({'floor': 1, 'event_type': "Checkpoint"},),
        })
        cached = BoardChart(chart)
        for first_step in (chart.first_step, 1):
            board = BoardLayer(cached)
            start = 100.0
            arc = chart.arcs[first_step]
            origin = chart.song_origin(first_step)
            launch = -START_LEAD
            pressed_at = start + launch
            state = initial_run()
            state.update({'anchor': (0, 0, 0), 'dimension': 0, 'checkpoint': first_step})
            start_run(state, chart, False, pressed_at)
            clock = {
                'center': (0.0, 0.0, 0.0), 'yaw': 0, 'start': start,
                'origin': origin, 'menu_at': pressed_at,
            }
            predicted = dict(state, launch_preview=True)

            # 预览按节拍转动，普通和较晚的回包都接续当前方向。
            for offset, delay in ((-0.120, 0.18), (0.120, 0.65)):
                preview = ScreenView(predicted, clock, cached, pressed_at)
                preview_board = preview.board
                early = preview.frame(pressed_at + duration * 0.1, True, 0, offset, ())[3]
                later = preview.frame(pressed_at + duration * 0.25, True, 0, offset, ())[3]
                assert abs(math.hypot(*early[:2]) - 0.19) < 1e-4
                assert abs(math.hypot(*later[:2]) - 0.4375) < 1e-4
                turn = (math.atan2(early[1], early[0]) - math.atan2(later[1], later[0])) * arc.clockwise
                expected = duration * 0.15 / arc.initial_beat * math.pi
                assert abs(turn % REVOLUTION - expected) < 0.001

                received_at = pressed_at + delay
                before_reply = preview.frame(received_at, True, 0, offset, ())[3]
                confirmed_start = start + delay
                preview.apply(dict(state), cached, dict(clock, start=confirmed_start), received_at)
                assert preview.board is preview_board and preview.start == confirmed_start
                assert preview.frame(received_at, True, 0, offset, ())[3] == before_reply

                if delay < duration:
                    reference = ScreenView(predicted, clock, cached, pressed_at)
                    unchanged_ages = (delay + 0.025, duration) if count_in else (delay + 0.025,)
                    for age in unchanged_ages:
                        at = pressed_at + age
                        orbit = preview.frame(at, True, 0, offset, ())[3]
                        assert orbit == reference.frame(at, True, 0, offset, ())[3]

                target = confirmed_start + arc.target - origin - offset
                joined_at = min(target, max(pressed_at + duration, received_at) + arc.initial_beat)
                frames = int(math.ceil((joined_at - received_at) / 0.02))
                heading = math.atan2(before_reply[1], before_reply[0])
                for frame in range(1, frames + 1):
                    at = received_at + (joined_at - received_at) * frame / frames
                    orbit = preview.frame(at, True, 0, offset, ())[3]
                    following = math.atan2(orbit[1], orbit[0])
                    turn = (heading - following) * arc.clockwise % REVOLUTION
                    assert 0.0 < turn < math.pi
                    heading = following
                synced = ScreenView(state, dict(clock, start=confirmed_start), cached, joined_at)
                orbit = synced.frame(joined_at, True, 0, offset, ())[3]
                assert abs((heading - math.atan2(orbit[1], orbit[0]) + math.pi) % REVOLUTION - math.pi) < 0.001

            if count_in:
                delayed = ScreenView(predicted, clock, cached, pressed_at)
                frame = delayed.frame(start + 0.125, True, 0, 0, ())
                assert frame[1][0] % TEMPO_FRAME_STRIDE == BeatGrade.NONE

            for delta, expected_radius in ((-0.01, 0.0), (0.0, 0.0), (duration * 0.5, 0.75), (duration, 1.0)):
                elapsed = launch + delta
                frame = board.frame(
                    start + elapsed, first_step, first_step, elapsed, origin, start, True, (),
                )
                orbit = frame.orbit
                points = unpack_smoke(frame.trail[0])
                assert abs(math.hypot(*orbit[:2]) - expected_radius) < 1e-4
                assert frame.color == first_step % 2 and bool(points) == (delta > 0.0)
                if expected_radius == 0.75:
                    accuracy = math.sqrt(0.5) / SMOKE_LAUNCH_SCALE
                    history = sorted(sample for sample in board.planets.smoke.samples if sample)
                    pivot_x, pivot_y = chart.tiles[first_step]
                    assert len(points) == len(history)
                    for point, sample in zip(points, history):
                        assert math.hypot(point[0] + pivot_x - sample[4], point[1] + pivot_y - sample[5]) <= accuracy
                    head = math.atan2(orbit[1], orbit[0])
                    assert any(
                        0.12 < (math.atan2(y, x) - head) * arc.clockwise % REVOLUTION < math.pi
                        for x, y, _, _ in points if math.hypot(x, y) > 0.2
                    )

            elapsed = launch + duration + 0.025
            trail = board.frame(
                start + elapsed, first_step, first_step, elapsed, origin, start, True, (),
            ).trail
            points = unpack_smoke(trail[0])
            assert any(math.hypot(x, y) < 0.8 for x, y, _, _ in points)
            elapsed = arc.target - origin
            orbit = board.frame(
                start + elapsed, first_step, first_step, elapsed, origin, start, True, (),
            ).orbit
            assert orbit[:2] == (1.0, 0.0)
            assert RhythmRun(chart, first_step).update(elapsed, True) == BeatGrade.X_PERFECT
            cases += 1

    return {'ok': True, 'cases': cases}
