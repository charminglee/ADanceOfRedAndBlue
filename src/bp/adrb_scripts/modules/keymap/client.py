# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


import time

import mod.client.extraClientApi as client_api
from mod.common.minecraftEnum import InputMode, KeyBoardType, OptionId

from ...common.constant import ClientEvent, ClientModule, Data
from ...nuoyanlib import client as nyl
from ...nuoyanlib.client import LvComp, PlrComp
from .._base.client import BaseClient
from .config import DEFAULT_HIT_BINDINGS, HIT_BINDING_KEYS, MAP_JUMP_KEYS, MOUSE_KEYS, TOUCH_INPUT, UI_KEYS


arcade_event = nyl.event(sys_name=ClientModule.Arcade.value[0])


class KeymapClient(BaseClient):
    """
    管理本机输入，按物理键配对按下和松开，向当前街机广播动作。
    """
    def __init__(self, namespace, system_name):
        super(KeymapClient, self).__init__(namespace, system_name)
        platform = client_api.GetPlatform()
        self.is_windows = platform == 0
        self.is_mobile = platform in (1, 2)
        self.clock = time.clock if self.is_windows else time.time
        self.active = ""
        self.ready = False
        self.retry = False
        self.controls = ()
        self.held = {}
        self.debug_down = False
        self.bindings = {}
        self.hit_targets = {}

    def get_hit_bindings(self):
        """
        返回左右手和普通击打用键的独立副本，键码使用 KeyBoardType。
        """
        if not self.bindings:
            bindings = nyl.read_setting(Data.HIT_BINDINGS_STORE, DEFAULT_HIT_BINDINGS, True)
            self._apply_hit_bindings(bindings)
        return dict((group, list(keys)) for group, keys in self.bindings.items())

    def set_hit_bindings(self, bindings):
        """
        保存完整的 left、right、plain 三组击打键。返回本机写入结果，成功后对新按下的键生效。
        """
        if set(bindings) != set(DEFAULT_HIT_BINDINGS):
            raise ValueError("expected left, right and plain hit bindings")
        groups = dict((group, list(keys)) for group, keys in bindings.items())
        keys = [key for group in groups.values() for key in group]
        if len(keys) != len(set(keys)):
            raise ValueError("duplicate hit key")
        if any(type(key) not in (int, long) or key not in HIT_BINDING_KEYS for key in keys):
            raise ValueError("unsupported hit key code")
        if not nyl.save_setting(Data.HIT_BINDINGS_STORE, groups, True):
            return False
        self._apply_hit_bindings(groups)
        return True

    def _apply_hit_bindings(self, bindings):
        """
        按白名单应用击打键，触屏始终可击打。
        """
        self.bindings = {
            group: [key for key in keys if key in HIT_BINDING_KEYS]
            for group, keys in bindings.items()
        }
        self.hit_targets = {TOUCH_INPUT: ()}
        for group, targets in (("left", ("Action1",)), ("right", ("Action2",)), ("plain", ())):
            self.hit_targets.update((key, targets) for key in self.bindings[group])

    @arcade_event
    def AdrbKeymapContext(self, args):
        """
        退出即清空在途输入，镜头归还后再恢复进入前的原版操作权限。
        """
        if self.active != args.id:
            self.held.clear()
            self.active = args.id
            if self.active and not self.bindings:
                self.get_hit_bindings()
        self.ready = args.ready
        self.retry = args.retry
        if args.lock_controls and not self.controls:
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
            for set_allowed, _ in self.controls:
                set_allowed(False)
        elif not args.lock_controls and self.controls:
            self._restore_controls()

    def _restore_controls(self):
        """
        恢复捕获前的操作权限。
        """
        for set_allowed, allowed in self.controls:
            set_allowed(allowed)
        self.controls = ()

    def _press(self, key, source):
        """
        一次物理按下可以同时用于菜单和打拍，订阅方按所处页面消费。
        """
        if not self.active or key in self.held:
            return
        now = self.clock()
        command = UI_KEYS.get(key) if self.is_windows else None
        if not command and self.is_windows and key in MAP_JUMP_KEYS:
            command = "jump"
        if source == "touch":
            command = "press"
        elif key == KeyBoardType.KEY_SPACE:
            command = "confirm"
        elif not self.is_mobile and key == KeyBoardType.KEY_ESCAPE:
            command = "back"
        hit = key in self.hit_targets and command != "back"
        if not command:
            if hit:
                command = "hit"
            elif self.ready:
                command = "start"
            elif self.retry:
                command = "retry"
            else:
                return
        targets = self.hit_targets.get(key, ())
        if key == KeyBoardType.KEY_SPACE:
            targets += ("Confirm",)
        data = {
            'id': self.active, 'key': key, 'source': source, 'command': command,
            'hit': hit, 'targets': targets, 'pressed': True, 'now': now,
        }
        self.held[key] = data
        self.BroadcastEvent(ClientEvent.AdrbKeymapInput, dict(data))

    def _release(self, key):
        """
        沿用按下时的映射，合并重复的松开回调。
        """
        data = self.held.pop(key, None)
        if data:
            data.update(pressed=False, now=self.clock())
            self.BroadcastEvent(ClientEvent.AdrbKeymapInput, data)

    def _touch_mode(self):
        """
        识别移动设备的触屏输入模式。
        """
        return not self.is_windows and PlrComp.PlayerView.GetToggleOption(OptionId.INPUT_MODE) == InputMode.Touch

    def _mouse_press(self, args, key):
        """
        取消原版攻击或放置，触屏产生的鼠标回调共用触点标识。
        """
        if self.active:
            args.cancel = True
            if self._touch_mode():
                self._press(TOUCH_INPUT, "touch")
            else:
                self._press(key, "mouse")

    def LeftClickBeforeClientEvent(self, args):
        self._mouse_press(args, KeyBoardType.KEY_MOUSE_LEFT)

    def RightClickBeforeClientEvent(self, args):
        self._mouse_press(args, KeyBoardType.KEY_MOUSE_RIGHT)

    def LeftClickReleaseClientEvent(self, args):
        self._release(KeyBoardType.KEY_MOUSE_LEFT)

    def RightClickReleaseClientEvent(self, args):
        self._release(KeyBoardType.KEY_MOUSE_RIGHT)

    def GetEntityByCoordEvent(self, args):
        if self.active and self._touch_mode():
            self._press(TOUCH_INPUT, "touch")

    @nyl.event("GetEntityByCoordReleaseClientEvent")
    @nyl.event("TapOrHoldReleaseClientEvent")
    def _touch_release(self, args):
        self._release(TOUCH_INPUT)

    @nyl.event("TapBeforeClientEvent")
    @nyl.event("HoldBeforeClientEvent")
    def _cancel_game_touch(self, args):
        if self.active:
            args.cancel = True

    def OnKeyPressInGame(self, args):
        key = int(args.key)
        if key in MOUSE_KEYS:
            return
        pressed = int(args.isDown)
        if key == KeyBoardType.KEY_F10:
            if not pressed:
                self.debug_down = False
            elif self.debug_down:
                return
            elif not self.retry and key not in self.held:
                self.debug_down = True
                LvComp.Game.AddTimer(0.0, self._reload_shaders)
                return
        if pressed:
            self._press(key, "mouse" if key == KeyBoardType.KEY_MOUSE_Middle else "keyboard")
        else:
            self._release(key)

    def _reload_shaders(self):
        """
        执行开发快捷键，仅在街机内广播重载结果。
        """
        vertex_updated = client_api.ReloadOneShader("glsl/adrb_screen.vertex")
        fragment_updated = client_api.ReloadOneShader("glsl/adrb_screen.fragment")
        updated = vertex_updated and fragment_updated
        if self.active:
            self.BroadcastEvent(ClientEvent.AdrbShadersReloaded, {'updated': updated})

    def Destroy(self):
        self._restore_controls()
        super(KeymapClient, self).Destroy()
