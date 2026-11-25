# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


import math

from ...lib.chart import START_LEAD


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
ANGLE_TICKS = 1020
WORD_BASE = 1024
MANTISSA_SIZE = 1 << 23
MARK_BASE = 8


def pack_render_word(values):
    """
    用三个十位整数写入 float32 的尾数与指数。
    """
    number = 0
    for value in reversed(values):
        number = number * WORD_BASE + value
    exponent, mantissa = divmod(number, MANTISSA_SIZE)
    return math.ldexp(1.0 + float(mantissa) / MANTISSA_SIZE, exponent)


def _track_window(directions, markers, tile):
    """
    传送前后三维方向组，每个浮点方向的量化仅用于屏幕像素。
    """
    behind = directions[max(0, tile - 3):tile][::-1]
    forward = directions[tile:tile + 8]
    tail = (forward[6:] + [0, 0])[:2]
    mask = sum(marker * MARK_BASE ** i for i, marker in enumerate(markers[tile:tile + 4]))
    return (
        -pack_render_word(behind) if mask & 1024 else pack_render_word(behind),
        -pack_render_word(forward[:3]) if mask & 2048 else pack_render_word(forward[:3]),
        pack_render_word(forward[3:6]),
        pack_render_word(tail + [mask % WORD_BASE]),
    )


def _opening_time(arc, count_in):
    """
    取开场倒数与正式公转中较早的起始时刻。
    """
    return min(arc.motion_start, arc.target - count_in * arc.initial_beat)


def _opening_radius(arc, song_time, origin, count_in):
    """
    从起始砖中心平滑展开，最长半拍。预备拍不足时提前使用开播缓冲。
    """
    half_beat = arc.initial_beat * 0.5
    duration = min(half_beat, START_LEAD)
    launch_at = max(
        origin - START_LEAD,
        min(_opening_time(arc, count_in), arc.target - half_beat - duration),
    )
    progress = min(1.0, max(0.0, (song_time - launch_at) / duration))
    return progress * progress * (3.0 - 2.0 * progress)


def _orbit_heading(arc, song_time, count_in):
    """
    开场倒数期间绕行，进入正谱后读取解析器的停顿与分段角速度。
    """
    if count_in and arc.start == arc.motion_start and arc.hold is None and song_time < arc.motion_start:
        opening = _opening_time(arc, count_in)
        degrees = max(song_time, opening) - arc.motion_start
        heading = arc.heading - degrees / arc.initial_beat * 180.0 * arc.clockwise
    else:
        heading, _ = arc.phase(song_time)
    return math.radians(heading % 360.0)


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

    def frame(self, step, now, heading, clockwise, beat, heading_before, time_past_target=0.0):
        """
        用当前支点的相位计算拖尾，并返回旧拖尾的角度、弧长和消散进度。
        """
        if self.current and self.current[0] == step:
            started_at = self.current[1]
        else:
            started_at = now
            self.departing = self.current[2:] if self.current and self.current[0] == step - 1 else ()

        # 按实际经过的角度绘制，停顿和变速也沿用各自的运动相位。
        duration = min(SMOKE_LIFETIME, now - started_at, SMOKE_ARC_LIMIT * beat / math.pi)
        past = heading_before(duration)
        span = -clockwise * min(SMOKE_ARC_LIMIT, (clockwise * (past - heading)) % (2.0 * math.pi))

        # 换位残影只保留到地砖落点，当前拖尾仍随绕行球转动。
        departing_heading, departing_span = heading, span
        if time_past_target > 0.0:
            departing_heading = heading_before(time_past_target)
            departing_span = -clockwise * max(0.0, abs(span) - time_past_target * math.pi / beat)
        self.current = (step, started_at, now, departing_heading, departing_span)
        if self.departing:
            stopped_at, old_heading, old_span = self.departing
            old_age = (now - stopped_at) / SMOKE_LIFETIME
            if old_age < 1.0:
                return span, old_heading, old_span, old_age
            self.departing = ()
        return span, 0.0, 0.0, 0.0


class BoardChart(object):
    """
    缓存谱面的几何数据及着色器使用的轨道窗口。
    """
    def __init__(self, chart):
        self.directions = chart.directions
        self.tiles = chart.tiles
        self.arcs = chart.arcs
        self.length = chart.length
        self.count_in = chart.count_in
        codes = [1 + int(round(angle * ANGLE_TICKS / 360.0)) % ANGLE_TICKS for angle in self.directions]
        markers = tuple(chart.marks.get(tile, 0) for tile in range(self.length + 1))
        self.windows = tuple(
            _track_window(codes, markers, tile) for tile in range(self.length + 1)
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
        self.smoke = SmokeTrail()

    def frame(self, now, step, first_step, elapsed, origin, start, playing, wrong_input):
        """
        计算镜头、轨道窗口、球的位置和轨迹。
        """
        song_time = elapsed + origin
        count_in = self.chart.count_in if step == first_step else 0
        moving_radius = 1.0
        if step < self.chart.length:
            arc = self.chart.arcs[step]
            heading = _orbit_heading(arc, song_time, count_in)
            if step == first_step:
                moving_radius = _opening_radius(arc, song_time, origin, count_in)
        else:
            heading = math.radians((self.chart.directions[-1] + 180.0) % 360.0)

        trail_span, old_heading, old_span, old_age = (0.0, 0.0, 0.0, 0.0)
        orbiting = playing and step < self.chart.length
        # 展开阶段的路径在虚线环内，从进入公转轨道的帧开始积累拖尾。
        if orbiting and moving_radius >= 1.0:
            trail_span, old_heading, old_span, old_age = self.smoke.frame(
                step, now, heading, arc.clockwise, arc.beat,
                lambda duration: _orbit_heading(arc, song_time - duration, count_in),
                time_past_target=max(0.0, song_time - arc.target),
            )

        x, y = self.chart.tiles[step]
        next_x, next_y = self.chart.tiles[min(step + 1, self.chart.length)]
        focus_x = x + 0.6 * (next_x - x)
        focus_y = y + 0.6 * (next_y - y)
        anchor_color = step % 2
        if self.focus:
            elapsed_frame = max(0.0, now - self.drawn_at)
            # 换向只改变虚线的转速符号，沿用上一帧的相位。
            if orbiting and (song_time >= arc.motion_start or arc.start == arc.motion_start):
                dash_delta = elapsed_frame * ORBIT_DASHES_PER_SECOND * arc.clockwise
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

        wrong_marker = 0.0
        if wrong_input:
            wrong_step, wrong_elapsed = wrong_input
            age = max(0.0, now - start - wrong_elapsed) / WRONG_INPUT_DURATION
            if age < 1.0:
                wrong_x, wrong_y = self.chart.tiles[wrong_step]
                wrong_count = self.chart.count_in if wrong_step == first_step else 0
                wrong_arc = self.chart.arcs[wrong_step]
                wrong_time = wrong_elapsed + origin
                wrong_heading = _orbit_heading(wrong_arc, wrong_time, wrong_count)
                wrong_radius = 1.0
                if wrong_step == first_step:
                    wrong_radius = _opening_radius(wrong_arc, wrong_time, origin, wrong_count)
                local_x = wrong_x - x + math.cos(wrong_heading) * wrong_radius
                local_y = wrong_y - y + math.sin(wrong_heading) * wrong_radius
                if abs(local_x) <= 6.0 and abs(local_y) <= 6.0:
                    encoded_x = int(round((local_x + 6.0) * 255.0 / 12.0))
                    encoded_y = int(round((local_y + 6.0) * 255.0 / 12.0))
                    opacity = max(1, int(round((1.0 - age) * 255.0)))
                    wrong_marker = float(encoded_x + 256 * (encoded_y + 256 * opacity))
        moving_extent = moving_radius + (1.0 - self.orbit_handoff.radius(now))
        orbit = tuple(round(value, 4) for value in (
            math.cos(heading) * moving_extent, math.sin(heading) * moving_extent, focus_x - x, focus_y - y,
        ))
        track = self.chart.windows[step]
        return track, orbit, anchor_color, trail_span, old_heading, old_span, old_age, wrong_marker
