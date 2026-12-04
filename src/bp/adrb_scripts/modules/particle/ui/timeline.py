# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
提供粒子界面的通用时间插值、缓动、控件顺序入场和按压回弹工具。
"""


PRESS_DURATION = 0.14


def unit(value):
    """
    将进度限制在零到一之间。
    """
    return max(0.0, min(1.0, value))


def smooth(value):
    """
    首尾速度为零的三次缓动。
    """
    t = unit(value)
    return t * t * (3.0 - 2.0 * t)


class Transition(object):
    """
    允许中途转向的标量过渡，供页面显隐和控件焦点使用。
    """
    def __init__(self, duration):
        self.duration = duration
        self.ease = smooth
        self.start = 0.0
        self.target = 0.0
        self.changed_at = 0.0

    def value(self, now):
        """
        返回当前插值。
        """
        progress = self.ease((now - self.changed_at) / self.duration)
        return self.start + (self.target - self.start) * progress

    def set(self, target, now, duration=None, ease=smooth):
        """
        从当前值开始趋向新目标，可在转向时指定时长和缓动。
        """
        if target != self.target:
            self.start = self.value(now)
            self.target = target
            self.changed_at = now
            self.ease = ease
            if duration is not None:
                self.duration = duration


def enter_pose(amount, index, count):
    """
    返回依次就位的控件的透明度和纵向偏移。
    """
    delay = 0.08 * index
    progress = smooth((amount - delay) / (1.0 - 0.08 * (count - 1)))
    return progress, (1.0 - progress) * 0.032


def press_scale(now, started_at):
    """
    在一次按压周期内收缩并回弹。
    """
    progress = unit((now - started_at) / PRESS_DURATION)
    return 1.0 - 0.09 * (1.0 - smooth(abs(2.0 * progress - 1.0)))
