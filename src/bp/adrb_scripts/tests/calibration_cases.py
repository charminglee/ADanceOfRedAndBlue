# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


from .chart_cases import FIXTURE
from ..common.constant import BeatGrade
from ..lib.chart import Chart
from ..modules.arcade.calibration import BEAT, CalibrationPhase, CalibrationRank, CalibrationRun, _round_even
from ..modules.arcade.rhythm import RhythmRun
from ..modules.renderer.ui import calibration_frame


def run_calibration_cases():
    """
    开发期自检：验证桌面校准的边界、退出条件和判定偏移。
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
    frame = calibration_frame(0.0, True, (0, 0), (int(median.phase), 230, int(median.rank), 0.0, 0.0, marks))
    assert frame[1][2] == 4.0 and all(word % 2048 >= 1024 for word in frame[2][:2])
    assert all(word // 2048 < 1024 for word in frame[2][:2])

    # 三个离群点锁在 E 档，淘汰最早的样本后重新评级。
    sliding = CalibrationRun(0.0)
    for beat in range(15):
        offset = 0.23 if beat < 3 else 0.02
        sliding.update(sliding.start + beat * BEAT + offset, True)
    assert sliding.phase == CalibrationPhase.SAMPLING and sliding.rank == CalibrationRank.E
    sliding.update(sliding.start + 15 * BEAT + 0.02, True)
    assert sliding.phase == CalibrationPhase.COMPLETE and len(sliding.samples) == 15

    crowded = CalibrationRun(0.0)
    for press in range(4):
        crowded.update(0.01 * (press + 1), True)
    assert crowded.phase == CalibrationPhase.OVERLOAD
    assert [_round_even(value) for value in (-3.5, -2.5, 2.5, 3.5)] == [-4, -2, 2, 4]
    rounding = CalibrationRun(0.0)
    for sign in (-1, 1):
        rounding.average_offset = sign * 0.0125000001
        assert rounding.milliseconds(saved=True) == sign * 12
        assert rounding.milliseconds() == sign * 13

    # 偏移移动命中窗口，同时保留反馈用于联机同步的实际时刻。
    chart = Chart("adrb_scripts.tests.calibration_cases", FIXTURE)
    for offset in (-0.12, 0.12):
        run = RhythmRun(chart, 0, offset)
        elapsed = chart.arcs[0].target - run.origin + offset
        assert run.update(elapsed, True) == BeatGrade.X_PERFECT
        assert run.last_feedback_at == elapsed
        assert RhythmRun(chart, 0).update(elapsed, True) != BeatGrade.X_PERFECT
    return {'ok': True, 'fast_ms': fast.milliseconds(), 'long_rank': steady.rank.name, 'wrapped_ms': -113}
