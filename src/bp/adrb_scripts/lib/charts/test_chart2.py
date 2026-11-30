# -*- coding: utf-8 -*-
# 由 tools/convert_chart.py 生成。


CHART = {
    'angle_data': (
        0, 0, 0, 0, 270, 270, 270, 270, 0, 0, 0, 0,
        270, 270, 270, 270, 0, 0, 0, 0, 270, 270, 270, 270,
        0, 0, 0, 0, 0, 90, 90, 90, 0, 0, 0, 0,
        270, 270, 270, 270, 0, 0, 0, 0, 270, 270, 270, 270,
        0, 0, 0, 0, 270, 270, 270, 270, 0, 0, 0, 0,
        90, 90, 90, 90, 0, 0, 0, 0, 0, 0, 0, 0,
        0, 0, 0, 0, 0, 0, 0, 0, 0, 90, 90, 90,
        90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90,
        90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90, 90,
        90, 90, 90, 90, 90, 180, 180, 180, 180, 90, 90, 90,
        90, 180, 180, 180, 180, 90, 90, 90, 90, 180, 180, 180,
        180, 90, 90, 90, 90, 180, 180, 180, 180, 180, 270, 270,
        270,
    ),
    'settings': {
        'bpm': 160.0,
        'artist': "Hafiz Azman",
        'offset': 0.0,
        'countdown_ticks': 4,
        'separate_countdown_time': False,
        'relative_to': "Player",
        'position': [0, 0],
        'rotation': 0,
        'zoom': 100,
        'pulse_on_floor': True,
        'start_cam_low_vfx': False,
        'legacy_cam_relative_to': False,
        'camera_size': 5.0,
        'pulse_magnitude': 0.1,
        'follow_speed_changes': False,
        'tile_shape': "Long",
        'track_style': "Standard",
        'stick_to_floors': True,
        'audio_segment_timing': "entry",
        'audio_segments': (
            (0, "adrb.chart.test_chart2.0"),
        ),
    },
    'actions': (
        {
            'floor': 65,
            'event_type': "SetSpeed",
            'speed_type': "bpm",
            'beats_per_minute': 40.0,
            'angle_offset': 0,
        },
        {
            'floor': 69,
            'event_type': "SetSpeed",
            'speed_type': "bpm",
            'beats_per_minute': 80.0,
            'angle_offset': 0,
        },
        {
            'floor': 73,
            'event_type': "SetSpeed",
            'speed_type': "bpm",
            'beats_per_minute': 160.0,
            'angle_offset': 0,
        },
        {
            'floor': 87,
            'event_type': "RotateCamera",
            'rotation': 180.0,
        },
        {
            'floor': 17,
            'angle_offset': 0.0,
            'event_type': "SetCameraPulse",
            'magnitude': 0.30000001192092896,
        },
    ),
}
