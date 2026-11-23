# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-23
#  ⠀
# =================================================


from ...nuoyanlib.common.enum import IntEnum

from .chart import CHART


class BeatGrade(IntEnum):
    """
    按下时的输入等级及连续失误导致的失败状态。编号同时用于屏幕标签。
    """
    NONE = 0
    TOO_EARLY = 1
    VERY_EARLY = 2
    EARLY_PERFECT = 3
    PERFECT_MINUS = 4
    X_PERFECT = 5
    PERFECT_PLUS = 6
    LATE_PERFECT = 7
    VERY_LATE = 8
    TOO_LATE = 9
    MISS = 10
    OVERLOAD = 11
    MULTIPRESS = 12


FAILED_GRADES = (BeatGrade.MISS, BeatGrade.OVERLOAD)
REJECTED_GRADES = (BeatGrade.TOO_EARLY, BeatGrade.TOO_LATE)
WRONG_INPUT_GRADES = REJECTED_GRADES + (BeatGrade.OVERLOAD,)


def is_hit(grade):
    """
    有效输入消耗一块地砖。
    """
    return BeatGrade.VERY_EARLY <= grade <= BeatGrade.VERY_LATE


def x_score(grade):
    """
    中央三档对 X-Score 的贡献。
    """
    if grade == BeatGrade.X_PERFECT:
        return 2
    return int(grade in (BeatGrade.PERFECT_MINUS, BeatGrade.PERFECT_PLUS))


def _input_grade(error, counted, beat):
    """
    根据输入相对目标的秒差归类，负值表示按早。
    """
    perfect = max(0.030, beat * 0.25)
    pure = max(0.025, beat / 6.0)
    x_perfect = max(1.0 / 60.0, beat * 12.5 / 180.0)
    if -x_perfect < error <= x_perfect:
        return BeatGrade.X_PERFECT

    # 保留左右窗口的边界归属。
    for boundary, grade in (
        (-counted, BeatGrade.TOO_EARLY),
        (-perfect, BeatGrade.VERY_EARLY),
        (-pure, BeatGrade.EARLY_PERFECT),
        (0.0, BeatGrade.PERFECT_MINUS),
        (pure, BeatGrade.PERFECT_PLUS),
        (perfect, BeatGrade.LATE_PERFECT),
        (counted, BeatGrade.VERY_LATE),
    ):
        if error <= boundary:
            return grade
    return BeatGrade.TOO_LATE


def _allows_multipress(step):
    """
    照 GetMultipressPenalty 检查后三砖及密集转角豁免。
    """
    if step + 3 > CHART.length:
        return False
    # 末砖的出段角相对入段角为半圈，整圈的首尾同向视为零度。
    turns = [abs(arc.sweep) % 360 for arc in CHART.arcs[step:step + 4]]
    if len(turns) == 3:
        turns.append(180)
    first, second, third, fourth = turns
    return not (
        (first < 30.1 and second > 30.1)
        or (first < 30.1 and second < 30.1 and third > 30.1)
        or (max(first, second, third) < 15.1 and fourth > 15.1)
    )


class RhythmRun(object):
    """
    以谱面的绝对时刻判定单局，不累积实际按键带来的时钟偏移。
    """
    def __init__(self, first_step):
        self.first_step = first_step
        self.step = first_step
        self.origin = CHART.song_origin(first_step)
        self.last_grade = BeatGrade.NONE
        self.feedback_grade = BeatGrade.NONE
        self.last_feedback_at = 0.0
        self.wrong_input = ()
        self.last_early_at = 0.0
        self.overload = 0.0
        self.multipress_damage = 0.0
        self.last_multipress_at = 0.0
        self.consecutive_multipresses = 0
        self.multipress_pending = False
        self.multipress_failed = False
        self.finished = False

    def _apply_multipress(self, elapsed, arc, frame_time):
        """
        按 SwitchChosen、OnDamage 和 scrFailBar 判定同帧多按的反馈及惩罚。
        """
        turn = abs(arc.sweep) % 360
        duration = turn / 180.0 * arc.beat
        damage = turn > 89.9 and duration > max(0.04, 3.5 * frame_time)
        if damage:
            beats = (elapsed - self.last_multipress_at) / CHART.base_beat
            prior = max(0.0, self.multipress_damage - 0.2 * beats) if beats <= 6.0 else 0.0
            self.multipress_damage = prior + 0.35
            self.last_multipress_at = elapsed
        elif duration > 0.02:
            self.consecutive_multipresses += 1
        self.multipress_failed = self.multipress_damage > 1.0 or self.consecutive_multipresses > 8
        return damage or self.consecutive_multipresses > 5

    def update(self, elapsed, pressed, remaining_presses=0, single_press=True, frame_time=0.0):
        """
        执行一次输入判定或漏拍检查，并返回本次新增的结果。
        """
        if self.finished:
            return BeatGrade.NONE
        if pressed and single_press:
            self.consecutive_multipresses = 0
        arc = CHART.arcs[self.step]
        error = elapsed + self.origin - arc.target
        counted = max(0.065, arc.beat / 3.0)
        if self.multipress_failed:
            grade = BeatGrade.OVERLOAD
        elif error > max(arc.beat, 2.0 * counted):
            grade = BeatGrade.MISS
        elif not pressed or (self.step == self.first_step and error < -arc.beat * 0.5):
            return BeatGrade.NONE
        else:
            grade = _input_grade(error, counted, arc.beat)

        # 无效的过早输入累积过载，离开该次按键后按基础拍衰减。
        if grade == BeatGrade.TOO_EARLY:
            decayed = 0.4 * (elapsed - self.last_early_at) / CHART.base_beat
            self.overload = max(0.0, self.overload - decayed) + 0.5
            self.last_early_at = elapsed
            if self.overload > 1.0:
                grade = BeatGrade.OVERLOAD

        self.feedback_grade = grade
        if is_hit(grade):
            if self.multipress_pending and _allows_multipress(self.step) and self._apply_multipress(elapsed, arc, frame_time):
                self.feedback_grade = BeatGrade.MULTIPRESS
            self.step += 1
            self.multipress_pending = remaining_presses > 0
        else:
            self.multipress_pending = False
        if pressed and grade in WRONG_INPUT_GRADES:
            self.wrong_input = (self.step, elapsed)
        self.last_grade = grade
        self.last_feedback_at = elapsed
        self.finished = grade in FAILED_GRADES or self.step == CHART.length
        return grade
