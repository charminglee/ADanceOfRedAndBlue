# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


from ..common.worlds import WORLDS
from ..lib.chart import Chart, load_chart
from ..modules.renderer.camera.cues import CameraTrack
from ..modules.renderer.camera.motion import CameraMotion


def run_import_tagged_camera_cases(import_module):
    """
    离线／MCDK 自检：用第五张真实谱面验证标签调度、空轴和相对位置。
    """
    chart = load_chart("adrb_scripts.lib.charts.test_chart5", import_module)
    track = CameraTrack(chart)
    camera = CameraMotion(track, chart.first_step)
    assert len(track.automatic) == 24
    assert len(track.tagged['CAMERA']) == 23
    assert not track.input_cues and not track.condition_floors
    beat = 60.0 / 170
    first = 1.453 + beat / 180
    assert camera.frame(first, 1)[0] == (2.5, 2.0)
    focus = camera.frame(first + 5 * beat, 1)[0]
    assert abs(focus[0] - (2.5 + 2.489)) < 1e-8
    # 后续 X 轴相对移动不覆盖同时执行的 Y 轴动画。
    focus = camera.frame(first + 12.5 * beat, 1)[0]
    assert abs(focus[0] - (2.5 + 2.489 + 11.58617 / 2)) < 1e-8
    focus = camera.frame(first + 60 * beat, 1)[0]
    assert abs(focus[0] - (2.5 + 2.489 + 11.58617 + 15.44822 * 2)) < 1e-8
    assert abs(focus[1] - 14.0) < 1e-8
    return {'ok': True, 'camera_events': 23, 'focus_after_60_beats': focus}


def run_import_timing_cases(import_module):
    """
    离线／MCDK 自检：按原版指挥器的首拍时刻验证独立倒数和音源内置倒数。
    """
    expected = (
        1.63, 1.5, 0.176, 2.823529411764706, 1.453, 1.3577142714285713,
        0.0, 1.2, 1.7142857142857142, 0.0, 0.0, 1.558,
    )
    embedded = (1, 2, 4, 6, 8, 9, 12)
    checkpoints = 0
    for number, ((_, path), first_hit) in enumerate(zip(WORLDS[0]['charts'], expected), 1):
        chart = load_chart(path, import_module)
        assert abs(chart.arcs[0].target - first_hit) < 1.0e-9, number
        assert chart.separate_countdown_time == (number not in embedded)
        if number in embedded:
            assert not chart.count_in_cues(chart.first_step)
        else:
            assert len(chart.count_in_cues(chart.first_step)) == 4
        for checkpoint in chart.checkpoints:
            arc = chart.arcs[checkpoint]
            cues = chart.count_in_cues(checkpoint)
            assert len(cues) == 4
            assert abs(cues[-1] + arc.initial_beat - arc.target) < 1.0e-9
            preroll = arc.motion_start - 4 * arc.initial_beat
            assert abs(chart.song_origin(checkpoint) - preroll) < 1.0e-9
            checkpoints += 1
        if number == 12:
            assert abs(chart.song_origin(175) - 47.58925) < 1.0e-9
    return {'ok': True, 'charts': 12, 'embedded_countdowns': len(embedded), 'checkpoints': checkpoints}


def run_import_floor_rotation_cases(import_module):
    """
    自检旧场景转镜的命中时刻、过渡、结算和续关。
    """
    results = {}
    for number, floor in ((2, 87), (6, 148)):
        path = WORLDS[0]['charts'][number - 1][1]
        chart = load_chart(path, import_module)
        track = CameraTrack(chart)
        assert track.floor_rotations == {floor: 180.0}
        camera = CameraMotion(track, chart.first_step)
        hit = track.entries[floor] + 0.05

        # 理论拍点已过，实际落砖前角度仍为零。
        assert camera.frame(hit - 0.01, floor - 1)[1] == 0.0
        camera.judgment(floor - 1, floor, 0, hit)
        assert camera.frame(hit, floor)[1] == 0.0
        next_hit = hit + 0.25
        assert camera.frame(next_hit, floor)[1] == 0.0
        assert abs(camera.player_effect[1] + 9.0) < 1.0e-9

        # 下一个零度砖会从 9 度继续补间，检查点则直接用目标角。
        camera.judgment(floor, floor + 1, 0, next_hit)
        finish_time = next_hit + 0.25
        finish = camera.frame(finish_time, floor + 1)
        assert finish[1] == 0.0 and abs(camera.player_effect[1] + 17.55) < 1.0e-9
        focus, angle, zoom = camera.frame(finish_time, floor + 1, clear_age=5.0)
        assert (focus, angle, zoom) == finish and camera.player_effect[1] == -180.0
        results[number] = camera.player_effect[1]
        if number == 6:
            assert 191 in chart.checkpoints
            resumed = CameraMotion(track, 191)
            assert resumed.frame(chart.song_origin(191), 191)[1] == 0.0
            assert resumed.player_effect[1] == -180.0
    return {'ok': True, 'player_rotations': results, 'checkpoint_191': -180.0}


def run_import_camera_cases():
    """
    离线／MCDK 自检：验证场景镜头尺寸、命中触发的冲击以及恢复跟随。
    """
    chart = Chart(__name__, {
        'angle_data': (0, 0, 0, 0, 0),
        'settings': {
            'bpm': 120, 'song_filename': "import_camera.ogg", 'camera_size': 7,
            'pulse_magnitude': 0, 'follow_speed_changes': False,
            'camera_rotation_target': "Arcade",
        },
        'actions': (
            {'floor': 1, 'event_type': "JerkCamera", 'size': 3, 'should_skew_angle': True},
            {'floor': 3, 'event_type': "RestoreCamera"},
        ),
    })
    track = CameraTrack(chart)
    camera = CameraMotion(track, 0)
    assert not track.automatic and len(track.hit_cues) == 2
    assert camera.frame(0, 0) == ((0, 0), 0, 1.4)

    # 已到理论触发时刻但未落砖，镜头仍保持跟随；命中后才锁定并收缩。
    assert camera.following
    camera.judgment(0, 1, 0, 0.05)
    assert camera.frame(0.05, 1) == ((1, 0), 2.5, 0.6)
    assert not camera.following
    focus, rotation, zoom = camera.frame(0.55, 1)
    assert focus == (1, 0) and rotation == 3.75 and abs(zoom - 0.57) < 1.0e-9

    camera.judgment(1, 3, 0, 1.05)
    assert camera.frame(1.05, 3) == ((1, 0), 0, 1.4)
    assert camera.frame(1.55, 3) == ((2, 0), 0, 1.4)
    assert camera.frame(2.05, 3) == ((3, 0), 0, 1.4)
    assert camera.following and camera.pulsing
    return {'ok': True, 'camera_size': 7, 'hit_effects': 2}
