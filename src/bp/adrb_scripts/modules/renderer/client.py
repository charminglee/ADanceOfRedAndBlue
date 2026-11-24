# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


import mod.client.extraClientApi as client_api

from ...lib.chart import load_chart
from ...common.constant import ClientEvent, ClientModule
from ...nuoyanlib import client as nyl
from .._base.client import BaseClient
from .board import BoardChart
from .view import ScreenView


arcade_event = nyl.event(sys_name=ClientModule.Arcade.value[0])


class RendererClient(BaseClient):
    """
    订阅街机事件并刷新附近的屏幕。
    """
    def __init__(self, namespace, system_name):
        super(RendererClient, self).__init__(namespace, system_name)
        self.charts = {}
        self.screens = {}
        self.visible = set()

    @arcade_event
    def AdrbRenderScreen(self, args):
        """
        建立屏幕视图或应用本局同步状态。
        """
        state = args.state
        screen_id = state['id']
        path = state['chart']
        if path and path not in self.charts:
            self.charts[path] = BoardChart(load_chart(path, client_api.ImportModule))
        chart = self.charts[path] if path else None
        if screen_id in self.screens:
            self.screens[screen_id].apply(state, chart, args, args.now)
        else:
            self.screens[screen_id] = ScreenView(state, args, chart, args.now)

    @arcade_event
    def AdrbRenderScreenRemoved(self, args):
        """
        移除拆掉的屏幕视图。
        """
        self.screens.pop(args.id, None)
        self.visible.discard(args.id)

    @arcade_event
    def AdrbLocalJudgment(self, args):
        """
        立即显示本地判定，本局状态仍由服务端同步。
        """
        view = self.screens[args.id]
        if view.state['run'] == args.run:
            view.local = args.result

    @arcade_event
    def AdrbRenderFrame(self, args):
        """
        在输入处理后提交画面，并同步可播放场景音频的屏幕。
        """
        visibility_changed = False
        for screen_id, view in self.screens.items():
            if view.background.ready(args.pos, args.dimension):
                if screen_id not in self.visible:
                    self.visible.add(screen_id)
                    visibility_changed = True
                active = screen_id == args.active
                frame = view.frame(
                    args.now, active, args.reload_status if active else 0,
                    args.offsets if active else (0, 0), args.calibration if active else (),
                )
                view.background.draw(frame)
            elif screen_id in self.visible:
                self.visible.remove(screen_id)
                if view.board:
                    view.board.focus = ()
                    view.board.smoke = ()
                    view.board.departing_smoke = ()
                visibility_changed = True
        if visibility_changed:
            self.BroadcastEvent(ClientEvent.AdrbVisibleScreens, {'ids': tuple(sorted(self.visible))})
