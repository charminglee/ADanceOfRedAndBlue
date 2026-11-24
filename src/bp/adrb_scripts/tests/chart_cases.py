# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


from ..common.chart import Chart
from ..common.constant import BeatGrade, ScreenMode
from ..modules.arcade.rhythm import RhythmRun
from ..modules.arcade.session import accept_judgment, initial_run, start_run
from ..modules.renderer.board import BoardChart


FIXTURE = {
    'angle_data': (0, 37.25, 999, 90, 0, 270, 270),
    'settings': {'bpm': 120, 'song_filename': "chart_cases.ogg"},
    'actions': (
        {'floor': 1, 'event_type': "set_speed", 'speed_type': "bpm", 'beats_per_minute': 150},
        {'floor': 1, 'event_type': "set_speed", 'speed_type': "multiplier", 'bpm_multiplier': 2, 'angle_offset': 60},
        {'floor': 3, 'event_type': "twirl"},
        {'floor': 3, 'event_type': "pause", 'duration': 2, 'countdown_ticks': 1},
        {'floor': 3, 'event_type': "checkpoint", 'tile_offset': 1},
        {'floor': 4, 'event_type': "hold", 'duration': 1},
        {'floor': 5, 'event_type': "hold", 'duration': 0},
    ),
}


def run_chart_cases():
    """
    开发期自检：经由正式谱面、判定和结算函数验证相邻机制的衔接。
    """
    chart = Chart("adrb_scripts.tests.chart_cases", FIXTURE)
    assert abs(chart.arcs[1].target - (60.0 / 450 + 82.75 / 900)) < 1e-9
    assert abs(chart.arcs[2].target - chart.arcs[1].target) < 1e-9
    assert abs(chart.tiles[3][0] - chart.tiles[1][0]) < 1e-9
    assert abs(chart.tiles[3][1] - chart.tiles[1][1]) < 1e-9
    assert chart.next_steps[:4] == [1, 3, 3, 4]
    wait = chart.arcs[3]
    assert wait.clockwise == -1
    assert abs(wait.motion_start - wait.start - 0.4) < 1e-9
    assert wait.phase(wait.start + 0.2) == (wait.heading, 0.0)
    assert chart.checkpoint_targets == {3: 4}
    assert chart.arcs[4].sweep == -450.0
    assert chart.arcs[5].hold == 0
    assert len(BoardChart(chart).windows) == chart.length + 1

    # 依次跨中旋、停顿、连续长按，服务端只计有效输入且在途中登记检查点。
    screen = initial_run()
    start_run(screen, chart, True, 0.0)
    run = RhythmRun(chart, screen['first_step'])
    for step, key, pressed, released in (
        (0, "A", True, False), (1, "A", True, False), (3, "A", True, False),
        (4, "B", True, False), (5, "B", False, True), (6, "A", True, False),
    ):
        if step == 3:
            assert run.update(wait.start + 0.2 - run.origin, True, key="C") == BeatGrade.NONE
        at = chart.arcs[step].target - run.origin
        if step == 5:
            assert run.update(at, True, key="C") == BeatGrade.NONE
        grade = run.update(at, pressed, key=key, released=released)
        assert grade == BeatGrade.X_PERFECT
        assert accept_judgment(screen, chart, run.step, grade, at, pressed, grade, at + screen['start'])
    assert screen['mode'] == ScreenMode.CLEAR and screen['x_score'] == 12
    assert screen['checkpoint'] == 4 and screen['checkpoint_score'] == 4

    # 检查点落在长按头时自动走完首段，后续长按仍要求有效按住。
    start_run(screen, chart, False, 0.0)
    run = RhythmRun(chart, screen['first_step'])
    assert run.step == 4 and screen['x_score'] == 4
    assert run.update(chart.arcs[4].target - run.origin) == BeatGrade.X_PERFECT
    run = RhythmRun(chart, 0)
    for step in (0, 1, 3):
        at = chart.arcs[step].target - run.origin
        assert run.update(at, True, key="A") == BeatGrade.X_PERFECT
    early = chart.arcs[4].motion_start + 0.05 - run.origin
    assert run.update(early, key="A", released=True) == BeatGrade.MISS
    return {'ok': True, 'manual_hits': 6, 'checkpoint': 4, 'score': 12}
