# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
实现街机校准计时与评级，维护桌面模式下的采样偏差、过载衰减、一致性检查和存档取整。
"""


import math

from ...nuoyanlib.common.enum import IntEnum


class CalibrationPhase(IntEnum):
    """
    校准页面与着色器共用的阶段编号。
    """
    READY = 0
    SAMPLING = 1
    COMPLETE = 2
    OVERLOAD = 3
    OBSERVING = 4


class CalibrationRank(IntEnum):
    """
    按采样稳定度从低到高排列。
    """
    E = 0
    D = 1
    C = 2
    B = 3
    A = 4
    S = 5


def _round_even(value):
    """
    复现 Math.Round 和 Mathf.RoundToInt 的中点取偶行为。
    """
    lower = int(math.floor(value))
    fraction = value - lower
    return lower + int(fraction > 0.5 or (fraction == 0.5 and lower % 2))


def _single(value):
    """
    按单精度的 24 位有效数字和最小间距执行中点取偶舍入。
    """
    _, exponent = math.frexp(value)
    step_exponent = max(exponent - 24, -149)
    return math.ldexp(_round_even(math.ldexp(value, -step_exponent)), step_exponent)


DESKTOP_BPM = 130
BEAT = _single(60.0 / DESKTOP_BPM)
PI = _single(math.pi)
TAU = 2.0 * PI
HALF_PI = PI * 0.5
THREE_HALF_PI = _single(math.pi * 1.5)
START_LEAD = 0.6
PRESS_DAMAGE = _single(0.3)
RANK_THRESHOLDS = (
    (0.010, CalibrationRank.S),
    (0.015, CalibrationRank.A),
    (0.020, CalibrationRank.B),
    (0.025, CalibrationRank.C),
    (0.050, CalibrationRank.D),
)


def _deviation(offsets):
    """
    计算总体标准差。
    """
    mean = sum(offsets) / len(offsets)
    return math.sqrt(sum((offset - mean) ** 2 for offset in offsets) / len(offsets))


class CalibrationRun(object):
    """
    按 scnCalibration 的桌面分支采样、评级和检查过载。
    """
    def __init__(self, now):
        self.phase = CalibrationPhase.SAMPLING
        self.start = now + START_LEAD
        self.last_update = self.start
        self.continue_at = 0.0
        self.overload = 0.0
        self.samples = []
        self.outliers = set()
        self.average_offset = 0.0
        self.deviation = 0.0
        self.rank = CalibrationRank.E

    def heading(self, now):
        """
        返回相对节拍预计出声时刻的绕行角度。
        """
        return -(now - self.start) / BEAT * PI

    def milliseconds(self, saved=False):
        """
        返回界面显示值或按单精度取整的存档值。
        """
        value = self.average_offset * 1000.0
        return _round_even(_single(value) if saved else value)

    def update(self, now, pressed):
        """
        从节拍出声起按输入事件时刻取样，并按经过的拍数衰减过载。
        """
        if self.phase != CalibrationPhase.SAMPLING or now < self.start:
            return
        if pressed:
            self._sample(self.heading(now))
            self.overload = _single(self.overload + PRESS_DAMAGE)

        decay = _single((now - self.last_update) / BEAT)
        self.overload = max(0.0, _single(self.overload - decay))
        self.last_update = now
        if self.phase == CalibrationPhase.SAMPLING and self.overload > 1.0:
            self.phase = CalibrationPhase.OVERLOAD
        if self.phase != CalibrationPhase.SAMPLING:
            self.continue_at = now + 1.0

    def _sample(self, heading):
        """
        按桌面模式的归拍边界测量偏差，保留最近十五个样本。
        """
        angle = math.fmod(HALF_PI - heading, TAU)
        if angle < HALF_PI * 0.5:
            target = -HALF_PI
        elif angle < PI + HALF_PI * 0.5:
            target = HALF_PI
        else:
            target = THREE_HALF_PI
        offset = (angle - target) * (60.0 / DESKTOP_BPM) / PI
        self.samples.append((heading % TAU, offset))
        if len(self.samples) > 15:
            del self.samples[0]

        self.rank = self._check_consistency()
        count = len(self.samples)
        if (count > 10 and self.rank >= CalibrationRank.A) or (count >= 15 and self.rank >= CalibrationRank.D):
            self.phase = CalibrationPhase.COMPLETE

    def _check_consistency(self):
        """
        比较原偏差与跨拍折叠的离散度，以排序后上中位数剔除离群点。
        """
        offsets = [offset for _, offset in self.samples]
        negative_count = sum(offset < 0.0 for offset in offsets)
        if negative_count > len(offsets) // 2:
            wrapped = [offset - BEAT if offset > 0.0 else offset for offset in offsets]
        else:
            wrapped = [offset + BEAT if offset < 0.0 else offset for offset in offsets]
        chosen = offsets if _deviation(offsets) < _deviation(wrapped) else wrapped
        ordered = sorted(enumerate(chosen), key=lambda sample: sample[1])
        median = ordered[len(ordered) // 2][1]
        inliers = []
        self.outliers.clear()
        for index, offset in ordered:
            if abs(offset - median) > BEAT * 0.25:
                self.outliers.add(index)
            else:
                inliers.append(offset)
        self.average_offset = sum(inliers) / len(inliers)

        if len(self.outliers) < 3:
            self.deviation = _deviation(inliers)
            for threshold, rank in RANK_THRESHOLDS:
                if self.deviation < threshold:
                    return rank
        return CalibrationRank.E
