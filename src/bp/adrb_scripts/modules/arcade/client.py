# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


import sys
import time

import mod.client.extraClientApi as client_api
from mod.common.minecraftEnum import InputMode, KeyBoardType, OptionId

from ...common.constant import BlockId, ClientEvent, ClientModule, Data, MOD_NAME, ScreenMode, FAILED_GRADES, BeatGrade
from ...nuoyanlib import client as nyl
from ...nuoyanlib.client import LvComp, PlrComp, PLAYER_ID
from .._base.client import BaseClient
from .menu import (
    CONTINUE_TILE, INTRO_DURATION, MAP_TILES, adjacent_tile, landing_direction, orbit_heading, title_heading,
)
from ...lib.chart import load_chart
from ...common.worlds import WORLD_CHARTS, WORLD_IDS
from .calibration import BEAT, PI, TAU, CalibrationPhase, CalibrationRank, CalibrationRun
from .config import (
    CALIBRATION_OFFSETS, CALIBRATION_OFFSET_BUTTONS, CALIBRATION_SOUND, CALIBRATION_VERSION,
    EXIT_BUTTON, MAP_BUTTON, RESTART_BUTTON, SERVER_SYSTEM, SONG_NEXT, SONG_PAGE_SIZE, SONG_PREVIOUS,
    SONG_ROW, SONG_ROW_PITCH, START_BUTTON,
)
from .layout import ORIENTATIONS, block_hit_uv, inside_button, screen_blocks
from .playback import ScreenPlayback
from .rhythm import RhythmRun
from .session import start_run, start_saved_run


server_event = nyl.event(sys_name=SERVER_SYSTEM)
renderer_event = nyl.event(sys_name=ClientModule.Renderer.value[0])


CROSSHAIR_UI = "adrb_crosshair"
SHADER_RELOAD_KEY = str(KeyBoardType.KEY_F10)
MOUSE_LEFT = str(KeyBoardType.KEY_MOUSE_LEFT)
MOUSE_RIGHT = str(KeyBoardType.KEY_MOUSE_RIGHT)
TOUCH_INPUT = "touch"
ESCAPE_KEY = str(KeyBoardType.KEY_ESCAPE)
FINE_OFFSET_KEY = str(KeyBoardType.KEY_LSHIFT)

# 原作的 Action1、Action2 分别对应左右手键区，回车也属于 Confirm。
CAMERA_INPUT_TARGETS = {str(ord(key)): ("Action1",) for key in "QWERTASDFGZXCVB"}
CAMERA_INPUT_TARGETS.update({str(ord(key)): ("Action2",) for key in "YUIOPHJKLMN"})
CAMERA_INPUT_TARGETS.update({
    str(KeyBoardType.KEY_CAPS_LOCK): ("Action1",),
    FINE_OFFSET_KEY: ("Action1",),
    str(KeyBoardType.KEY_LBRACKET): ("Action2",),
    str(KeyBoardType.KEY_RBRACKET): ("Action2",),
    str(KeyBoardType.KEY_SEMICOLON): ("Action2",),
    str(KeyBoardType.KEY_APOSTRAPHE): ("Action2",),
    str(KeyBoardType.KEY_COMMA): ("Action2",),
    str(KeyBoardType.KEY_PERIOD): ("Action2",),
    str(KeyBoardType.KEY_SLASH): ("Action2",),
    str(KeyBoardType.KEY_RETURN): ("Action2", "Confirm"),
    str(KeyBoardType.KEY_SPACE): ("Confirm",),
    str(KeyBoardType.KEY_UP): ("Up",),
    str(KeyBoardType.KEY_DOWN): ("Down",),
    str(KeyBoardType.KEY_LEFT): ("Left",),
    str(KeyBoardType.KEY_RIGHT): ("Right",),
})


# region Arcade Client ==================================================


class ArcadeClient(BaseClient):
    """
    接管屏内输入，执行本地打拍并呈现共享的游戏状态。
    """
    def __init__(self, namespace, system_name):
        super(ArcadeClient, self).__init__(namespace, system_name)
        # Python 2.7 在 Windows 的 clock 使用高精度的单调时间，移动端沿用实时时钟。
        self.is_windows = client_api.GetPlatform() == 0
        self.clock = time.clock if self.is_windows else time.time
        self.screens = {}
        self.audible_screens = set()
        self.active = ""
        self.keys_down = set()
        self.inputs = []
        self.play_button = ()
        self.local_run = None
        self.pending_start = False
        self.calibration = None
        self.calibration_inputs = []
        self.calibration_audio = ""
        self.offsets = dict.fromkeys(CALIBRATION_OFFSETS, 0)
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

    @staticmethod
    def _face_screen(view):
        """
        将独立相机对准街机屏幕中心。
        """
        # 独立相机的零偏航与世界玩家视角相差 180 度。
        LvComp.Camera.SetCameraRotation((0.0, float(view.yaw + 180), 0.0))

    def _begin(self, screen_id, view):
        """
        进入固定机位并暂时关闭 Minecraft 的操作和界面。
        """
        x, y, z = view.center
        nx, nz, _ = ORIENTATIONS[view.orientation]
        camera_pos = (x + nx * 2.15, y, z + nz * 2.15)
        camera = LvComp.Camera
        camera.DepartCamera()
        if not camera.SetCameraPos(camera_pos):
            camera.UnDepartCamera()
            self.active = screen_id
            self._send("exit")
            self.active = ""
            return

        self._face_screen(view)
        self.active = screen_id
        saved_offsets = nyl.read_setting(Data.CALIBRATION_STORE, {}, True)
        self.offsets = dict.fromkeys(CALIBRATION_OFFSETS, 0)
        if 'version' in saved_offsets and saved_offsets['version'] == CALIBRATION_VERSION:
            self.offsets.update((key, saved_offsets[key]) for key in CALIBRATION_OFFSETS)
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

    def _end(self):
        """
        恢复进入之前的视角、输入和界面状态。
        """
        if not self.active:
            return
        self.screens[self.active].stop_sound()
        self.active = ""
        self.local_run = None
        self.pending_start = False
        self._clear_calibration()
        self.keys_down.clear()
        del self.inputs[:]
        self.play_button = ()
        LvComp.Camera.ResetCameraPos()
        LvComp.Camera.UnDepartCamera()
        for set_allowed, allowed in self.controls:
            set_allowed(allowed)
        self.controls = ()
        PlrComp.PlayerView.SetToggleOption(OptionId.HIDE_HAND, self.hand_hidden)
        if self.crosshair:
            self.crosshair.SetRemove()
            self.crosshair = None
            self.crosshair_visible = False
        self.shader_reload_notice = (0, 0.0)
        client_api.HideHudGUI(self.hud_hidden)

    def _judge(self, view, now, key="", pressed=False, released=False):
        """
        按本地时间判定节拍，向旁观客户端同步进度。
        """
        if not self.local_run or view.local_failed:
            return
        elapsed = now - view.start
        run = self.local_run
        run_id = view.state['run']
        # 输入镜头标签在打拍前处理，以便谱面的 ignoreInput 消耗这次按下。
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
            if data['ignore']:
                return

        previous = run.step
        grade = run.update(elapsed, pressed, key, released)
        if grade != BeatGrade.NONE:
            if view.chart.has_camera:
                self.BroadcastEvent(ClientEvent.AdrbCameraJudgment, {
                    'id': self.active, 'run': run_id, 'result': (previous, run.step, int(grade), elapsed),
                })
            if grade in FAILED_GRADES:
                view.local_failed = True
                view.stop_sound()
            self._publish_local_judgment(run_id)
            self._send(
                "judge", run=run_id, step=run.step, grade=int(grade),
                elapsed=elapsed, pressed=pressed, feedback_grade=int(run.feedback_grade),
            )

    def _publish_local_judgment(self, run_id):
        """
        发布本地游玩的首帧与即时判定结果。
        """
        run = self.local_run
        self.BroadcastEvent(ClientEvent.AdrbLocalJudgment, {
            'id': self.active,
            'run': run_id,
            'result': (run.step, int(run.feedback_grade), run.wrong_input, run.last_feedback_at, run.finished),
        })

    def _publish_screen(self, view, state, now, start, origin):
        """
        把屏幕状态和时钟交给本地渲染器。
        """
        self.BroadcastEvent(ClientEvent.AdrbRenderScreen, {
            'state': state, 'now': now, 'start': start, 'origin': origin,
            'center': view.center, 'yaw': view.yaw, 'menu_at': view.menu_at,
        })

    def _preview_start(self, view, path, now, from_beginning=True, saved_run=()):
        """
        从本次按下的时刻渲染开局，服务端确认后建立播放与判定状态。
        """
        if self.pending_start:
            return
        try:
            chart = load_chart(path, client_api.ImportModule)
        except (ImportError, SyntaxError, ValueError):
            # 留在选曲页，由接下来的服务端响应显示谱面加载错误。
            return

        state = dict(view.state, launch_preview=True)
        if saved_run:
            checkpoint, score = saved_run
            start_saved_run(state, chart, checkpoint, score, now)
        else:
            start_run(state, chart, from_beginning, now)
        self.pending_start = True
        self._face_screen(view)
        origin = chart.song_origin(state['first_step'])
        self._publish_screen(view, state, now, state['start'], origin)

    def _clear_calibration(self):
        """
        离开校准或重试时释放节拍音源和本轮采样。
        """
        if self.calibration_audio:
            LvComp.CustomAudio.StopCustomMusicById(self.calibration_audio)
            self.calibration_audio = ""
        self.calibration = None
        del self.calibration_inputs[:]

    def _save_offset(self, key, milliseconds):
        """
        调整校准页上的单项毫秒偏移，并写入本机全局存档。
        """
        lower = 0 if key == "output" else -999
        self.offsets[key] = min(999, max(lower, milliseconds))
        nyl.save_setting(Data.CALIBRATION_STORE, dict(self.offsets, version=CALIBRATION_VERSION), True)

    def _update_calibration(self, view, now):
        """
        按预计出声时刻启动节拍，按收到的事件时刻采样。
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
            output_delay = self.offsets['output'] / 1000.0
            if now < run.start - output_delay:
                return
            submitted_at = self.clock()
            self.calibration_audio = audio.PlayCustomMusic(CALIBRATION_SOUND, view.center, 1.0, 1.0, True)
            if not self.calibration_audio or self.calibration_audio.startswith("-"):
                self.calibration_audio = ""
                self._clear_calibration()
                LvComp.Game.SetTipMessage("未能播放校准节拍")
                return
            run.start = submitted_at + output_delay
            run.last_update = run.start

        for at in presses:
            run.update(at, True)
        run.update(now, False)
        if run.phase != CalibrationPhase.SAMPLING and self.calibration_audio:
            audio.StopCustomMusicById(self.calibration_audio, 3.0)
        if run.phase == CalibrationPhase.COMPLETE:
            self._save_offset("input", run.milliseconds(saved=True))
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
            return (int(CalibrationPhase.READY),) + tuple(self.offsets[key] for key in CALIBRATION_OFFSETS)
        return (
            int(run.phase), run.milliseconds(), int(run.rank),
            run.heading(present_at) % TAU, -run.average_offset / BEAT * PI,
            tuple((heading, index in run.outliers) for index, (heading, _) in enumerate(run.samples)),
        )

    def _button_action(self, view, touch):
        """
        获取触点或准星命中的可用屏内按钮。
        """
        mode = view.state['mode']
        if mode == ScreenMode.IDLE:
            return "", {}
        camera = LvComp.Camera
        hit = camera.GetChosen() if touch else camera.PickFacing()
        if hit['type'] != "Block":
            return "", {}
        block_pos = (hit['x'], hit['y'], hit['z'])
        if block_pos not in screen_blocks(view.anchor, view.orientation):
            return "", {}
        offset = (
            hit['hitPosX'] - block_pos[0],
            hit['hitPosY'] - block_pos[1],
            hit['hitPosZ'] - block_pos[2],
        )
        uv = block_hit_uv(view.anchor, view.orientation, block_pos, offset)
        if inside_button(uv, EXIT_BUTTON):
            return "exit", {}
        if mode != ScreenMode.SELECT and inside_button(uv, MAP_BUTTON):
            return "map", {}
        if mode == ScreenMode.CALIBRATION and not self.calibration:
            for offset, direction, bounds in CALIBRATION_OFFSET_BUTTONS:
                if inside_button(uv, bounds):
                    return "calibration_offset", {'offset': offset, 'direction': direction}
        if mode in (ScreenMode.CLEAR, ScreenMode.FAIL) and inside_button(uv, START_BUTTON):
            return "start", {}
        if mode == ScreenMode.FAIL and view.state['checkpoint'] >= 0 and inside_button(uv, RESTART_BUTTON):
            return "restart", {}
        if mode == ScreenMode.SONGS:
            songs = WORLD_CHARTS[view.state['world']]
            page = view.state['song_page']
            first = page * SONG_PAGE_SIZE
            if page and inside_button(uv, SONG_PREVIOUS):
                return "song_page", {'page': page - 1}
            if first + SONG_PAGE_SIZE < len(songs) and inside_button(uv, SONG_NEXT):
                return "song_page", {'page': page + 1}
            left, top, right, bottom = SONG_ROW
            for slot in range(min(SONG_PAGE_SIZE, len(songs) - first)):
                shift = slot * SONG_ROW_PITCH
                if inside_button(uv, (left, top + shift, right, bottom + shift)):
                    return "song", {'index': first + slot}
        return "", {}

    def _submit_input(self, view, at, key, pressed):
        """
        立即判定已进入歌曲时钟的输入，开播前按收到顺序暂存。
        """
        if not self.local_run or view.local_failed:
            return
        if (view.resume_sound and not view.resume_started) or self.inputs:
            self.inputs.append((at, key, pressed))
        else:
            self._judge(view, at, key, pressed, not pressed)

    def _press_screen(self, key, now, pointer=False, touch=False):
        """
        按画面状态将输入交给按钮、地图走位或谱面判定。
        """
        view = self.screens[self.active]
        mode = view.state['mode']
        if view.state['menu_intro'] and now - view.menu_at < INTRO_DURATION:
            return
        if mode == ScreenMode.CALIBRATION and key == FINE_OFFSET_KEY and not self.calibration:
            return
        if mode == ScreenMode.CALIBRATION and key == ESCAPE_KEY:
            action, data = "map", {}
        elif mode == ScreenMode.PLAY and not pointer:
            # 相机位置固定，键盘打拍只在转动瞄准时刷新按钮命中。
            rotation = LvComp.Camera.GetCameraRotation()
            if not self.play_button or rotation != self.play_button[0]:
                self.play_button = (rotation, self._button_action(view, False))
            action, data = self.play_button[1]
        else:
            action, data = self._button_action(view, touch)
        if action in ("exit", "map"):
            del self.inputs[:]
            del self.calibration_inputs[:]
        if action == "map":
            self._send("map", resume_world=self.last_run.get('world', ""))
        elif action == "calibration_offset":
            amount = 1 if FINE_OFFSET_KEY in self.keys_down else 10
            offset = data['offset']
            self._save_offset(offset, self.offsets[offset] + data['direction'] * amount)
        elif action:
            if action == "song":
                path = WORLD_CHARTS[view.state['world']][data['index']][1]
                self._preview_start(view, path, now)
            elif action in ("start", "restart"):
                from_beginning = action == "restart" or mode == ScreenMode.CLEAR
                self._preview_start(view, view.chart.path, now, from_beginning=from_beginning)
            self._send(action, **data)
        elif mode == ScreenMode.IDLE:
            self._send("reveal", heading=title_heading(now), resume_world=self.last_run.get('world', ""))
        elif mode == ScreenMode.SELECT:
            self._step_on_map(view, now)
        elif mode == ScreenMode.PLAY:
            self._submit_input(view, now, key, True)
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
        data = {'direction': direction, 'turn': menu[3]}
        if tile == CONTINUE_TILE and view.state['resume_world']:
            path = self.last_run.get('chart', "")
            data.update({
                'chart': path,
                'checkpoint': self.last_run['checkpoint'],
                'score': self.last_run['score'],
            })
            world = WORLD_IDS[view.state['resume_world'] - 1]
            if any(song_path == path for _, song_path in WORLD_CHARTS[world]):
                self._preview_start(view, path, now, saved_run=(data['checkpoint'], data['score']))
        self._send("move", **data)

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
            self._press_screen(key, now, pointer=True, touch=touch)

    def _release_input(self, key, now):
        """
        记录物理松开，按输入顺序交给节拍状态机。
        """
        if key in self.keys_down:
            self.keys_down.remove(key)
            if self.active:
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
            self._press_screen(TOUCH_INPUT, now, pointer=True, touch=True)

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
        if args.key in self.keys_down:
            return
        self.keys_down.add(args.key)
        if reload_shaders:
            LvComp.Game.AddTimer(0.0, self._reload_shaders)
            return
        self._press_screen(args.key, now)

    def GameRenderTickEvent(self, args):
        """
        建立本局的歌曲时钟，依次处理输入、漏拍检查和画面提交。
        """
        now = self.clock()
        pos = PlrComp.Pos.GetPos() if self.screens else ()
        dimension = LvComp.Game.GetCurrentDimension() if pos else None
        if self.active:
            view = self.screens[self.active]
            mode = view.state['mode']
            if view.resume_sound and pos:
                if dimension != view.state['dimension']:
                    view.stop_sound()
                else:
                    started = view.play_resume_audio(self.clock(), self.offsets['output'] / 1000.0)
                    if started:
                        self._publish_screen(view, view.state, now, view.start, view.origin)
                    elif started is False:
                        LvComp.Game.SetTipMessage("未能播放曲目，请重试")
                        self._send("audio_failed", run=view.state['run'])
            if mode == ScreenMode.CALIBRATION:
                self._update_calibration(view, now)
            # 开播前的输入等待音频提交，按采集时刻在已建立的时钟上判定。
            if not view.resume_sound or view.resume_started:
                if self.inputs:
                    inputs, self.inputs = self.inputs, []
                    for at, key, pressed in inputs:
                        self._judge(view, at, key, pressed, not pressed)
                self._judge(view, now)
            if self.crosshair:
                input_mode = PlrComp.PlayerView.GetToggleOption(OptionId.INPUT_MODE)
                visible = (
                    mode != ScreenMode.PLAY
                    and not self.pending_start
                    and input_mode in (InputMode.Mouse, InputMode.GamePad)
                    and not (self.is_windows and client_api.IsTouchWithMouse())
                )
                if visible != self.crosshair_visible:
                    self.crosshair.SetScreenVisible(visible)
                    self.crosshair_visible = visible
        if pos:
            # 听拍校准同时对齐公转与判定，画面补偿在该拍点上微调。
            visual_lead = (self.offsets['visual'] - self.offsets['input']) / 1000.0
            reload_status, notice_until = self.shader_reload_notice
            if now >= notice_until:
                reload_status = 0
            self.BroadcastEvent(ClientEvent.AdrbRenderFrame, {
                'pos': pos, 'dimension': dimension, 'now': now, 'active': self.active, 'reload_status': reload_status,
                'visual_lead': visual_lead,
                'calibration': self._calibration_frame(now)
                if self.active and mode == ScreenMode.CALIBRATION else (),
            })
            for screen_id in self.audible_screens:
                view = self.screens[screen_id]
                if screen_id != self.active or not view.resume_sound:
                    view.play_audio(now)

    # endregion

    # region Custom Events ==================================================

    @renderer_event
    def AdrbVisibleScreens(self, args):
        """
        只在已载入且位于观察范围内的屏幕播放场景音乐。
        """
        visible = set(args.ids)
        for screen_id in self.audible_screens - visible:
            view = self.screens[screen_id]
            if screen_id != self.active or not view.resume_sound:
                view.stop_sound()
        self.audible_screens = visible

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
            self.audible_screens.discard(args.id)
            self.BroadcastEvent(ClientEvent.AdrbRenderScreenRemoved, {'id': args.id})
            return

        state = args.screen
        screen_id = state['id']
        now = self.clock()
        chart = load_chart(state['chart'], client_api.ImportModule) if state['chart'] else None
        if screen_id in self.screens:
            view = self.screens[screen_id]
            prior_mode = view.state['mode']
            prior_run = view.state['run']
            prior_checkpoint = view.state['checkpoint']
            view.apply(state, chart, now)
        else:
            view = ScreenPlayback(state, chart, now)
            self.screens[screen_id] = view
            prior_mode = ScreenMode.IDLE
            prior_run = 0
            prior_checkpoint = -1

        render_state = state
        if self.active == screen_id:
            self.pending_start = False
            if (
                state['run'] == prior_run and state['mode'] in (ScreenMode.CLEAR, ScreenMode.FAIL)
                and self.local_run and self.local_run.finished
            ):
                render_state = dict(state, elapsed=self.local_run.last_feedback_at)
        self._publish_screen(view, render_state, now, view.start, view.origin)
        if screen_id != self.active and 'camera_judgment' in state:
            self.BroadcastEvent(ClientEvent.AdrbCameraJudgment, {
                'id': screen_id, 'run': state['run'], 'result': state['camera_judgment'],
            })

        if state['player'] != PLAYER_ID:
            if self.active == screen_id:
                self._end()
            return
        if not self.active:
            self._begin(screen_id, view)
        if self.active != screen_id:
            return
        if prior_mode == ScreenMode.CALIBRATION and state['mode'] != ScreenMode.CALIBRATION:
            self._clear_calibration()
        if state['mode'] == ScreenMode.PLAY:
            if state['run'] != prior_run or not self.local_run:
                self._face_screen(view)
                del self.inputs[:]
                self.play_button = ()
                self.local_run = RhythmRun(view.chart, state['first_step'], self.offsets['input'] / 1000.0)
                self._publish_local_judgment(state['run'])
        else:
            del self.inputs[:]
            self.local_run = None
        if state['mode'] == ScreenMode.PLAY and (
            state['run'] != prior_run or state['checkpoint'] != prior_checkpoint
        ):
            self.last_run = {
                'world': state['world'], 'chart': state['chart'],
                'checkpoint': state['checkpoint'], 'score': state['checkpoint_score'],
            }
            nyl.save_setting(Data.LAST_RUN_STORE, self.last_run, True)
        if state['mode'] == ScreenMode.CLEAR and prior_mode != ScreenMode.CLEAR:
            self.last_run = {'world': state['world'], 'chart': state['chart'], 'checkpoint': -1, 'score': 0}
            nyl.save_setting(Data.LAST_RUN_STORE, self.last_run, True)
            progress = nyl.read_setting(Data.PROGRESS_STORE, {}, True)
            chart_id = view.chart.id
            best = progress[chart_id]['x_score'] if chart_id in progress else 0
            progress[chart_id] = {'cleared': True, 'x_score': max(best, state['x_score'])}
            nyl.save_setting(Data.PROGRESS_STORE, progress, True)

    # endregion

    def Destroy(self):
        self._end()
        for view in self.screens.values():
            view.stop_sound()
        super(ArcadeClient, self).Destroy()


# endregion
