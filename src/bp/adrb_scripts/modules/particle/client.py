# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
实现粒子界面客户端入口，消费街机状态和渲染投影，生成交互 UI 并将控件操作回传给街机。
"""


import mod.client.extraClientApi as client_api

from ...common.constant import ClientEvent, ClientModule, MOD_NAME, UI_CLS_PATH
from ...lib.chart import load_chart
from ...nuoyanlib import client as nyl
from ...nuoyanlib.client import LvComp
from ...ui.key_hints import page_hints
from .._base.client import BaseClient
from .ui.screens import ScreenUI
from .ui.screens.settings import SettingsMenu


arcade_event = nyl.event(sys_name=ClientModule.Arcade.value[0])
renderer_event = nyl.event(sys_name=ClientModule.Renderer.value[0])


class ParticleClient(BaseClient):
    """
    消费街机状态与渲染器投影，通过事件将 UI 操作交回街机。
    """
    def __init__(self, namespace, system_name):
        super(ParticleClient, self).__init__(namespace, system_name)
        self.screens = {}
        self.local = None
        self.key_hints = None

    @arcade_event
    def AdrbRenderScreen(self, args):
        """
        建立新屏幕的粒子面或应用共享状态。
        """
        screen_id = args.state['id']
        path = args.state['chart']
        chart = load_chart(path, client_api.ImportModule) if path else None
        if screen_id in self.screens:
            self.screens[screen_id].apply(args, chart)
        else:
            self.screens[screen_id] = ScreenUI(LvComp.ParticleSystem, args, chart)

    @arcade_event
    def AdrbRenderScreenRemoved(self, args):
        """
        拆除屏幕时移走其粒子。
        """
        if self.key_hints and self.local and self.local.active == args.id:
            self.key_hints.set_rows(())
        view = self.screens.pop(args.id, None)
        if view:
            view.hide()

    @arcade_event
    def AdrbUIFrame(self, args):
        """
        收集本机输入和校准数据。离开街机时重置本地菜单。
        """
        if self.local and self.local.active != args.active and self.local.active in self.screens:
            self.screens[self.local.active].menu = SettingsMenu()
        self.local = args
        if args.keyboard:
            view = self.screens.get(args.active)
            rows = page_hints(view, args) if view and not args.transitioning else ()
            if rows is None:
                return
            if rows and not self.key_hints:
                client_api.RegisterUI(MOD_NAME, "adrb_key_hints", UI_CLS_PATH + ".key_hints.KeyHints",
                                      "adrb_key_hints.main")
                self.key_hints = client_api.CreateUI(MOD_NAME, "adrb_key_hints", {'isHud': 1})
            if self.key_hints:
                self.key_hints.set_rows(rows)

    @arcade_event
    def AdrbUIInput(self, args):
        """
        分发键盘导航和触屏输入，回传控件操作。
        """
        if args.id in self.screens:
            args.handled, action = self.screens[args.id].press(args)
            if action:
                self._send_action(args.id, action, args.now)

    @renderer_event
    def AdrbSceneFrame(self, args):
        """
        与场景对齐刷新 UI，离开可见范围时回收粒子。
        """
        view = self.screens[args.id]
        if not args.visible:
            view.hide()
            return
        local = self.local if self.local and self.local.active == args.id else None
        # 先画完离场页，使切页操作能保留最后一帧粒子。
        view.draw(args, local)
        if local and not args.get('transition'):
            action = view.advance(args.now)
            if action:
                self._send_action(args.id, action, args.now)

    def _send_action(self, screen_id, action, now):
        """
        通知街机执行控件的语义操作。
        """
        name, value = action
        self.BroadcastEvent(ClientEvent.AdrbUIAction, {'id': screen_id, 'action': name, 'value': value, 'now': now})

    def Destroy(self):
        """
        释放关卡中所有依赖客户端的发射器。
        """
        for screen in self.screens.values():
            screen.hide()
        self.screens.clear()
        if self.key_hints:
            self.key_hints.SetRemove()
        super(ParticleClient, self).Destroy()
