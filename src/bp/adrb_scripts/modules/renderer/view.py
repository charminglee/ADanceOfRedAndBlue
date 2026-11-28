# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


import math
from collections import deque
from operator import itemgetter

from ...common.constant import ScreenMode
from ...common.worlds import SONG_AUTO_PLAY_LABEL, SONG_LABEL_INDEX, SONG_LABEL_ROWS, WORLD_CHARTS
from ...lib.chart import START_LEAD
from ...nuoyanlib.client import LvComp
from ..arcade.config import FAIL_ANIMATION_DURATION, FAIL_RESULT_TIME, SONG_PAGE_SIZE
from ..arcade.layout import ORIENTATIONS, screen_blocks
from ..arcade.menu import DIRECTIONS, INTRO_DURATION, ORBIT_PERIOD, orbit_heading, title_heading
from .board.board import BoardLayer, TEMPO_ICON_FPS, TEMPO_ICON_LOOP_FRAMES
from .board.planets import ORBIT_DASHES_PER_SECOND, PlanetMotion, REVOLUTION, SMOKE_LIFETIME, opening_radius
from .camera.motion import CameraMotion, FollowCamera
from .packing import pack_camera_word, pack_render_word, pack_screen_word
from .ui import calibration_frame, clear_frame, countdown_stage


JUDGMENTS_PER_PANEL = 16
JUDGMENT_POSITION_STEPS = 512.0
TEMPO_FRAME_STRIDE = 6
CLEAR_TRAIL_MAX_SPAN = 2.8
JUDGMENT_DURATION = 0.42
JUDGMENT_HALF_WIDTH = 0.19 * 0.8
JUDGMENT_HALF_HEIGHT = JUDGMENT_HALF_WIDTH * 1.5 / 8.0
JUDGMENT_LINE_HEIGHT = 2 * JUDGMENT_HALF_HEIGHT + 0.008


class ScreenView(object):
    """
    组装三层画面，集中处理屏幕着色器的参数编码。
    """
    def __init__(self, state, screen, chart, now, camera_track=None):
        self.anchor = tuple(state['anchor'])
        self.center = tuple(screen['center'])
        self.dimension = state['dimension']
        self.yaw = screen['yaw']
        self.model_ready = False
        self.uniforms = ()
        orientation, facing = next((i, facing) for i, facing in enumerate(ORIENTATIONS) if facing[2] == self.yaw)
        self.parts = tuple(screen_blocks(self.anchor, orientation)[1:])
        self.normal = facing[:2]
        self.judgment_panels = 0
        self._start_scene(chart, camera_track, state)
        self.state = state
        self.start = screen['start']
        self.launch_at = self.start - START_LEAD
        self.origin = screen['origin']
        self.menu_at = screen['menu_at']
        self.menu_planets = PlanetMotion()
        self.menu_launch = (state['menu'][3], now if state['mode'] == ScreenMode.IDLE else self.menu_at)

    def draw(self, now, active, reload_status, input_offset, calibration, auto_play=False):
        """
        生成当前画面，写入底板并缓存成功提交的值。
        """
        frame = self.frame(now, active, reload_status, input_offset, calibration, auto_play)
        block_info = LvComp.BlockInfo
        accepted = True
        for index, values in enumerate(frame):
            if index < len(self.uniforms) and values == self.uniforms[index]:
                continue
            accepted = block_info.SetBlockEntityExtraUniforms(self.anchor, index + 1, values) and accepted
        if accepted:
            self.uniforms = frame

    def draw_judgments(self):
        """
        将判定写入屏幕附属方块。
        """
        labels = self.judgment_frame
        block_info = LvComp.BlockInfo
        count = (len(labels) + JUDGMENTS_PER_PANEL - 1) // JUDGMENTS_PER_PANEL
        for part in self.parts[count:self.judgment_panels]:
            for slot in range(1, 5):
                block_info.SetBlockEntityExtraUniforms(part, slot, (1.0,) * 4)
        ready_panels = self.judgment_panels
        self.judgment_panels = 0
        for panel, part in enumerate(self.parts[:count]):
            # 对齐主面板，并偏向观察者以避免两个面共用深度。
            if panel >= ready_panels:
                nx, nz = self.normal
                x, y, z = self.center
                px, py, pz = part
                offset = (x - px + nx * 0.003, y - 1.0 - py, z - pz + nz * 0.003)
                if not (
                    block_info.SetBlockEntityModelPosOffset(part, offset)
                    and block_info.SetBlockEntityModelRotation(part, -self.yaw, "y")
                ):
                    break
            self.judgment_panels += 1
            first = panel * JUDGMENTS_PER_PANEL
            words = [
                pack_render_word((
                    int(round((x + 0.25) * JUDGMENT_POSITION_STEPS)),
                    int(round((y + 0.25) * JUDGMENT_POSITION_STEPS)),
                    int(grade) + 16 * max(1, int(round(opacity * 63.0))),
                ))
                for x, y, grade, opacity in labels[first:first + JUDGMENTS_PER_PANEL]
            ]
            words.extend([1.0] * (JUDGMENTS_PER_PANEL - len(words)))
            for slot in range(4):
                first_word = slot * 4
                block_info.SetBlockEntityExtraUniforms(part, slot + 1, tuple(words[first_word:first_word + 4]))

    def _start_scene(self, chart, camera_track, state):
        """
        创建独立的棋盘和镜头运行状态。
        """
        self.board = BoardLayer(chart) if chart else None
        self.judgments = deque()
        self.judgment_frame = ()
        self.camera_track = camera_track
        self.camera = None
        if camera_track:
            self.camera = CameraMotion(camera_track, state['first_step'])
        elif chart:
            self.camera = FollowCamera()

    def apply(self, state, chart, screen, now, camera_track=None):
        """
        对局切换时重置局内动画和判定。
        """
        previous_chart = self.board.chart if self.board else None
        mode = state['mode']
        previous_mode = self.state['mode']
        if (
            state['run'] != self.state['run'] or chart != previous_chart or camera_track != self.camera_track
            or (mode == ScreenMode.PLAY and (
                previous_mode == ScreenMode.READY or state['first_step'] != self.state['first_step']
            ))
        ):
            self._start_scene(chart, camera_track, state)
            self.launch_at = screen['start'] - START_LEAD
        elif mode == ScreenMode.PLAY and screen['start'] != self.start:
            # 实际开播后对齐歌曲时间，保持开场发射和公转连续。
            self.board.launch_sync = (now - screen['start'], screen['start'] - self.start)
        if mode not in (ScreenMode.PLAY, ScreenMode.FAIL):
            if self.board:
                self.board.planets.smoke.clear()
        if mode != previous_mode and (previous_mode, mode) != (ScreenMode.IDLE, ScreenMode.SELECT):
            self.menu_planets.clear()
            if mode == ScreenMode.SELECT:
                self.menu_launch = (state['menu'][3], screen['menu_at'])
        self.state = state
        self.start = screen['start']
        self.origin = screen['origin']
        self.menu_at = screen['menu_at']

    def _expire_judgments(self, now):
        """
        依次移除已经完成淡出的判定。
        """
        while self.judgments and now - self.judgments[0][0] >= JUDGMENT_DURATION:
            self.judgments.popleft()

    def judgment(self, previous, step, now):
        """
        命中反馈归属落脚砖，未命中反馈归属本拍目标砖。
        """
        self._expire_judgments(now)
        floor = step if previous != step else self.board.chart.next_steps[step]
        self.judgments.append((now, floor, self.state['grade']))

    def _project_judgments(self, now, song_time, focus, rotation, zoom, stage):
        """
        将仍可见的判定投影到屏幕，后出现的文字避让已有文字。
        """
        self._expire_judgments(now)
        if not self.judgments or zoom <= 0.0:
            return ()
        chart = self.board.chart
        _, motion_time, variant = chart.layout.frame(int(chart.track[0][2]), song_time, self.state['first_step'])
        origin_x, origin_y = (0.5, 0.515) if self.camera_track else (0.39, 0.51)
        angle = math.radians(rotation)
        cosine, sine = math.cos(angle), math.sin(angle)
        scale = chart.layout.tile_size * 0.112 / (1.5 * zoom)

        # 使用与棋盘相同的逆镜头旋转，字图始终与屏幕对齐。
        labels = []
        for at, floor, grade in self.judgments:
            x, y = chart.layout.position(floor, motion_time, variant)
            dx, dy = x - focus[0], y - focus[1]
            x = origin_x + (cosine * dx + sine * dy) * scale / 1.5
            y = origin_y - (-sine * dx + cosine * dy) * scale - 0.086
            if stage and abs(x - 0.495) < 0.25 and 0.217 - JUDGMENT_HALF_HEIGHT < y < 0.337 + JUDGMENT_HALF_HEIGHT:
                y = 0.217 - JUDGMENT_HALF_HEIGHT - 0.020
            if not -JUDGMENT_HALF_WIDTH < x < 1.0 + JUDGMENT_HALF_WIDTH:
                continue
            for old_x, old_y, _, _ in sorted(labels, key=itemgetter(1), reverse=True):
                if abs(x - old_x) < 2 * JUDGMENT_HALF_WIDTH and abs(y - old_y) < JUDGMENT_LINE_HEIGHT:
                    y = old_y - JUDGMENT_LINE_HEIGHT
            if -JUDGMENT_HALF_HEIGHT < y < 1.0 + JUDGMENT_HALF_HEIGHT:
                opacity = 1.0 - max(0.0, now - at) / JUDGMENT_DURATION
                labels.append((x, y, float(grade), opacity))
        return labels

    def hide(self):
        """
        清除不可见屏幕的拖尾历史并重置关卡镜头。
        """
        self.menu_planets.clear()
        if self.board:
            if not self.camera_track:
                self.camera.reset()
            self.board.planets.clear()

    def frame(self, now, active, reload_status, input_offset, calibration, auto_play=False):
        """
        将谱面位置与 UI 状态编码为现有的四组 uniform。
        """
        state = self.state
        mode = state['mode']
        self.judgment_frame = ()
        progress_notice = 2.0 * reload_status
        if mode == ScreenMode.CALIBRATION:
            return calibration_frame(progress_notice, active, calibration)
        if mode in (ScreenMode.IDLE, ScreenMode.SELECT):
            return self._menu_frame(now, progress_notice)

        if mode == ScreenMode.SONGS:
            songs = WORLD_CHARTS[state['world']]
            page = state['song_page']
            first = page * SONG_PAGE_SIZE
            labels = tuple(
                (SONG_LABEL_INDEX[name] + 0.5) / SONG_LABEL_ROWS
                for name, _ in songs[first:first + SONG_PAGE_SIZE]
            )
            auto_play_row = (SONG_LABEL_INDEX[SONG_AUTO_PLAY_LABEL] + 0.5) / SONG_LABEL_ROWS
            return (
                (pack_screen_word(mode), auto_play_row if auto_play else -auto_play_row, progress_notice, 0.0),
                (1.0 / SONG_LABEL_ROWS, float(page > 0), float(first + SONG_PAGE_SIZE < len(songs)),
                 float(state['song_error'])),
                labels + (0.0,) * (SONG_PAGE_SIZE - len(labels)),
            )

        step = state['step']
        wrong_input = state['wrong_input']
        playing = mode == ScreenMode.PLAY
        ready = mode == ScreenMode.READY
        clear = mode == ScreenMode.CLEAR
        failed = mode == ScreenMode.FAIL
        if ready:
            ready_age = max(0.0, now - self.launch_at)
            now = self.start
            input_offset = 0.0
        elapsed = now - self.start if playing else state['elapsed']
        clear_age = max(0.0, now - self.start - elapsed) if clear else 0.0
        fail_age = max(0.0, now - self.start - elapsed) if failed else None

        first_step = state['first_step']
        # 结算冻结歌曲与轨道时钟，终点公转单独使用通关后的经过时间。
        origin = self.origin - input_offset
        board = self.board.frame(
            now, step, first_step, elapsed, origin, self.start, playing, wrong_input,
            launch_lead=self.start - self.launch_at, clear_age=clear_age, fail_age=fail_age,
        )
        chart = self.board.chart
        pivot = board.track[:2]
        tile_size = chart.layout.tile_size
        if self.camera_track:
            focus, rotation, zoom = self.camera.frame(elapsed + origin, step)
        else:
            grid_pivot = tuple(axis / tile_size for axis in pivot)
            camera_time = self.start + elapsed if failed else now
            focus = self.camera.frame(camera_time, grid_pivot, chart.tiles[min(step + 1, chart.length)])
            rotation, zoom = 0.0, 1.0
        orbit = board.orbit + tuple(round(value * tile_size - axis, 4) for value, axis in zip(focus, pivot))
        camera = pack_camera_word(rotation, zoom, bool(self.camera_track), reload_status)
        tempo_frame = int(max(0.0, elapsed - input_offset) * TEMPO_ICON_FPS) % TEMPO_ICON_LOOP_FRAMES
        # 倒数跟随歌曲时钟，判定文字沿自己的时钟淡出。
        stage = 0
        if playing:
            arc = chart.arcs[step] if step < chart.length else None
            opening = arc if step == first_step and chart.count_in else None
            stage = countdown_stage(elapsed + origin, opening, chart.count_in, arc)
        if self.judgments:
            self.judgment_frame = self._project_judgments(now, elapsed + origin, focus, rotation, zoom, stage)
        if not playing:
            name = next(name for name, path in WORLD_CHARTS[state['world']] if path == state['chart'])
            song_label = SONG_LABEL_INDEX[name]
        if ready:
            dash_phase = -ready_age * ORBIT_DASHES_PER_SECOND * chart.arcs[step].clockwise
            return (
                (pack_screen_word(mode, dash_phase), 0.0, camera, 0.0),
                (float(song_label * 32 + tempo_frame), 0.0, 0.0, 0.0),
                board.track,
                (0.0, 0.0) + orbit[2:],
            )
        if clear:
            (first, second), feedback = clear_frame(state['result'], song_label, tempo_frame)
            # 终点是定半径公转，用十位字段传送有方向的拖尾弧长，保留统计占用的粒子槽位。
            span = chart.clear_velocity * min(clear_age, SMOKE_LIFETIME)
            span = max(-CLEAR_TRAIL_MAX_SPAN, min(CLEAR_TRAIL_MAX_SPAN, span))
            trail_phase = (511 + int(round(511 * span / CLEAR_TRAIL_MAX_SPAN))) / 1023.0
            screen = pack_screen_word(mode, self.board.planets.dash_phase, board.color, trail_phase)
            return (screen, first, camera, second), feedback, board.track, orbit

        if not playing:
            # 从整首谱面的起点计算进度，从检查点重试后仍显示整首谱面的完成度。
            completion = (step - chart.first_step) * 100 // (chart.length - chart.first_step)
            smoke, clock, link = board.trail
            # 向下量化失败时钟，爆炸只能在球位真正到达支点之后触发。
            phase_code = min(1023, int(fail_age * 1023 / FAIL_ANIMATION_DURATION))
            phase = phase_code / 1023.0
            screen = pack_screen_word(mode, self.board.planets.dash_phase, board.color, phase, clock, link)
            # 槽位切换与着色器的十位时间量化一致，避免淡入首帧把拖尾误读成检查点。
            animating = phase_code * FAIL_ANIMATION_DURATION < FAIL_RESULT_TIME * 1023
            feedback = (
                float(song_label * 32 + tempo_frame), float(completion), smoke[2] if animating else 0.0,
                smoke[3] if animating else float(state['checkpoint'] >= 0),
            )
            return (screen, smoke[0], camera, smoke[1]), feedback, board.track, orbit

        smoke, clock, link = board.trail
        screen = pack_screen_word(mode, self.board.planets.dash_phase, board.color, smoke_clock=clock, smoke_link=link)
        return (
            (screen, smoke[0], camera, smoke[1]),
            (float(stage + TEMPO_FRAME_STRIDE * tempo_frame), smoke[3], board.wrong, smoke[2]),
            board.track,
            orbit,
        )

    def _menu_frame(self, now, progress_notice):
        """
        组装标题与开始地图的公转效果、镜头和落脚点坐标。
        """
        state = self.state
        mode = state['mode']
        x, y, direction, turn = state['menu']
        idle = mode == ScreenMode.IDLE
        elapsed = max(0.0, now - self.menu_at)
        color = turn % 2

        # 保留未取模的转角，采样跨过零度时仍可比较转动方向。
        launch_turn, launch_at = self.menu_launch
        speed = REVOLUTION / ORBIT_PERIOD
        heading = (
            title_heading(launch_at) - speed * (now - launch_at)
            if idle else orbit_heading(direction, 0.0) - speed * elapsed
        )
        launch_elapsed = now - launch_at
        duration = ORBIT_PERIOD * 0.25

        def position_before(age):
            """
            回溯菜单球位的转角和展开半径。
            """
            radius = opening_radius(launch_elapsed - age, duration) if turn == launch_turn else 1.0
            return heading + speed * age, radius

        _, radius = position_before(0.0)
        extent = self.menu_planets.extent(color, now, radius, 1)
        smoke, clock, link = self.menu_planets.smoke.frame(turn, now, (x, y), 1 - color, position_before)
        screen = pack_screen_word(
            mode, self.menu_planets.dash_phase, color, heading % REVOLUTION / REVOLUTION, clock, link,
        )
        if idle:
            return (screen, smoke[0], progress_notice + extent, smoke[1]), (0.0, 0.0, smoke[2], smoke[3])
        reveal = min(1.0, elapsed / INTRO_DURATION) if state['menu_intro'] else 1.0
        session = (screen, smoke[0], progress_notice + reveal, smoke[1])

        # 两轴共用落砖缓动，保留各自原有的镜头跟随范围。
        travel = min(1.0, elapsed / 0.18)
        easing = travel * travel * (3.0 - 2.0 * travel)
        dx, dy = DIRECTIONS[direction]
        remaining = 1.0 - easing if turn else 0.0
        horizontal = x - remaining * dx
        vertical = y - remaining * dy
        camera_x = round(horizontal - min(1.0, max(-3.0, horizontal)), 4)
        camera_y = round(vertical - min(2.0, max(0.0, vertical)), 4)
        return (
            session,
            (camera_x, smoke[2], smoke[3], extent),
            (float(x), float(y), camera_y, float(state['resume_world'])),
        )
