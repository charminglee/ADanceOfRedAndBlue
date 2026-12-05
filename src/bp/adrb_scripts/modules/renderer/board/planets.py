# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
计算棋盘双球的公转、球位交接、拖尾采样和失败收拢，并将粒子历史编码为着色器参数。
"""


import math

from ...arcade.config import FAIL_COLLISION_TIME
from ..packing import pack_render_word


SHRINK_DELAY = 0.3


def failure_orbit(heading, radius, velocity, age, orbit_radius):
    """
    从失败时的球位继续旋转并收拢到支点中心，供球体与拖尾共同采样。
    """
    age = min(FAIL_COLLISION_TIME, max(0.0, age))
    progress = max(0.0, (age - SHRINK_DELAY) / (FAIL_COLLISION_TIME - SHRINK_DELAY))
    remaining = (1.0 - progress) ** 2 * (1.0 + 2.0 * progress)
    heading += velocity * age * (1.0 + 0.125 * age / FAIL_COLLISION_TIME)
    return heading, radius * remaining


# 虚线分段数与 adrb_planets.h 一致，整体每秒转动 30 度。
ORBIT_DASH_COUNT = 20
ORBIT_DASHES_PER_SECOND = 30.0 * ORBIT_DASH_COUNT / 360.0
ORBIT_HANDOFF_DURATION = 0.1
REVOLUTION = 2.0 * math.pi
SMOKE_LIFETIME = 0.42
SMOKE_SAMPLES = 8
SMOKE_PERIOD = SMOKE_LIFETIME / SMOKE_SAMPLES
SMOKE_COORD_SCALE = 8
SMOKE_COORD_BASE = 64
SMOKE_LAUNCH_SCALE = SMOKE_COORD_BASE // 2 - 1
SMOKE_SAMPLE_BASE = 1 << 15
SMOKE_MIN_TRAVEL = 0.015


def opening_radius(elapsed, duration):
    """
    计算绕行球从砖心到一格距离的平滑过渡。
    """
    progress = min(1.0, max(0.0, elapsed / duration))
    return progress * progress * (3.0 - 2.0 * progress)


def _smoke_link(heading, radius, previous_heading, previous_radius, orbit_radius, arc=True):
    """
    用两位数表示相邻采样之间的直线或顺、逆时针短弧。
    """
    if not arc:
        return 1
    turn = heading - previous_heading
    if abs(turn) > math.pi:
        return 0
    if min(radius, previous_radius) < orbit_radius:
        return 1
    return 2 if turn < 0.0 else 3


class OrbitHandoff(object):
    """
    在两个球的虚线轨道之间线性交接半径。
    """
    def __init__(self, color):
        self.color = color
        self.started_at = 0.0
        self.start_radius = 1.0

    def switch(self, color, now):
        """
        换位时从新支点原有的虚线半径继续放大。
        """
        if color != self.color:
            self.start_radius = 1.0 - self.radius(now)
            self.started_at = now
            self.color = color

    def radius(self, now):
        """
        计算新支点虚线的半径比例。
        """
        progress = min(1.0, max(0.0, (now - self.started_at) / ORBIT_HANDOFF_DURATION))
        return self.start_radius + (1.0 - self.start_radius) * progress


class SmokeTrail(object):
    """
    在棋盘坐标记录固定时刻的球位与球色，编码时以一砖距为单位。
    """
    def __init__(self):
        self.clear()

    def clear(self):
        """
        清除存活粒子并重置发射时钟。
        """
        self.samples = [()] * SMOKE_SAMPLES
        self.last_frame = ()
        self._cached_key = ()
        self._cached_words = ()

    def seed(self, step, at, pivot, color, heading, radius):
        """
        从转场落点接续发射，使首个采样随绕行球连续延伸。
        """
        self.clear()
        self.clock_start = self.step_start = at
        self.last_frame = (step, 0, at)
        x = pivot[0] + math.cos(heading) * radius
        y = pivot[1] + math.sin(heading) * radius
        self.samples[0] = (0, step, heading, radius, x, y, color, 0)

    def frame(self, step, now, pivot, color, position_before, launch=False, orbit_radius=1.0, shrinking=False, arc=True):
        """
        返回从旧到新的粒子数据、寿命时钟和最新一段的曲线类型。
        """
        if not self.last_frame or now < self.last_frame[2]:
            self.clear()
            self.clock_start = now
            self.step_start = now
            self.last_frame = (step, 0, now)
        last_step, last_tick, _ = self.last_frame
        cursor = (now - self.clock_start) / SMOKE_PERIOD
        tick = int(cursor)
        link = 0
        dirty = False

        # 换位时只中断发射路径，保留已有粒子的坐标和出生时刻。
        if position_before is None or last_step != step:
            self.step_start = now
        else:
            first_tick = max(last_tick + 1, tick - SMOKE_SAMPLES + 1)
            for sample_tick in range(first_tick, tick + 1):
                elapsed = (cursor - sample_tick) * SMOKE_PERIOD
                heading, radius = position_before(elapsed)
                before = min(elapsed + SMOKE_PERIOD, now - self.step_start)
                previous_heading, previous_radius = position_before(before)
                travel = abs(radius - previous_radius) + radius * abs(heading - previous_heading)
                if travel < SMOKE_MIN_TRAVEL * orbit_radius:
                    continue

                neighbor = self.samples[(sample_tick - 1) % SMOKE_SAMPLES]
                sample_link = 0
                if neighbor and neighbor[:2] == (sample_tick - 1, step):
                    sample_link = _smoke_link(heading, radius, neighbor[2], neighbor[3], orbit_radius, arc)
                x = pivot[0] + math.cos(heading) * radius
                y = pivot[1] + math.sin(heading) * radius
                self.samples[sample_tick % SMOKE_SAMPLES] = (
                    sample_tick, step, heading, radius, x, y, color, sample_link,
                )
                dirty = True

            newest = self.samples[tick % SMOKE_SAMPLES]
            if newest and newest[:2] == (tick, step):
                heading, radius = position_before(0.0)
                link = _smoke_link(heading, radius, newest[2], newest[3], orbit_radius, arc)

        self.last_frame = (step if position_before is not None else None, tick, now)

        clock = tick % SMOKE_SAMPLES * SMOKE_SAMPLES + int((cursor - tick) * SMOKE_SAMPLES)
        # 采样点与量化参数未变时复用上一帧编码，避免每帧重复打包。
        cache_key = (tick, pivot, launch, orbit_radius, shrinking)
        if not dirty and cache_key == self._cached_key:
            return self._cached_words, clock, link

        # 每点使用两组六位坐标、球色和曲线类型，两个点占一个 float32。
        words = []
        half = SMOKE_COORD_BASE // 2
        for first_tick in range(tick - SMOKE_SAMPLES + 1, tick + 1, 2):
            pair = []
            for sample_tick in (first_tick, first_tick + 1):
                sample = self.samples[sample_tick % SMOKE_SAMPLES]
                pair.append(sample if sample and sample[0] == sample_tick else ())
            # 收拢时逐字提高精度，较远的旧支点粒子保留原坐标范围。
            fine = launch or (shrinking and all(
                max(abs(sample[4] - pivot[0]), abs(sample[5] - pivot[1])) <= orbit_radius
                for sample in pair if sample
            ))
            scale = (SMOKE_LAUNCH_SCALE if fine else SMOKE_COORD_SCALE) / orbit_radius
            codes = []
            for sample in pair:
                if not sample:
                    codes.append(0)
                    continue
                code = 0
                _, _, _, _, x, y, sample_color, sample_link = sample
                x = int(round((x - pivot[0]) * scale)) + half
                y = int(round((y - pivot[1]) * scale)) + half
                if 0 < x < SMOKE_COORD_BASE and 0 < y < SMOKE_COORD_BASE:
                    code = x + SMOKE_COORD_BASE * (y + SMOKE_COORD_BASE * (sample_color + 2 * sample_link))
                codes.append(code)
            words.append((-1.0 if fine else 1.0) * pack_render_word(codes, SMOKE_SAMPLE_BASE))
        self._cached_key = cache_key
        self._cached_words = tuple(words)
        return self._cached_words, clock, link


class PlanetMotion(object):
    """
    为开始地图和关卡维护双球的轨道交接、虚线相位和拖尾。
    """
    def __init__(self):
        self.clear()

    def clear(self):
        """
        在进入新画面或离开可见范围时重置动画历史。
        """
        self.handoff = None
        self.drawn_at = None
        self.dash_phase = 0.0
        self.smoke = SmokeTrail()
        self.pivot_smoke = SmokeTrail()

    def sample(
        self, step, now, pivot, color, radius, dash_direction, position_before,
        launch=False, orbit_radius=1.0, shrinking=False, arc=True,
    ):
        """
        为当前支点推进虚线交接，并采样绕行球的拖尾。
        """
        extent = self._extent(color, now, radius, dash_direction, orbit_radius)
        trail = self.smoke.frame(
            step, now, pivot, 1 - color, position_before, launch, orbit_radius, shrinking=shrinking, arc=arc,
        )
        return extent, trail

    def _extent(self, color, now, moving_radius, dash_direction, orbit_radius):
        """
        推进虚线相位并将公转距离与交接半径编码到同一个距离值。
        """
        if self.handoff is None:
            self.handoff = OrbitHandoff(color)
        else:
            self.handoff.switch(color, now)
            delta = max(0.0, now - self.drawn_at) * ORBIT_DASHES_PER_SECOND * dash_direction
            self.dash_phase = (self.dash_phase - delta) % 1.0
        self.drawn_at = now
        return moving_radius + orbit_radius * (1.0 - self.handoff.radius(now))
