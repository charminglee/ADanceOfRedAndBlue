# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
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
from ..world.menu import (
    CONTINUE_TILE, FIRST_LANDING_DURATION, INTRO_DURATION, MAP_TILES,
    adjacent_tile, landing_direction, orbit_heading, title_heading,
)
from ..world.worlds import WORLD_IDS
from .chart import CHARTS
from .config import (
    EXIT_BUTTON, MAP_BUTTON, RESTART_BUTTON,
    SERVER_SYSTEM, START_BUTTON,
)
from .layout import ORIENTATIONS, block_hit_uv, inside_button, screen_blocks
from .playback import ScreenPlayback
from .rhythm import RhythmRun


server_event = nyl.event(sys_name=SERVER_SYSTEM)
renderer_event = nyl.event(sys_name=ClientModule.Renderer.value[0])


CROSSHAIR_UI = "adrb_crosshair"
SHADER_RELOAD_KEY = str(KeyBoardType.KEY_F10)
MOUSE_BUTTON_KEYS = (str(KeyBoardType.KEY_MOUSE_LEFT), str(KeyBoardType.KEY_MOUSE_RIGHT))


# region Arcade Client ==================================================


class ArcadeClient(BaseClient):
    """
    接管屏内输入，执行本地打拍并呈现共享的游戏状态。
    """
    def __init__(self, namespace, system_name):
        super(ArcadeClient, self).__init__(namespace, system_name)
        self.screens = {}
        self.audible_screens = set()
        self.active = ""
        self.keys_down = set()
        self.pending_presses = []
        self.last_render_at = time.time()
        self.average_frame_time = 0.0
        self.local_run = None
        self.last_run = {}
        self.controls = ()
        self.hud_hidden = False
        self.shader_reload_notice = (0, 0.0)
        self.hand_hidden = False
        self.crosshair = None
        self.crosshair_visible = False
        self.is_windows = client_api.GetPlatform() == 0

    def _send(self, action, **data):
        """
        发送屏幕操作。
        """
        data.update({'action': action, 'screen': self.active})
        self.NotifyToServer(ClientEvent.AdrbArcadeAction, data)

    def _begin(self, screen_id, view):
        """
        进入固定机位并暂时关闭 Minecraft 的操作和界面。
        """
        x, y, z = view.center
        nx, nz, yaw = ORIENTATIONS[view.orientation]
        camera_pos = (x + nx * 2.15, y, z + nz * 2.15)
        camera = LvComp.Camera
        camera.DepartCamera()
        if not camera.SetCameraPos(camera_pos):
            camera.UnDepartCamera()
            self.active = screen_id
            self._send("exit")
            self.active = ""
            return

        # 独立相机的零偏航与世界玩家视角相差 180 度。
        camera.SetCameraRotation((0.0, float(yaw + 180), 0.0))
        self.active = screen_id
        self.last_run = nyl.read_setting(Data.LAST_RUN_STORE, {}, True)
        if not self.last_run:
            progress = nyl.read_setting(Data.PROGRESS_STORE, {}, True)
            if len(progress) == 1:
                world_id = next(iter(progress))
                self.last_run = {'world': world_id, 'checkpoint': 0, 'score': 0}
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
        self.active = ""
        self.local_run = None
        self.keys_down.clear()
        del self.pending_presses[:]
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

    def _judge(self, view, now, pressed, remaining_presses=0, single_press=True):
        """
        按本地时间判定节拍，向旁观客户端同步进度。
        """
        if not self.local_run:
            return
        elapsed = now - view.start
        grade = self.local_run.update(elapsed, pressed, remaining_presses, single_press, self.average_frame_time)
        if grade != BeatGrade.NONE:
            run = self.local_run
            if grade in FAILED_GRADES:
                view.local_failed = True
                view.stop_sound()
            self._publish_local_judgment(view.state['run'])
            self._send(
                "judge", run=view.state['run'], step=run.step, grade=int(grade),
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

    def _button_action(self, view, touch):
        """
        获取触点或准星命中的可用屏内按钮。
        """
        mode = view.state['mode']
        if mode == ScreenMode.IDLE:
            return
        camera = LvComp.Camera
        hit = camera.GetChosen() if touch else camera.PickFacing()
        if hit['type'] != "Block":
            return
        block_pos = (hit['x'], hit['y'], hit['z'])
        if block_pos not in screen_blocks(view.anchor, view.orientation):
            return
        offset = (
            hit['hitPosX'] - block_pos[0],
            hit['hitPosY'] - block_pos[1],
            hit['hitPosZ'] - block_pos[2],
        )
        uv = block_hit_uv(view.anchor, view.orientation, block_pos, offset)
        if inside_button(uv, EXIT_BUTTON):
            return "exit"
        if mode in (ScreenMode.PLAY, ScreenMode.CLEAR, ScreenMode.FAIL) and inside_button(uv, MAP_BUTTON):
            return "map"
        if mode in (ScreenMode.CLEAR, ScreenMode.FAIL) and inside_button(uv, START_BUTTON):
            return "start"
        if mode == ScreenMode.FAIL and view.state['checkpoint'] and inside_button(uv, RESTART_BUTTON):
            return "restart"

    def _press_screen(self, touch=False):
        """
        按画面状态将输入交给按钮、地图走位或谱面判定。
        """
        now = time.time()
        view = self.screens[self.active]
        if view.state['menu_intro'] and now - view.menu_at < INTRO_DURATION:
            return
        action = self._button_action(view, touch)
        if action in ("exit", "map"):
            del self.pending_presses[:]
        if action == "map":
            self._send("map", resume_world=self.last_run.get('world', ""))
        elif action:
            self._send(action)
        elif view.state['mode'] == ScreenMode.IDLE:
            self._send("reveal", heading=title_heading(now), resume_world=self.last_run.get('world', ""))
        elif view.state['mode'] == ScreenMode.SELECT:
            self._step_on_map(view, now)
        elif view.state['mode'] == ScreenMode.PLAY:
            self.pending_presses.append(now)

    def _step_on_map(self, view, now):
        """
        按当前绕行球的方位落到相邻砖；继续节点附带本地检查点。
        """
        menu = view.state['menu']
        elapsed = now - view.menu_at
        if view.state['menu_intro']:
            elapsed -= FIRST_LANDING_DURATION
        direction = landing_direction(orbit_heading(menu[2], elapsed))
        tile = adjacent_tile(menu, direction)
        if tile not in MAP_TILES:
            return
        data = {'direction': direction, 'turn': menu[3]}
        if tile == CONTINUE_TILE and view.state['resume_world']:
            world_id = WORLD_IDS[view.state['resume_world'] - 1]
            checkpoint = self.last_run['checkpoint']
            if checkpoint not in CHARTS[world_id].checkpoints:
                checkpoint = 0
            data.update({'checkpoint': checkpoint, 'score': self.last_run['score'] if checkpoint else 0})
        self._send("move", **data)

    def _reload_shaders(self):
        """
        重新加载街机屏幕着色器并显示本次热更结果。
        """
        updated = client_api.ReloadOneShader("glsl/adrb_screen.fragment")
        if self.active:
            self.shader_reload_notice = (1 if updated else 2, time.time() + 2.0)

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

    @nyl.event("LeftClickBeforeClientEvent")
    @nyl.event("RightClickBeforeClientEvent")
    def _on_game_click(self, args):
        """
        将鼠标按键交给街机，并拦截原生攻击或交互。
        """
        if not self.active:
            return
        args.cancel = True
        self._press_screen()

    def GetEntityByCoordEvent(self, args):
        """
        在触屏或 PC 模拟触屏按下时立即处理输入。
        """
        if not self.active:
            return
        mode = PlrComp.PlayerView.GetToggleOption(OptionId.INPUT_MODE)
        if mode == InputMode.Touch or (self.is_windows and client_api.IsTouchWithMouse()):
            self._press_screen(touch=True)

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
        if args.key in MOUSE_BUTTON_KEYS:
            return
        reload_shaders = args.key == SHADER_RELOAD_KEY and "DEBUG_ENV_SCRIPT.Config" in sys.modules
        if not self.active and not reload_shaders:
            return
        if args.isDown == "0":
            self.keys_down.discard(args.key)
            return
        if args.key in self.keys_down:
            return
        self.keys_down.add(args.key)
        if reload_shaders:
            LvComp.Game.AddTimer(0.0, self._reload_shaders)
            return
        self._press_screen()

    def GameRenderTickEvent(self, args):
        """
        处理本帧按键和漏拍，再驱动画面与音频。
        """
        now = time.time()
        if self.active:
            view = self.screens[self.active]
            presses, self.pending_presses = self.pending_presses, []
            if presses:
                for index, pressed_at in enumerate(presses):
                    self._judge(view, pressed_at, True, len(presses) - index - 1, len(presses) == 1)
            else:
                self._judge(view, now, False)
            if self.crosshair:
                mode = PlrComp.PlayerView.GetToggleOption(OptionId.INPUT_MODE)
                visible = (
                    mode in (InputMode.Mouse, InputMode.GamePad)
                    and not (self.is_windows and client_api.IsTouchWithMouse())
                )
                if visible != self.crosshair_visible:
                    self.crosshair.SetScreenVisible(visible)
                    self.crosshair_visible = visible
        # 用上一帧的平均帧时长判多按，处理完本帧再更新均值。
        self.average_frame_time = 0.5 * (self.average_frame_time + max(0.0, now - self.last_render_at))
        self.last_render_at = now
        if not self.screens:
            return
        pos = PlrComp.Pos.GetPos()
        if pos:
            dimension = LvComp.Game.GetCurrentDimension()
            reload_status, notice_until = self.shader_reload_notice
            if now >= notice_until:
                reload_status = 0
            self.BroadcastEvent(ClientEvent.AdrbRenderFrame, {
                'pos': pos, 'dimension': dimension, 'now': now, 'active': self.active, 'reload_status': reload_status,
            })
            for screen_id in self.audible_screens:
                self.screens[screen_id].play_audio(now)

    # endregion

    # region Custom Events ==================================================

    @renderer_event
    def AdrbVisibleScreens(self, args):
        """
        只在已载入且位于观察范围内的屏幕播放场景音乐。
        """
        visible = set(args.ids)
        for screen_id in self.audible_screens - visible:
            self.screens[screen_id].stop_sound()
        self.audible_screens = visible

    @server_event
    def AdrbScreenUpdate(self, args):
        """
        接收服务端的屏幕和占用状态。
        """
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
        now = time.time()
        if screen_id in self.screens:
            view = self.screens[screen_id]
            prior_mode = view.state['mode']
            prior_run = view.state['run']
            prior_checkpoint = view.state['checkpoint']
            view.apply(state, now)
        else:
            view = ScreenPlayback(state, now)
            self.screens[screen_id] = view
            prior_mode = ScreenMode.IDLE
            prior_run = 0
            prior_checkpoint = 0

        self.BroadcastEvent(ClientEvent.AdrbRenderScreen, {
            'state': state, 'now': now, 'start': view.start, 'origin': view.origin,
            'center': view.center, 'yaw': view.yaw, 'menu_at': view.menu_at,
        })

        if state['player'] != PLAYER_ID:
            if self.active == screen_id:
                self._end()
            return
        if not self.active:
            self._begin(screen_id, view)
        if self.active != screen_id:
            return
        if state['mode'] == ScreenMode.PLAY:
            if state['run'] != prior_run or not self.local_run:
                del self.pending_presses[:]
                self.local_run = RhythmRun(CHARTS[state['world']], state['first_step'])
                self._publish_local_judgment(state['run'])
        else:
            del self.pending_presses[:]
            self.local_run = None
        if state['mode'] == ScreenMode.PLAY and (
            state['run'] != prior_run or state['checkpoint'] != prior_checkpoint
        ):
            self.last_run = {
                'world': state['world'], 'checkpoint': state['checkpoint'], 'score': state['checkpoint_score'],
            }
            nyl.save_setting(Data.LAST_RUN_STORE, self.last_run, True)
        if state['mode'] == ScreenMode.CLEAR and prior_mode != ScreenMode.CLEAR:
            self.last_run = {'world': state['world'], 'checkpoint': 0, 'score': 0}
            nyl.save_setting(Data.LAST_RUN_STORE, self.last_run, True)
            progress = nyl.read_setting(Data.PROGRESS_STORE, {}, True)
            world_id = state['world']
            best = progress[world_id]['x_score'] if world_id in progress else 0
            progress[world_id] = {'cleared': True, 'x_score': max(best, state['x_score'])}
            nyl.save_setting(Data.PROGRESS_STORE, progress, True)

    # endregion

    def Destroy(self):
        self._end()
        for view in self.screens.values():
            view.stop_sound()
        super(ArcadeClient, self).Destroy()


# endregion
