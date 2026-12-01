# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


import math

from .chart_cases import FIXTURE
from ..common.constant import BeatGrade, ScreenMode
from ..common.worlds import WORLD_CHARTS, WORLD_IDS
from ..lib.chart import Chart
from ..modules.arcade.calibration import BEAT, CalibrationPhase, CalibrationRank, CalibrationRun, _round_even
from ..modules.arcade.config import FAIL_ANIMATION_DURATION
from ..modules.arcade.rhythm import RhythmRun
from ..modules.arcade.screen_state import initial_run
from ..modules.arcade.session import start_run
from ..modules.renderer.board.board import BoardChart
from ..modules.particle.ui.calibration import CalibrationUI, MARKS
from ..modules.particle.ui.hud import song_hud
from ..modules.particle.ui.pages import page_buttons
from ..modules.particle.ui.widgets import Canvas
from ..modules.renderer.view import ScreenView


def run_calibration_cases():
    """
    开发期自检：验证桌面校准的边界、退出条件与判定和小球的同步。
    """
    # 十一个稳定输入直接完成，D 档等到第十五个输入。
    fast = CalibrationRun(0.0)
    for beat in range(11):
        assert fast.phase == CalibrationPhase.SAMPLING
        fast.update(fast.start + beat * BEAT + 0.034, True)
    assert fast.phase == CalibrationPhase.COMPLETE and fast.rank == CalibrationRank.S
    assert fast.milliseconds() == fast.milliseconds(saved=True) == 34
    assert abs(fast.continue_at - fast.last_update - 1.0) < 1e-9

    steady = CalibrationRun(0.0)
    for beat in range(15):
        assert steady.phase == CalibrationPhase.SAMPLING
        steady.update(steady.start + beat * BEAT + (0.04 if beat % 2 == 0 else 0.12), True)
    assert steady.phase == CalibrationPhase.COMPLETE and steady.rank == CalibrationRank.D
    for spread, rank in (
        (0.01001, CalibrationRank.A), (0.01501, CalibrationRank.B), (0.02001, CalibrationRank.C),
        (0.02501, CalibrationRank.D), (0.05001, CalibrationRank.E),
    ):
        sample = CalibrationRun(0.0)
        sample.update(sample.start + 0.10 - spread, True)
        sample.update(sample.start + BEAT + 0.10 + spread, True)
        assert sample.rank == rank

    # 比较跨拍前后的标准差，并按上中位数确定离群样本。
    wrapped = CalibrationRun(0.0)
    for beat, offset in enumerate((0.34, -0.110, -0.108)):
        wrapped.update(wrapped.start + beat * BEAT + offset, True)
    assert wrapped.rank == CalibrationRank.S and wrapped.milliseconds() == -113

    median = CalibrationRun(0.0)
    for beat, offset in enumerate((0.02, 0.23, 0.02, 0.23)):
        median.update(median.start + beat * BEAT + offset, True)
    assert median.milliseconds() == 230 and median.outliers == {0, 2}
    marks = tuple((heading, i in median.outliers) for i, (heading, _) in enumerate(median.samples))
    canvas = Canvas()
    ui = CalibrationUI()
    sampling_frame = (int(median.phase), 230, int(median.rank), 0.0, 0.0, marks)
    ui.draw(canvas, sampling_frame, 1.0, None, (None, 0.0))
    assert [canvas.sprites[('mark', i)].region for i in range(4)] == [MARKS[1], MARKS[0], MARKS[1], MARKS[0]]
    canvas = Canvas()
    ui.draw(canvas, sampling_frame, 1.5, None, (None, 0.0))
    assert ('average_axis', -3) in canvas.sprites and ('average_axis', 3) in canvas.sprites
    assert ('average_axis', 0) not in canvas.sprites
    aligned = {key: canvas.sprites[key].bounds for key in ("calibration_head", "calibration_offset", "rank_value")}
    finished = (int(CalibrationPhase.COMPLETE),) + sampling_frame[1:]
    ui.draw(Canvas(), finished, 2.0, None, (None, 0.0))
    canvas = Canvas()
    ui.draw(canvas, finished, 2.5, None, (None, 0.0))
    assert {key: canvas.sprites[key].bounds for key in aligned} == aligned
    assert not any(key[0] == 'calibration_action' for key in canvas.sprites)
    canvas = Canvas()
    ui.draw(canvas, finished, 3.4, None, (None, 0.0))
    assert not any(key[0] == 'calibration_action' for key in canvas.sprites)

    # 三个离群点锁在 E 档，淘汰最早的样本后重新评级。
    sliding = CalibrationRun(0.0)
    for beat in range(15):
        offset = 0.23 if beat < 3 else 0.02
        sliding.update(sliding.start + beat * BEAT + offset, True)
    assert sliding.phase == CalibrationPhase.SAMPLING and sliding.rank == CalibrationRank.E
    sliding.update(sliding.start + 15 * BEAT + 0.02, True)
    assert sliding.phase == CalibrationPhase.COMPLETE and len(sliding.samples) == 15

    crowded = CalibrationRun(0.0)
    crowded.update(crowded.start - 0.01, True)
    assert not crowded.samples
    for press in range(4):
        crowded.update(crowded.start + 0.01 * (press + 1), True)
    assert crowded.phase == CalibrationPhase.OVERLOAD
    assert [_round_even(value) for value in (-3.5, -2.5, 2.5, 3.5)] == [-4, -2, 2, 4]
    rounding = CalibrationRun(0.0)
    for sign in (-1, 1):
        rounding.average_offset = sign * 0.0125000001
        assert rounding.milliseconds(saved=True) == sign * 12
        assert rounding.milliseconds() == sign * 13

    # 校准后的判定与画面共用落拍相位。
    _, path = WORLD_CHARTS[WORLD_IDS[0]][0]
    chart = Chart(path, FIXTURE)
    state = initial_run()
    state.update({'anchor': (0, 0, 0), 'dimension': 0, 'world': WORLD_IDS[0]})
    start_run(state, chart, True, 0.0)
    first_step = state['first_step']
    arc = chart.arcs[first_step]
    clock = {
        'center': (0.0, 0.0, 0.0), 'yaw': 0.0, 'start': state['start'],
        'origin': chart.song_origin(first_step), 'menu_at': 0.0,
    }
    board = BoardChart(chart)
    heading = math.radians(arc.exit_angle)
    tile_size = board.layout.tile_size
    landing = (round(math.cos(heading) * tile_size, 4), round(math.sin(heading) * tile_size, 4))
    for milliseconds in (-120, 120):
        offset = milliseconds / 1000.0
        run = RhythmRun(chart, first_step, offset)
        elapsed = arc.target - run.origin + offset
        assert run.update(elapsed, True) == BeatGrade.X_PERFECT
        assert run.last_feedback_at == elapsed
        assert RhythmRun(chart, first_step).update(elapsed, True) != BeatGrade.X_PERFECT
        now = clock['start'] + elapsed
        view = ScreenView(state, clock, board, now)
        assert view.frame(now, offset, None)[3][:2] == landing
        assert view.frame(now - 0.02, offset, None)[3][:2] != landing
        failed = dict(state, mode=ScreenMode.FAIL, elapsed=elapsed)
        view.apply(failed, board, clock, now)
        orbit = view.frame(now, offset, None)[3]
        assert orbit[:2] == landing
        result_at = now + FAIL_ANIMATION_DURATION
        canvas = Canvas()
        song_hud(canvas, failed, chart, result_at, clock['start'], clock['origin'], offset)
        assert canvas.sprites[('completion', 0)].region.x == 0

        canvas = Canvas()
        failed = dict(failed, step=4, first_step=4, checkpoint=4)
        song_hud(canvas, failed, chart, result_at, clock['start'], clock['origin'], offset)
        assert [canvas.sprites[('completion', i)].region.x for i in range(3)] == [160, 224, 320]
    canvas = Canvas()
    ready = (int(CalibrationPhase.READY), 12)
    CalibrationUI().draw(canvas, ready, 1.0, None, (None, 0.0))
    assert all((('milliseconds', index), (0, 0)) in canvas.sprites for index in range(3))
    buttons = page_buttons({'mode': ScreenMode.CALIBRATION}, ready)
    assert [(button.action, button.value) for button in buttons] == [
        ("calibration_offset", delta) for delta in (-10, -1, 1, 10)
    ]
    for button, x in zip(buttons, (239.0, 295.0, 473.0, 529.0)):
        assert button.hit((x / 768, 246.0 / 512))
    return {
        'ok': True, 'fast_ms': fast.milliseconds(), 'long_rank': steady.rank.name, 'wrapped_ms': -113,
        'aligned_offsets_ms': [-120, 120],
    }
