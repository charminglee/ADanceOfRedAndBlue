# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


import math

from ...lib.chart import START_LEAD
from .packing import WORD_BASE, pack_render_word
from .planets import PlanetMotion, REVOLUTION, SMOKE_LIFETIME


CAMERA_FOLLOW_RATE = 16.0
WRONG_INPUT_DURATION = 0.42
TEMPO_ICON_FPS = 5
TEMPO_ICON_LOOP_FRAMES = 20
ANGLE_TICKS = 1020
MARK_BASE = 8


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


def _opening_radius(elapsed, duration):
    """
    按 OnMusicScheduled 使用的 DOTween 默认 OutQuad 展开半径。
    """
    progress = min(1.0, max(0.0, elapsed / duration))
    return progress * (2.0 - progress)


def _orbit_heading(arc, song_time, opening):
    """
    开场从第一段入段相位按拍回推，正谱取分段角速度。
    """
    if opening and song_time < arc.motion_start:
        beats = (song_time - arc.motion_start) / arc.initial_beat
        heading = arc.heading - beats * 180.0 * arc.clockwise
    else:
        heading, _ = arc.phase(song_time)
    return math.radians(heading)


def _orbit_speed(arc, song_time):
    """
    取第一段指定相位处的角速度大小，单位为弧度每秒。
    """
    for at, _, speed in reversed(arc.speed_parts):
        if song_time >= at:
            return math.radians(speed)
    return math.pi / arc.initial_beat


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
        # OnMusicScheduled 用曲目 BPM 计算 50 / BPM，最长半秒。
        self.launch_duration = min(chart.base_beat * (5.0 / 6.0), 0.5)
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
        self.launch_sync = ()
        self.drawn_at = 0.0

    def _heading_at(self, arc, elapsed, origin, opening, launch_lead):
        """
        沿按键时钟展开，接轨时匹配两端的相位和角速度。
        """
        if opening and self.launch_sync:
            confirmed, delay = self.launch_sync
            launch_end = self.chart.launch_duration - launch_lead
            first_target = arc.target - origin
            # 同速段的相位修正峰值为 1.5 倍平均值，首拍前预留对应时长。
            correction_time = min(arc.initial_beat, 1.5 * abs(delay))
            handoff = max(confirmed, min(launch_end, first_target - correction_time))
            if elapsed < handoff:
                return _orbit_heading(arc, elapsed + origin + delay, True)
            join = handoff + arc.initial_beat
            if first_target > handoff:
                join = min(join, first_target)
            prior_time = handoff + origin + delay
            target_time = join + origin
            prior = _orbit_heading(arc, prior_time, True)
            target = _orbit_heading(arc, target_time, True)
            rotation = (prior - target) * arc.clockwise
            duration = join - handoff
            entry_tangent = _orbit_speed(arc, prior_time) * duration
            exit_tangent = _orbit_speed(arc, target_time) * duration
            # 三次 Hermite 保持两端角速度。选取同方向的整圈来避免中途反转。
            minimum = max(entry_tangent, exit_tangent) / 3.0
            extra_rotation = REVOLUTION * max(0.0, math.ceil((minimum - rotation) / REVOLUTION))
            if elapsed >= join:
                return _orbit_heading(arc, elapsed + origin, True) - arc.clockwise * extra_rotation
            progress = (elapsed - handoff) / duration
            left = 1.0 - progress
            moved = progress * (
                (rotation + extra_rotation) * progress * (3.0 - 2.0 * progress)
                + left * (entry_tangent * left - exit_tangent * progress)
            )
            return prior - arc.clockwise * moved
        return _orbit_heading(arc, elapsed + origin, opening)

    def frame(
        self, now, step, first_step, elapsed, origin, start, playing, wrong_input,
        launch_lead=START_LEAD,
    ):
        """
        计算镜头、轨道窗口、球的位置和轨迹。
        """
        song_time = elapsed + origin
        opening = step == first_step
        launch_elapsed = elapsed + launch_lead
        launch_duration = self.chart.launch_duration
        moving_radius = 1.0
        if step < self.chart.length:
            arc = self.chart.arcs[step]
            heading = self._heading_at(arc, elapsed, origin, opening, launch_lead)
            if opening:
                moving_radius = _opening_radius(launch_elapsed, launch_duration)
        else:
            heading = math.radians((self.chart.directions[-1] + 180.0) % 360.0)

        x, y = self.chart.tiles[step]
        anchor_color = step % 2
        orbiting = playing and step < self.chart.length
        position_before = None
        if orbiting:
            def position_before(duration):
                """
                回溯当前弧段上的实际转角和展开半径。
                """
                radius = _opening_radius(launch_elapsed - duration, launch_duration) if opening else 1.0
                heading = self._heading_at(arc, elapsed - duration, origin, opening, launch_lead)
                return heading, radius

        launch_trail = opening and launch_elapsed < launch_duration + SMOKE_LIFETIME
        trail = self.planets.smoke.frame(step, now, (x, y), 1 - anchor_color, position_before, launch_trail)

        next_x, next_y = self.chart.tiles[min(step + 1, self.chart.length)]
        focus_x = x + 0.6 * (next_x - x)
        focus_y = y + 0.6 * (next_y - y)
        dash_direction = 0
        if orbiting and (opening or song_time >= arc.motion_start or arc.start == arc.motion_start):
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
                wrong_opening = wrong_step == first_step
                wrong_arc = self.chart.arcs[wrong_step]
                wrong_heading = self._heading_at(wrong_arc, wrong_elapsed, origin, wrong_opening, launch_lead)
                wrong_radius = 1.0
                if wrong_opening:
                    wrong_radius = _opening_radius(wrong_elapsed + launch_lead, launch_duration)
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
        return track, orbit, anchor_color, trail, wrong_marker
