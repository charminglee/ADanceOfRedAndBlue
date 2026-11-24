# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


CHART = {
    'angle_data': (
        0, 0, 0, 0, 90, 0, 90, 0, 0, 270, 270, 0,
        0, 90, 0, 90, 0, 0, 270, 0, 270, 0, 0, 0,
        0, 0, 270, 270, 0, 0, 90, 0, 0, 90, 0, 0,
        0, 90, 0, 0, 270, 0, 0, 90, 0, 270, 270, 0,
        0, 0, 270, 0, 90, 0, 0, 0, 90, 0, 270, 0,
        0, 90, 0, 90, 0, 270, 0, 0, 270, 0, 90, 0,
        0, 90, 0, 270, 0, 0, 90, 0, 0, 0, 270, 0,
        0, 0, 270, 0, 0, 90, 90, 0, 270, 0, 0, 0,
    ),
    'settings': {
        'bpm': 150,
        'audio_segments': (
            (0, "adrb.circuit_01"),
            (12, "adrb.circuit_02"),
            (24, "adrb.circuit_03"),
            (36, "adrb.circuit_04"),
            (48, "adrb.circuit_05"),
            (60, "adrb.circuit_06"),
            (72, "adrb.circuit_07"),
            (84, "adrb.circuit_08"),
        ),
    },
    'actions': (
        {'floor': 18, 'event_type': "twirl"},
        {'floor': 24, 'event_type': "checkpoint"},
        {'floor': 31, 'event_type': "twirl"},
        {'floor': 36, 'event_type': "set_speed", 'speed_type': "bpm", 'beats_per_minute': 165},
        {'floor': 48, 'event_type': "checkpoint"},
        {'floor': 57, 'event_type': "twirl"},
        {'floor': 60, 'event_type': "set_speed", 'speed_type': "bpm", 'beats_per_minute': 150},
        {'floor': 72, 'event_type': "checkpoint"},
        {'floor': 77, 'event_type': "twirl"},
    ),
}
