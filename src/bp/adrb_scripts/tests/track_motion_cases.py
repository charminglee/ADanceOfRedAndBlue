# -*- coding: utf-8 -*-

from ..lib.chart import Chart
from ..lib.charts.test_chart3 import CHART as WIND_UP
from ..lib.charts.test_chart11 import CHART as HERACLES
from ..modules.renderer.board.board import BoardChart, BoardLayer
from ..modules.renderer.board.track import CLOCK_ZERO, TRACK_CHART_BASE, TRACK_WORD_BASE, TrackLayout


def run_track_motion_cases():
    """
    离线／MCDK 自检：核对原谱预摆、补间起止与检查点时钟字。
    """
    chart = Chart("adrb_scripts.lib.charts.test_chart3", WIND_UP)
    layout = TrackLayout(chart)
    first, checkpoint = layout.variants
    assert len(chart.track_actions) == 82
    assert layout.half_width == 0.4125 / 1.5
    assert TrackLayout(Chart("adrb_scripts.lib.charts.test_chart11", HERACLES)).half_width == 0.4125 / 1.5
    assert layout.poses[24][2] == -3 and layout.poses[25][2] == 2
    assert layout.poses[24][:2] == chart.tiles[24]
    for floor in (33, 97):
        assert layout.poses[floor][:2] == chart.tiles[floor]  # editor_only
    assert layout.sticking[0] and not layout.sticking[1] and not layout.sticking[160]
    rotation, fade = first[24][2], first[24][5]
    assert (rotation[0].at, rotation[0].initial, rotation[0].target, rotation[0].ease) == (
        layout.entries[24], -8, -3, "OutBack",
    )
    assert abs(rotation[0].end - rotation[0].at - 120.0 / 170.0) < 1.0e-9
    assert fade[0].at == layout.entries[25] and fade[0].target == 0
    assert first[0][0][0].target == chart.tiles[0][0] - 10
    assert 0 not in first[24] and 1 in first[24]
    assert 0 not in first[24] and 0 in checkpoint[29]
    assert checkpoint[29][0][-1].at < layout.entries[96]
    assert checkpoint[29][0][-1].target == layout.poses[29][0] - 10

    board = BoardLayer(BoardChart(chart))
    frame = board.frame(10.0, 24, 0, layout.entries[25] + 2.0, 0, 0, True, ())
    # 星球不跟随跌落的砖，轨道与球共享同一个静态砖位坐标系。
    assert frame.track[:2] == tuple(axis * layout.tile_size for axis in chart.tiles[24])
    assert int(frame.track[2]) // TRACK_WORD_BASE > CLOCK_ZERO
    resume = board.frame(10.0, 96, 96, layout.entries[96] - 0.3, 0, 0, True, ())
    assert int(resume.track[2]) % TRACK_WORD_BASE // TRACK_CHART_BASE == 1

    demo = TrackLayout(Chart("move-track-test", {
        'angle_data': (0, 0, 0, 0), 'settings': {'bpm': 120, 'song_filename': "track-test.ogg"},
        'actions': (
            {'event_type': "PositionTrack", 'floor': 1, 'position_offset': (2, 1), 'scale': 50},
            {'event_type': "PositionTrack", 'floor': 2, 'rotation': 15, 'just_this_tile': True},
            {'event_type': "MoveTrack", 'floor': 2, 'start_tile': (0, "End"), 'end_tile': (1, "Start"),
             'gap_length': 1, 'position_offset': (None, 2), 'scale': (None, 200), 'opacity': 40, 'duration': 4},
            {'event_type': "MoveTrack", 'floor': 3, 'start_tile': (1, "Start"), 'end_tile': (1, "Start"),
             'position_offset': (None, 4), 'duration': 1},
        ),
    }))
    assert demo.poses[1] == (3, 1, 0, 0.5, 0.5, 1)
    assert demo.poses[2][2] == 15 and demo.poses[3][2] == 0
    tracks = demo.variants[0]
    assert not tracks[2] and not tracks[4]
    assert tracks[3][4][0].target == 2 and tracks[3][5][0].target == 0.4 and 3 not in tracks[3]
    assert tracks[1][1][1].initial == 3.0 and tracks[1][1][1].target == 5.0
    assert demo.position(1, tracks[1][1][1].at, 0) == (3, 3)
    return {'ok': True, 'actions': 82, 'checkpoints': layout.checkpoints, 'variants': len(layout.variants)}
