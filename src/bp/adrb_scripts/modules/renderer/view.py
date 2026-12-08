# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
组装单个街机屏幕的棋盘、开始地图、双球和镜头状态，生成并提交逐帧渲染参数。
"""


from collections import deque

from ...common.constant import ScreenMode
from ...lib.chart import START_LEAD
from ...nuoyanlib.client import LvComp
from ..arcade.menu import INTRO_DURATION
from ..arcade.page_transition import BALL_FLIGHT, page_progress
from .background.background import song_position, song_tick
from .background.config import SONG_BACKGROUNDS
from .board.board import BoardLayer, TEMPO_ICON_FPS, TEMPO_ICON_LOOP_FRAMES
from .board.planets import ORBIT_DASHES_PER_SECOND, SMOKE_LIFETIME, PlanetMotion
from .camera.motion import CameraMotion, FollowCamera, menu_camera_offset
from .judgments import JUDGMENT_LIMIT, pack_board_frame
from .page_transition import PageMotion
from .planets import draw_planets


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
        self.page_phase = ()
        playing = self.state['mode'] == ScreenMode.PLAY
        landing = ()
        tail_age = None
        if self.page_motion:
            motion = self.page_motion
            effect, started, duration = motion.timing
            progress = page_progress(motion.timing, now)
            if progress < 1.0:
                self.page_phase = (effect, progress)
            else:
                arrived_at = started + duration
                if (
                    effect != BALL_FLIGHT or now >= arrived_at + SMOKE_LIFETIME
                    or (playing and (self.judgments or self.state['wrong_input']))
                ):
                    self.page_motion = None
                else:
                    tail_age = now - arrived_at
                    if not motion.landed:
                        landing = motion.landing
                        motion.landed = True

        frame = self.frame(now, input_offset, calibration_heading, landing)
        if self.state['mode'] in (ScreenMode.READY, ScreenMode.PLAY, ScreenMode.FAIL, ScreenMode.CLEAR):
            layout = self.board.chart.layout
            effects = layout.screen_effects
            clock_range = effects.flash_range if effects else ()
            if not clock_range and self.background:
                clock_range = 0.0, self.background[1]
            position = song_position(self.state, now, self.start, self.origin)
            tick = song_tick(position, *clock_range) if clock_range else 0
            frame = pack_board_frame(frame, layout, self.state['step'], self.judgments, now, tick)
        scene_frame = (frame, self.ball_positions)
        if self.page_motion:
            frame = self.page_motion.compose(frame, self.ball_positions, progress, tail_age, playing)
        block_info = LvComp.BlockInfo
        accepted = True
        for index, values in enumerate(frame):
            if index < len(self.uniforms) and values == self.uniforms[index]:
                continue
            accepted = block_info.SetBlockEntityExtraUniforms(self.anchor, index + 1, values) and accepted
        if accepted:
            self.uniforms = frame
            if not self.page_phase:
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
        new_run = state['run'] != self.state['run']
        continues_flight = (
            (previous_mode, mode) == (ScreenMode.READY, ScreenMode.PLAY) and not new_run
            and self.page_motion and bool(self.page_motion.destination_balls)
        )
        if mode != previous_mode or new_run:
            timing = screen.get('transition', ())
            if not continues_flight:
                self.page_motion = None
                if timing and self.scene_frame and (timing[0] != BALL_FLIGHT or self.scene_frame[1]):
                    self.page_motion = PageMotion(timing, self.state, state, self.scene_frame)
            # 连续切页时，只能用实际显示过的页面作离场帧。
            self.scene_frame = ()
        if (
            new_run or chart != previous_chart or camera_track != self.camera_track
            or (mode == ScreenMode.PLAY and (
                previous_mode == ScreenMode.READY or state['first_step'] != self.state['first_step']
            ))
        ):
            self._start_scene(chart, camera_track, state)
            self.launch_at = screen['start'] - START_LEAD
            if continues_flight:
                self.board.launch_from_flight = True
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

    def frame(self, now, input_offset, calibration_heading, landing=()):
        """
        组装棋盘、开始地图和双球的渲染参数。
        """
        state = self.state
        mode = state['mode']
        self.ball_positions = ()
        self.board_camera = ()
        if mode in (ScreenMode.CALIBRATION, ScreenMode.SONGS):
            frame, self.ball_positions = draw_planets(mode, now=now, heading=calibration_heading)
            return frame
        if mode in (ScreenMode.IDLE, ScreenMode.SELECT):
            return self._menu_frame(now, landing)

        step = state['step']
        wrong_input = state['wrong_input']
        playing = mode == ScreenMode.PLAY
        ready = mode == ScreenMode.READY
        clear = mode == ScreenMode.CLEAR
        failed = mode == ScreenMode.FAIL
        if ready:
            # 定格在开局时刻。镜头沿用游玩时的校准偏移，使落点在按键时保持一致。
            ready_age = max(0.0, now - self.launch_at)
            now = self.start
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
            focus, rotation, zoom = self.camera.frame(elapsed + origin, step, clear_age=clear_age if clear else None)
        else:
            grid_pivot = tuple(axis / tile_size for axis in pivot)
            camera_time = self.start + elapsed if failed else now
            focus = self.camera.frame(camera_time, grid_pivot, chart.tiles[min(step + 1, chart.length)])
            rotation, zoom = 0.0, 1.0
        self.board_camera = focus, rotation, zoom
        tempo_frame = int(max(0.0, elapsed - input_offset) * TEMPO_ICON_FPS) % TEMPO_ICON_LOOP_FRAMES
        dash_phase = self.board.planets.dash_phase
        if ready:
            dash_phase = -ready_age * ORBIT_DASHES_PER_SECOND * chart.arcs[step].clockwise
        frame, self.ball_positions = draw_planets(
            mode, board=board, focus=focus, tile_size=tile_size, camera=(rotation, zoom, bool(self.camera_track)),
            tempo_frame=tempo_frame, dash_phase=dash_phase, fail_age=fail_age, interrupted=state['interrupted'],
            clear_orbit=(chart.clear_velocity, clear_age) if clear else None,
        )
        return frame

    def _menu_frame(self, now, landing):
        """
        更新开始地图的镜头与展开进度，并提交标题或地图的小球运动数据。
        """
        state = self.state
        mode = state['mode']
        elapsed = max(0.0, now - self.menu_at)
        menu_from = state['menu_from'] if 'menu_from' in state else ()
        map_view = None
        if mode == ScreenMode.IDLE:
            self.map_reveal = 0.0
        else:
            reveal = min(1.0, elapsed / INTRO_DURATION) if state['menu_intro'] else 1.0
            self.map_offset = menu_camera_offset(state['menu'], elapsed, menu_from)
            self.map_reveal = reveal
            map_view = (self.map_offset, reveal, state['resume_world'])

        frame, self.ball_positions = draw_planets(
            mode, now=now, elapsed=elapsed, menu=state['menu'], launch=self.menu_launch,
            motion=self.menu_planets, map_view=map_view, landing=landing, menu_from=menu_from,
        )
        return frame
