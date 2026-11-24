# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


CHART = {
    'angleData': (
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
        'audioSegments': (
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
        {'floor': 18, 'eventType': "Twirl"},
        {'floor': 24, 'eventType': "Checkpoint"},
        {'floor': 31, 'eventType': "Twirl"},
        {'floor': 36, 'eventType': "SetSpeed", 'speedType': "Bpm", 'beatsPerMinute': 165},
        {'floor': 48, 'eventType': "Checkpoint"},
        {'floor': 57, 'eventType': "Twirl"},
        {'floor': 60, 'eventType': "SetSpeed", 'speedType': "Bpm", 'beatsPerMinute': 150},
        {'floor': 72, 'eventType': "Checkpoint"},
        {'floor': 77, 'eventType': "Twirl"},
    ),
}
