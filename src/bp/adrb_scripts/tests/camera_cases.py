# -*- coding: utf-8 -*-


import math
from bisect import bisect_right

from ..lib.chart import Chart
from ..lib.charts.test_chart1 import CHART as FIRST_CHART
from ..lib.charts.test_chart11 import CHART
from ..modules.renderer.board.board import BoardChart, BoardLayer
from ..modules.renderer.camera.cues import CameraTrack
from ..modules.renderer.camera.easing import EASE_NAMES, ease_value
from ..modules.renderer.camera.motion import CameraMotion
from ..modules.renderer.packing import pack_camera_word


def _chart(actions, settings=None, target="Arcade"):
    config = {'bpm': 120, 'song_filename': "camera_cases.ogg", 'countdown_ticks': 0, 'pulse_on_floor': False}
    if target:
        config.update(camera_rotation_target=target, camera_shake_target=target, camera_pulse_target=target)
    config.update(settings or {})
    return Chart(__name__, {
        'angle_data': (0,) * 8, 'settings': config, 'actions': actions,
    })


def _move(floor, duration=0, **params):
    return dict(params, event_type="MoveCamera", floor=floor, duration=duration)


def _close(a, b):
    assert abs(a - b) < 1e-8, (a, b)


def _channels():
    track = CameraTrack(_chart((
        _move(0, relative_to="Global", position=(2, 3), rotation=30),
        _move(1, 4, position=(6, None), rotation=90, zoom=150, ease="Linear"),
        _move(2, 1, zoom=200),
        _move(2, angle_offset=90, position=(None, 4)),
        _move(4, relative_to="LastPosition", position=(2, -2), rotation=450),
        _move(5, relative_to="LastPositionNoRotation", position=(1, 2), rotation=-30),
        _move(7, relative_to="Player", position=(0, 1)),
        _move(8, zoom=0),
    )))
    cam = CameraMotion(track, 0)
    pose, angle, zoom = cam.frame(0.25, 1)
    assert pose == (2.5, 3.0)
    _close(angle, 37.5)
    _close(zoom, 1.0625)
    pose, angle, zoom = cam.frame(0.5, 2)
    assert pose == (3.0, 3.0)
    _close(angle, 45.0)
    _close(zoom, 1.5)
    assert cam.frame(1.25, 3) == ((4.5, 4.0), 67.5, 2.0)
    assert cam.frame(1.5, 4) == ((8.0, 2.0), 540.0, 2.0)
    assert cam.frame(2.0, 5) == ((9.0, 4.0), -30.0, 2.0)
    assert cam.frame(3.0, 7) == ((7.0, 1.0), -30.0, 2.0)
    assert cam.frame(3.5, 8)[-1] == 0.0

    # 续玩重建相交的旧补间，在当前砖入场前保持同一时刻。
    resumed = CameraMotion(track, 3)
    assert resumed.frame(-10.0, 3) == ((4.0, 4.0), 60.0, 2.0)
    legacy = CameraMotion(CameraTrack(_chart((
        _move(0, relative_to="Global", position=(2, 3)), _move(1, position=(1, 0)),
    ), {'legacy_cam_relative_to': True})), 0)
    assert legacy.frame(1.0, 2)[0] == (3.0, 3.0)

    # 新砖的 Tile 参考填充缺轴。同一砖重复指定 Tile 时保留未写轴。
    partial = CameraMotion(CameraTrack(_chart((
        _move(1, relative_to="Tile", position=(1, 4)),
        _move(1, angle_offset=90, relative_to="Tile", position=(2, None)),
        _move(2, relative_to="Tile", position=(2, None)),
    ))), 0)
    assert partial.frame(0.25, 1)[0] == (3.0, 4.0)
    assert partial.frame(0.5, 2)[0] == (4.0, 0.0)


def _timing_and_vfx():
    track = CameraTrack(_chart((
        {'event_type': "SetSpeed", 'floor': 1, 'angle_offset': 90, 'speed_type': "bpm", 'beats_per_minute': 240},
        _move(1, 2, angle_offset=-90, zoom=200),
        _move(2, zoom=400, min_vfx_only=True),
        _move(3, zoom=300, dont_disable=True),
        {'event_type': "ShakeScreen", 'floor': 4, 'duration': 2, 'strength': 75, 'intensity': 100,
         'fade_out': True, 'ease': "InOutSine"},
    ), {'start_cam_low_vfx': True, 'zoom': 125}))
    _close(track.automatic[0].at, -0.1875)
    _close(track.automatic[0].duration, 0.75)
    full = CameraMotion(track, 0)
    minimum = CameraMotion(track, 0, minimum_vfx=True)
    _close(full.frame(track.entries[2], 2)[2], 1.8125)
    _close(minimum.frame(track.entries[2], 2)[2], 4.0)
    _close(minimum.frame(track.entries[3], 3)[2], 3.0)
    start = track.entries[4]
    full.frame(start, 4)
    assert full.shake.value(start) == (0.0, 0.0)
    assert math.hypot(*full.shake.value(start + 0.25)) > 0.01
    assert full.shake.value(start + 0.5) == (0.0, 0.0)
    minimum.frame(start + 0.25, 4)
    assert minimum.shake is None

    pulse = CameraMotion(CameraTrack(_chart((), {'pulse_on_floor': True})), 0)
    assert pulse.frame(0.0, 1) == ((0.0, 0.0), 0.0, 0.96)
    assert pulse.frame(0.5, 1) == ((0.5, 0.0), 0.0, 0.98)
    for ease in EASE_NAMES:
        assert ease_value(ease, 0) == 0.0 and ease_value(ease, 1) == 1.0
        assert all(not math.isnan(ease_value(ease, i / 32.0)) for i in range(33))
    _close(ease_value("OutCubic", 0.25), 0.578125)
    _close(ease_value("InOutCirc", 0.25), (1 - math.sqrt(0.75)) * 0.5)


def _triggers():
    chart = _chart((
        _move(1, event_tag="input", zoom=170),
        {'event_type': "RepeatEvents", 'floor': 1, 'tag': "input", 'repeat_type': "Beat",
         'repetitions': 2, 'interval': 0.5},
        {'event_type': "SetInputEvent", 'floor': 1, 'target': "Action1", 'state': "Down",
         'target_event_tag': "input", 'ignore_input': True},
        _move(2, event_tag="perfect", rotation=35, angle_offset=90),
        _move(2, event_tag="failed", rotation=90, angle_offset=90),
        _move(2, event_tag="resume", zoom=210),
        {'event_type': "SetConditionalEvents", 'floor': 2, 'perfect_tag': "perfect", 'loss_tag': "failed",
         'on_checkpoint_tag': "resume"},
    ))
    track = CameraTrack(chart)
    cam = CameraMotion(track, 0)
    assert cam.input("Down", ("Action1",), -0.01) == (False, False)
    assert cam.input("Down", ("Action2",), 0.1) == (False, False)
    assert cam.input("Down", ("Action1",), 0.1) == (True, True)
    assert len(cam.pending) == 3
    _close(cam.frame(0.1, 1)[2], 1.7)
    cam.judgment(1, 2, 0, 0.51)
    assert cam.frame(0.75, 2)[1] == 0.0
    assert cam.frame(0.77, 2)[1] == 35.0
    cam.judgment(2, 2, 7, 0.8)
    assert cam.frame(0.8, 2)[1] == 90.0
    assert CameraMotion(track, 2).frame(-1.0, 2)[2] == 2.1

    repeated = CameraTrack(_chart((
        _move(1, event_tag="repeated", relative_to="Tile", position=(1, 0)),
        {'event_type': "RepeatEvents", 'floor': 1, 'tag': "repeated", 'repeat_type': "Floor", 'floor_count': 2,
         'gap_length': 2, 'execute_on_current_floor': True},
        {'event_type': "SetInputEvent", 'floor': 3, 'target': "Confirm", 'state': "Up",
         'target_event_tag': "repeated", 'ignore_input': True},
    )))
    assert [cue.floor for cue in repeated.tagged['repeated']] == [1, 3, 5]
    camera = CameraMotion(repeated, 0)
    assert camera.input("Up", ("Confirm",), 1.1) == (True, False)
    assert camera.frame(1.1, 3)[0] == (4.0, 0.0)

    # 普通标签只用于分组和重复；没有输入绑定时仍按谱面时间轴执行。
    automatic = CameraTrack(_chart((
        _move(1, event_tag="group", relative_to="Global", position=(2, 0)),
        {'event_type': "RepeatEvents", 'floor': 1, 'tag': "group", 'repeat_type': "Beat",
         'repetitions': 2, 'interval': 0.5},
    )))
    assert len(automatic.automatic) == 3
    assert [cue.at for cue in automatic.automatic] == [0.0, 0.25, 0.5]
    assert CameraMotion(automatic, 0).frame(0.0, 1)[0] == (2.0, 0.0)
    assert not track.automatic
    assert [cue.floor for cue in repeated.automatic] == [1, 5]


def run_camera_cases():
    """
    MCDK 自检：验证镜头通道、时间轴、续玩、触发器及 test_chart11 的所有帧。
    """
    _channels()
    _timing_and_vfx()
    _triggers()

    chart = Chart("adrb_scripts.lib.charts.test_chart11", CHART)
    board = BoardLayer(BoardChart(chart))
    track = CameraTrack(chart)
    camera = CameraMotion(track, chart.first_step)
    assert len(track.automatic) == 96
    steps = [arc.start for arc in chart.arcs] + [chart.arcs[-1].target]
    frames = 0
    zooms = set()
    for index in range(int(120 * steps[-1])):
        at = index / 120.0
        step = bisect_right(steps, at) - 1
        frame = board.frame(at + 100.0, step, 0, at, 0.0, 100.0, True, ())
        focus, rotation, zoom = camera.frame(at, step)
        assert frame.track[:2] == tuple(axis * board.chart.layout.tile_size for axis in chart.tiles[step])
        assert all(not math.isnan(value) and not math.isinf(value) for value in frame.orbit + focus + (zoom,))
        assert zoom > 0 and pack_camera_word(rotation, zoom, True) > 0
        zooms.add(round(zoom, 2))
        frames += 1
    assert len(zooms) > 50
    return {'ok': True, 'move_camera': 96, 'frames': frames, 'eases': len(EASE_NAMES), 'zoom_samples': len(zooms)}


def run_player_camera_cases():
    """
    MCDK 自检：检查玩家镜头、重叠的独立抖动和检查点重新取样。
    """
    board_shake = dict(event_type="ShakeScreen", floor=2, duration=3, strength=75)
    player_shake = dict(event_type="ShakeScreen", floor=3, duration=1, player_strength=2)
    shared_shake = dict(event_type="ShakeScreen", floor=5, duration=2, strength=75, player_strength=3)
    movement = (
        _move(0, relative_to="Global", position=(0, 0)),
        _move(1, 2, zoom=80, player_roll=4, player_fov_offset=-6),
        _move(4, 1, player_roll=0, player_fov_offset=0),
    )
    track = CameraTrack(_chart(movement + (board_shake, player_shake, shared_shake)))
    linked = CameraMotion(track, 0)
    board = CameraMotion(CameraTrack(_chart(movement + (board_shake, shared_shake))), 0)
    minimum = CameraMotion(track, 0, minimum_vfx=True)

    assert linked.frame(0.25, 1) == ((0.0, 0.0), 0.0, 0.95)
    assert linked.player_effect == (0.0, 1.0, -1.5)
    assert linked.frame(1.2, 3) == board.frame(1.2, 3)
    assert linked.player_effect[:2] != board.player_effect[:2]
    minimum.frame(1.2, 3)
    assert minimum.player_effect == (0.0, 0.0, 0.0)

    focus, _, _ = linked.frame(2.2, 5)
    pitch, roll, fov = linked.player_effect
    _close(roll, focus[0] * track.tile_size * 4)
    _close(pitch, focus[1] * track.tile_size * 4 * 0.35)
    _close(fov, 0.0)

    resumed = CameraMotion(track, 6)
    assert resumed.frame(2.7, 6) == linked.frame(2.7, 6)
    assert resumed.player_effect == linked.player_effect
    resumed.frame(3.0, 7)
    assert resumed.player_effect == (0.0, 0.0, 0.0)
    return {'ok': True, 'shared_shake': True, 'checkpoint': True}


def run_player_camera_transfer_cases():
    """
    MCDK 自检：原谱转镜和抖动换到玩家端后，街机的定位和缩放照常取样。
    """
    movement = (
        _move(0, relative_to="Global", position=(2, -3)),
        _move(1, 2, rotation=24, zoom=120, ease="OutCubic"),
        _move(3, 2, relative_to="LastPosition", rotation=-12, position=(1, 0)),
        {'event_type': "RotateCamera", 'floor': 5, 'rotation': 30},
    )
    shake = {'event_type': "ShakeScreen", 'floor': 2, 'duration': 3, 'strength': 50}
    actions = movement + (shake,)
    original = CameraMotion(CameraTrack(_chart(actions)), 0)
    steady = CameraMotion(CameraTrack(_chart(movement)), 0)
    player = CameraMotion(CameraTrack(_chart(actions, target=None)), 0)
    both = CameraMotion(CameraTrack(_chart(actions, target="Both")), 0)

    for at, step in ((0.25, 1), (0.9, 2), (1.4, 3), (2.6, 6)):
        board = original.frame(at, step)
        _, angle, zoom = board
        focus, _, _ = steady.frame(at, step)
        assert player.frame(at, step) == (focus, 0.0, zoom)
        x, y = original.shake.value(at) if original.shake else (0.0, 0.0)
        pitch, roll, fov = player.player_effect
        _close(pitch, y * 5.0 * 0.35)
        _close(roll, -angle + x * 5.0)
        assert fov == 0.0
        assert both.frame(at, step) == board and both.player_effect == player.player_effect
        if step == 2:
            assert pitch != 0.0
    mixed = CameraTrack(_chart(actions, {
        'player_rotation_and_shake': False, 'camera_shake_target': "Both",
    }, target=None))
    assert (mixed.rotation_target, mixed.shake_target, mixed.pulse_target) == ("Arcade", "Both", "Player")
    return {'ok': True, 'targets': ("Arcade", "Player", "Both"), 'samples': 4}


def run_player_pulse_cases():
    """
    自检：落砖脉冲移至玩家端，保留街机取景和续玩时机。
    """
    moves = (_move(2, zoom=80),)
    settings = {'pulse_on_floor': True, 'pulse_magnitude': 0.1, 'zoom': 150}
    original = CameraMotion(CameraTrack(_chart(moves, settings)), 0)
    track = CameraTrack(_chart(moves, settings, target=None))
    player = CameraMotion(track, 0)
    both = CameraMotion(CameraTrack(_chart(moves, settings, target="Both")), 0)

    samples = (
        (-0.125, 0, 1.5, 1.0),
        (0.0, 1, 1.5, 0.98),
        (0.25, 1, 1.5, 0.985),
        (0.5, 2, 0.8, 0.98),
        (1.5, 2, 0.8, 1.0),
    )
    for at, step, zoom, scale in samples:
        _close(player.frame(at, step)[2], zoom)
        _close(player.player_fov_scale, scale)
        _close(original.frame(at, step)[2], zoom * scale)
        assert original.player_fov_scale == 1.0
        _close(both.frame(at, step)[2], zoom * scale)
        _close(both.player_fov_scale, scale)

    resumed = CameraMotion(track, 2)
    resumed.frame(track.checkpoints[2], 2)
    assert resumed.player_fov_scale == 1.0
    resumed.frame(track.entries[3], 3)
    _close(resumed.player_fov_scale, 0.98)
    return {'ok': True, 'min_scale': 0.98, 'samples': len(samples)}


def run_camera_clear_tail_cases():
    """
    自检：结算保留街机取景，并让延后的玩家镜头动作播完。
    """
    actions = (
        _move(1, 2, relative_to="Global", position=(3, 1), rotation=30, zoom=150),
        {'event_type': "RotateCamera", 'floor': 2, 'rotation': 60},
        {'event_type': "ShakeScreen", 'floor': 2, 'angle_offset': 180, 'duration': 1, 'strength': 80},
    )
    player = CameraMotion(CameraTrack(_chart(actions, target=None)), 0)
    arcade = CameraMotion(CameraTrack(_chart(actions)), 0)
    both = CameraMotion(CameraTrack(_chart(actions, target="Both")), 0)
    finished = player.track.entries[2]
    initial = player.frame(finished, 2, clear_age=0.0)
    arcade.frame(finished, 2, clear_age=0.0)
    both.frame(finished, 2, clear_age=0.0)
    assert player.player_tail and both.player_tail and not arcade.player_tail

    assert player.frame(finished, 2, clear_age=0.75) == initial
    focus, rotation, zoom = both.frame(finished, 2, clear_age=0.75)
    assert focus != initial[0] and zoom == initial[2]
    assert arcade.frame(finished, 2, clear_age=0.75) == (initial[0], 24.0, zoom)
    assert rotation == 39.0 and player.player_effect == both.player_effect
    assert player.player_effect[0] != 0.0

    assert player.frame(finished, 2, clear_age=5.1) == initial
    assert not player.player_tail
    return {'ok': True, 'delayed_shake': True, 'framing_frozen': True}


def run_camera_screen_case(anchor):
    """
    MCDK 自检：通过街机事件及正常的屏幕渲染入口检查旋转、缩放和输入消费。
    anchor 是当前测试世界中已载入的屏幕主方块。
    """
    from ..common.constant import BeatGrade, ClientEvent, ClientModule, ScreenMode
    from ..modules.arcade.layout import screen_center
    from ..modules.renderer.view import ScreenView
    from ..nuoyanlib import client as nyl
    from ..nuoyanlib.client import LvComp, PlrComp

    actions = (
        _move(0, relative_to="Global", position=(2, 0), rotation=90, zoom=150),
        _move(1, event_tag="input", zoom=190),
        {'event_type': "SetInputEvent", 'floor': 1, 'target': "Action1", 'state': "Down",
         'target_event_tag': "input", 'ignore_input': True},
    )
    reference = Chart("adrb_scripts.lib.charts.test_chart1", dict(
        FIRST_CHART,
        settings=dict(FIRST_CHART['settings'], countdown_ticks=0, pulse_on_floor=False, camera_rotation_target="Arcade"),
        actions=FIRST_CHART['actions'] + actions,
    ))
    screen_id = "mcdk-camera-projection"
    dimension = LvComp.Game.GetCurrentDimension()
    state = {
        'id': screen_id, 'run': 1, 'anchor': anchor, 'dimension': dimension, 'mode': ScreenMode.PLAY,
        'step': 1, 'first_step': 0, 'grade': BeatGrade.NONE, 'wrong_input': (), 'x_score': 0, 'menu': (0, 0, 0, 0),
    }
    time = {'start': 100.0, 'origin': 0.0, 'menu_at': 0.0, 'center': screen_center(anchor), 'yaw': 0}
    view = ScreenView(state, time, BoardChart(reference), 100.05, CameraTrack(reference))
    arcade = nyl.get_system(ClientModule.Arcade.value[0])
    renderer = nyl.get_system(ClientModule.Renderer.value[0])
    renderer.screens[screen_id] = view
    try:
        before = view.frame(100.05, 0.0, None)
        assert before[0][2] == pack_camera_word(90.0, 1.5, True)
        args = {'id': screen_id, 'run': 1, 'elapsed': 0.1, 'edge': "Down", 'targets': ("Action1",),
                'ignore': False, 'matched': False}
        arcade.BroadcastEvent(ClientEvent.AdrbCameraInput, args)
        assert args['ignore'] and args['matched']
        after = view.frame(100.125, 0.0, None)
        assert after[0][2] == pack_camera_word(90.0, 1.9, True) and after[3][2:] == (1.0, 0.0)
        assert after[2] == before[2] and after[2][2] > 0
        assert renderer.ready(view, PlrComp.Pos.GetPos(), dimension)
        view.draw(100.125, True, 0, 0.0, ())
        assert view.uniforms == after
        return {'ok': True, 'rotation': 90, 'zoom': 190, 'ignore_input': args['ignore'], 'uniforms': len(after)}
    finally:
        del renderer.screens[screen_id]


def run_track_screen_case(anchor, tilt=0.0):
    """
    MCDK 自检：在游玩支点已远离起点时绘制起始区的大视野棋盘。
    """
    from ..common.constant import BeatGrade, ClientModule, ScreenMode
    from ..modules.arcade.layout import screen_center
    from ..modules.renderer.view import ScreenView
    from ..nuoyanlib import client as nyl
    from ..nuoyanlib.client import LvComp, PlrComp

    position = (8, 0)
    magnification = 2.0
    chart = Chart("adrb_scripts.lib.charts.test_chart11", dict(
        CHART,
        settings=dict(CHART['settings'], relative_to="Global", position=position, rotation=tilt, zoom=200,
                      pulse_on_floor=False, camera_rotation_target="Arcade"),
        actions=tuple(action for action in CHART['actions'] if action['event_type'] != "MoveCamera"),
    ))
    step = 420
    at = chart.arcs[step].start + 0.02
    dimension = LvComp.Game.GetCurrentDimension()
    state = {
        'id': "mcdk-full-track", 'run': 1, 'anchor': anchor, 'dimension': dimension,
        'mode': ScreenMode.PLAY, 'step': step, 'first_step': 0, 'grade': BeatGrade.NONE,
        'wrong_input': (), 'x_score': 0, 'menu': (0, 0, 0, 0),
    }
    clock = {'start': 100.0, 'origin': 0.0, 'menu_at': 0.0, 'center': screen_center(anchor), 'yaw': 0}
    view = ScreenView(state, clock, BoardChart(chart), 100.0 + at, CameraTrack(chart))
    frame = view.frame(100.0 + at, 0.0, None)
    assert frame[0][2] == pack_camera_word(tilt, magnification, True)
    assert frame[2][:2] == tuple(axis * view.board.chart.layout.tile_size for axis in chart.tiles[step])
    assert frame[2][2] > 0
    renderer = nyl.get_system(ClientModule.Renderer.value[0])
    assert renderer.ready(view, PlrComp.Pos.GetPos(), dimension)
    view.draw(100.0 + at, True, 0, 0.0, ())
    assert view.uniforms == frame

    # 返回理论可见的砖及其 UV，供截图回归时取样。
    radians = math.radians(tilt)
    cosine, sine = math.cos(radians), math.sin(radians)
    visible = []
    for floor, (x, y) in enumerate(chart.tiles):
        dx, dy = x - position[0], y - position[1]
        u = 0.5 + (dx * cosine + dy * sine) * (0.112 / 1.5 / magnification)
        v = 0.515 - (-dx * sine + dy * cosine) * (0.112 / magnification)
        if 0.065 < u < 0.935 and 0.24 < v < 0.79:
            visible.append((floor, round(u, 4), round(v, 4)))
    assert len(visible) > 12 and all(abs(floor - step) > 8 for floor, _, _ in visible)
    return {'ok': True, 'step': step, 'rotation': tilt, 'centers': visible}
