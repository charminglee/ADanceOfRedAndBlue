# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


from mod.common.minecraftEnum import KeyBoardType

from ..lib.chart import Chart
from ..common.constant import BeatGrade, ScreenMode
from ..modules.arcade.rhythm import MULTIPRESS_WINDOW, RhythmRun, is_hit
from ..modules.arcade.screen_state import initial_run
from ..modules.arcade.session import apply_judgment, start_run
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
        {'floor': 4, 'event_type': "Hold", 'duration': 1},
        {'floor': 5, 'event_type': "Hold", 'duration': 0},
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
    assert len(BoardChart(chart).track) == chart.length + 1

    # 依次跨中旋、停顿、连续长按，在客户端计分并登记检查点。
    screen = initial_run()
    start_run(screen, chart, True, 0.0)
    run = RhythmRun(chart, screen['first_step'])
    for step, key, pressed, released in (
        (0, KeyBoardType.KEY_A, True, False),
        (1, KeyBoardType.KEY_A, True, False),
        (3, KeyBoardType.KEY_A, True, False),
        (4, KeyBoardType.KEY_B, True, False),
        (5, KeyBoardType.KEY_B, False, True),
        (6, KeyBoardType.KEY_A, True, False),
    ):
        if step == 3:
            assert run.update(wait.start + 0.2 - run.origin, True, key=KeyBoardType.KEY_C) == BeatGrade.NONE
        at = chart.arcs[step].target - run.origin
        if step == 5:
            assert run.update(at, True, key=KeyBoardType.KEY_C) == BeatGrade.NONE
        grade = run.update(at, pressed, key=key, released=released)
        assert grade == BeatGrade.X_PERFECT
        apply_judgment(screen, run, grade)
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
        assert run.update(at, True, key=KeyBoardType.KEY_A) == BeatGrade.X_PERFECT
    early = chart.arcs[4].motion_start + 0.05 - run.origin
    assert run.update(early, key=KeyBoardType.KEY_A, released=True) == BeatGrade.MISS

    run = RhythmRun(chart, screen['first_step'])
    opening = chart.arcs[4].target - run.origin
    apply_judgment(screen, run, run.update(opening))
    at = chart.arcs[5].target - run.origin + chart.arcs[5].beat * 2.0
    grade = run.update(at)
    assert grade == BeatGrade.MISS
    apply_judgment(screen, run, grade)
    assert screen['mode'] == ScreenMode.FAIL and screen['elapsed'] == at
    assert screen['checkpoint'] == 4 and screen['checkpoint_score'] == 4 and screen['x_score'] == 6
    return {'ok': True, 'manual_hits': 6, 'checkpoint': 4, 'score': 12}


def run_timed_input_cases():
    """
    开发期自检：验证固定多按窗口、密集转角豁免和长按的事件顺序。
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
        for key, at in ((KeyBoardType.KEY_A, 0.040), (KeyBoardType.KEY_B, 0.052)):
            while frame / float(fps) < at:
                run.update(frame / float(fps))
                frame += 1
            grade = run.update(at, True, key=key)
        assert is_hit(grade) and run.feedback_grade == BeatGrade.MULTIPRESS
        grades.append(grade)
    assert len(set(grades)) == 1

    for delta, multi in ((MULTIPRESS_WINDOW, True), (MULTIPRESS_WINDOW + 0.001, False)):
        run = RhythmRun(chart, 0)
        run.update(0.040, True, key=KeyBoardType.KEY_A)
        run.update(0.040 + delta, True, key=KeyBoardType.KEY_B)
        assert (run.feedback_grade == BeatGrade.MULTIPRESS) == multi
    dense = Chart("adrb_scripts.tests.timed_input", {
        'angle_data': (0, 160, 160, 160, 160, 160),
        'settings': {'bpm': 600, 'countdown_ticks': 0, 'song_filename': "timed_input.ogg"},
    })
    run = RhythmRun(dense, 0)
    run.update(dense.arcs[0].target, True, key=KeyBoardType.KEY_A)
    run.update(dense.arcs[1].target, True, key=KeyBoardType.KEY_B)
    assert run.feedback_grade == BeatGrade.X_PERFECT

    holds = Chart("adrb_scripts.tests.timed_input", {
        'angle_data': (0, 0, 0, 0),
        'settings': {'bpm': 120, 'countdown_ticks': 0, 'song_filename': "timed_input.ogg"},
        'actions': (
            {'floor': 1, 'event_type': "Hold", 'duration': 1},
            {'floor': 2, 'event_type': "Hold", 'duration': 0},
        ),
    })
    run = RhythmRun(holds, 0)
    assert run.update(0.0, True, key=KeyBoardType.KEY_A) == BeatGrade.X_PERFECT
    assert run.update(0.010, True, key=KeyBoardType.KEY_B) == BeatGrade.NONE
    assert run.update(0.020, key=KeyBoardType.KEY_A, released=True) == BeatGrade.NONE
    assert run.hold_keys == {KeyBoardType.KEY_B}
    assert run.update(holds.arcs[1].target, True, key=KeyBoardType.KEY_C) == BeatGrade.X_PERFECT
    assert run.update(holds.arcs[1].target + 0.010, key=KeyBoardType.KEY_B, released=True) == BeatGrade.NONE
    assert run.update(holds.arcs[2].target, key=KeyBoardType.KEY_C, released=True) == BeatGrade.X_PERFECT
    run = RhythmRun(holds, 0)
    run.update(0.0, True, key=KeyBoardType.KEY_A)
    assert run.update(0.006, key=KeyBoardType.KEY_A, released=True) == BeatGrade.MISS
    assert run.update(0.012, True, key=KeyBoardType.KEY_B) == BeatGrade.NONE
    return {'ok': True, 'fps': (30, 60, 120), 'hold': True}
