# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


import math

from ...common.constant import ScreenMode
from ...common.worlds import SONG_LABEL_INDEX, SONG_LABEL_ROWS, WORLD_CHARTS
from ...lib.chart import START_LEAD
from ..arcade.config import SONG_PAGE_SIZE
from ..arcade.menu import DIRECTIONS, INTRO_DURATION, ORBIT_PERIOD, orbit_heading, title_heading
from .background import BackgroundLayer
from .board import BoardLayer, TEMPO_ICON_FPS, TEMPO_ICON_LOOP_FRAMES
from .camera.motion import CameraMotion, FollowCamera
from .map_layout import MAP_HEIGHT, MAP_WIDTH, map_uniforms
from .packing import WORD_BASE, pack_camera_word, pack_render_word, pack_screen_word
from .planets import PlanetMotion, REVOLUTION, opening_radius
from .ui import calibration_frame, overlay_frame


TEMPO_FRAME_STRIDE = 96


class ScreenView(object):
    """
    组装三层画面，集中处理屏幕着色器的参数编码。
    """
    def __init__(self, state, screen, chart, now, camera_track=None):
        self.background = BackgroundLayer(state['anchor'], screen['center'], state['dimension'], screen['yaw'])
        self._start_scene(chart, camera_track, state)
        self.state = state
        self.start = screen['start']
        self.launch_at = self.start - START_LEAD
        self.origin = screen['origin']
        self.menu_at = screen['menu_at']
        self.menu_planets = PlanetMotion()
        self.menu_launch = (state['menu'][3], now if state['mode'] == ScreenMode.IDLE else self.menu_at)
        self.feedback_at = now
        self.local = ()

    def _start_scene(self, chart, camera_track, state):
        """
        创建独立的棋盘和镜头运行状态。
        """
        self.board = BoardLayer(chart) if chart else None
        self.camera_track = camera_track
        self.camera = None
        if camera_track:
            self.camera = CameraMotion(camera_track, state['first_step'])
        elif chart:
            self.camera = FollowCamera()

    def apply(self, state, chart, screen, now, camera_track=None):
        """
        对局切换时重置局内动画，记录同步到的反馈时刻。
        """
        previous_chart = self.board.chart if self.board else None
        # 同一局的确认保留按下时的发射时刻和拖尾历史。
        if (
            state['run'] != self.state['run'] or chart != previous_chart or camera_track != self.camera_track
            or (state['mode'] == ScreenMode.PLAY and state['first_step'] != self.state['first_step'])
        ):
            self._start_scene(chart, camera_track, state)
            self.launch_at = screen['start'] - START_LEAD
            self.local = ()
        elif (
            'launch_preview' in self.state and 'launch_preview' not in state
            and state['mode'] == ScreenMode.PLAY
        ):
            self.board.launch_sync = (now - screen['start'], screen['start'] - self.start)
        elif self.board and self.board.launch_sync and screen['start'] != self.start:
            # 音频提交建立实际基准后，把开场过渡换算到同一条歌曲时间轴。
            shift = screen['start'] - self.start
            confirmed, delay = self.board.launch_sync
            self.board.launch_sync = (confirmed - shift, delay + shift)
        if state['grade']:
            self.feedback_at = now
        mode = state['mode']
        previous_mode = self.state['mode']
        if mode != ScreenMode.PLAY:
            if self.board:
                self.board.planets.smoke.clear()
            self.local = ()
        if mode != previous_mode and (previous_mode, mode) != (ScreenMode.IDLE, ScreenMode.SELECT):
            self.menu_planets.clear()
            if mode == ScreenMode.SELECT:
                self.menu_launch = (state['menu'][3], screen['menu_at'])
        self.state = state
        self.start = screen['start']
        self.origin = screen['origin']
        self.menu_at = screen['menu_at']

    def hide(self):
        """
        清除不可见屏幕的拖尾历史并重置关卡镜头。
        """
        self.menu_planets.clear()
        if self.board:
            if not self.camera_track:
                self.camera.reset()
            self.board.planets.clear()

    def frame(self, now, active, reload_status, visual_lead, calibration):
        """
        将谱面位置与 UI 状态编码为现有的四组 uniform。
        """
        state = self.state
        mode = state['mode']
        progress_notice = 2.0 * reload_status
        if mode == ScreenMode.CALIBRATION:
            return calibration_frame(progress_notice, active, calibration)
        if mode <= ScreenMode.SELECT:
            return self._menu_frame(now, progress_notice)

        if mode == ScreenMode.SONGS:
            songs = WORLD_CHARTS[state['world']]
            page = state['song_page']
            first = page * SONG_PAGE_SIZE
            labels = tuple(
                (SONG_LABEL_INDEX[name] + 0.5) / SONG_LABEL_ROWS
                for name, _ in songs[first:first + SONG_PAGE_SIZE]
            )
            return (
                (pack_screen_word(mode), 0.0, progress_notice, 0.0),
                (1.0 / SONG_LABEL_ROWS, float(page > 0), float(first + SONG_PAGE_SIZE < len(songs)),
                 float(state['song_error'])),
                labels + (0.0,) * (SONG_PAGE_SIZE - len(labels)),
            )

        step = state['step']
        grade = state['grade']
        wrong_input = state['wrong_input']
        feedback_at = self.feedback_at
        playing = mode == ScreenMode.PLAY
        launch_pending = 'launch_preview' in state
        elapsed = now - self.start if playing else state['elapsed']
        finished = False
        if playing and active and self.local:
            step, grade, wrong_input, last_feedback_at, finished = self.local
            feedback_at = self.start + last_feedback_at
            if finished:
                elapsed = last_feedback_at

        first_step = state['first_step']
        # 公转和倒数跟随校准后的判定相位，结算保留最后一拍的显示相位。
        origin = self.origin + visual_lead
        board = self.board.frame(
            now, step, first_step, elapsed, origin, self.start, playing and not finished, wrong_input,
            launch_lead=self.start - self.launch_at,
        )
        chart = self.board.chart
        # 棋盘按谱面坐标求值。镜头在提交着色器数据时提供视野变换。
        pivot = chart.tiles[step]
        if self.camera_track:
            focus, rotation, zoom = self.camera.frame(elapsed + origin, step)
        else:
            focus = self.camera.frame(now, pivot, chart.tiles[min(step + 1, chart.length)])
            rotation, zoom = 0.0, 1.0
        orbit = board.orbit + tuple(round(value - axis, 4) for value, axis in zip(focus, pivot))
        # 倒数画面跟随已确认的歌曲时钟。
        arc = chart.arcs[step] if step < chart.length and not launch_pending else None
        opening = arc if step == first_step and chart.count_in else None
        ui_grade, feedback = overlay_frame(
            mode, elapsed + origin, opening, chart.count_in, arc, now, grade, feedback_at, state['x_score'],
        )
        tempo_frame = int(max(0.0, elapsed + visual_lead) * TEMPO_ICON_FPS) % TEMPO_ICON_LOOP_FRAMES
        smoke, clock, link = board.trail
        # 游玩时判定亮度和粒子时钟写入屏幕头部，分数和检查点仍由结算页面读取。
        screen = pack_screen_word(
            mode, self.board.planets.dash_phase, board.color, feedback if playing else 0.0, clock, link,
        )
        return (
            (
                screen,
                smoke[0],
                pack_camera_word(rotation, zoom, bool(self.camera_track), reload_status),
                smoke[1],
            ),
            (
                ui_grade + TEMPO_FRAME_STRIDE * tempo_frame, smoke[3] if playing else feedback, board.wrong,
                smoke[2] if playing else float(state['checkpoint'] >= 0),
            ),
            board.track,
            orbit,
        )

    def _menu_frame(self, now, progress_notice):
        """
        组装标题与开始地图的公转效果、镜头和地砖窗口。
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
        camera_y_steps = int(round((vertical - min(2.0, max(0.0, vertical))) * WORD_BASE))
        # 地图上侧的视野略宽，窗口向上取整，渲染时再减去亚格偏移。
        camera_row = (camera_y_steps + WORD_BASE - 1) // WORD_BASE
        camera_offset = camera_row * WORD_BASE - camera_y_steps
        first_column = int(math.floor(camera_x)) - 5
        first_row = camera_row - MAP_HEIGHT // 2
        lower_rows, upper_rows = map_uniforms(first_column, first_row)
        # 最后一槽同时传输纵向亚格偏移和原有的三个功能格。
        markers = int(upper_rows[3])
        upper_rows = upper_rows[:3] + (pack_render_word((camera_offset, markers % WORD_BASE, markers // WORD_BASE)),)

        # 绕行距离占十位，菜单格占七位，镜头窗口行占六位，世界编号占七位。
        menu_cell = (y - first_row) * MAP_WIDTH + x - first_column
        location = menu_cell + 128 * (camera_row + 32)
        menu = pack_render_word((
            int(round(extent * 511.0)),
            location % WORD_BASE,
            location // WORD_BASE + 8 * state['resume_world'],
        ))
        return session, (camera_x, smoke[2], smoke[3], menu), lower_rows, upper_rows
