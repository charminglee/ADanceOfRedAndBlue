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
        'resume_audio': True,
        'audio_segments': (
            (0, "adrb.chart.copper_circuit.0"),
            (12, "adrb.chart.copper_circuit.12"),
            (24, "adrb.chart.copper_circuit.24"),
            (36, "adrb.chart.copper_circuit.36"),
            (48, "adrb.chart.copper_circuit.48"),
            (60, "adrb.chart.copper_circuit.60"),
            (72, "adrb.chart.copper_circuit.72"),
            (84, "adrb.chart.copper_circuit.84"),
        ),
    },
    'actions': (
        {'floor': 18, 'event_type': "Twirl"},
        {'floor': 24, 'event_type': "Checkpoint"},
        {'floor': 31, 'event_type': "Twirl"},
        {'floor': 36, 'event_type': "SetSpeed", 'speed_type': "bpm", 'beats_per_minute': 165},
        {'floor': 48, 'event_type': "Checkpoint"},
        {'floor': 57, 'event_type': "Twirl"},
        {'floor': 60, 'event_type': "SetSpeed", 'speed_type': "bpm", 'beats_per_minute': 150},
        {'floor': 72, 'event_type': "Checkpoint"},
        {'floor': 77, 'event_type': "Twirl"},
    ),
}
