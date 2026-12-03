# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
实现单局节奏判定，将输入时刻映射到谱面落点，处理判定等级、X-Score、漏拍与多按惩罚。
"""


from ...common.constant import BeatGrade, FAILED_GRADES, WRONG_INPUT_GRADES


MULTIPRESS_WINDOW = 1.0 / 60.0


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


def _allows_multipress(chart, step):
    """
    照 GetMultipressPenalty 检查后三砖及密集转角豁免。
    """
    turns = []
    for arc in chart.arcs[step:]:
        if not arc.auto:
            turns.append(arc.turn)
        if len(turns) == 4:
            break
    if len(turns) < 3:
        return False
    # 末砖的出段角为半圈。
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
    def __init__(self, chart, first_step, input_offset=0.0, auto_play=False, no_fail=False):
        self.first_step = first_step
        self.step = first_step
        self.chart = chart
        self.origin = chart.song_origin(first_step)
        self.judgment_origin = self.origin - input_offset
        self.auto_play = auto_play
        self.no_fail = no_fail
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
        self.press_window_at = None
        self.press_count = 0
        self.press_keys = set()
        self.hold_keys = set()
        self.hold_started_at = 0.0
        self.finished = False

    @property
    def target_elapsed(self):
        """
        返回当前落点在校准后对应的按键时刻。
        """
        return self.chart.arcs[self.step].target - self.judgment_origin

    def is_overdue(self, elapsed):
        """
        检查当前节拍是否超时，不死模式在有效窗口结束后即可前进。
        """
        beat = self.chart.arcs[self.step].beat
        counted = max(0.065, beat / 3.0)
        limit = counted if self.no_fail else max(beat, 2.0 * counted)
        return elapsed - self.target_elapsed > limit

    def _apply_multipress(self, elapsed, arc):
        """
        按 60 FPS 原有基准判定固定时间窗内多按的反馈及惩罚。
        """
        turn = arc.turn
        duration = turn / 180.0 * arc.beat
        damage = turn > 89.9 and duration > 3.5 * MULTIPRESS_WINDOW
        if damage:
            beats = (elapsed - self.last_multipress_at) / self.chart.base_beat
            prior = max(0.0, self.multipress_damage - 0.2 * beats) if beats <= 6.0 else 0.0
            self.multipress_damage = prior + 0.35
            self.last_multipress_at = elapsed
        elif duration > 0.02:
            self.consecutive_multipresses += 1
        self.multipress_failed = self.multipress_damage > 1.0 or self.consecutive_multipresses > 8
        return damage or self.consecutive_multipresses > 5

    def update(self, elapsed, pressed=False, key=None, released=False):
        """
        执行一次输入判定或漏拍检查，并返回本次新增的结果。
        """
        if self.finished:
            return BeatGrade.NONE
        if pressed:
            # 多按窗口始于组内第一个按键。帧间漏拍检查不影响窗口。
            if self.press_window_at is None or elapsed > self.press_window_at + MULTIPRESS_WINDOW:
                if self.press_count <= 1:
                    self.consecutive_multipresses = 0
                self.press_window_at = elapsed
                self.press_count = 0
                self.press_keys.clear()
                self.multipress_pending = False
            self.press_count += 1
            self.press_keys.add(key)
        elif released:
            self.press_keys.discard(key)
        arc = self.chart.arcs[self.step]
        next_step = self.chart.next_steps[self.step]
        next_is_hold = next_step < self.chart.length and self.chart.arcs[next_step].hold is not None
        # 判定使用校准后的谱面时间，联机反馈记录本局实际经过的时间。
        error = elapsed - self.target_elapsed
        counted = max(0.065, arc.beat / 3.0)
        hold_release = released and key in self.hold_keys
        if hold_release:
            self.hold_keys.remove(key)
            hold_release = not self.hold_keys

        # 单段长按在最后一个起按键松开时结算，连续长按在下一次按下时换段。
        opening_hold = self.step == self.first_step and arc.hold is not None
        if self.multipress_failed:
            grade = BeatGrade.OVERLOAD
        elif (
            pressed and self.hold_keys and elapsed <= self.hold_started_at + MULTIPRESS_WINDOW
            and (not next_is_hold or error <= -counted)
        ):
            self.hold_keys.add(key)
            return BeatGrade.NONE
        elif opening_hold and error >= 0.0 and not (pressed and next_is_hold and error <= counted):
            grade = BeatGrade.X_PERFECT
        elif self.is_overdue(elapsed) or (hold_release and error <= -counted):
            grade = BeatGrade.MISS
        elif arc.motion_start > arc.start and elapsed < arc.motion_start - self.judgment_origin:
            return BeatGrade.NONE
        elif arc.hold is not None and (pressed and next_is_hold or hold_release and not next_is_hold):
            grade = _input_grade(error, counted, arc.beat)
        elif (
            arc.hold is not None or not pressed
            or (self.step == self.first_step and error < -arc.initial_beat * 0.5)
        ):
            return BeatGrade.NONE
        else:
            grade = _input_grade(error, counted, arc.beat)

        # 无效的过早输入累积过载，离开该次按键后按基础拍衰减。
        if grade == BeatGrade.TOO_EARLY:
            decayed = 0.4 * (elapsed - self.last_early_at) / self.chart.base_beat
            self.overload = max(0.0, self.overload - decayed) + 0.5
            self.last_early_at = elapsed
            if self.overload > 1.0:
                grade = BeatGrade.OVERLOAD

        # 在地砖换位前记录失误发生时的球位。
        failure_marker = self.no_fail and grade in FAILED_GRADES
        if failure_marker or (pressed and grade in WRONG_INPUT_GRADES):
            self.wrong_input = (self.step, elapsed, failure_marker)
        self.feedback_grade = grade
        if is_hit(grade):
            if (
                pressed and arc.hold is None and self.multipress_pending
                and _allows_multipress(self.chart, self.step) and self._apply_multipress(elapsed, arc)
            ):
                self.feedback_grade = BeatGrade.MULTIPRESS
            self.step = next_step
            self.hold_keys.clear()
            if next_is_hold and pressed:
                self.hold_keys.update(self.press_keys)
                self.hold_started_at = elapsed
            # 自动输入每个拍点只按一次，密集拍点仍各自判定。
            self.multipress_pending = pressed and not next_is_hold and not self.auto_play
        else:
            self.multipress_pending = False
            if self.no_fail and grade == BeatGrade.MISS:
                self.step = next_step
                self.hold_keys.clear()
            elif self.no_fail and grade == BeatGrade.OVERLOAD:
                self.overload = 0.0
                self.multipress_damage = 0.0
                self.consecutive_multipresses = 0
                self.multipress_failed = False
        self.last_grade = grade
        self.last_feedback_at = elapsed
        self.finished = self.step == self.chart.length or (grade in FAILED_GRADES and not self.no_fail)
        return grade
