# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-02
#  ⠀
# =================================================


from ..common.constant import ClientEvent


class InputArgs(dict):
    __getattr__ = dict.__getitem__
    __setattr__ = dict.__setitem__


def make_keymap_probe(active, clock, listener):
    """
    游戏内自检使用正式输入处理方法，但不注册第二个系统或修改玩家配置。
    """
    from ..modules.keymap.client import KeymapClient
    from ..modules.keymap.config import DEFAULT_HIT_BINDINGS

    keymap = object.__new__(KeymapClient)
    keymap.active, keymap.clock = active, clock
    keymap.ready = False
    keymap.retry = keymap.debug_down = keymap.is_mobile = False
    keymap.is_windows = True
    keymap.held = {}
    keymap.controls = ()
    keymap._apply_hit_bindings(DEFAULT_HIT_BINDINGS)
    def broadcast(event, data):
        assert event == ClientEvent.AdrbKeymapInput
        listener(InputArgs(data))
    keymap.BroadcastEvent = broadcast
    return keymap


def run_keymap_cases():
    """
    游戏内自检：验证会话隔离、三种输入去重、改绑后的长按配对与触屏拦截。
    """
    from mod.common.minecraftEnum import KeyBoardType as K
    from ..modules.keymap.config import TOUCH_INPUT

    events = []
    keymap = make_keymap_probe("", lambda: 1.0, events.append)
    args = InputArgs(key=K.KEY_W, isDown="1", cancel=False)
    keymap.OnKeyPressInGame(args)
    keymap.LeftClickBeforeClientEvent(args)
    keymap._cancel_game_touch(args)
    assert not events and not args.cancel

    keymap.AdrbKeymapContext(InputArgs(id="local", ready=False, retry=False, lock_controls=False))
    keymap.OnKeyPressInGame(args)
    keymap.OnKeyPressInGame(args)
    assert len(events) == 1 and events[0].command == "up" and events[0].hit
    assert events[0].targets == ("Action1",)
    keymap._apply_hit_bindings({'left': (), 'right': (K.KEY_1,), 'plain': ()})
    args.isDown = "0"
    keymap.OnKeyPressInGame(args)
    assert len(events) == 2 and not events[-1].pressed and events[-1].targets == ("Action1",)
    args.isDown = "1"
    keymap.OnKeyPressInGame(args)
    assert events[-1].command == "up" and not events[-1].hit
    args.key = K.KEY_1
    keymap.OnKeyPressInGame(args)
    assert events[-1].hit and events[-1].targets == ("Action2",)

    keymap.LeftClickBeforeClientEvent(args)
    assert args.cancel and events[-1].command == "confirm" and not events[-1].hit
    args.key = K.KEY_MOUSE_LEFT
    keymap.OnKeyPressInGame(args)
    keymap.LeftClickReleaseClientEvent(args)
    assert [e.pressed for e in events if e.source == "mouse"] == [True, False]

    keymap.is_windows, keymap.is_mobile = False, True
    keymap._touch_mode = lambda: True
    keymap.GetEntityByCoordEvent(args)
    keymap.RightClickBeforeClientEvent(args)
    keymap._touch_release(args)
    keymap._touch_release(args)
    assert [(e.key, e.pressed) for e in events if e.source == "touch"] == [
        (TOUCH_INPUT, True), (TOUCH_INPUT, False),
    ]
    args.cancel = False
    keymap._cancel_game_touch(args)
    assert args.cancel
    keymap.AdrbKeymapContext(InputArgs(id="", ready=False, retry=False, lock_controls=False))
    size = len(events)
    keymap._release(K.KEY_1)
    assert not keymap.held and len(events) == size
    return {'ok': True, 'events': size}


def run_hit_binding_store_case():
    """
    MCDK 自检：写入实际本机配置，重新读取并恢复测试前的配置。
    """
    from mod.common.minecraftEnum import KeyBoardType as K
    from ..common.constant import Data
    from ..nuoyanlib.client import LvComp
    from ..modules.keymap.config import DEFAULT_HIT_BINDINGS

    store = LvComp.ConfigClient
    previous = store.GetConfigData(Data.HIT_BINDINGS_STORE, True)
    keymap = make_keymap_probe("settings", lambda: 0.0, lambda args: None)
    bindings = {'left': [K.KEY_1], 'right': [K.KEY_2], 'plain': [K.KEY_MOUSE_LEFT]}
    try:
        assert keymap.set_hit_bindings(bindings)
        bindings['left'].append(K.KEY_3)
        readback = make_keymap_probe("readback", lambda: 0.0, lambda args: None)
        readback.bindings = {}
        actual = readback.get_hit_bindings()
        assert actual == {'left': [K.KEY_1], 'right': [K.KEY_2], 'plain': [K.KEY_MOUSE_LEFT]}
        actual['right'].append(K.KEY_3)
        assert readback.get_hit_bindings()['right'] == [K.KEY_2]
        assert keymap.set_hit_bindings(DEFAULT_HIT_BINDINGS)
    finally:
        assert store.SetConfigData(Data.HIT_BINDINGS_STORE, previous or {}, True)
    return {'ok': True, 'groups': 3}


def run_bound_play_input_case():
    """
    MCDK 自检：未绑定的键在准备页开局，后续击打保留采集时刻、物理键和谱面标签。
    """
    from mod.common.minecraftEnum import KeyBoardType as K
    from ..common.constant import ScreenMode
    from ..modules.arcade.client import ArcadeClient

    arcade = object.__new__(ArcadeClient)
    arcade.active = "play_test"
    arcade.is_windows, arcade.is_mobile, arcade.menu_open = True, False, False
    arcade.start_key = None
    arcade.inputs = []
    arcade.local_run = InputArgs(auto_play=False)
    view = InputArgs(state={'mode': ScreenMode.READY, 'menu_intro': False, 'interrupted': False},
                     audio_submitted=False)
    arcade.screens = {arcade.active: view}
    arcade._start_play = lambda screen, now: screen.state.update(mode=ScreenMode.PLAY)
    clock = iter([2.0, 2.1, 2.2, 2.3, 2.4, 2.5])
    keymap = make_keymap_probe(arcade.active, lambda: next(clock), arcade.AdrbKeymapInput)
    keymap._apply_hit_bindings({'left': (K.KEY_1,), 'right': (K.KEY_2,), 'plain': ()})
    arcade.player_hidden = False
    arcade.input_context = ("", None, False)
    arcade.BroadcastEvent = lambda event, data: keymap.AdrbKeymapContext(InputArgs(data))
    arcade._sync_keymap()
    assert keymap.ready
    args = InputArgs(key=K.KEY_3, isDown="1")
    keymap.OnKeyPressInGame(args)
    assert view.state['mode'] == ScreenMode.PLAY and arcade.start_key == K.KEY_3
    arcade._sync_keymap()
    assert not keymap.ready
    args.isDown = "0"
    keymap.OnKeyPressInGame(args)
    assert arcade.start_key is None and not arcade.inputs
    for key, down in ((K.KEY_1, 1), (K.KEY_2, 1), (K.KEY_1, 0), (K.KEY_2, 0)):
        args.key, args.isDown = key, down
        keymap.OnKeyPressInGame(args)
    assert arcade.inputs == [
        (2.2, K.KEY_1, True, ("Action1",)), (2.3, K.KEY_2, True, ("Action2",)),
        (2.4, K.KEY_1, False, ("Action1",)), (2.5, K.KEY_2, False, ("Action2",)),
    ]
    return {'ok': True, 'edges': len(arcade.inputs)}
