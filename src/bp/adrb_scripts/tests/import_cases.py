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


def run_import_timing_cases(import_module):
    """
    离线／MCDK 自检：按原版指挥器的首拍时刻验证独立倒数和音源内置倒数。
    """
    expected = (0.176, 0.0, 1.558)
    embedded = (3,)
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
        if number == 3:
            assert abs(chart.song_origin(175) - 47.58925) < 1.0e-9
    return {'ok': True, 'charts': 3, 'embedded_countdowns': len(embedded), 'checkpoints': checkpoints}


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
