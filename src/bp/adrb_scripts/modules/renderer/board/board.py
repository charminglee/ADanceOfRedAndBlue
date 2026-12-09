# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
构建街机棋盘场景，编译曲目地砖数据，并按歌曲时钟绘制轨道、双球、拖尾和错误输入反馈。
"""


import math

from ....lib.chart import START_LEAD
from ...arcade.config import FAIL_COLLISION_TIME
from ..packing import WORD_BASE, pack_render_word
from .planets import PlanetMotion, REVOLUTION, SMOKE_LIFETIME, failure_orbit
from .track import TRACK_NUMBERS, TrackLayout, direction_code


WRONG_INPUT_DURATION = 0.42
TEMPO_ICON_FPS = 5
TEMPO_ICON_LOOP_FRAMES = 20


class BoardFrame(object):
    """
    保存向屏幕渲染器提交的棋盘、绕行球和输入反馈数据。
    """
    __slots__ = ('track', 'orbit', 'color', 'trail', 'wrong')

    def __init__(self, track, orbit, color, trail, wrong):
        self.track = track
        self.orbit = orbit
        self.color = color
        self.trail = trail
        self.wrong = wrong


def _opening_radius(elapsed, duration, from_flight=False):
    """
    按 OnMusicScheduled 的 OutQuad 展开半径，接续飞行时先平滑起步。
    """
    progress = min(1.0, max(0.0, elapsed / duration))
    radius = progress * (2.0 - progress)
    if from_flight:
        release = min(1.0, progress * 5.0)
        radius *= release * (2.0 - release)
    return radius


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
    缓存独立于视野的棋盘与当前地砖数据。
    """
    def __init__(self, chart):
        self.path = chart.path
        self.background = chart.background
        self.directions = chart.directions
        self.layout = TrackLayout(chart)
        self.tiles = tuple(pose[:2] for pose in self.layout.poses)
        self.arcs = chart.arcs
        self.next_steps = chart.next_steps
        self.length = chart.length
        self.first_step = chart.first_step
        self.count_in = chart.count_in
        final_arc = next(arc for arc in reversed(self.arcs) if not arc.auto)
        self.clear_velocity = -final_arc.clockwise * _orbit_speed(final_arc, final_arc.target)
        # OnMusicScheduled 用曲目 BPM 计算 50 / BPM，最长半秒。
        self.launch_duration = min(chart.base_beat * (5.0 / 6.0), 0.5)
        atlas = float(TRACK_NUMBERS.get(chart.path, 0))
        codes = [direction_code(angle) for angle in self.directions] + [0]
        tile_size = self.layout.tile_size
        self.track = tuple(
            (x * tile_size, y * tile_size, atlas, pack_render_word((code, step % WORD_BASE, step // WORD_BASE)))
            for step, ((x, y), code) in enumerate(zip(self.tiles, codes))
        )


class BoardLayer(object):
    """
    根据曲目时间绘制地砖、双球与轨道效果。
    """
    def __init__(self, chart):
        self.chart = chart
        self.planets = PlanetMotion()
        self.launch_sync = ()
        self.launch_from_flight = False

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
        launch_lead=START_LEAD, clear_age=0.0, fail_age=None,
    ):
        """
        用世界单位计算支点、球位和拖尾，按谱面时钟更新轨道。
        """
        song_time = elapsed + origin
        opening = step == first_step
        launch_elapsed = elapsed + launch_lead
        launch_duration = self.chart.launch_duration
        orbit_radius = self.chart.layout.tile_size
        moving_radius = orbit_radius
        dash_direction = 0
        if step < self.chart.length:
            arc = self.chart.arcs[step]
            heading = self._heading_at(arc, elapsed, origin, opening, launch_lead)
            if opening:
                moving_radius *= _opening_radius(launch_elapsed, launch_duration, self.launch_from_flight)
            if fail_age is not None:
                velocity = -arc.clockwise * _orbit_speed(arc, song_time)
                heading, moving_radius = failure_orbit(heading, moving_radius, velocity, fail_age, orbit_radius)
                dash_direction = arc.clockwise if fail_age < FAIL_COLLISION_TIME else 0
        else:
            heading = math.radians((self.chart.directions[-1] + 180.0) % 360.0)
            if clear_age > 0.0:
                # 轨道仍使用冻结的歌曲时刻，只有终点公转沿末段的速度与方向推进。
                velocity = self.chart.clear_velocity
                heading += (clear_age * velocity) % REVOLUTION
                dash_direction = -1 if velocity > 0.0 else 1

        track = self.chart.track[step]
        render_word, motion_time, variant = self.chart.layout.frame(int(track[2]), song_time, first_step)
        x, y = self.chart.layout.position(step, motion_time, variant)
        x, y = x * orbit_radius, y * orbit_radius
        anchor_color = step % 2
        orbiting = playing and step < self.chart.length
        position_before = None
        if orbiting:
            def position_before(duration):
                """
                回溯当前弧段上的实际转角和展开半径。
                """
                radius = orbit_radius
                if opening:
                    radius *= _opening_radius(launch_elapsed - duration, launch_duration, self.launch_from_flight)
                heading = self._heading_at(arc, elapsed - duration, origin, opening, launch_lead)
                return heading, radius

        if fail_age is not None and fail_age < FAIL_COLLISION_TIME:
            def position_before(duration):
                """
                跨失败时刻保留原弧段的拖尾，再沿收拢轨迹继续发射。
                """
                age = fail_age - duration
                radius = orbit_radius
                if opening:
                    radius *= _opening_radius(
                        launch_elapsed + min(0.0, age), launch_duration, self.launch_from_flight,
                    )
                heading = self._heading_at(arc, elapsed + min(0.0, age), origin, opening, launch_lead)
                return failure_orbit(heading, radius, velocity, age, orbit_radius)

        if orbiting and (opening or song_time >= arc.motion_start or arc.start == arc.motion_start):
            dash_direction = arc.clockwise
        launch_trail = opening and launch_elapsed < launch_duration + SMOKE_LIFETIME
        moving_extent, trail = self.planets.sample(
            step, now, (x, y), anchor_color, moving_radius, dash_direction, position_before,
            launch=launch_trail, orbit_radius=orbit_radius, shrinking=fail_age is not None,
        )
        cosine, sine = math.cos(heading), math.sin(heading)

        wrong_marker = 0.0
        if wrong_input:
            wrong_step, wrong_elapsed = wrong_input[:2]
            failure_marker = len(wrong_input) > 2 and wrong_input[2]
            age = max(0.0, now - start - wrong_elapsed) / WRONG_INPUT_DURATION
            if age < 1.0:
                wrong_x, wrong_y = self.chart.layout.position(wrong_step, wrong_elapsed + origin, variant)
                wrong_opening = wrong_step == first_step
                wrong_arc = self.chart.arcs[wrong_step]
                wrong_heading = self._heading_at(wrong_arc, wrong_elapsed, origin, wrong_opening, launch_lead)
                wrong_radius = orbit_radius
                if wrong_opening:
                    wrong_radius *= _opening_radius(
                        wrong_elapsed + launch_lead, launch_duration, self.launch_from_flight,
                    )
                local_x = (wrong_x * orbit_radius - x + math.cos(wrong_heading) * wrong_radius) / orbit_radius
                local_y = (wrong_y * orbit_radius - y + math.sin(wrong_heading) * wrong_radius) / orbit_radius
                if abs(local_x) <= 6.0 and abs(local_y) <= 6.0:
                    encoded_x = int(round((local_x + 6.0) * 255.0 / 12.0))
                    encoded_y = int(round((local_y + 6.0) * 255.0 / 12.0))
                    opacity = max(1, int(round((1.0 - age) * 255.0)))
                    wrong_marker = float(encoded_x + 256 * (encoded_y + 256 * opacity))
                    if failure_marker:
                        # (-1, 0) 区分失败图标，保留原来的 24 位坐标和透明度。
                        wrong_marker /= -(1 << 24)
        orbit = (round(cosine * moving_extent, 4), round(sine * moving_extent, 4))
        return BoardFrame((x, y, render_word, track[3]), orbit, anchor_color, trail, wrong_marker)
