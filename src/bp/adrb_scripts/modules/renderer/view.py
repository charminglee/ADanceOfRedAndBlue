# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
组装单个街机屏幕的棋盘、开始地图、双球和镜头状态，生成并提交逐帧渲染参数。
"""


from collections import deque

from ...common.constant import ScreenMode
from ...lib.chart import START_LEAD
from ...nuoyanlib.client import LvComp
from ..arcade.calibration import BEAT, PI
from ..arcade.config import FAIL_ANIMATION_DURATION, FAIL_COLLISION_TIME
from ..arcade.menu import DIRECTIONS, INTRO_DURATION, ORBIT_PERIOD, orbit_heading, title_heading
from ..arcade.page_transition import page_progress
from .background.background import background_tick
from .background.config import SONG_BACKGROUNDS
from .board.board import BoardLayer, TEMPO_ICON_FPS, TEMPO_ICON_LOOP_FRAMES
from .board.planets import (
    ORBIT_DASHES_PER_SECOND, PlanetMotion, REVOLUTION, SMOKE_LIFETIME, opening_radius, pack_circular_planets,
)
from .camera.motion import CameraMotion, FollowCamera
from .judgments import JUDGMENT_LIMIT, pack_board_frame
from .packing import pack_camera_word, pack_screen_word
from .page_transition import PageMotion, board_balls, map_balls


class ScreenView(object):
    """
    绘制街机场景和地砖上的判定反馈。
    """
    def __init__(self, state, screen, chart, now, camera_track=None):
        self.anchor = tuple(state['anchor'])
        self.center = tuple(screen['center'])
        self.dimension = state['dimension']
        self.yaw = screen['yaw']
        self.model_ready = False
        self.uniforms = ()
        self.scene_frame = ()
        self.ball_positions = ()
        self.page_motion = None
        self.page_phase = ()
        self.map_offset = (0.0, 0.0)
        self.map_reveal = 0.0
        self._start_scene(chart, camera_track, state)
        self.state = state
        self.start = screen['start']
        self.launch_at = self.start - START_LEAD
        self.origin = screen['origin']
        self.menu_at = screen['menu_at']
        self.menu_planets = PlanetMotion()
        self.menu_launch = (state['menu'][3], now if state['mode'] == ScreenMode.IDLE else self.menu_at)

    def draw(self, now, input_offset, calibration_heading):
        """
        生成当前画面，写入底板并缓存成功提交的值。
        """
        frame = self.frame(now, input_offset, calibration_heading)
        if self.state['mode'] in (ScreenMode.READY, ScreenMode.PLAY, ScreenMode.FAIL, ScreenMode.CLEAR):
            background = self.background
            tick = background_tick(background[1], self.state, now, self.start, self.origin) if background else 0
            frame = pack_board_frame(frame, self.board.chart.layout, self.state['step'], self.judgments, now, tick)
        scene_frame = (frame, self.ball_positions)
        self.page_phase = ()
        if self.page_motion:
            progress = page_progress(self.page_motion.timing, now)
            if progress < 1.0:
                frame = self.page_motion.compose(frame, self.ball_positions, progress)
                self.page_phase = (self.page_motion.timing[0], progress)
            else:
                self.page_motion = None
        block_info = LvComp.BlockInfo
        accepted = True
        for index, values in enumerate(frame):
            if index < len(self.uniforms) and values == self.uniforms[index]:
                continue
            accepted = block_info.SetBlockEntityExtraUniforms(self.anchor, index + 1, values) and accepted
        if accepted:
            self.uniforms = frame
            if not self.page_motion:
                self.scene_frame = scene_frame

    def _start_scene(self, chart, camera_track, state):
        """
        创建独立的棋盘和镜头运行状态。
        """
        self.board = BoardLayer(chart) if chart else None
        self.background = SONG_BACKGROUNDS.get(chart.path) if chart else None
        self.judgments = deque(maxlen=JUDGMENT_LIMIT)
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
        if mode != previous_mode:
            timing = screen.get('transition', ())
            self.page_motion = (
                PageMotion(timing, self.state, state, self.scene_frame) if timing and self.scene_frame else None
            )
            # 连续切页时，只能用实际显示过的页面作离场帧。
            self.scene_frame = ()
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

    def judgment(self, previous, step, now):
        """
        命中反馈归属落脚砖，未命中反馈归属本拍目标砖。
        """
        floor = step if previous != step else self.board.chart.next_steps[step]
        self.judgments.append((now, floor, self.state['grade']))

    def hide(self):
        """
        清除不可见屏幕的拖尾历史并重置关卡镜头。
        """
        self.scene_frame = self.page_phase = ()
        self.page_motion = None
        self.menu_planets.clear()
        if self.board:
            if not self.camera_track:
                self.camera.reset()
            self.board.planets.clear()

    def frame(self, now, input_offset, calibration_heading):
        """
        组装棋盘、开始地图和双球的渲染参数。
        """
        state = self.state
        mode = state['mode']
        self.ball_positions = ()
        if mode == ScreenMode.CALIBRATION:
            if calibration_heading is None:
                return ((pack_screen_word(mode), 0.0, 0.0, 0.0),)
            age = SMOKE_LIFETIME + now % SMOKE_LIFETIME
            screen = pack_circular_planets(mode, 0.0, 0, -PI / BEAT, age)
            return ((screen, 0.0, 1.0, calibration_heading),)
        if mode in (ScreenMode.IDLE, ScreenMode.SELECT):
            return self._menu_frame(now)
        if mode == ScreenMode.SONGS:
            return ((pack_screen_word(mode), 0.0, 0.0, 0.0),)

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
        if playing and state['interrupted']:
            now = self.start + state['elapsed']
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
            focus, rotation, zoom = self.camera.frame(elapsed + origin, step, clear_age=clear_age)
        else:
            grid_pivot = tuple(axis / tile_size for axis in pivot)
            camera_time = self.start + elapsed if failed else now
            focus = self.camera.frame(camera_time, grid_pivot, chart.tiles[min(step + 1, chart.length)])
            rotation, zoom = 0.0, 1.0
        orbit = board.orbit + tuple(round(value * tile_size - axis, 4) for value, axis in zip(focus, pivot))
        authored = bool(self.camera_track)
        camera = pack_camera_word(rotation, zoom, authored)
        if not playing:
            collapsed = ready or (failed and fail_age >= FAIL_COLLISION_TIME)
            positions = (0.0, 0.0) + orbit[2:] if collapsed else orbit
            self.ball_positions = board_balls(positions, tile_size, rotation, zoom, authored, 0 if ready else board.color)
        tempo_frame = int(max(0.0, elapsed - input_offset) * TEMPO_ICON_FPS) % TEMPO_ICON_LOOP_FRAMES
        if ready:
            dash_phase = -ready_age * ORBIT_DASHES_PER_SECOND * chart.arcs[step].clockwise
            return (
                (pack_screen_word(mode, dash_phase), 0.0, camera, 0.0),
                (float(tempo_frame), 0.0, 0.0, 0.0),
                board.track,
                (0.0, 0.0) + orbit[2:],
            )
        if clear:
            screen = pack_circular_planets(
                mode, self.board.planets.dash_phase, board.color, chart.clear_velocity, clear_age,
            )
            return (screen, 0.0, camera, 0.0), (float(tempo_frame), 0.0, 0.0, 0.0), board.track, orbit

        if not playing:
            smoke, clock, link = board.trail
            # 向下量化失败时钟，爆炸只能在球位真正到达支点之后触发。
            phase_code = min(1023, int(fail_age * 1023 / FAIL_ANIMATION_DURATION))
            phase = phase_code / 1023.0
            screen = pack_screen_word(mode, self.board.planets.dash_phase, board.color, phase, clock, link)
            history = smoke if fail_age < FAIL_COLLISION_TIME else (0.0,) * 4
            return (screen, history[0], camera, history[1]), (float(tempo_frame), 0.0) + history[2:], board.track, orbit

        smoke, clock, link = board.trail
        screen = pack_screen_word(mode, self.board.planets.dash_phase, board.color, smoke_clock=clock, smoke_link=link)
        return (
            (screen, smoke[0], camera, smoke[1]),
            (float(tempo_frame), smoke[3], board.wrong, smoke[2]),
            board.track,
            orbit,
        )

    def _menu_frame(self, now):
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
            self.map_reveal = 0.0
            return (screen, smoke[0], extent, smoke[1]), (0.0, 0.0, smoke[2], smoke[3])
        reveal = min(1.0, elapsed / INTRO_DURATION) if state['menu_intro'] else 1.0
        session = (screen, smoke[0], reveal, smoke[1])

        # 两轴共用落砖缓动，保留各自原有的镜头跟随范围。
        travel = min(1.0, elapsed / 0.18)
        easing = travel * travel * (3.0 - 2.0 * travel)
        dx, dy = DIRECTIONS[direction]
        remaining = 1.0 - easing if turn else 0.0
        horizontal = x - remaining * dx
        vertical = y - remaining * dy
        camera_x = round(horizontal - min(1.0, max(-3.0, horizontal)), 4)
        camera_y = round(vertical - min(2.0, max(0.0, vertical)), 4)
        self.map_offset = (camera_x, camera_y)
        self.map_reveal = reveal * reveal * (3.0 - 2.0 * reveal)
        self.ball_positions = map_balls((x, y), self.map_offset, heading, extent, color)
        return (
            session,
            (camera_x, smoke[2], smoke[3], extent),
            (float(x), float(y), camera_y, float(state['resume_world'])),
        )
