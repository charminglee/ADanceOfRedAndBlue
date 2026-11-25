# -*- coding: utf-8 -*-


import math
from bisect import bisect_right

from ..lib.chart import Chart
from ..lib.charts.copper_circuit import CHART as COPPER_CIRCUIT
from ..lib.charts.test_chart2 import CHART
from ..modules.renderer.board import BoardChart, BoardLayer
from ..modules.renderer.camera.cues import CameraTrack
from ..modules.renderer.camera.easing import EASE_NAMES, ease_value
from ..modules.renderer.camera.hitboxes import CameraHitboxes
from ..modules.renderer.camera.motion import CameraMotion
from ..modules.renderer.packing import pack_camera_word


def _chart(actions, settings=None, decorations=()):
    config = {'bpm': 120, 'song_filename': "camera_cases.ogg", 'countdown_ticks': 0, 'pulse_on_floor': False}
    config.update(settings or {})
    return Chart(__name__, {
        'angle_data': (0,) * 8, 'settings': config, 'actions': actions, 'camera_decorations': decorations,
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
    pose, angle, zoom = cam.frame(0.25, 1, True, ())
    assert pose == (2.5, 3.0)
    _close(angle, 37.5)
    _close(zoom, 1.0625)
    pose, angle, zoom = cam.frame(0.5, 2, True, ())
    assert pose == (3.0, 3.0)
    _close(angle, 45.0)
    _close(zoom, 1.5)
    assert cam.frame(1.25, 3, True, ()) == ((4.5, 4.0), 67.5, 2.0)
    assert cam.frame(1.5, 4, True, ()) == ((8.0, 2.0), 540.0, 2.0)
    assert cam.frame(2.0, 5, True, ()) == ((9.0, 4.0), -30.0, 2.0)
    assert cam.frame(3.0, 7, True, ()) == ((7.0, 1.0), -30.0, 2.0)
    assert cam.frame(3.5, 8, True, ())[-1] == 0.0

    # 续玩重建相交的旧补间，在当前砖入场前保持同一时刻。
    resumed = CameraMotion(track, 3)
    assert resumed.frame(-10.0, 3, True, ()) == ((4.0, 4.0), 60.0, 2.0)
    legacy = CameraMotion(CameraTrack(_chart((
        _move(0, relative_to="Global", position=(2, 3)), _move(1, position=(1, 0)),
    ), {'legacy_cam_relative_to': True})), 0)
    assert legacy.frame(1.0, 2, True, ())[0] == (3.0, 3.0)

    # 新砖的 Tile 参考填充缺轴。同一砖重复指定 Tile 时保留未写轴。
    partial = CameraMotion(CameraTrack(_chart((
        _move(1, relative_to="Tile", position=(1, 4)),
        _move(1, angle_offset=90, relative_to="Tile", position=(2, None)),
        _move(2, relative_to="Tile", position=(2, None)),
    ))), 0)
    assert partial.frame(0.25, 1, True, ())[0] == (3.0, 4.0)
    assert partial.frame(0.5, 2, True, ())[0] == (4.0, 0.0)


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
    _close(full.frame(track.entries[2], 2, True, ())[2], 1.8125)
    _close(minimum.frame(track.entries[2], 2, True, ())[2], 4.0)
    _close(minimum.frame(track.entries[3], 3, True, ())[2], 3.0)
    start = track.entries[4]
    full.frame(start, 4, True, ())
    assert full.shake.value(start) == (0.0, 0.0)
    assert math.hypot(*full.shake.value(start + 0.25)) > 0.01
    assert full.shake.value(start + 0.5) == (0.0, 0.0)
    minimum.frame(start + 0.25, 4, True, ())
    assert minimum.shake is None

    pulse = CameraMotion(CameraTrack(_chart((), {'pulse_on_floor': True})), 0)
    assert pulse.frame(0.0, 1, True, ()) == ((0.0, 0.0), 0.0, 0.96)
    assert pulse.frame(0.5, 1, True, ()) == ((0.5, 0.0), 0.0, 0.98)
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
        _move(3, event_tag="collider", relative_to="Global", position=(7, 3)),
        {'event_type': "MoveDecorations", 'floor': 3, 'tag': "area", 'duration': 0,
         'position_offset': (-3.0, 0)},
    ), decorations=({
        'floor': 3, 'position': (3, 0), 'tag': "area", 'hitbox_event_tag': "collider", 'size': (0.6, 0.6),
        'hitbox_target_planet': "Center", 'hitbox_trigger_type': "PerTouch",
    },))
    track = CameraTrack(chart)
    hitboxes = CameraHitboxes(track)
    cam = CameraMotion(track, 0, hitboxes=hitboxes)
    assert cam.input("Down", ("Action1",), -0.01) == (False, False)
    assert cam.input("Down", ("Action2",), 0.1) == (False, False)
    assert cam.input("Down", ("Action1",), 0.1) == (True, True)
    assert len(cam.pending) == 3
    planets = ((0.0, 0.0), (1.0, 0.0))
    _close(cam.frame(0.1, 1, True, planets)[2], 1.7)
    cam.judgment(1, 2, 0, 0.51)
    assert cam.frame(0.75, 2, True, planets)[1] == 0.0
    assert cam.frame(0.77, 2, True, planets)[1] == 35.0
    cam.judgment(2, 2, 7, 0.8)
    assert cam.frame(0.8, 2, False, planets)[1] == 90.0
    assert cam.frame(1.0, 3, True, ((3.0, 0.0), (4.0, 0.0)))[0] == (7.0, 3.0)
    assert not list(hitboxes.contacts(1.1, ((3.0, 0.0), (4.0, 0.0)), ((0, 0), 0, 1), 1))
    assert CameraMotion(track, 2).frame(-1.0, 2, True, ())[2] == 2.1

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
    assert camera.frame(1.1, 3, True, ())[0] == (4.0, 0.0)


def run_camera_cases():
    """
    MCDK 自检：验证镜头通道、时间轴、续玩、触发器及 test_chart2 的所有帧。
    """
    _channels()
    _timing_and_vfx()
    _triggers()

    chart = Chart("adrb_scripts.lib.charts.test_chart2", CHART)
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
        focus, rotation, zoom = camera.frame(at, step, True, frame.planets)
        assert frame.track[:2] == chart.tiles[step]
        assert all(not math.isnan(value) and not math.isinf(value) for value in frame.orbit + focus + (zoom,))
        assert zoom > 0 and pack_camera_word(rotation, zoom, True, 2) > 0
        zooms.add(round(zoom, 2))
        frames += 1
    assert len(zooms) > 50
    return {'ok': True, 'move_camera': 96, 'frames': frames, 'eases': len(EASE_NAMES), 'zoom_samples': len(zooms)}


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
    reference = Chart("adrb_scripts.lib.charts.copper_circuit", dict(
        COPPER_CIRCUIT,
        settings=dict(COPPER_CIRCUIT['settings'], countdown_ticks=0, pulse_on_floor=False),
        actions=COPPER_CIRCUIT['actions'] + actions,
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
        before = view.frame(100.05, True, 0, 0.0, ())
        assert before[0][2] == pack_camera_word(90.0, 1.5, True, 0)
        args = {'id': screen_id, 'run': 1, 'elapsed': 0.1, 'edge': "Down", 'targets': ("Action1",),
                'ignore': False, 'matched': False}
        arcade.BroadcastEvent(ClientEvent.AdrbCameraInput, args)
        assert args['ignore'] and args['matched']
        after = view.frame(100.125, True, 0, 0.0, ())
        assert after[0][2] == pack_camera_word(90.0, 1.9, True, 0) and after[3][2:] == (1.0, 0.0)
        assert after[2] == before[2] and after[2][2] > 0
        assert view.background.ready(PlrComp.Pos.GetPos(), dimension)
        view.background.draw(after)
        assert view.background.uniforms == after
        return {'ok': True, 'rotation': 90, 'zoom': 190, 'ignore_input': args['ignore'], 'uniforms': len(after)}
    finally:
        del renderer.screens[screen_id]


def run_track_screen_case(anchor, tilt=0.0):
    """
    MCDK 自检：在游玩支点已远离起点时绘制起始区的大视野棋盘。
    """
    from ..common.constant import BeatGrade, ScreenMode
    from ..modules.arcade.layout import screen_center
    from ..modules.renderer.view import ScreenView
    from ..nuoyanlib.client import LvComp, PlrComp

    position = (8, 0)
    magnification = 2.0
    chart = Chart("adrb_scripts.lib.charts.test_chart2", dict(
        CHART,
        settings=dict(CHART['settings'], relative_to="Global", position=position, rotation=tilt, zoom=200,
                      pulse_on_floor=False),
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
    frame = view.frame(100.0 + at, True, 0, 0.0, ())
    assert frame[0][2] == pack_camera_word(tilt, magnification, True, 0)
    assert frame[2][:2] == chart.tiles[step] and frame[2][2] > 0
    assert view.background.ready(PlrComp.Pos.GetPos(), dimension)
    view.background.draw(frame)
    assert view.background.uniforms == frame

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
