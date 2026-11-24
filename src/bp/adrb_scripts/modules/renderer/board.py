# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


import math
from ...common.config import COUNT_IN


CAMERA_FOLLOW_RATE = 16.0
# 轨道虚线的转速依据 scrRing.Update，分段数与 adrb_screen.fragment 一致。
ORBIT_DASH_COUNT = 20
ORBIT_DASHES_PER_SECOND = 30.0 * ORBIT_DASH_COUNT / 360.0
ORBIT_HANDOFF_DURATION = 0.1
SMOKE_LIFETIME = 0.42
SMOKE_ARC_LIMIT = 2.6
WRONG_INPUT_DURATION = 0.42
TEMPO_ICON_FPS = 5
TEMPO_ICON_LOOP_FRAMES = 20


def _pack(values, base):
    """
    将短方向序列编码到着色器参数，最低位对应离当前砖最近的一项。
    """
    result = 0
    for value in reversed(values):
        result = result * base + value
    return result


def _track_window(directions, markers, tile):
    """
    编排镜头附近的前后地砖及当前四格内的事件标记。
    """
    behind = directions[max(0, tile - 3):tile][::-1]
    marks = [markers[index] if index < len(markers) else 0 for index in range(tile, tile + 4)]
    return (
        float(_pack(behind, 5)),
        float(_pack(directions[tile:tile + 4], 5)),
        float(_pack(directions[tile + 4:tile + 8], 5)),
        float(_pack(marks, 6)),
    )


def _orbit_heading(arc, song_time, opening):
    """
    返回绕行球的弧度方向和已绕行的时间。
    """
    # 开场从第一声预备拍起转。后续提前落脚时，等到谱面时刻再转。
    turn_beats = COUNT_IN if opening else abs(arc.sweep) / 180.0
    duration = turn_beats * arc.beat
    remaining = min(duration, arc.target - song_time)
    # 从目标拍的出段方向倒推角度，保持落脚与节拍对齐。
    turn = remaining / arc.beat * math.copysign(180.0, arc.sweep)
    return math.radians(arc.heading - arc.sweep + turn), duration - remaining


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


class BoardChart(object):
    """
    缓存谱面的几何数据及着色器使用的轨道窗口。
    """
    def __init__(self, chart):
        self.directions = chart.directions
        self.tiles = chart.tiles
        self.arcs = chart.arcs
        self.length = chart.length
        markers = tuple(chart.marks.get(tile, 0) for tile in range(self.length + 1))
        self.windows = tuple(
            _track_window(self.directions, markers, tile) for tile in range(self.length + 1)
        )


class BoardLayer(object):
    """
    根据曲目时间绘制地砖、双球与轨道效果。
    """
    def __init__(self, chart):
        self.chart = chart
        self.focus = ()
        self.focus_velocity = (0.0, 0.0)
        self.orbit_dash_phase = 0.0
        self.orbit_handoff = OrbitHandoff(0)
        self.drawn_at = 0.0
        self.smoke = ()
        self.departing_smoke = ()

    def frame(self, now, step, first_step, elapsed, origin, start, playing, wrong_input):
        """
        计算镜头、轨道窗口、球的位置和轨迹。
        """
        if step < self.chart.length:
            arc = self.chart.arcs[step]
            heading, moving_time = _orbit_heading(arc, elapsed + origin, step == first_step)
        else:
            heading = math.radians((self.chart.directions[-1] - 1) * 90 + 180)

        trail_span, old_heading, old_span, old_age = (0.0, 0.0, 0.0, 0.0)
        orbiting = playing and step < self.chart.length
        if orbiting:
            trail_span, old_heading, old_span, old_age = self._smoke_frame(step, now, heading, moving_time, arc)

        x, y = self.chart.tiles[step]
        next_x, next_y = self.chart.tiles[min(step + 1, self.chart.length)]
        focus_x = x + 0.6 * (next_x - x)
        focus_y = y + 0.6 * (next_y - y)
        anchor_color = step % 2
        if self.focus:
            elapsed_frame = max(0.0, now - self.drawn_at)
            # 换向只改变虚线的转速符号，沿用上一帧的相位。
            if orbiting:
                dash_delta = math.copysign(elapsed_frame * ORBIT_DASHES_PER_SECOND, arc.sweep)
                self.orbit_dash_phase = (self.orbit_dash_phase - dash_delta) % 1.0

            self.orbit_handoff.switch(anchor_color, now)

            # 临界阻尼保留转向前的速度，卡帧恢复时限制单帧追赶量。
            frame_time = min(0.05, elapsed_frame)
            decay = math.exp(-CAMERA_FOLLOW_RATE * frame_time)
            focus = []
            velocity = []
            for target, position, speed in zip((focus_x, focus_y), self.focus, self.focus_velocity):
                offset = position - target
                travel = (speed + CAMERA_FOLLOW_RATE * offset) * frame_time
                focus.append(target + (offset + travel) * decay)
                velocity.append((speed - CAMERA_FOLLOW_RATE * travel) * decay)
            focus_x, focus_y = focus
            self.focus_velocity = tuple(velocity)
        else:
            self.focus_velocity = (0.0, 0.0)
            self.orbit_handoff = OrbitHandoff(anchor_color)
        self.focus = (focus_x, focus_y)
        self.drawn_at = now

        track = self.chart.windows[step]
        if wrong_input:
            wrong_step, wrong_elapsed = wrong_input
            age = max(0.0, now - start - wrong_elapsed) / WRONG_INPUT_DURATION
            if age < 1.0:
                wrong_x, wrong_y = self.chart.tiles[wrong_step]
                wrong_heading, _ = _orbit_heading(
                    self.chart.arcs[wrong_step], wrong_elapsed + origin, wrong_step == first_step,
                )
                # 轨道整数部分照常解码，小数部分携带红叉相对当前砖的坐标和淡出量。
                track = (
                    track[0] + 0.25 + (wrong_x - x + math.cos(wrong_heading)) / 32.0,
                    track[1] + 0.25 + (wrong_y - y + math.sin(wrong_heading)) / 32.0,
                    track[2] + (1.0 - age) * 0.5,
                    track[3],
                )
        moving_extent = 2.0 - self.orbit_handoff.radius(now)
        orbit = tuple(round(value, 4) for value in (
            math.cos(heading) * moving_extent, math.sin(heading) * moving_extent, focus_x - x, focus_y - y,
        ))
        return track, orbit, anchor_color, trail_span, old_heading, old_span, old_age

    def _smoke_frame(self, step, now, heading, moving_time, arc):
        """
        保留刚交接一侧的弧段，让已经留下的烟雾在原轨迹上散去。
        """
        if self.smoke and self.smoke[0] == step:
            started_at = self.smoke[1]
        else:
            started_at = now
            self.departing_smoke = self.smoke[2:] if self.smoke and self.smoke[0] == step - 1 else ()

        # 提前落脚后球会先停在入段方向，只在实际绕行过的部分生成烟雾。
        duration = min(SMOKE_LIFETIME, moving_time, now - started_at)
        arc_length = min(SMOKE_ARC_LIMIT, duration * math.pi / arc.beat)
        span = -math.copysign(arc_length, arc.sweep)
        self.smoke = (step, started_at, now, heading, span)
        if self.departing_smoke:
            stopped_at, old_heading, old_span = self.departing_smoke
            old_age = (now - stopped_at) / SMOKE_LIFETIME
            if old_age < 1.0:
                return span, old_heading, old_span, old_age
            self.departing_smoke = ()
        return span, 0.0, 0.0, 0.0
