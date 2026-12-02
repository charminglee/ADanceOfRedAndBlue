# -*- coding: utf-8 -*-


import math
from struct import pack, unpack

from ..common.constant import BeatGrade, ScreenMode
from ..common.worlds import WORLD_CHARTS, WORLD_IDS
from ..lib.chart import Chart
from ..modules.arcade.config import FAIL_ANIMATION_DURATION, FAIL_COLLISION_TIME, FAIL_RESULT_TIME
from ..modules.arcade.rhythm import RhythmRun
from ..modules.arcade.screen_state import initial_run
from ..modules.renderer.board.board import BoardChart, BoardLayer
from ..modules.renderer.camera.cues import CameraTrack
from ..modules.renderer.board.planets import failure_orbit
from ..modules.renderer.view import ScreenView
from .board_trail_cases import unpack_smoke, unpack_word


def run_failure_cases():
    """
    开发期自检：验证失败衔接、顺逆时针收拢、拖尾、冻结轨道及结算参数。
    """
    cases = 0
    path = WORLD_CHARTS[WORLD_IDS[0]][0][1]
    clock = {'center': (0, 0, 0), 'yaw': 0, 'start': 100.0, 'origin': 0.0, 'menu_at': 0.0}
    for tile_shape in ("Short", "Long"):
        for clockwise in (1, -1):
            for bpm in (120, 600):
                for step in (0, 1, 2):
                    for authored in (False, True):
                        actions = [{'floor': 0, 'event_type': "Twirl"}] if clockwise == -1 else []
                        if authored:
                            actions.append({'floor': 0, 'event_type': "MoveCamera", 'rotation': 37, 'zoom': 130})
                        chart = Chart(path, {
                            'angle_data': (0,) * 6,
                            'settings': {
                                'bpm': bpm, 'countdown_ticks': 0, 'song_filename': "failure_cases.ogg",
                                'tile_shape': tile_shape, 'pulse_on_floor': False,
                            },
                            'actions': actions,
                        })
                        elapsed = chart.arcs[step].target - 0.01
                        at = clock['start'] + elapsed
                        state = dict(initial_run(), anchor=(0, 0, 0), dimension=0, chart=path,
                                     mode=ScreenMode.PLAY, step=step)
                        board = BoardChart(chart)
                        camera = CameraTrack(chart) if authored else None
                        view = ScreenView(state, clock, board, at - 0.2, camera)
                        view.frame(at - 0.12, 0.0, None)
                        before = view.frame(at, 0.0, None)
                        trail = list(view.board.planets.smoke.samples)
                        failed = dict(state, mode=ScreenMode.FAIL, elapsed=elapsed, grade=BeatGrade.MISS)
                        view.apply(failed, board, clock, at, camera)
                        assert view.board.planets.smoke.samples == trail
                        initial = view.frame(at, 0.0, None)
                        assert initial[3] == before[3], (tile_shape, clockwise, bpm, step, initial[3], before[3])
                        assert initial[2] == before[2]
                        assert unpack_smoke((initial[0][1], initial[0][3], initial[1][2], initial[1][3]))
                        radii = []
                        previous_angle = math.atan2(initial[3][1], initial[3][0])
                        for index in range(1, 49):
                            age = FAIL_COLLISION_TIME * index / 48.0
                            frame = view.frame(at + age, 0.0, None)
                            radius = math.hypot(*frame[3][:2]) / board.layout.tile_size
                            radii.append(radius)
                            assert frame[2] == initial[2] and frame[3][2:] == initial[3][2:]
                            angle = math.atan2(frame[3][1], frame[3][0])
                            delta = (angle - previous_angle + math.pi) % (2 * math.pi) - math.pi
                            if radius > 0.0001:
                                assert delta * clockwise < 0.0
                            previous_angle = angle
                            word = unpack_word(unpack('<f', pack('<f', frame[0][0]))[0])
                            phase = (word // 1024) % 1024
                            assert -1e-8 <= age - phase * FAIL_ANIMATION_DURATION / 1023.0 < FAIL_ANIMATION_DURATION / 1023.0 + 1e-8
                        assert all(b <= a + 0.0002 for a, b in zip(radii, radii[1:]))
                        assert radii[-1] < 0.0001
                        for age in (FAIL_RESULT_TIME + 0.01, FAIL_ANIMATION_DURATION, 8.0):
                            frame = view.frame(at + age, 0.0, None)
                            assert frame[1][2:] == (0.0, 0.0)
                            assert frame[2] == initial[2] and frame[3] == view.frame(at + age + 0.01, 0.0, None)[3]
                        ready = dict(state, mode=ScreenMode.READY, run=state['run'] + 1)
                        view.apply(ready, board, clock, at + 9.0, camera)
                        assert view.board.planets.smoke.samples == [()] * 8
                        cases += 1

    # 任意初始半径都收拢到零，时钟越过碰撞时刻后保持中心重合。
    for radius in (0.0, 0.2, 1.0, 1.5):
        start = failure_orbit(0.0, radius, -6.0, 0.0, 1.0)
        end = failure_orbit(0.0, radius, -6.0, FAIL_COLLISION_TIME, 1.0)
        assert start == (0.0, radius)
        assert end[1] == 0.0
        assert failure_orbit(0.0, radius, -6.0, 10.0, 1.0) == end
    return {'ok': True, 'cases': cases + 4, 'checks': (
        'entry continuity', 'both directions and colors', 'short and long tiles', 'existing smoke',
        'frozen camera and track', 'float32 timeline', 'keyboard checkpoint retry', 'map button', 'retry reset',
    )}


def run_failure_center_cases():
    """
    开发期逐帧回归：爆炸首帧必须中心重合，前一帧绕行球已进入支点球内部。
    """
    path = WORLD_CHARTS[WORLD_IDS[0]][0][1]
    cases = 0
    last_radius = 0.0
    for tile_shape in ("Short", "Long"):
        for clockwise in (1, -1):
            chart = Chart(path, {
                'angle_data': (0,) * 6,
                'settings': {'bpm': 120, 'song_filename': "failure_cases.ogg", 'tile_shape': tile_shape},
                'actions': ({'floor': 0, 'event_type': "Twirl"},) if clockwise == -1 else (),
            })
            board = BoardChart(chart)
            for step in (1, 2):
                elapsed = chart.arcs[step].target - 0.01
                clock = {'center': (0, 0, 0), 'yaw': 0, 'start': 100.0, 'origin': 0.0, 'menu_at': 0.0}
                at = clock['start'] + elapsed
                state = dict(initial_run(), anchor=(0, 0, 0), dimension=0, chart=path,
                             mode=ScreenMode.FAIL, step=step, elapsed=elapsed)
                for fps in (20, 24, 30, 60, 120):
                    for offset in (0.0, 0.25, 0.5, 0.75):
                        view = ScreenView(state, clock, board, at)
                        previous = None
                        for tick in range(-2, 4):
                            age = FAIL_COLLISION_TIME + (tick + offset) / fps
                            frame = view.frame(at + age, 0.0, None)
                            word = unpack_word(unpack('<f', pack('<f', frame[0][0]))[0])
                            phase = (word // 1024) % 1024
                            radius = math.hypot(*frame[3][:2]) / board.layout.tile_size
                            if phase * FAIL_ANIMATION_DURATION >= FAIL_COLLISION_TIME * 1023:
                                assert radius == 0.0, (tile_shape, clockwise, fps, offset, age, radius)
                                assert age >= FAIL_COLLISION_TIME - 1e-12
                                assert previous < 0.1, (fps, previous)
                                last_radius = max(last_radius, previous)
                                break
                            previous = radius
                        else:
                            raise AssertionError("Explosion did not start")
                        cases += 1
    return {'ok': True, 'cases': cases, 'max_radius_before_burst': last_radius}


def run_failure_input_cases():
    """
    验证 Esc 和右键统一分发返回操作，其余输入在失败动效结束后从检查点重试。
    """
    from mod.common.minecraftEnum import KeyBoardType
    from ..modules.arcade.client import ArcadeClient
    from ..modules.keymap.config import TOUCH_INPUT
    from .keymap_cases import InputArgs, make_keymap_probe

    class Probe(object):
        pass

    screen = Probe()
    screen.state = {
        'mode': ScreenMode.FAIL, 'menu_intro': False, 'elapsed': 0.8, 'interrupted': False,
        'checkpoint': 4, 'auto_play': False,
    }
    screen.chart = Probe()
    screen.chart.path = WORLD_CHARTS[WORLD_IDS[0]][0][1]
    screen.start = 100.0
    screen.transition = ()
    client = Probe()
    client.active = "failure_test"
    client.menu_open = False
    client.screens = {client.active: screen}
    client.inputs = []
    client.calibration_inputs = []
    client.last_run = {'world': WORLD_IDS[0]}
    client.camera = Probe()
    client.camera.reset_idle_timer = lambda now: None
    client.start_key = client.local_run = None
    sends = []
    retries = []

    navigation = []

    def ui_input(view, kind, point, now, page_buttons=False, mobile=False):
        if kind == "back":
            navigation.append(kind)
            return True
        assert kind == "press" and not page_buttons and mobile
        return point == (0.93, 0.1)

    client._touch_point = lambda view: (0.42, 0.58)
    client._ui_input = ui_input
    client._press_screen = ArcadeClient._press_screen.im_func.__get__(client)
    client._submit_input = ArcadeClient._submit_input.im_func.__get__(client)
    client._return_map = ArcadeClient._return_map.im_func.__get__(client)
    client._send = lambda action, **data: sends.append((action, data))
    client._prepare_song = lambda view, state, path, now, from_beginning, auto_play: retries.append(
        (view, state['checkpoint'], path, now, from_beginning, auto_play)
    )
    keyboard = (
        KeyBoardType.KEY_SPACE, KeyBoardType.KEY_1, KeyBoardType.KEY_ESCAPE, KeyBoardType.KEY_LSHIFT,
    )
    pointer = (KeyBoardType.KEY_MOUSE_LEFT, KeyBoardType.KEY_MOUSE_RIGHT, TOUCH_INPUT)
    keymap = make_keymap_probe(client.active, lambda: now, ArcadeClient.AdrbKeymapInput.im_func.__get__(client))
    keymap.retry = True
    keymap._touch_mode = lambda: client.is_mobile
    args = InputArgs()
    blocked_inputs = 0
    for age in (0.0, 0.3, FAIL_COLLISION_TIME, FAIL_RESULT_TIME, FAIL_ANIMATION_DURATION - 0.01,
                FAIL_ANIMATION_DURATION + 0.01):
        now = screen.start + screen.state['elapsed'] + age
        client.clock = lambda: now
        for key in keyboard + pointer:
            prior_retries = len(retries)
            client.is_mobile = key == TOUCH_INPUT
            client.is_windows = not client.is_mobile
            keymap.is_mobile, keymap.is_windows = client.is_mobile, client.is_windows
            if key in keyboard:
                args.key, args.isDown = str(key), "1"
                keymap.OnKeyPressInGame(args)
                assert set(keymap.held) == {key}
                args.isDown = "0"
                keymap.OnKeyPressInGame(args)
                assert not keymap.held
            else:
                keymap._mouse_press(args, key)
                keymap._release(key)
            if key in (KeyBoardType.KEY_ESCAPE, KeyBoardType.KEY_MOUSE_RIGHT):
                assert navigation.pop() == "back"
                assert len(retries) == prior_retries
            elif age < FAIL_ANIMATION_DURATION:
                assert len(retries) == prior_retries
                blocked_inputs += 1
            else:
                assert retries[prior_retries:] == [(screen, 4, screen.chart.path, now, False, False)]

    client._touch_point = lambda view: (0.93, 0.1)
    keymap.GetEntityByCoordEvent(args)
    keymap._touch_release(args)
    assert len(retries) == len(keyboard) + len(pointer) - 2 and not sends
    screen.state['mode'] = ScreenMode.CLEAR
    client.is_windows = keymap.is_windows = True
    client.is_mobile = keymap.is_mobile = False
    keymap.retry = False
    keymap._press(KeyBoardType.KEY_F, "keyboard")
    keymap._release(KeyBoardType.KEY_F)
    keymap._press(KeyBoardType.KEY_ESCAPE, "keyboard")
    keymap._release(KeyBoardType.KEY_ESCAPE)
    assert navigation == ["back"] and not sends
    keymap._press(KeyBoardType.KEY_SPACE, "keyboard")
    keymap._release(KeyBoardType.KEY_SPACE)
    assert sends == [("map", {'resume_world': WORLD_IDS[0]})]
    return {'ok': True, 'blocked_inputs': blocked_inputs, 'retries': len(retries)}


def run_failure_trail_cases():
    """
    开发期自检：快速换位后的失败拖尾保留旧颜色和坐标范围，并逐字提高近处采样精度。
    """
    cases = 0
    for tile_shape in ("Short", "Long"):
        for clockwise in (1, -1):
            for failed_step in (3, 4):
                chart = Chart(__name__, {
                    'angle_data': (0,) * 8,
                    'settings': {'bpm': 600, 'countdown_ticks': 0, 'song_filename': "failure_cases.ogg",
                                 'tile_shape': tile_shape},
                    'actions': ({'floor': 0, 'event_type': "Twirl"},) if clockwise == -1 else (),
                })
                board = BoardLayer(BoardChart(chart))
                run = RhythmRun(chart, chart.first_step)
                start = 100.0
                for _ in range(failed_step):
                    target = chart.arcs[run.step].target - run.origin
                    for index in range(7, -1, -1):
                        elapsed = target - index * 0.01
                        board.frame(start + elapsed, run.step, run.first_step, elapsed, run.origin, start, True, ())
                    assert run.update(target, True) == BeatGrade.X_PERFECT
                    board.frame(start + target, run.step, run.first_step, target, run.origin, start, True, ())
                assert run.step == failed_step
                mixed = False
                for age in (0.0, 0.1, 0.32, 0.44, 0.57):
                    frame = board.frame(start + target + age, run.step, run.first_step,
                                        target, run.origin, start, False, (), fail_age=age)
                    words = tuple(unpack('<f', pack('<f', word))[0] for word in frame.trail[0])
                    mixed = mixed or (any(word < -1.0 for word in words) and any(word > 1.0 for word in words))
                    if age == 0.0:
                        assert {point[2] for point in unpack_smoke(words)} == {0, 1}
                    decoded = []
                    for word in words:
                        for point in unpack_smoke((word,)):
                            decoded.append((point, 1.0 / (31 if word < 0.0 else 8)))
                    samples = sorted(sample for sample in board.planets.smoke.samples if sample)
                    assert len(decoded) == len(samples), (tile_shape, clockwise, age, len(decoded), len(samples))
                    for ((x, y, color, _), quantum), sample in zip(decoded, samples):
                        actual = tuple((axis - pivot) / board.chart.layout.tile_size
                                       for axis, pivot in zip(sample[4:6], frame.track[:2]))
                        assert max(abs(x - actual[0]), abs(y - actual[1])) <= quantum * 0.5 + 1e-9
                        assert color == sample[6]
                    cases += 1
                assert mixed
    return {'ok': True, 'cases': cases, 'checks': ('mixed precision', 'float32 samples', 'old colors and positions')}
