# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


import math


# 虚线分段数与 adrb_planets.h 一致，整体每秒转动 30 度。
ORBIT_DASH_COUNT = 20
ORBIT_DASHES_PER_SECOND = 30.0 * ORBIT_DASH_COUNT / 360.0
ORBIT_HANDOFF_DURATION = 0.1
SMOKE_LIFETIME = 0.42
SMOKE_ARC_LIMIT = 2.6
REVOLUTION = 2.0 * math.pi


def opening_radius(elapsed, duration):
    """
    计算绕行球从砖心到一格距离的平滑过渡。
    """
    progress = min(1.0, max(0.0, elapsed / duration))
    return progress * progress * (3.0 - 2.0 * progress)


def _trim_trail(heading, span, landing_heading, excess):
    """
    截去拖尾越过落点的部分，保留尾端与弧长方向。
    """
    if excess > 0.0:
        return landing_heading, math.copysign(max(0.0, abs(span) - excess), span)
    return heading, span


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
    记录当前公转的拖尾，并在换位后让旧拖尾留在原支点消散。
    """
    def __init__(self):
        self.clear()

    def clear(self):
        """
        清除当前拖尾和上一支点的残影。
        """
        self.current = ()
        self.departing = ()

    def frame(
        self, step, now, heading, clockwise, beat, heading_before, moving_radius,
        time_past_target=0.0, landing_heading=None,
    ):
        """
        从入轨开始积累拖尾，并在换位时返回上一个支点的残影。
        """
        if moving_radius < 1.0:
            return 0.0, 0.0, 0.0, 0.0

        if self.current and self.current[0] == step:
            started_at = self.current[1]
        else:
            started_at = now
            self.departing = self.current[2:] if self.current and self.current[0] == step - 1 else ()
            # 地图在换位时才知道落点，按新位置的入段方向截住旧拖尾。
            if self.departing and landing_heading is not None:
                stopped_at, old_heading, old_span = self.departing
                excess = (clockwise * (landing_heading - old_heading) + math.pi) % REVOLUTION - math.pi
                old_heading, old_span = _trim_trail(old_heading, old_span, landing_heading, excess)
                self.departing = stopped_at, old_heading, old_span

        # 按实际经过的角度绘制，停顿和变速也沿用各自的运动相位。
        duration = min(SMOKE_LIFETIME, now - started_at, SMOKE_ARC_LIMIT * beat / math.pi)
        past = heading_before(duration)
        span = -clockwise * min(SMOKE_ARC_LIMIT, (clockwise * (past - heading)) % REVOLUTION)

        # 关卡预先知道落拍时刻，可按实际转过的弧长截取残影。
        departing_heading, departing_span = heading, span
        if time_past_target > 0.0:
            departing_heading, departing_span = _trim_trail(
                heading, span, heading_before(time_past_target), time_past_target * math.pi / beat,
            )
        self.current = (step, started_at, now, departing_heading, departing_span)
        if self.departing:
            stopped_at, old_heading, old_span = self.departing
            old_age = (now - stopped_at) / SMOKE_LIFETIME
            if old_age < 1.0:
                return span, old_heading, old_span, old_age
            self.departing = ()
        return span, 0.0, 0.0, 0.0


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

    def extent(self, color, now, moving_radius, dash_direction):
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
        return moving_radius + (1.0 - self.handoff.radius(now))
