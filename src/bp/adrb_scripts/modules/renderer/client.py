# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


from itertools import chain

import mod.client.extraClientApi as client_api

from ...lib.chart import load_chart
from ...common.constant import BeatGrade, ClientEvent, ClientModule
from ...nuoyanlib import client as nyl
from .._base.client import BaseClient
from .board import BoardChart
from .camera.cues import CameraTrack
from .view import ScreenView


arcade_event = nyl.event(sys_name=ClientModule.Arcade.value[0])
CAMERA_CONDITIONS = {
    BeatGrade.PERFECT_MINUS: 0,
    BeatGrade.X_PERFECT: 0,
    BeatGrade.PERFECT_PLUS: 0,
    BeatGrade.EARLY_PERFECT: 1,
    BeatGrade.LATE_PERFECT: 2,
    BeatGrade.VERY_EARLY: 3,
    BeatGrade.VERY_LATE: 4,
    BeatGrade.TOO_EARLY: 5,
    BeatGrade.TOO_LATE: 6,
    BeatGrade.MISS: 7,
    BeatGrade.OVERLOAD: 7,
}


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
            chart = load_chart(path, client_api.ImportModule)
            board = BoardChart(chart)
            self.charts[path] = (board, CameraTrack(chart, board.tiles) if chart.has_camera else None)
        board, camera = self.charts[path] if path else (None, None)
        if screen_id in self.screens:
            self.screens[screen_id].apply(state, board, args, args.now, camera)
        else:
            self.screens[screen_id] = ScreenView(state, args, board, args.now, camera)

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
    def AdrbCameraInput(self, args):
        """
        在该局的歌曲时钟上触发输入标签，返回是否取消打拍。
        """
        view = self.screens.get(args.id)
        if view and view.state['run'] == args.run and view.camera_track:
            args.matched, args.ignore = view.camera.input(args.edge, args.targets, args.elapsed + view.origin)

    @arcade_event
    def AdrbCameraJudgment(self, args):
        """
        将真实落砖时刻和判定标签交给该屏幕的镜头。
        """
        view = self.screens.get(args.id)
        if view and view.state['run'] == args.run and view.camera_track:
            previous, step, grade, elapsed = args.result
            view.camera.judgment(previous, step, CAMERA_CONDITIONS.get(grade, -1), elapsed + view.origin)

    @arcade_event
    def AdrbRenderFrame(self, args):
        """
        先提交游玩者的画面，再刷新旁观屏和可播放场景音频的范围。
        """
        visibility_changed = False
        active_id = args.active
        screens = self.screens.items()
        if active_id in self.screens:
            screens = chain(((active_id, self.screens[active_id]),), (pair for pair in screens if pair[0] != active_id))
        for screen_id, view in screens:
            if view.background.ready(args.pos, args.dimension):
                if screen_id not in self.visible:
                    self.visible.add(screen_id)
                    visibility_changed = True
                active = screen_id == active_id
                frame = view.frame(
                    args.now, active, args.reload_status if active else 0,
                    args.visual_lead if active else 0.0, args.calibration if active else (),
                )
                view.background.draw(frame)
            elif screen_id in self.visible:
                self.visible.remove(screen_id)
                view.hide()
                visibility_changed = True
        if visibility_changed:
            self.BroadcastEvent(ClientEvent.AdrbVisibleScreens, {'ids': tuple(sorted(self.visible))})
