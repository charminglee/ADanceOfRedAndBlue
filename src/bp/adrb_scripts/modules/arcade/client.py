# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


import sys
import time

import mod.client.extraClientApi as client_api
from mod.common.minecraftEnum import InputMode, KeyBoardType, OptionId

from ...common.config import SCREEN_RANGE
from ...common.constant import BlockId, ClientEvent, ClientModule, Data, MOD_NAME, ScreenMode, BeatGrade
from ...nuoyanlib import client as nyl
from ...nuoyanlib.client import LvComp, PlrComp, PLAYER_ID
from .._base.client import BaseClient
from .menu import (
    CONTINUE_TILE, INTRO_DURATION, MAP_TILES, adjacent_tile, landing_direction, orbit_heading, title_heading,
)
from ...lib.chart import START_LEAD, load_chart
from ...common.worlds import WORLD_CHARTS, WORLD_IDS
from .calibration import BEAT, PI, TAU, CalibrationPhase, CalibrationRank, CalibrationRun
from .camera import ScreenCamera
from .config import CALIBRATION_SOUND, CALIBRATION_VERSION, FAIL_ANIMATION_DURATION, SERVER_SYSTEM
from .layout import block_hit_uv, screen_blocks
from .playback import ScreenPlayback
from .rhythm import RhythmRun
from .screen_state import RUN_SYNC_FIELDS
from .session import apply_judgment, start_run, start_saved_run


server_event = nyl.event(sys_name=SERVER_SYSTEM)
particle_event = nyl.event(sys_name=ClientModule.Particle.value[0])


CROSSHAIR_UI = "adrb_crosshair"
BUTTON_MODES = (ScreenMode.SONGS, ScreenMode.CALIBRATION, ScreenMode.FAIL)
SHADER_RELOAD_KEY = str(KeyBoardType.KEY_F10)
MOUSE_LEFT = str(KeyBoardType.KEY_MOUSE_LEFT)
MOUSE_RIGHT = str(KeyBoardType.KEY_MOUSE_RIGHT)
TOUCH_INPUT = "touch"
ESCAPE_KEY = str(KeyBoardType.KEY_ESCAPE)
FINE_OFFSET_KEY = str(KeyBoardType.KEY_LSHIFT)

# 街机键盘白名单，同时保留左右手键区和空格的镜头输入映射。
CAMERA_INPUT_TARGETS = {str(ord(key)): ("Action1",) for key in "QWERTASDFGZXCVB"}
CAMERA_INPUT_TARGETS.update({str(ord(key)): ("Action2",) for key in "YUIOPHJKLMN"})
CAMERA_INPUT_TARGETS[str(KeyBoardType.KEY_SPACE)] = ("Confirm",)
PLAY_INPUTS = frozenset(CAMERA_INPUT_TARGETS).union((MOUSE_LEFT, MOUSE_RIGHT, TOUCH_INPUT))
AUTO_PLAY_KEYS = (str(ord("F")), str(ord("J")))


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
        self.keys_down = set()
        self.inputs = []
        self.local_run = None
        self.menu_open = False
        self.auto_play = False
        self.start_key = ""
        self.calibration = None
        self.calibration_inputs = []
        self.calibration_audio = ""
        self.input_offset_ms = 0
        self.last_run = {}
        self.controls = ()
        self.hud_hidden = False
        self.shader_reload_notice = (0, 0.0)
        self.hand_hidden = False
        self.crosshair = None
        self.crosshair_visible = False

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
        if not self.camera.place(view, locked, now):
            self.camera.release()
            self._restore_controls()
            self.active = screen_id
            self._send("exit")
            self.active = ""
            return

        self.active = screen_id
        saved_offsets = nyl.read_setting(Data.CALIBRATION_STORE, {}, True)
        self.input_offset_ms = 0
        if 'version' in saved_offsets and saved_offsets['version'] == CALIBRATION_VERSION:
            self.input_offset_ms = saved_offsets['input']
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
        if not self.controls:
            operation = LvComp.Operation
            self.controls = (
                (operation.SetCanMove, operation.IsCanMove()),
                (operation.SetCanJump, operation.IsCanJump()),
                (operation.SetCanAttack, operation.IsCanAttack()),
                (operation.SetCanWalkMode, operation.IsCanWalkMode()),
                (operation.SetCanPerspective, operation.IsCanPerspective()),
                (operation.SetCanPause, operation.IsCanPause()),
                (operation.SetCanPauseScreen, operation.IsCanPauseScreen()),
                (operation.SetCanChat, operation.IsCanChat()),
                (operation.SetCanScreenShot, operation.IsCanScreenShot()),
                (operation.SetCanOpenInv, operation.IsCanOpenInv()),
                (operation.SetCanInair, operation.IsCanInair()),
            )
        player_view = PlrComp.PlayerView
        self.hud_hidden = bool(player_view.GetToggleOption(OptionId.HIDE_HUD))
        self.hand_hidden = bool(player_view.GetToggleOption(OptionId.HIDE_HAND))
        player_view.SetToggleOption(OptionId.HIDE_HAND, True)
        for set_allowed, _ in self.controls:
            set_allowed(False)
        client_api.HideHudGUI(True)
        self.crosshair = client_api.CreateUI(MOD_NAME, CROSSHAIR_UI, {'isHud': 1})

    def _end(self, transition=True):
        """
        恢复进入之前的视角、输入和界面状态。
        """
        if not self.active:
            if not transition:
                self.camera.release()
                self._restore_controls()
            return
        # 隐藏手部是全局设置，先恢复它，再清理当前世界的资源。
        PlrComp.PlayerView.SetToggleOption(OptionId.HIDE_HAND, self.hand_hidden)
        view = self.screens[self.active]
        view.stop_sound()
        self.active = ""
        self.local_run = None
        self.menu_open = False
        self.auto_play = False
        self.start_key = ""
        self._clear_calibration()
        self.keys_down.clear()
        del self.inputs[:]
        if (
            not transition
            or view.state['dimension'] != LvComp.Game.GetCurrentDimension()
            or not self.camera.restore(self.clock())
        ):
            self.camera.release()
        if not self.camera.transition:
            self._restore_controls()
        if self.crosshair:
            self.crosshair.SetRemove()
            self.crosshair = None
            self.crosshair_visible = False
        self.shader_reload_notice = (0, 0.0)
        client_api.HideHudGUI(self.hud_hidden)

    def _restore_controls(self):
        """
        在相机归还后恢复玩家操作，避免返程时玩家移动机位。
        """
        for set_allowed, allowed in self.controls:
            set_allowed(allowed)
        self.controls = ()

    def _judge(self, view, elapsed, key="", pressed=False, released=False):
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
            targets = CAMERA_INPUT_TARGETS.get(key, ())
            data = {
                'id': self.active, 'run': run_id, 'elapsed': elapsed, 'edge': edge,
                'targets': targets, 'matched': False, 'ignore': False,
            }
            self.BroadcastEvent(ClientEvent.AdrbCameraInput, data)
            if data['matched']:
                self._send("camera_input", run=run_id, elapsed=elapsed, edge=edge, targets=targets)
            if data['ignore'] and not run.auto_play:
                return

        previous = run.step
        grade = run.update(elapsed, pressed, key, released)
        if grade == BeatGrade.NONE:
            return
        state = view.state
        prior_checkpoint = state['checkpoint']
        apply_judgment(state, run, grade)
        if run.finished:
            self.local_run = None
            if state['mode'] == ScreenMode.FAIL:
                view.stop_sound()
        if state['mode'] == ScreenMode.CLEAR or state['checkpoint'] != prior_checkpoint:
            self._save_run(view)
        self._publish_run(view, view.start + elapsed, judgment=(previous, run.step, int(grade), elapsed))

    def _advance_auto_play(self, view, elapsed):
        """
        补齐本帧已经到达的拍点，并按谱面切换长按键。
        """
        run = self.local_run
        chart = run.chart
        first_key, second_key = AUTO_PLAY_KEYS
        while not run.finished:
            at = run.target_elapsed
            if at > elapsed:
                break
            next_step = chart.next_steps[run.step]
            next_is_hold = next_step < chart.length and chart.arcs[next_step].hold is not None
            held = next(iter(run.hold_keys), "")
            if chart.arcs[run.step].hold is not None and not next_is_hold:
                self._judge(view, at, held, released=bool(held))
            else:
                key = second_key if held == first_key else first_key
                self._judge(view, at, key, pressed=True)
                if held:
                    self._judge(view, at, held, released=True)
                if not next_is_hold:
                    self._judge(view, at, key, released=True)

    def _publish_run(self, view, now, judgment=(), clock_sync=False, audio_start=False):
        """
        先刷新本地画面，再将对局快照交给服务端转发。
        """
        state = view.state
        render_state = {key: value for key, value in state.items() if key != 'run_stats'}
        self._publish_screen(view, render_state, now, view.start, view.origin, judgment)
        snapshot = {key: state[key] for key in RUN_SYNC_FIELDS}
        snapshot['mode'] = int(snapshot['mode'])
        snapshot['grade'] = int(snapshot['grade'])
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
        self.BroadcastEvent(ClientEvent.AdrbRenderScreen, {
            'state': state, 'now': now, 'start': start, 'origin': origin,
            'center': view.center, 'yaw': view.yaw, 'menu_at': view.menu_at,
        })
        if judgment:
            self.BroadcastEvent(ClientEvent.AdrbJudgment, {
                'id': state['id'], 'run': state['run'], 'result': judgment, 'now': now,
            })

    def _prepare_song(self, view, state, path, now, from_beginning=True, saved_run=(), auto_play=False):
        """
        加载谱面和起点，自动模式选曲后直接开局。
        """
        try:
            chart = load_chart(path, client_api.ImportModule)
        except (ImportError, SyntaxError, ValueError) as error:
            print("[ADRB] {0}".format(error))
            state.update(mode=ScreenMode.SONGS, chart="", song_error=True, elapsed=0.0)
            view.apply(state, None, now)
            self._publish_run(view, now)
            return

        # 续玩先按本机存档恢复检查点，普通开局和重试沿用各自的起点。
        if saved_run:
            checkpoint_statistics = saved_run.get('checkpoint_statistics', (-1, ()))
            start_saved_run(state, chart, saved_run['checkpoint'], saved_run['score'], now, checkpoint_statistics)
        else:
            start_run(state, chart, from_beginning, now)
        state.update(mode=ScreenMode.READY, auto_play=auto_play, song_error=False, elapsed=now - state.pop('start'))
        view.apply(state, chart, now)
        del self.inputs[:]
        self.local_run = None
        self.start_key = ""
        if auto_play:
            self._start_play(view, now)
        else:
            self._save_run(view)
            self._publish_run(view, now)

    def _start_play(self, view, now):
        """
        使用本机校准和开场提前量启动对局。
        """
        state = dict(view.state, mode=ScreenMode.PLAY, elapsed=-START_LEAD)
        view.apply(state, view.chart, now, clock_sync=True)
        self.local_run = RhythmRun(view.chart, state['first_step'], self.input_offset_ms / 1000.0, state['auto_play'])
        self._publish_run(view, now, clock_sync=True)

    def _save_run(self, view):
        """
        写入本地续玩点，通关时更新本机的最佳成绩。
        """
        state = view.state
        if state['auto_play']:
            return
        cleared = state['mode'] == ScreenMode.CLEAR
        self.last_run = {
            'world': state['world'], 'chart': state['chart'],
            'checkpoint': -1 if cleared else state['checkpoint'],
            'score': 0 if cleared else state['checkpoint_score'],
        }
        if self.last_run['checkpoint'] >= 0:
            stats = state['run_stats']
            self.last_run['checkpoint_statistics'] = (stats['checkpoints_used'], stats['checkpoint_counts'])
        nyl.save_setting(Data.LAST_RUN_STORE, self.last_run, True)
        if cleared:
            progress = nyl.read_setting(Data.PROGRESS_STORE, {}, True)
            chart_id = view.chart.id
            best = progress[chart_id]['x_score'] if chart_id in progress else 0
            progress[chart_id] = {'cleared': True, 'x_score': max(best, state['x_score'])}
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

    def _screen_point(self, view, touch):
        """
        将触点或准星的方块命中转换成屏幕坐标。
        """
        camera = LvComp.Camera
        hit = camera.GetChosen() if touch else camera.PickFacing()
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
        return block_hit_uv(view.anchor, view.orientation, block_pos, offset)

    def _ui_input(self, view, kind, point, now, page_buttons=False, mobile=False):
        """
        通知粒子界面处理先于节拍的输入。
        """
        data = {
            'id': self.active, 'kind': kind, 'point': point, 'now': now, 'mobile': mobile, 'handled': False,
            'page_buttons': page_buttons, 'auto_play': self.auto_play,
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
        self.start_key = ""
        del self.inputs[:]
        state = dict(view.state, interrupted=True, elapsed=now - view.start, wrong_input=())
        view.apply(state, view.chart, now)
        self._publish_run(view, now)

    def _submit_input(self, view, at, key, pressed):
        """
        立即判定已进入歌曲时钟的输入，开播前按收到顺序暂存。
        """
        if key not in PLAY_INPUTS or not self.local_run or self.local_run.auto_play:
            return
        if not view.audio_submitted or self.inputs:
            self.inputs.append((at, key, pressed))
        else:
            self._judge(view, at - view.start, key, pressed, not pressed)

    def _press_screen(self, key, now, touch=False):
        """
        按画面状态将输入交给按钮、地图走位或谱面判定；失败画面键盘直接续关。
        """
        view = self.screens[self.active]
        mode = view.state['mode']
        pointer = key in (MOUSE_LEFT, MOUSE_RIGHT, TOUCH_INPUT)
        if key == FINE_OFFSET_KEY:
            return
        failure_animating = (
            mode == ScreenMode.FAIL and now - view.start - view.state['elapsed'] < FAIL_ANIMATION_DURATION
        )
        page_buttons = mode in BUTTON_MODES and not failure_animating and (mode != ScreenMode.FAIL or pointer)
        mobile_entry = self.is_mobile and pointer
        if (self.menu_open or mobile_entry or page_buttons) and self._ui_input(
            view, "press", self._screen_point(view, touch), now, page_buttons, mobile_entry,
        ):
            return
        if self.menu_open or view.state['interrupted']:
            return
        if view.state['menu_intro'] and now - view.menu_at < INTRO_DURATION:
            return
        if failure_animating:
            return
        if mode in (ScreenMode.READY, ScreenMode.CLEAR) and key not in PLAY_INPUTS:
            return
        if mode == ScreenMode.READY:
            self.start_key = key
            self._start_play(view, now)
            return
        if mode == ScreenMode.PLAY:
            self._submit_input(view, now, key, True)
            return
        if mode == ScreenMode.FAIL and not pointer:
            self._prepare_song(
                view, dict(view.state), view.chart.path, now, from_beginning=False, auto_play=view.state['auto_play'],
            )
        elif mode == ScreenMode.CLEAR:
            self._return_map(view)
        elif mode == ScreenMode.IDLE:
            self._send("reveal", heading=title_heading(now), resume_world=self.last_run.get('world', ""))
        elif mode == ScreenMode.SELECT:
            self._step_on_map(view, now)
        elif mode == ScreenMode.CALIBRATION:
            self.calibration_inputs.append(now)

    def _step_on_map(self, view, now):
        """
        按当前绕行球的方位落到相邻砖；继续节点附带本地检查点。
        """
        menu = view.state['menu']
        direction = landing_direction(orbit_heading(menu[2], max(0.0, now - view.menu_at)))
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

    def _reload_shaders(self):
        """
        重新加载街机屏幕着色器并显示本次热更结果。
        """
        updated = client_api.ReloadOneShader("glsl/adrb_screen.fragment")
        if self.active:
            self.shader_reload_notice = (1 if updated else 2, self.clock() + 2.0)

    # region Engine Events ==================================================

    def ClientItemUseOnEvent(self, args):
        if args.blockName in (BlockId.ADRB_SCREEN_ANCHOR, BlockId.ADRB_SCREEN_PART):
            args.ret = True
            # 取消原版使用后，引擎可能不再向服务端转发这次点击。
            if not self.active:
                self._send("enter", block=(args.x, args.y, args.z), face=args.face)

    def UiInitFinished(self, args):
        """
        注册不接管游戏输入的准星界面。
        """
        client_api.RegisterUI(
            MOD_NAME,
            CROSSHAIR_UI,
            "mod.client.ui.screenNode.ScreenNode",
            "adrb_crosshair.main",
        )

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
            for view in self.screens.values():
                view.stop_sound()

    @nyl.event()
    def UnLoadClientAddonScriptsBefore(self, args):
        """
        在卸载街机脚本前归还视角和玩家设置。
        """
        self._end(transition=False)

    def _is_touch_input(self):
        """
        识别触屏及 PC 模拟触屏。
        """
        return (
            PlrComp.PlayerView.GetToggleOption(OptionId.INPUT_MODE) == InputMode.Touch
            or self.is_windows and client_api.IsTouchWithMouse()
        )

    def _mouse_press(self, args, key, now):
        """
        拦截原生攻击与放置，将按下交给街机。
        """
        if not self.active:
            return
        args.cancel = True
        touch = self._is_touch_input()
        if touch:
            key = TOUCH_INPUT
        if key not in self.keys_down:
            self.keys_down.add(key)
            self.camera.reset_idle_timer(now)
            self._press_screen(key, now, touch=touch)

    def _release_input(self, key, now):
        """
        记录物理松开，按输入顺序交给节拍状态机。
        """
        if key in self.keys_down:
            self.keys_down.remove(key)
            if key == self.start_key:
                self.start_key = ""
            elif self.active:
                self._submit_input(self.screens[self.active], now, key, False)

    def LeftClickBeforeClientEvent(self, args):
        """
        接收鼠标左键按下。
        """
        self._mouse_press(args, MOUSE_LEFT, self.clock())

    def RightClickBeforeClientEvent(self, args):
        """
        接收鼠标右键按下。
        """
        self._mouse_press(args, MOUSE_RIGHT, self.clock())

    def LeftClickReleaseClientEvent(self, args):
        """
        接收普通鼠标左键松开。
        """
        self._release_input(MOUSE_LEFT, self.clock())

    def RightClickReleaseClientEvent(self, args):
        """
        接收普通鼠标右键松开。
        """
        self._release_input(MOUSE_RIGHT, self.clock())

    def GetEntityByCoordEvent(self, args):
        """
        记录触屏按下，合并同次按下的多个引擎回调。
        """
        now = self.clock()
        if self.active and self._is_touch_input() and TOUCH_INPUT not in self.keys_down:
            self.keys_down.add(TOUCH_INPUT)
            self._press_screen(TOUCH_INPUT, now, touch=True)

    def GetEntityByCoordReleaseClientEvent(self, args):
        """
        最后一根手指离开时释放触屏输入。
        """
        self._release_input(TOUCH_INPUT, self.clock())

    def TapOrHoldReleaseClientEvent(self, args):
        """
        接收触屏模式松开，包括模拟触屏的鼠标右键。
        """
        self._release_input(TOUCH_INPUT, self.clock())

    @nyl.event("TapBeforeClientEvent")
    @nyl.event("HoldBeforeClientEvent")
    def _cancel_game_touch(self, args):
        """
        游玩时拦截触屏引起的原生攻击、挖掘或交互。
        """
        if self.active:
            args.cancel = True

    def OnKeyPressInGame(self, args):
        """
        每次按下触发一次调试热更或街机输入。
        """
        now = self.clock()
        if args.key in (MOUSE_LEFT, MOUSE_RIGHT):
            return
        reload_shaders = args.key == SHADER_RELOAD_KEY and "DEBUG_ENV_SCRIPT.Config" in sys.modules
        if not self.active and not reload_shaders:
            return
        if args.isDown == "0":
            self._release_input(args.key, now)
            return
        if not reload_shaders and args.key not in CAMERA_INPUT_TARGETS:
            if args.key == ESCAPE_KEY:
                if self.is_mobile:
                    return
            elif args.key != FINE_OFFSET_KEY or self.screens[self.active].state['mode'] != ScreenMode.CALIBRATION:
                return
        if args.key in self.keys_down:
            return
        self.keys_down.add(args.key)
        if reload_shaders:
            LvComp.Game.AddTimer(0.0, self._reload_shaders)
            return
        if args.key == ESCAPE_KEY:
            self._ui_input(self.screens[self.active], "escape", None, now)
        else:
            self._press_screen(args.key, now)

    def GameRenderTickEvent(self, args):
        """
        建立本局的歌曲时钟，依次处理输入、漏拍检查和画面提交。
        """
        now = self.clock()
        pos = PlrComp.Pos.GetPos() if self.screens else ()
        dimension = LvComp.Game.GetCurrentDimension() if pos else None
        point = None
        calibration = ()
        if not self.active and self.camera.transition:
            if not self.camera.update(now):
                self.camera.release()
            if not self.camera.transition:
                self._restore_controls()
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
                    for at, key, pressed in inputs:
                        self._judge(view, at - view.start, key, pressed, not pressed)
                elapsed = now - view.start
                if self.local_run and self.local_run.auto_play:
                    self._advance_auto_play(view, elapsed)
                else:
                    self._judge(view, elapsed)
            mode = view.state['mode']
            failure_animating = (
                mode == ScreenMode.FAIL and now - view.start - view.state['elapsed'] < FAIL_ANIMATION_DURATION
            )
            crosshair_visible = (
                (self.menu_open or (mode in BUTTON_MODES and not failure_animating))
                and not self.camera.transition
                and PlrComp.PlayerView.GetToggleOption(OptionId.INPUT_MODE) in (InputMode.Mouse, InputMode.GamePad)
                and not (self.is_windows and client_api.IsTouchWithMouse())
            )
            point = self._screen_point(view, touch=False) if crosshair_visible else None
            page_buttons = mode in BUTTON_MODES and not failure_animating and (mode != ScreenMode.FAIL or point)
            pointing_ui = (
                point is not None
                and (self.menu_open or page_buttons)
                and self._ui_input(view, "hover", point, now, page_buttons, False)
            )
            locked = not self.menu_open and not view.state['interrupted'] and (
                mode in (ScreenMode.READY, ScreenMode.PLAY) or failure_animating
            )
            if locked != self.camera.playing:
                camera_ready = self.camera.place(view, locked, now)
            else:
                camera_ready = self.camera.update(now, pointing_ui)
            if not camera_ready:
                self._send("exit")
                self._end(transition=False)
                return
            if self.crosshair:
                visible = crosshair_visible and not self.camera.transition
                if visible != self.crosshair_visible:
                    self.crosshair.SetScreenVisible(visible)
                    self.crosshair_visible = visible
        if pos:
            # 听拍校准同时对齐公转与判定。
            reload_status, notice_until = self.shader_reload_notice
            if now >= notice_until:
                reload_status = 0
            self.BroadcastEvent(ClientEvent.AdrbUIFrame, {
                'active': self.active, 'mobile': self.is_mobile, 'point': point, 'reload_status': reload_status,
                'input_offset': self.input_offset_ms / 1000.0, 'auto_play': self.auto_play, 'calibration': calibration,
            })
            self.BroadcastEvent(ClientEvent.AdrbRenderFrame, {
                'pos': pos, 'dimension': dimension, 'now': now, 'active': self.active,
                'input_offset': self.input_offset_ms / 1000.0,
                'calibration_heading': calibration[3] if calibration and calibration[0] == CalibrationPhase.SAMPLING else None,
            })

    # endregion

    # region Custom Events ==================================================

    @particle_event
    def AdrbUIAction(self, args):
        """
        将粒子控件的语义操作接到现有街机流程。
        """
        if not self.active or args.id != self.active:
            return
        view = self.screens[self.active]
        action = args.action
        if action == "menu":
            self.menu_open = args.value
            if self.menu_open and view.state['mode'] == ScreenMode.PLAY and not view.state['interrupted']:
                self._interrupt_song(view, args.now)
        elif action == "map":
            self.menu_open = False
            self._return_map(view)
        elif action == "exit":
            self.menu_open = False
            self._send("exit")
        elif action in ("restart", "restart_checkpoint", "start_auto"):
            self.menu_open = False
            self._prepare_song(
                view, dict(view.state), view.chart.path, args.now,
                from_beginning=action != "restart_checkpoint",
                auto_play=action == "start_auto" or view.state['auto_play'],
            )
        elif action == "auto_play":
            self.auto_play = not self.auto_play
        elif action == "song":
            path = WORLD_CHARTS[view.state['world']][args.value][1]
            self._prepare_song(view, dict(view.state), path, args.now, auto_play=self.auto_play)
        elif action == "song_page":
            self._send("song_page", page=args.value)
        elif action == "calibration_offset":
            amount = 1 if FINE_OFFSET_KEY in self.keys_down else 10
            self._save_input_offset(self.input_offset_ms + args.value * amount)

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
        if view and (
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
            view = ScreenPlayback(state, chart, now)
            self.screens[screen_id] = view
            prior_mode = ScreenMode.IDLE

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
            if self.active == screen_id:
                self._end()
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
