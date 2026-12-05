# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
实现街机客户端入口，接管屏内输入并本地执行节奏判定，同时处理菜单导航、选曲、校准、歌曲播放和共享状态同步。
"""


import time

import mod.client.extraClientApi as client_api

from ...common.config import SCREEN_RANGE
from ...common.constant import BlockId, ClientEvent, ClientModule, Data, ScreenMode, BeatGrade, ORIENTATIONS
from ...nuoyanlib import client as nyl
from ...nuoyanlib.client import LvComp, PlrComp, PLAYER_ID
from .._base.client import BaseClient
from ..keymap.config import MAP_JUMP_KEYS
from .menu import (
    CONTINUE_TILE, INTRO_DURATION, JUMP_TILES, MAP_TILES, adjacent_tile, landing_direction, menu_heading,
    menu_jump_duration, title_heading,
)
from ...lib.chart import START_LEAD, load_chart
from ...common.worlds import WORLD_CHARTS, WORLD_IDS
from .calibration import BEAT, PI, TAU, CalibrationPhase, CalibrationRank, CalibrationRun
from .camera import ScreenCamera
from .config import (
    CALIBRATION_SOUND, CALIBRATION_VERSION, FAIL_ANIMATION_DURATION, SERVER_SYSTEM,
)
from .page_transition import page_progress
from .playback import ScreenPlayback
from .rhythm import RhythmRun
from .session import RUN_SYNC_FIELDS, apply_judgment, start_run, start_saved_run


server_event = nyl.event(sys_name=SERVER_SYSTEM)
keymap_event = nyl.event(sys_name=ClientModule.Keymap.value[0])
particle_event = nyl.event(sys_name=ClientModule.Particle.value[0])


BUTTON_MODES = (ScreenMode.SONGS, ScreenMode.CALIBRATION)


def screen_blocks(anchor, orientation):
    """
    列出屏幕占用的六格，第一格为下排中间的主方块。
    """
    x, y, z = anchor
    nx, nz, _ = ORIENTATIONS[orientation]
    return [
        (x + nz * col, y + row, z - nx * col)
        for row in (0, 1)
        for col in (0, -1, 1)
    ]


# region Arcade Client ==================================================


class ArcadeClient(BaseClient):
    """
    接管屏内输入，执行本地打拍并呈现共享的游戏状态。
    """
    def __init__(self, namespace, system_name):
        super(ArcadeClient, self).__init__(namespace, system_name)
        # Python 2.7 在 Windows 的 clock 使用高精度的单调时间，移动端沿用实时时钟。
        platform = client_api.GetPlatform()
        self.is_windows = platform == 0
        self.is_mobile = platform in (1, 2)
        self.clock = time.clock if self.is_windows else time.time
        self.screens = {}
        self.active = ""
        self.camera = ScreenCamera()
        self.inputs = []
        self.local_run = None
        self.menu_open = False
        self.song_mode = ""
        self.start_key = None
        self.calibration = None
        self.calibration_inputs = []
        self.calibration_audio = ""
        self.input_offset_ms = 0
        self.run_input_offset = 0.0
        self.last_run = {}
        self.player_hidden = False
        self.input_context = ("", None, False)
        self.shader_reload_notice = (0, 0.0)

    def _send(self, action, **data):
        """
        发送屏幕操作。
        """
        data.update({'action': action, 'screen': self.active})
        self.NotifyToServer(ClientEvent.AdrbArcadeAction, data)

    def _begin(self, screen_id, view):
        """
        过渡到街机机位并暂时关闭 Minecraft 的操作和界面。
        """
        now = self.clock()
        locked = view.state['mode'] in (ScreenMode.READY, ScreenMode.PLAY) or (
            view.state['mode'] == ScreenMode.FAIL and now - view.start - view.state['elapsed'] < FAIL_ANIMATION_DURATION
        )
        self.active = screen_id
        if not self.camera.place(view, locked, now):
            self._send("exit")
            self._end(transition=False)
            return

        saved_offsets = nyl.read_setting(Data.CALIBRATION_STORE, {}, True)
        self.input_offset_ms = 0
        if 'version' in saved_offsets and saved_offsets['version'] == CALIBRATION_VERSION:
            self.input_offset_ms = saved_offsets['input']
        self.run_input_offset = self.input_offset_ms / 1000.0
        self.last_run = nyl.read_setting(Data.LAST_RUN_STORE, {}, True)
        if not self.last_run:
            progress = nyl.read_setting(Data.PROGRESS_STORE, {}, True)
            if len(progress) == 1:
                chart_id = next(iter(progress))
                for world_id, songs in WORLD_CHARTS.items():
                    for _, path in songs:
                        if path.rsplit(".", 1)[-1] == chart_id:
                            self.last_run = {'world': world_id, 'chart': path, 'checkpoint': -1, 'score': 0}
                            break
        # 谱面模块迁移目录后，仍按世界和谱面文件名恢复旧进度。
        if self.last_run:
            world_id = self.last_run['world']
            chart_id = self.last_run.get('chart', world_id).rsplit(".", 1)[-1]
            for _, path in WORLD_CHARTS.get(world_id, ()):
                if path.rsplit(".", 1)[-1] == chart_id:
                    if 'chart' not in self.last_run:
                        self.last_run['checkpoint'] = self.last_run['checkpoint'] or -1
                    self.last_run['chart'] = path
                    break
        self.player_hidden = True
        self._sync_keymap()
        PlrComp.ActorRender.SetNotRenderAtAll(True)
        client_api.HideHudGUI(True)

    def _end(self, transition=True):
        """
        恢复进入之前的视角、输入和界面状态。
        """
        if not self.active:
            if not transition:
                self.camera.release()
                self._restore_player()
            return
        view = self.screens[self.active]
        view.stop_sound()
        if self.local_run and 'run_stats' in view.state:
            self._save_run(view)
        self.active = ""
        self.local_run = None
        self.menu_open = False
        self.song_mode = ""
        self.start_key = None
        self._clear_calibration()
        del self.inputs[:]
        if (
            not transition
            or view.state['dimension'] != LvComp.Game.GetCurrentDimension()
            or not self.camera.restore(self.clock())
        ):
            self.camera.release()
        self._sync_keymap()
        if not self.camera.transition:
            self._restore_player()
        self.shader_reload_notice = (0, 0.0)

    def _restore_player(self):
        """
        镜头归还后统一恢复手臂、HUD 和进入前保存的操作权限。
        """
        if not self.player_hidden:
            return
        PlrComp.ActorRender.SetNotRenderAtAll(False)
        client_api.HideHudGUI(False)
        self.player_hidden = False
        self._sync_keymap()

    def _sync_keymap(self):
        """
        进出街机、失败重试和退场镜头分别决定输入范围及原版操作权限。
        """
        mode = self.screens[self.active].state['mode'] if self.active and not self.menu_open else None
        context = (self.active, mode, self.player_hidden)
        if context != self.input_context:
            self.input_context = context
            self.BroadcastEvent(ClientEvent.AdrbKeymapContext, {
                'id': self.active, 'ready': mode == ScreenMode.READY, 'retry': mode == ScreenMode.FAIL,
                'lock_controls': self.player_hidden,
            })

    def _judge(self, view, elapsed, key=None, pressed=False, released=False, targets=()):
        """
        按本地时间判定节拍，向旁观客户端同步进度。
        """
        if not self.local_run:
            return
        run = self.local_run
        run_id = view.state['run']
        # 输入标签照常触发镜头，ignoreInput 消耗玩家的物理按键。
        if (pressed or released) and view.chart.has_camera_input:
            edge = "Down" if pressed else "Up"
            data = {
                'id': self.active, 'run': run_id, 'elapsed': elapsed, 'edge': edge,
                'targets': targets, 'matched': False, 'ignore': False,
            }
            self.BroadcastEvent(ClientEvent.AdrbCameraInput, data)
            if data['matched']:
                self._send("camera_input", run=run_id, elapsed=elapsed, edge=edge, targets=targets)
            if data['ignore'] and not run.auto_play:
                return

        state = view.state
        while True:
            # 不死模式先结算超时和上一组多按的惩罚，保留本次按键。
            pending_failure = run.no_fail and (run.multipress_failed or run.is_overdue(elapsed))
            previous = run.step
            grade = run.update(elapsed) if pending_failure else run.update(elapsed, pressed, key, released)
            if grade == BeatGrade.NONE:
                return
            prior_checkpoint = state['checkpoint']
            apply_judgment(state, run, grade)
            if run.finished:
                self.local_run = None
                if state['mode'] == ScreenMode.FAIL:
                    view.stop_sound()
            if run.finished or state['checkpoint'] != prior_checkpoint:
                self._save_run(view)
            self._publish_run(view, view.start + elapsed, judgment=(previous, run.step, int(grade), elapsed))
            if not pending_failure or run.finished:
                return

    def _advance_auto_play(self, view, elapsed):
        """
        补齐本帧已经到达的拍点，并按谱面切换长按键。
        """
        run = self.local_run
        chart = run.chart
        while not run.finished:
            at = run.target_elapsed
            if at > elapsed:
                break
            next_step = chart.next_steps[run.step]
            next_is_hold = next_step < chart.length and chart.arcs[next_step].hold is not None
            held = next(iter(run.hold_keys), None)
            if chart.arcs[run.step].hold is not None and not next_is_hold:
                self._judge(view, at, held, released=held is not None, targets=(held,))
            else:
                key = "Action2" if held == "Action1" else "Action1"
                self._judge(view, at, key, pressed=True, targets=(key,))
                if held is not None:
                    self._judge(view, at, held, released=True, targets=(held,))
                if not next_is_hold:
                    self._judge(view, at, key, released=True, targets=(key,))

    def _publish_run(self, view, now, judgment=(), clock_sync=False, audio_start=False):
        """
        先刷新本地画面，再将对局快照交给服务端转发。
        """
        state = view.state
        self._publish_screen(view, state, now, view.start, view.origin, judgment)
        snapshot = {key: state[key] for key in RUN_SYNC_FIELDS}
        snapshot['mode'] = int(snapshot['mode'])
        snapshot['grade'] = int(snapshot['grade'])
        if state['mode'] == ScreenMode.CLEAR:
            snapshot['result_combo'] = state.get('result_combo', ())
        if state['mode'] == ScreenMode.PLAY and not state['interrupted']:
            snapshot['elapsed'] = self.clock() - view.start
        self._send(
            "run_state", state=snapshot, judgment=judgment,
            clock_sync=clock_sync, audio_start=audio_start,
        )

    def _publish_screen(self, view, state, now, start, origin, judgment=()):
        """
        把屏幕状态和时钟交给本地渲染器。
        """
        if state['id'] == self.active:
            self._sync_keymap()
        if 'run_stats' in state:
            state = {key: value for key, value in state.items() if key != 'run_stats'}
        self.BroadcastEvent(ClientEvent.AdrbRenderScreen, {
            'state': state, 'now': now, 'start': start, 'origin': origin,
            'center': view.center, 'yaw': view.yaw, 'menu_at': view.menu_at, 'transition': view.transition,
        })
        if judgment:
            self.BroadcastEvent(ClientEvent.AdrbJudgment, {
                'id': state['id'], 'run': state['run'], 'result': judgment, 'now': now,
            })

    def _prepare_song(
        self, view, state, path, now, from_beginning=True, saved_run=(), auto_play=False, no_fail=None,
    ):
        """
        加载谱面和起点，自动游玩在转场落位后开局。
        """
        try:
            chart = load_chart(path, client_api.ImportModule)
        except (ImportError, SyntaxError, ValueError) as error:
            print("[ADRB] {0}".format(error))
            state.update(mode=ScreenMode.SONGS, chart="", song_error=True, elapsed=0.0)
            view.apply(state, None, now)
            self._publish_run(view, now)
            return

        if no_fail is None:
            no_fail = state['chart'] == path and state.get('no_fail', False)
        # 续玩先按本机存档恢复检查点，普通开局和重试沿用各自的起点。
        if saved_run:
            checkpoint_statistics = saved_run.get('checkpoint_statistics', (-1, ()))
            start_saved_run(state, chart, saved_run['checkpoint'], saved_run['score'], now, checkpoint_statistics)
        else:
            start_run(state, chart, from_beginning, now)
        state.update(
            mode=ScreenMode.READY, auto_play=auto_play, no_fail=no_fail and not auto_play,
            song_error=False, elapsed=now - state.pop('start'),
        )
        view.apply(state, chart, now)
        del self.inputs[:]
        self.local_run = None
        self.start_key = None
        self._save_run(view)
        if auto_play and not view.transition:
            self._start_play(view, now)
        else:
            self._publish_run(view, now)

    def _start_play(self, view, now):
        """
        使用本机校准和开场提前量启动对局。
        """
        state = dict(view.state, mode=ScreenMode.PLAY, elapsed=-START_LEAD)
        view.apply(state, view.chart, now, clock_sync=True)
        self.run_input_offset = self.input_offset_ms / 1000.0
        self.local_run = RhythmRun(
            view.chart, state['first_step'], self.run_input_offset,
            auto_play=state['auto_play'], no_fail=state.get('no_fail', False),
        )
        self._publish_run(view, now, clock_sync=True)

    def _save_run(self, view):
        """
        保存本地续玩点和最高连击，通关时更新最佳分数与准度。
        """
        state = view.state
        if state['auto_play']:
            return
        cleared = state['mode'] == ScreenMode.CLEAR
        stats = state['run_stats']
        self.last_run = {
            'world': state['world'], 'chart': state['chart'],
            'checkpoint': -1 if cleared else state['checkpoint'],
            'score': 0 if cleared else state['checkpoint_score'],
        }
        if self.last_run['checkpoint'] >= 0:
            self.last_run['checkpoint_statistics'] = (stats['checkpoints_used'], stats['checkpoint_counts'])
        nyl.save_setting(Data.LAST_RUN_STORE, self.last_run, True)

        combo = stats['max_combo']
        if not cleared and not combo:
            return
        progress = nyl.read_setting(Data.PROGRESS_STORE, {}, True)
        record = progress.setdefault(view.chart.id, {'x_score': 0})
        best_combo = record.get('max_combo', 0)
        if not cleared and combo <= best_combo:
            return
        record['max_combo'] = max(best_combo, combo)
        if cleared:
            record.update(cleared=True, x_score=max(record['x_score'], state['x_score']))
            accuracy = state['result'][6]
            if accuracy >= 0:
                record['x_accuracy'] = max(record.get('x_accuracy', 0), accuracy)
        nyl.save_setting(Data.PROGRESS_STORE, progress, True)

    def _clear_calibration(self):
        """
        离开校准或重试时释放节拍音源和本轮采样。
        """
        if self.calibration_audio:
            LvComp.CustomAudio.StopCustomMusicById(self.calibration_audio)
            self.calibration_audio = ""
        self.calibration = None
        del self.calibration_inputs[:]

    def _save_input_offset(self, milliseconds):
        """
        将输入偏移限制在可调范围内，并写入本机全局存档。
        """
        self.input_offset_ms = min(999, max(-999, milliseconds))
        nyl.save_setting(Data.CALIBRATION_STORE, {'input': self.input_offset_ms, 'version': CALIBRATION_VERSION}, True)

    def _update_calibration(self, view, now):
        """
        以节拍音源的提交时刻为基准，按收到的事件时刻采样。
        """
        presses, self.calibration_inputs = self.calibration_inputs, []
        run = self.calibration
        if not run:
            if presses:
                self.calibration = CalibrationRun(presses[0])
            return
        if run.phase != CalibrationPhase.SAMPLING:
            if presses and presses[-1] >= run.continue_at:
                if run.phase == CalibrationPhase.COMPLETE:
                    self._send("map", resume_world=self.last_run.get('world', ""))
                else:
                    self._clear_calibration()
                    self.calibration = CalibrationRun(presses[-1])
            return

        audio = LvComp.CustomAudio
        if not self.calibration_audio:
            if now < run.start:
                return
            submitted_at = self.clock()
            self.calibration_audio = audio.PlayCustomMusic(CALIBRATION_SOUND, view.center, 1.0, 1.0, True)
            if not self.calibration_audio or self.calibration_audio.startswith("-"):
                self.calibration_audio = ""
                self._clear_calibration()
                LvComp.Game.SetTipMessage("未能播放校准节拍")
                return
            run.start = submitted_at
            run.last_update = run.start

        for at in presses:
            run.update(at, True)
        run.update(now, False)
        if run.phase != CalibrationPhase.SAMPLING and self.calibration_audio:
            audio.StopCustomMusicById(self.calibration_audio, 3.0)
        if run.phase == CalibrationPhase.COMPLETE:
            self._save_input_offset(run.milliseconds(saved=True))
            if run.rank >= CalibrationRank.A:
                audio.PlayCustomMusic("random.levelup", view.center)
            audio.PlayCustomMusic("random.orb", view.center)
        elif run.phase == CalibrationPhase.OVERLOAD:
            audio.PlayCustomMusic("random.explode", view.center, 0.75)

    def _calibration_frame(self, present_at):
        """
        将校准进度和采样点交给本机屏幕渲染。
        """
        run = self.calibration
        if not run:
            return int(CalibrationPhase.READY), self.input_offset_ms
        return (
            int(run.phase), run.milliseconds(), int(run.rank),
            run.heading(present_at) % TAU, -run.average_offset / BEAT * PI,
            tuple((heading, index in run.outliers) for index, (heading, _) in enumerate(run.samples)),
        )

    def _screen_point(self, view, source):
        """
        将鼠标或触点命中的方块位置转换为街机屏幕坐标。
        """
        camera = LvComp.Camera
        hit = camera.GetChosen() if source == "touch" else camera.PickFacing()
        if hit['type'] != "Block":
            return None
        block_pos = (hit['x'], hit['y'], hit['z'])
        if block_pos not in screen_blocks(view.anchor, view.orientation):
            return None
        offset = (
            hit['hitPosX'] - block_pos[0],
            hit['hitPosY'] - block_pos[1],
            hit['hitPosZ'] - block_pos[2],
        )

        center_x, center_y, center_z = view.anchor[0] + 0.5, view.anchor[1] + 1.0, view.anchor[2] + 0.5
        x, y, z = block_pos
        hit_x, hit_y, hit_z = offset
        nx, nz, _ = ORIENTATIONS[view.orientation]
        dx = x + hit_x - center_x
        dy = y + hit_y - center_y
        dz = z + hit_z - center_z
        return 0.5 + (dx * nz - dz * nx) / 3.0, 0.5 - dy / 2.0

    def _ui_input(self, view, kind, point, now, page_buttons=False):
        """
        通知粒子界面处理先于节拍的输入。
        """
        data = {
            'id': self.active, 'kind': kind, 'point': point, 'now': now, 'handled': False,
            'page_buttons': page_buttons,
            'calibration': self._calibration_frame(now) if view.state['mode'] == ScreenMode.CALIBRATION else (),
        }
        self.BroadcastEvent(ClientEvent.AdrbUIInput, data)
        return data['handled']

    def _return_map(self, view):
        """
        按原有街机流程返回开始地图。
        """
        del self.inputs[:]
        del self.calibration_inputs[:]
        if view.state['mode'] != ScreenMode.SELECT:
            self._send("map", resume_world=self.last_run.get('world', ""))

    def _interrupt_song(self, view, now):
        """
        立即止住音轨和判定，向旁观端同步停下时的画面。
        """
        self.local_run = None
        self.start_key = None
        del self.inputs[:]
        state = dict(view.state, interrupted=True, elapsed=now - view.start, wrong_input=())
        view.apply(state, view.chart, now)
        self._save_run(view)
        self._publish_run(view, now)

    def _submit_input(self, view, at, key, pressed, targets):
        """
        立即判定已进入歌曲时钟的输入，开播前按收到顺序暂存。
        """
        if not self.local_run or self.local_run.auto_play:
            return
        if not view.audio_submitted or self.inputs:
            self.inputs.append((at, key, pressed, targets))
        else:
            self._judge(view, at - view.start, key, pressed, not pressed, targets)

    def _press_screen(self, view, args):
        """
        按画面状态分发输入，失败动画结束后按键或点击从检查点重试。
        """
        now = args.now
        if view.transition and page_progress(view.transition, now) < 1.0:
            return
        mode = view.state['mode']
        command = args.command
        hit = args.hit
        if command == "back":
            if mode == ScreenMode.READY and args.source == "keyboard":
                command = "pause"
            self._ui_input(view, command, None, now)
            return
        failure_animating = (
            mode == ScreenMode.FAIL and now - view.start - view.state['elapsed'] < FAIL_ANIMATION_DURATION
        )
        page_buttons = mode in BUTTON_MODES
        menu_from = view.state['menu_from'] if 'menu_from' in view.state else ()
        map_opening = (
            view.state['menu_intro'] and now - view.menu_at < INTRO_DURATION
            or bool(menu_from) and now - view.menu_at < menu_jump_duration(menu_from, view.state['menu'][:2])
        )
        map_buttons = mode == ScreenMode.SELECT and not map_opening
        if (
            args.source == "touch" and (self.menu_open or page_buttons or map_buttons)
            or args.source == "mouse" and command == "confirm" and map_buttons
        ):
            if self._ui_input(view, "press", self._screen_point(view, args.source), now, page_buttons):
                return
        elif self.is_windows:
            if (self.menu_open or page_buttons) and command not in ("hit", "retry"):
                if self._ui_input(view, command, None, now, page_buttons):
                    return
            if (
                mode in (ScreenMode.IDLE, ScreenMode.SELECT)
                and not hit
                and command != "confirm"
                and not (mode == ScreenMode.SELECT and command == "jump")
            ):
                return
            if mode == ScreenMode.CALIBRATION and command != "confirm":
                if not hit or not self.calibration or self.calibration.phase != CalibrationPhase.SAMPLING:
                    return
        if self.menu_open or view.state['interrupted']:
            return
        if map_opening:
            return
        if failure_animating:
            return
        if mode == ScreenMode.READY:
            self.start_key = args.key
            self._start_play(view, now)
            return
        if mode == ScreenMode.PLAY:
            if hit:
                self._submit_input(view, now, args.key, True, args.targets)
            return
        if mode == ScreenMode.FAIL:
            self._prepare_song(
                view, dict(view.state), view.chart.path, now, from_beginning=False, auto_play=view.state['auto_play'],
            )
        elif mode == ScreenMode.CLEAR:
            if command in ("confirm", "press"):
                self._return_map(view)
        elif mode == ScreenMode.IDLE:
            self._send("reveal", heading=title_heading(now), resume_world=self.last_run.get('world', ""))
        elif mode == ScreenMode.SELECT:
            if command == "jump":
                self._jump_on_map(view, now, MAP_JUMP_KEYS[args.key])
            else:
                self._step_on_map(view, now)
        elif mode == ScreenMode.CALIBRATION:
            self.calibration_inputs.append(now)

    def _step_on_map(self, view, now):
        """
        按当前绕行球的方位落到相邻砖；继续节点附带本地检查点。
        """
        menu = view.state['menu']
        menu_from = view.state['menu_from'] if 'menu_from' in view.state else ()
        direction = landing_direction(menu_heading(menu, max(0.0, now - view.menu_at), menu_from))
        tile = adjacent_tile(menu, direction)
        if tile not in MAP_TILES:
            return
        if tile == CONTINUE_TILE and view.state['resume_world']:
            path = self.last_run['chart']
            world = WORLD_IDS[view.state['resume_world'] - 1]
            if any(song_path == path for _, song_path in WORLD_CHARTS[world]):
                state = dict(
                    view.state, world=world, menu=tile + (direction, menu[3] + 1),
                    menu_intro=False, menu_elapsed=0.0, song_page=0,
                )
                self._prepare_song(view, state, path, now, saved_run=self.last_run)
                return
        self._send("move", direction=direction, turn=menu[3])

    def _jump_on_map(self, view, now, target):
        """
        在开始地图内按编号发起快捷飞行，已在目标砖或编号无效时忽略。
        """
        if target not in JUMP_TILES:
            return
        menu = view.state['menu']
        if tuple(menu[:2]) == JUMP_TILES[target]:
            return
        menu_from = view.state['menu_from'] if 'menu_from' in view.state else ()
        heading = menu_heading(menu, max(0.0, now - view.menu_at), menu_from)
        self._send("jump", target=target, heading=heading, turn=menu[3])

    # region Engine Events ==================================================

    @nyl.event("PlayerTryDropItemClientEvent")
    @nyl.event("ClientItemTryUseEvent")
    @nyl.event("ClientBlockUseEvent")
    @nyl.event("StartDestroyBlockClientEvent")
    @nyl.event("PlayerTryDestroyBlockClientEvent")
    @nyl.event("ItemReleaseUsingClientEvent")
    def _cancel_player_action(self, args):
        """
        街机占用输入期间拦截本地玩家的原版操作。
        """
        if self.active and args.playerId == PLAYER_ID:
            args.cancel = True

    def ClientItemUseOnEvent(self, args):
        if self.active and args.entityId == PLAYER_ID:
            args.ret = True
            return
        if args.blockName in (BlockId.ADRB_SCREEN_ANCHOR, BlockId.ADRB_SCREEN_PART):
            args.ret = True
            # 取消原版使用后，引擎可能不再向服务端转发这次点击。
            if not self.active:
                self._send("enter", block=(args.x, args.y, args.z), face=args.face)

    def OnLocalPlayerStopLoading(self, args):
        """
        加载完毕后获取当前世界的屏幕列表。
        """
        self._send("sync")

    def DimensionChangeClientEvent(self, args):
        """
        本地玩家离开维度时停止附近屏幕的音轨。
        """
        if args.playerId == PLAYER_ID:
            if self.active:
                self._send("exit")
            self._end(transition=False)
            for view in self.screens.values():
                view.stop_sound()

    def UnLoadClientAddonScriptsBefore(self, args):
        """
        在卸载街机脚本前归还视角和玩家设置。
        """
        self._end(transition=False)

    def GameRenderTickEvent(self, args):
        """
        建立本局的歌曲时钟，依次处理输入、漏拍检查和画面提交。
        """
        now = self.clock()
        pos = PlrComp.Pos.GetPos() if self.screens else ()
        dimension = LvComp.Game.GetCurrentDimension() if pos else None
        calibration = ()
        page_input_ready = False
        transitioning = False
        locked = False
        if not self.active and self.camera.transition:
            if not self.camera.update(now):
                self.camera.release()
            if not self.camera.transition:
                self._restore_player()
        if self.active:
            view = self.screens[self.active]
            mode = view.state['mode']
            if mode == ScreenMode.PLAY and not view.state['interrupted'] and pos:
                if dimension != view.state['dimension']:
                    view.stop_sound()
                else:
                    started = view.play_song(self.clock())
                    if started:
                        self._publish_run(view, self.clock(), clock_sync=True, audio_start=True)
                    elif started is False:
                        LvComp.Game.SetTipMessage("未能播放曲目，请重试")
                        self.local_run = None
                        del self.inputs[:]
                        view.state.update(mode=ScreenMode.FAIL, elapsed=max(0.0, now - view.start))
                        view.stop_sound()
                        self._publish_run(view, now)
            if mode == ScreenMode.CALIBRATION:
                self._update_calibration(view, now)
                calibration = self._calibration_frame(now)
            # 开播前的输入等待音频提交，按采集时刻在已建立的时钟上判定。
            if view.audio_submitted and not view.state['interrupted']:
                if self.inputs:
                    inputs, self.inputs = self.inputs, []
                    for at, key, pressed, targets in inputs:
                        self._judge(view, at - view.start, key, pressed, not pressed, targets)
                elapsed = now - view.start
                if self.local_run and self.local_run.auto_play:
                    self._advance_auto_play(view, elapsed)
                else:
                    self._judge(view, elapsed)
            mode = view.state['mode']
            failure_animating = (
                mode == ScreenMode.FAIL and now - view.start - view.state['elapsed'] < FAIL_ANIMATION_DURATION
            )
            transitioning = bool(view.transition) and page_progress(view.transition, now) < 1.0
            page_input_ready = not (
                transitioning or failure_animating or view.state['menu_intro'] and now - view.menu_at < INTRO_DURATION
                or self.calibration and now < self.calibration.continue_at
            )
            locked = not self.menu_open and not view.state['interrupted'] and (
                mode in (ScreenMode.READY, ScreenMode.PLAY) or failure_animating
            )
        frame_data = None
        if pos:
            # 听拍校准同时对齐公转与判定。
            input_offset = self.input_offset_ms / 1000.0
            reload_status, notice_until = self.shader_reload_notice
            if now >= notice_until:
                reload_status = 0
            self.BroadcastEvent(ClientEvent.AdrbUIFrame, {
                'active': self.active, 'mobile': self.is_mobile, 'keyboard': self.is_windows,
                'reload_status': reload_status,
                'page_input_ready': page_input_ready, 'transitioning': transitioning, 'now': now,
                'input_offset': input_offset, 'song_mode': self.song_mode, 'calibration': calibration,
            })
            # 本局画面沿用开局偏移，暂停调节后的新值随下次开局生效。
            render_offset = input_offset
            if self.active and mode in (ScreenMode.PLAY, ScreenMode.FAIL, ScreenMode.CLEAR):
                render_offset = self.run_input_offset
            frame_data = {
                'pos': pos, 'dimension': dimension, 'now': now, 'active': self.active,
                'input_offset': render_offset, 'player_camera': (), 'player_fov_scale': 1.0,
                'calibration_heading': calibration[3] if calibration and calibration[0] != CalibrationPhase.READY else None,
            }
            self.BroadcastEvent(ClientEvent.AdrbRenderFrame, frame_data)
        if self.active:
            if locked != self.camera.playing:
                immediate = not locked and mode in (ScreenMode.CLEAR, ScreenMode.FAIL)
                camera_ready = self.camera.place(self.screens[self.active], locked, now, immediate=immediate)
            else:
                camera_ready = self.camera.update(now)
            if not camera_ready or (
                frame_data and not self.camera.apply_effect(frame_data['player_camera'], frame_data['player_fov_scale'])
            ):
                self._send("exit")
                self._end(transition=False)
                return
        if pos:
            # 先画出转场落点，再用新的歌曲时钟启动自动游玩。
            view = self.screens.get(self.active)
            if (
                view and view.transition and view.state['mode'] == ScreenMode.READY
                and view.state.get('auto_play') and not self.menu_open and dimension == view.state['dimension']
                and page_progress(view.transition, now) == 1.0
            ):
                self._start_play(view, self.clock())

    # endregion

    # region Custom Events ==================================================

    @keymap_event
    def AdrbKeymapInput(self, args):
        """
        按采集时间分发本地输入，开局用键的松开不进入谱面判定。
        """
        if not self.active or args.id != self.active:
            return
        view = self.screens[self.active]
        if args.pressed:
            if args.source in ("mouse", "touch"):
                self.camera.reset_idle_timer(args.now)
            self._press_screen(view, args)
        elif args.key == self.start_key:
            self.start_key = None
        elif args.hit:
            self._submit_input(view, args.now, args.key, False, args.targets)

    @keymap_event
    def AdrbShadersReloaded(self, args):
        """
        在街机界面短暂显示开发环境热重载结果。
        """
        if self.active:
            self.shader_reload_notice = (1 if args.updated else 2, self.clock() + 2.0)

    @particle_event
    def AdrbUIAction(self, args):
        """
        将粒子控件的语义操作接到现有街机流程。
        """
        if not self.active or args.id != self.active:
            return
        view = self.screens[self.active]
        if view.transition and page_progress(view.transition, args.now) < 1.0:
            return
        action = args.action
        if action == "menu":
            self.menu_open = args.value
            if self.menu_open:
                if view.state['mode'] == ScreenMode.PLAY and not view.state['interrupted']:
                    self._interrupt_song(view, args.now)
                else:
                    view.stop_sound()
        elif action == "back":
            mode = view.state['mode']
            # 采样和结果都属于本轮校准，返回先结束本轮并恢复准备页。
            if mode == ScreenMode.CALIBRATION and self.calibration:
                self._clear_calibration()
                return
            del self.inputs[:]
            del self.calibration_inputs[:]
            self._send("back", mode=int(mode), resume_world=self.last_run.get('world', ""))
        elif action == "map":
            self.menu_open = False
            self._return_map(view)
        elif action == "exit":
            self.menu_open = False
            self._send("exit")
        elif action in ("restart", "restart_checkpoint", "start_auto", "stop_auto", "start_no_fail", "stop_no_fail"):
            self.menu_open = False
            state = dict(view.state)
            auto_play = state['auto_play']
            if action == "start_auto":
                auto_play = True
            elif action in ("stop_auto", "start_no_fail", "stop_no_fail"):
                auto_play = False
                self.song_mode = ""
                state['no_fail'] = action == "start_no_fail"
            self._prepare_song(
                view, state, view.chart.path, args.now,
                from_beginning=action != "restart_checkpoint", auto_play=auto_play,
            )
        elif action in ("auto_play", "no_fail") and view.state['mode'] == ScreenMode.SONGS:
            self.song_mode = "" if self.song_mode == action else action
        elif action == "song":
            path = WORLD_CHARTS[view.state['world']][args.value][1]
            self._prepare_song(
                view, dict(view.state), path, args.now,
                auto_play=self.song_mode == "auto_play", no_fail=self.song_mode == "no_fail",
            )
        elif action == "song_page":
            self._send("song_page", page=args.value)
        elif action == "calibration_offset":
            self._save_input_offset(self.input_offset_ms + args.value)
        self._sync_keymap()

    @server_event
    def AdrbArcadeExit(self, args):
        """
        服务端释放操作权后退出对应街机，旁观屏幕的状态独立更新。
        """
        if self.active == args.id:
            self._end()

    @server_event
    def AdrbScreenUpdate(self, args):
        """
        接收服务端的屏幕和占用状态。
        """
        if args.kind == "camera_input":
            if args.id != self.active:
                self.BroadcastEvent(ClientEvent.AdrbCameraInput, {
                    'id': args.id, 'run': args.run, 'elapsed': args.elapsed, 'edge': args.edge,
                    'targets': args.targets, 'matched': False, 'ignore': False,
                })
            return
        if args.kind == "busy":
            LvComp.Game.SetTipMessage("游玩中")
            return
        if args.kind == "space":
            LvComp.Game.SetTipMessage("屏幕需要三格宽、两格高的空位")
            return
        if args.kind == "removed":
            if self.active == args.id:
                self._end()
            if args.id in self.screens:
                self.screens.pop(args.id).stop_sound()
            self.BroadcastEvent(ClientEvent.AdrbRenderScreenRemoved, {'id': args.id})
            return

        state = args.screen
        screen_id = state['id']
        view = self.screens.get(screen_id)
        if view and state['player'] and (
            state['run'] < view.state['run']
            or (screen_id == self.active and state['player'] == PLAYER_ID and args.kind == "run_state")
        ):
            return

        now = self.clock()
        chart = load_chart(state['chart'], client_api.ImportModule) if state['chart'] else None
        if view:
            prior_mode = view.state['mode']
            view.apply(state, chart, now, clock_sync=args.get('clock_sync', False))
        else:
            view = ScreenPlayback(state, chart, now, self.clock)
            self.screens[screen_id] = view
            prior_mode = ScreenMode.IDLE
        clear_age = args.get('clear_age', 0.0)
        if clear_age:
            view.start = now - state['elapsed'] - clear_age

        # 开播广播只触发到达时同维度且听音范围内的客户端。
        if args.get('audio_start') and state['player'] != PLAYER_ID:
            pos = PlrComp.Pos.GetPos()
            if (
                pos and state['dimension'] == LvComp.Game.GetCurrentDimension()
                and sum((a - b) ** 2 for a, b in zip(pos, view.center)) <= SCREEN_RANGE ** 2
            ):
                view.play_song(now, from_broadcast=True)

        self._publish_screen(view, state, now, view.start, view.origin, state.get('judgment', ()))

        if state['player'] != PLAYER_ID:
            return
        if not self.active:
            self._begin(screen_id, view)
        if self.active == screen_id and prior_mode == ScreenMode.CALIBRATION and state['mode'] != prior_mode:
            self._clear_calibration()

    # endregion

    def Destroy(self):
        self._end(transition=False)
        for view in self.screens.values():
            view.stop_sound()
        super(ArcadeClient, self).Destroy()


# endregion
