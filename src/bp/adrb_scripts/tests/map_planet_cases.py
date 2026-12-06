# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


import math

from ..common.constant import BeatGrade, ScreenMode
from ..lib.chart import Chart, START_LEAD
from ..modules.arcade.menu import (
    DIRECTIONS, EXIT_TILE, JUMP_TILES, MAP_TILES, MENU_SPAWN, ORBIT_PERIOD, TITLE_HEADING,
    _build_jump_tiles, _parse_layout, menu_heading, menu_jump_duration, menu_jump_progress, title_heading,
)
from ..modules.arcade.page_transition import BALL_FLIGHT, page_transition
from ..modules.arcade.rhythm import RhythmRun
from ..modules.arcade.session import initial_run, start_saved_run
from ..modules.renderer.board.board import BoardChart, BoardLayer
from ..modules.renderer.packing import DASH_PHASE_STEPS, WORD_BASE
from ..modules.renderer.board.planets import REVOLUTION, SMOKE_LAUNCH_SCALE
from ..modules.particle.ui.screens.hud import countdown_stage, song_hud
from ..modules.particle.ui.widgets import Canvas
from ..modules.renderer.view import ScreenView
from .board_trail_cases import unpack_smoke, unpack_word


def run_map_layout_cases():
    """
    开发期自检：验证地图功能格的解析。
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

    assert JUMP_TILES == {0: (0, 0), 1: (5, -2), 2: (7, -2)}
    multi_tiles, multi_worlds, _, _, _ = _parse_layout(("x w w w", "  o o  "), ("w1", "w2", "w3"))
    assert _build_jump_tiles(multi_tiles, multi_worlds, ("w1", "w2", "w3")) == {
        0: (0, 0), 1: (2, -1), 2: (4, -1),
    }

    return {'ok': True}


def run_map_input_cases():
    """
    开发期自检：标题页和开始地图上，所有打歌键和确认键都能触发落砖。
    """
    from mod.common.minecraftEnum import KeyBoardType
    from ..modules.arcade.client import ArcadeClient
    from ..modules.keymap.config import LEFT_KEYS, RIGHT_KEYS
    from .keymap_cases import InputArgs, make_keymap_probe

    class Probe(object):
        pass

    now = 100.0
    view = Probe()
    view.state = initial_run()
    view.menu_at = now
    view.transition = ()
    client = Probe()
    client.active = "map_test"
    client.screens = {client.active: view}
    client.clock = lambda: now
    client.is_windows, client.is_mobile, client.menu_open = True, False, False
    client._press_screen = ArcadeClient._press_screen.im_func.__get__(client)
    keymap = make_keymap_probe(client.active, client.clock, ArcadeClient.AdrbKeymapInput.im_func.__get__(client))
    client._step_on_map = ArcadeClient._step_on_map.im_func.__get__(client)
    client._jump_on_map = ArcadeClient._jump_on_map.im_func.__get__(client)
    client.last_run = {}
    actions = []
    client._send = lambda action, **data: actions.append((action, data))

    # 鼠标和触屏由独立事件分发，键盘走原生按键入口。
    keyboard = set(LEFT_KEYS + RIGHT_KEYS)
    keyboard.add(KeyBoardType.KEY_SPACE)
    args = InputArgs()
    args.isDown = "1"
    cases = (
        (ScreenMode.IDLE, ("reveal", {'heading': title_heading(now), 'resume_world': ""})),
        (ScreenMode.SELECT, ("move", {'direction': 0, 'turn': MENU_SPAWN[3]})),
    )
    for mode, expected in cases:
        view.state['mode'] = mode
        keymap.held.clear()
        for key in sorted(keyboard):
            args.key = key
            keymap.OnKeyPressInGame(args)
            assert actions == [expected], (mode, key)
            del actions[:]
    view.transition = (BALL_FLIGHT, now, 0.36)
    args.key = KeyBoardType.KEY_SPACE
    keymap.held.clear()
    keymap.OnKeyPressInGame(args)
    assert not actions
    now += view.transition[2]
    keymap.held.clear()
    keymap.OnKeyPressInGame(args)
    assert actions == [("move", {'direction': 3, 'turn': MENU_SPAWN[3]})]
    del actions[:]

    # 标题页不响应数字跳转；地图内仅主键盘 0–9 触发，小键盘与无效/当前格忽略。
    view.state['mode'] = ScreenMode.IDLE
    for key in (KeyBoardType.KEY_0, KeyBoardType.KEY_1, KeyBoardType.KEY_NUMPAD1):
        args.key = key
        keymap.held.clear()
        keymap.OnKeyPressInGame(args)
    assert not actions

    view.state['mode'] = ScreenMode.SELECT
    view.state['menu'] = MENU_SPAWN
    for key in (KeyBoardType.KEY_0, KeyBoardType.KEY_3, KeyBoardType.KEY_NUMPAD0, KeyBoardType.KEY_NUMPAD1):
        args.key = key
        keymap.held.clear()
        keymap.OnKeyPressInGame(args)
    assert not actions

    expected_heading = menu_heading(MENU_SPAWN, max(0.0, now - view.menu_at))
    for key, target in ((KeyBoardType.KEY_1, 1), (KeyBoardType.KEY_2, 2)):
        args.key = key
        keymap.held.clear()
        keymap.OnKeyPressInGame(args)
        assert actions == [("jump", {'target': target, 'heading': expected_heading, 'turn': MENU_SPAWN[3]})]
        del actions[:]

    view.state['menu'] = JUMP_TILES[1] + (MENU_SPAWN[2], 1)
    args.key = KeyBoardType.KEY_1
    keymap.held.clear()
    keymap.OnKeyPressInGame(args)
    assert not actions

    args.key = KeyBoardType.KEY_0
    keymap.held.clear()
    keymap.OnKeyPressInGame(args)
    assert actions == [("jump", {'target': 0, 'heading': expected_heading, 'turn': 1})]

    # 地图内快捷跳转不触发页面转场，由开始地图直接移动摄像机和小球。
    previous = dict(view.state, menu=MENU_SPAWN, menu_from=())
    jumped = dict(previous, menu=JUMP_TILES[1] + (MENU_SPAWN[2], 1), menu_from=MENU_SPAWN[:2])
    assert not page_transition(previous, jumped, now)
    duration = menu_jump_duration(MENU_SPAWN[:2], JUMP_TILES[1])
    assert menu_jump_progress(MENU_SPAWN[:2], JUMP_TILES[1], 0.0) == 0.0
    assert abs(menu_jump_progress(MENU_SPAWN[:2], JUMP_TILES[1], duration * 0.5) - 0.5) < 1e-6
    assert menu_jump_progress(MENU_SPAWN[:2], JUMP_TILES[1], duration) == 1.0
    return {'ok': True, 'keys': len(keyboard), 'pages': len(cases)}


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
        extent = data[3]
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
        centered = view.frame(started_at, 0, None)
        half = view.frame(started_at + 0.125, 0, None)
        assert centered[0][2] == 0.0
        assert unpack_menu(centered)[4:] == (0.0, [])
        half_extent, half_points = unpack_menu(half)[4:]
        assert half_extent == 0.5 and half_points
        assert all(math.hypot(x, y) <= 0.5 for x, y, _, _ in half_points)
        view.frame(started_at + 0.26, 0, None)
        before = view.frame(move_at - 0.01, 0, None)
        previous = unpack_menu(before)[5]
        assert previous and all(point[2] == 1 for point in previous)

        # 换位只改变投影坐标和绕行球，寿命中的蓝色粒子仍留在上一段。
        state = dict(idle, mode=ScreenMode.SELECT, menu=(dx, dy, direction, 1), menu_intro=True, resume_world=1)
        view.apply(state, None, dict(clock, menu_at=move_at), move_at)
        after = view.frame(move_at, 0, None)
        mode, color, heading, _, extent, points = unpack_menu(after)
        assert mode == ScreenMode.SELECT and color == 1 and after[0][2] == 0.0
        assert extent == 2.0 and after[2][3] == 1.0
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
        _, map_color, heading, dash, extent, points = unpack_menu(view.frame(move_at + 0.05, 0, None))
        assert color == map_color == 1 and abs(math.hypot(*orbit[:2]) - extent) < 0.002
        assert abs((heading - math.atan2(orbit[1], orbit[0]) + math.pi) % REVOLUTION - math.pi) < 0.004
        assert dash == int(round(board.planets.dash_phase * DASH_PHASE_STEPS)) % DASH_PHASE_STEPS

        ready_at = move_at + 0.99
        steady = view.frame(ready_at, 0, None)
        assert steady[0][2] == 1.0 and unpack_menu(steady)[4] == 1.0
        back = (direction + 2) % 4
        state = dict(state, menu=(0, 0, back, 2), menu_intro=False)
        view.apply(state, None, dict(clock, menu_at=ready_at), ready_at)
        _, color, _, _, extent, points = unpack_menu(view.frame(ready_at, 0, None))
        assert color == 0 and extent == 2.0 and points and all(point[2] == 0 for point in points)
        view.hide()
        assert unpack_menu(view.frame(ready_at + 0.02, 0, None))[4:] == (1.0, [])

        songs = dict(state, mode=ScreenMode.SONGS)
        view.apply(songs, None, clock, ready_at)
        reopened_at = ready_at + 1.0
        view.apply(state, None, dict(clock, menu_at=reopened_at), reopened_at)
        for delta, expected in ((0.0, 0.0), (0.125, 0.5), (0.251, 1.0)):
            _, _, _, _, extent, points = unpack_menu(view.frame(reopened_at + delta, 0, None))
            assert abs(extent - expected) < 0.002
            assert bool(points) == (delta > 0.0)

    # 镜头保留上下跟随范围，并直接传输地图坐标。
    for y, camera_y in ((0, 0), (-1, -1), (-2, -2), (-3, -3), (1, 0), (2, 0), (3, 1)):
        state = dict(idle, mode=ScreenMode.SELECT, menu=(0, y, 3, 2))
        view = ScreenView(state, clock, None, started_at)
        frame = view.frame(started_at + 1.0, 0, None)
        assert frame[1][0] == 0.0 and frame[2] == (0.0, float(y), float(camera_y), 0.0)

    # 横向、向下及向上返回均使用同一缓动，落脚点始终使用世界格坐标。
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
            frame = view.frame(started_at + elapsed, 0, None)
            expected_x, expected_y = (a + (b - a) * progress for a, b in zip(start, end))
            assert abs(frame[1][0] - expected_x) < 0.0001 and abs(frame[2][2] - expected_y) < 0.0001
            assert frame[2][:2] == (float(x), float(y)) and frame[0][2] == 1.0

    return {'ok': True, 'directions': len(DIRECTIONS), 'handoffs': 2 * len(DIRECTIONS), 'camera_moves': len(camera_cases)}


def run_planet_opening_cases():
    """
    开发期自检：验证半径展开、歌曲时钟校正前后持续公转、拖尾和首个落点。
    """
    cases_by_tempo = (
        (0, 120, 5.0 / 12.0, ()),
        (1, 120, 5.0 / 12.0, ()),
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
        tile_size = cached.layout.tile_size
        for first_step in (chart.first_step, 1):
            board = BoardLayer(cached)
            start = 100.0
            arc = chart.arcs[first_step]
            origin = chart.song_origin(first_step)
            launch = -START_LEAD
            pressed_at = start + launch
            state = initial_run()
            state.update({'anchor': (0, 0, 0), 'dimension': 0})
            start_saved_run(state, chart, first_step, 0, pressed_at)
            clock = {
                'center': (0.0, 0.0, 0.0), 'yaw': 0, 'start': start,
                'origin': origin, 'menu_at': pressed_at,
            }

            # 开播前按节拍转动，收到实际歌曲时钟后接续当前方向。
            for offset, delay in ((0.120, 0.18), (-0.120, 0.65)):
                preview = ScreenView(state, clock, cached, pressed_at)
                preview_board = preview.board
                early = preview.frame(pressed_at + duration * 0.1, offset, None)[3]
                later = preview.frame(pressed_at + duration * 0.25, offset, None)[3]
                assert abs(math.hypot(*early[:2]) - 0.19 * tile_size) < 1e-4
                assert abs(math.hypot(*later[:2]) - 0.4375 * tile_size) < 1e-4
                turn = (math.atan2(early[1], early[0]) - math.atan2(later[1], later[0])) * arc.clockwise
                expected = duration * 0.15 / arc.initial_beat * math.pi
                assert abs(turn % REVOLUTION - expected) < 0.001

                synced_at = pressed_at + delay
                before_sync = preview.frame(synced_at, offset, None)[3]
                audio_start = start + delay
                preview.apply(dict(state), cached, dict(clock, start=audio_start), synced_at)
                assert preview.board is preview_board and preview.start == audio_start
                assert preview.frame(synced_at, offset, None)[3] == before_sync

                if delay < duration:
                    reference = ScreenView(state, clock, cached, pressed_at)
                    unchanged_ages = (delay + 0.025, duration) if count_in else (delay + 0.025,)
                    for age in unchanged_ages:
                        at = pressed_at + age
                        orbit = preview.frame(at, offset, None)[3]
                        assert orbit == reference.frame(at, offset, None)[3]

                target = audio_start + arc.target - origin + offset
                joined_at = min(target, max(pressed_at + duration, synced_at) + arc.initial_beat)
                frames = int(math.ceil((joined_at - synced_at) / 0.02))
                heading = math.atan2(before_sync[1], before_sync[0])
                for frame in range(1, frames + 1):
                    at = synced_at + (joined_at - synced_at) * frame / frames
                    orbit = preview.frame(at, offset, None)[3]
                    following = math.atan2(orbit[1], orbit[0])
                    turn = (heading - following) * arc.clockwise % REVOLUTION
                    assert 0.0 < turn < math.pi
                    heading = following
                synced = ScreenView(state, dict(clock, start=audio_start), cached, joined_at)
                orbit = synced.frame(joined_at, offset, None)[3]
                assert abs((heading - math.atan2(orbit[1], orbit[0]) + math.pi) % REVOLUTION - math.pi) < 0.001

            if count_in:
                first_count = arc.target - (count_in - 0.25) * arc.initial_beat - origin
                assert countdown_stage(first_count + origin, arc, count_in, arc) == (count_in - 1 or 5)
                if count_in == 4:
                    canvas = Canvas()
                    song_hud(canvas, state, chart, start + first_count - arc.initial_beat / 2.0, start, origin, 0.0)
                    prepare = canvas.sprites[('countdown', 4)].region
                    assert (prepare.x, prepare.y, prepare.width, prepare.height) == (192, 1408, 128, 64)

                    canvas = Canvas()
                    song_hud(canvas, state, chart, start + first_count, start, origin, 0.0)
                    countdown = canvas.sprites[('countdown', 3)]
                    assert countdown.region.x == 224 and countdown.region.y == 1472
                    assert countdown.region.width == 64
                    assert abs((countdown.bounds[0] + countdown.bounds[2]) / 2.0 - 0.495) < 1e-9
                    canvas = Canvas()
                    song_hud(canvas, state, chart, start + first_count + arc.initial_beat, start, origin, 0.0)
                    assert set(canvas.sprites) == {('countdown', 2)}
                    assert canvas.sprites[('countdown', 2)].bounds == countdown.bounds

            for delta, expected_radius in ((-0.01, 0.0), (0.0, 0.0), (duration * 0.5, 0.75), (duration, 1.0)):
                elapsed = launch + delta
                frame = board.frame(
                    start + elapsed, first_step, first_step, elapsed, origin, start, True, (),
                )
                orbit = frame.orbit
                points = unpack_smoke(frame.trail[0])
                assert abs(math.hypot(*orbit[:2]) - expected_radius * tile_size) < 1e-4
                assert frame.color == first_step % 2 and bool(points) == (delta > 0.0)
                if expected_radius == 0.75:
                    accuracy = math.sqrt(0.5) / SMOKE_LAUNCH_SCALE
                    history = sorted(sample for sample in board.planets.smoke.samples if sample)
                    pivot_x, pivot_y = chart.tiles[first_step]
                    assert len(points) == len(history)
                    for point, sample in zip(points, history):
                        assert math.hypot(
                            point[0] + pivot_x - sample[4] / tile_size, point[1] + pivot_y - sample[5] / tile_size,
                        ) <= accuracy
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
            assert orbit[:2] == (tile_size, 0.0)
            assert RhythmRun(chart, first_step).update(elapsed, True) == BeatGrade.X_PERFECT
            cases += 1

    return {'ok': True, 'cases': cases}
