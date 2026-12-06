# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


from ..lib.chart import Chart
from ..common.constant import BeatGrade, ScreenMode
from ..modules.arcade.rhythm import MULTIPRESS_WINDOW, RhythmRun, is_hit
from ..modules.arcade.session import apply_judgment, initial_run, start_run
from ..modules.renderer.board.board import BoardChart


FIXTURE = {
    'angle_data': (0, 37.25, 999, 90, 0, 270, 270),
    'settings': {'bpm': 120, 'song_filename': "chart_cases.ogg"},
    'actions': (
        {'floor': 1, 'event_type': "SetSpeed", 'speed_type': "bpm", 'beats_per_minute': 150},
        {'floor': 1, 'event_type': "SetSpeed", 'speed_type': "multiplier", 'bpm_multiplier': 2, 'angle_offset': 60},
        {'floor': 3, 'event_type': "Twirl"},
        {'floor': 3, 'event_type': "Pause", 'duration': 2, 'countdown_ticks': 1},
        {'floor': 3, 'event_type': "Checkpoint", 'tile_offset': 1},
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
    assert chart.arcs[4].sweep == -90.0
    assert len(BoardChart(chart).track) == chart.length + 1
    try:
        Chart("adrb_scripts.tests.chart_cases_hold", {
            'angle_data': (0, 0),
            'settings': {'bpm': 120, 'song_filename': "chart_cases.ogg"},
            'actions': ({'floor': 0, 'event_type': "Hold", 'duration': 1},),
        })
    except ValueError:
        pass
    else:
        raise AssertionError("Hold event should be rejected")

    # 依次跨中旋、停顿，在客户端计分并登记检查点。
    screen = initial_run()
    start_run(screen, chart, True, 0.0)
    run = RhythmRun(chart, screen['first_step'])
    for step in (0, 1, 3, 4, 5, 6):
        if step == 3:
            assert run.update(wait.start + 0.2 - run.origin, True) == BeatGrade.NONE
        at = chart.arcs[step].target - run.origin
        grade = run.update(at, True)
        assert grade == BeatGrade.X_PERFECT
        apply_judgment(screen, run, grade)
    assert screen['mode'] == ScreenMode.CLEAR and screen['x_score'] == 12
    assert screen['checkpoint'] == 4 and screen['checkpoint_score'] == 4

    # 从检查点续玩后漏拍触发失败，并保留检查点状态。
    start_run(screen, chart, False, 0.0)
    run = RhythmRun(chart, screen['first_step'])
    assert run.step == 4 and screen['x_score'] == 4
    opening = chart.arcs[4].target - run.origin
    apply_judgment(screen, run, run.update(opening, True))
    at = chart.arcs[5].target - run.origin + chart.arcs[5].beat * 2.0
    grade = run.update(at)
    assert grade == BeatGrade.MISS
    apply_judgment(screen, run, grade)
    assert screen['mode'] == ScreenMode.FAIL and screen['elapsed'] == at
    assert screen['checkpoint'] == 4 and screen['checkpoint_score'] == 4 and screen['x_score'] == 6
    return {'ok': True, 'manual_hits': 6, 'checkpoint': 4, 'score': 12}


def run_timed_input_cases():
    """
    开发期自检：验证固定多按窗口和密集转角豁免的事件顺序。
    """
    chart = Chart("adrb_scripts.tests.timed_input", {
        'angle_data': (0, 0, 0, 0, 0, 0),
        'settings': {'bpm': 600, 'countdown_ticks': 0, 'song_filename': "timed_input.ogg"},
    })
    # 同样的两个按下跨过不同渲染帧时，分档和多按反馈一致。
    grades = []
    for fps in (30, 60, 120):
        run = RhythmRun(chart, 0)
        frame = 0
        for at in (0.040, 0.052):
            while frame / float(fps) < at:
                run.update(frame / float(fps))
                frame += 1
            grade = run.update(at, True)
        assert is_hit(grade) and run.feedback_grade == BeatGrade.MULTIPRESS
        grades.append(grade)
    assert len(set(grades)) == 1

    for delta, multi in ((MULTIPRESS_WINDOW, True), (MULTIPRESS_WINDOW + 0.001, False)):
        run = RhythmRun(chart, 0)
        run.update(0.040, True)
        run.update(0.040 + delta, True)
        assert (run.feedback_grade == BeatGrade.MULTIPRESS) == multi
    dense = Chart("adrb_scripts.tests.timed_input", {
        'angle_data': (0, 160, 160, 160, 160, 160),
        'settings': {'bpm': 600, 'countdown_ticks': 0, 'song_filename': "timed_input.ogg"},
    })
    run = RhythmRun(dense, 0)
    run.update(dense.arcs[0].target, True)
    run.update(dense.arcs[1].target, True)
    assert run.feedback_grade == BeatGrade.X_PERFECT
    return {'ok': True, 'fps': (30, 60, 120)}
