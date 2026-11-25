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
from .planets import PlanetMotion, REVOLUTION, SMOKE_LIFETIME, opening_radius


CAMERA_FOLLOW_RATE = 16.0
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


def pack_opening_trail(elapsed, duration, heading_before):
    """
    用负值编码展开路径的末端方向、中段方向及展开或消散进度。
    """
    flight_time = min(elapsed, duration)
    age = (elapsed - flight_time) / SMOKE_LIFETIME
    if elapsed <= 0.0 or age >= 1.0:
        return 0.0

    head = heading_before(elapsed - flight_time) % REVOLUTION
    middle = heading_before(elapsed - flight_time * 0.5) % REVOLUTION
    precision = WORD_BASE - 1
    # 进度 0 到 1 对应飞行，1 到 2 对应入轨后的消散。
    return -pack_render_word((
        int(round(head * precision / REVOLUTION)),
        int(round(middle * precision / REVOLUTION)),
        int(round((flight_time / duration + age) * 0.5 * precision)),
    ))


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


def _opening_clock(arc, song_time, origin, count_in):
    """
    返回展开经过的时间和持续时间。预备拍不足时提前使用开播缓冲。
    """
    half_beat = arc.initial_beat * 0.5
    duration = min(half_beat, START_LEAD)
    launch_at = max(
        origin - START_LEAD,
        min(_opening_time(arc, count_in), arc.target - half_beat - duration),
    )
    return song_time - launch_at, duration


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
        self.planets = PlanetMotion()
        self.drawn_at = 0.0

    def frame(self, now, step, first_step, elapsed, origin, start, playing, wrong_input):
        """
        计算镜头、轨道窗口、球的位置和轨迹。
        """
        song_time = elapsed + origin
        count_in = self.chart.count_in if step == first_step else 0
        opening = ()
        moving_radius = 1.0
        if step < self.chart.length:
            arc = self.chart.arcs[step]
            heading = _orbit_heading(arc, song_time, count_in)
            if step == first_step:
                opening = _opening_clock(arc, song_time, origin, count_in)
                moving_radius = opening_radius(*opening)
        else:
            heading = math.radians((self.chart.directions[-1] + 180.0) % 360.0)

        trail_span, old_heading, old_span, old_age = (0.0, 0.0, 0.0, 0.0)
        opening_trail = 0.0
        orbiting = playing and step < self.chart.length
        if orbiting:
            def heading_before(duration):
                """
                取当前弧段上给定回溯时刻的球位方向。
                """
                return _orbit_heading(arc, song_time - duration, count_in)

            trail_span, old_heading, old_span, old_age = self.planets.smoke.frame(
                step, now, heading, arc.clockwise, arc.beat, heading_before, moving_radius,
                time_past_target=max(0.0, song_time - arc.target),
            )
            if opening:
                opening_elapsed, opening_duration = opening
                opening_trail = pack_opening_trail(opening_elapsed, opening_duration, heading_before)

        x, y = self.chart.tiles[step]
        next_x, next_y = self.chart.tiles[min(step + 1, self.chart.length)]
        focus_x = x + 0.6 * (next_x - x)
        focus_y = y + 0.6 * (next_y - y)
        anchor_color = step % 2
        dash_direction = 0
        if orbiting and (song_time >= arc.motion_start or arc.start == arc.motion_start):
            dash_direction = arc.clockwise
        moving_extent = self.planets.extent(anchor_color, now, moving_radius, dash_direction)
        if self.focus:
            elapsed_frame = max(0.0, now - self.drawn_at)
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
                    wrong_radius = opening_radius(*_opening_clock(wrong_arc, wrong_time, origin, wrong_count))
                local_x = wrong_x - x + math.cos(wrong_heading) * wrong_radius
                local_y = wrong_y - y + math.sin(wrong_heading) * wrong_radius
                if abs(local_x) <= 6.0 and abs(local_y) <= 6.0:
                    encoded_x = int(round((local_x + 6.0) * 255.0 / 12.0))
                    encoded_y = int(round((local_y + 6.0) * 255.0 / 12.0))
                    opacity = max(1, int(round((1.0 - age) * 255.0)))
                    wrong_marker = float(encoded_x + 256 * (encoded_y + 256 * opacity))
        orbit = tuple(round(value, 4) for value in (
            math.cos(heading) * moving_extent, math.sin(heading) * moving_extent, focus_x - x, focus_y - y,
        ))
        track = self.chart.windows[step]
        return track, orbit, anchor_color, trail_span, opening_trail or old_heading, old_span, old_age, wrong_marker
