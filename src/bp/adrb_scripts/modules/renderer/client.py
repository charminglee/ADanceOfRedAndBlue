# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
实现屏幕渲染客户端入口，订阅街机共享状态和判定事件，为附近屏幕创建视图并提交每帧 uniform。
"""


from itertools import chain

import mod.client.extraClientApi as client_api

from ...lib.chart import load_chart
from ...common.config import SCREEN_RANGE
from ...common.constant import BeatGrade, BlockId, ClientEvent, ClientModule, FAILED_GRADES, ScreenMode
from ...nuoyanlib import client as nyl
from ...nuoyanlib.client import LvComp
from .._base.client import BaseClient
from ..arcade.calibration import BEAT, PI, TAU
from .board.board import BoardChart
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
    def AdrbCameraInput(self, args):
        """
        在该局的歌曲时钟上触发输入标签，返回是否取消打拍。
        """
        view = self.screens.get(args.id)
        if view and view.state['run'] == args.run and view.camera_track:
            args.matched, args.ignore = view.camera.input(args.edge, args.targets, args.elapsed + view.origin)

    @arcade_event
    def AdrbJudgment(self, args):
        """
        记录该屏幕的新判定，并在歌曲时钟上触发镜头事件。
        """
        view = self.screens.get(args.id)
        if view and view.state['run'] == args.run:
            previous, step, grade, elapsed = args.result
            view.judgment(previous, step, args.now)
            if view.camera_track:
                condition = CAMERA_CONDITIONS.get(grade, -1)
                if grade in FAILED_GRADES and view.state['mode'] != ScreenMode.FAIL:
                    condition = -1
                view.camera.judgment(previous, step, condition, elapsed + view.origin)

    def ready(self, view, player_pos, dimension):
        """
        检查观察距离，并在方块载入时初始化屏幕模型。
        """
        block_info = LvComp.BlockInfo
        in_dimension = view.dimension == dimension
        distance = sum((a - b) ** 2 for a, b in zip(player_pos, view.center))
        if not in_dimension or distance > SCREEN_RANGE ** 2:
            if view.uniforms and in_dimension:
                block_info.SetBlockEntityExtraUniforms(view.anchor, 1, (0.0, 0.0, 0.0, 0.0))
            view.uniforms = ()
            view.model_ready = False
            return False

        block = block_info.GetBlock(view.anchor)
        if not block or block[0] != BlockId.ADRB_SCREEN_ANCHOR:
            view.uniforms = ()
            view.model_ready = False
            return False
        if not view.model_ready:
            view.model_ready = (
                block_info.SetBlockEntityModelPosOffset(view.anchor, (0.5, 0.0, 0.5))
                and block_info.SetBlockEntityModelRotation(view.anchor, -view.yaw, "y")
            )
        return view.model_ready

    @arcade_event
    def AdrbRenderFrame(self, args):
        """
        先提交游玩者的画面，再刷新附近的屏幕。
        """
        active_id = args.active
        screens = self.screens.items()
        if active_id in self.screens:
            screens = chain(((active_id, self.screens[active_id]),), (pair for pair in screens if pair[0] != active_id))
        for screen_id, view in screens:
            if self.ready(view, args.pos, args.dimension):
                self.visible.add(screen_id)
                active = screen_id == active_id
                heading = args.calibration_heading if active else None
                if not active and view.state['mode'] == ScreenMode.CALIBRATION:
                    heading = ((view.menu_at - args.now) * PI / BEAT) % TAU
                view.draw(args.now, args.input_offset if active else 0.0, heading)
                # 玩家镜头只接收本地对局的开局机位、游玩演出和结算尾奏。
                if active and view.camera_track and not view.state['interrupted']:
                    mode = view.state['mode']
                    player_tail = mode == ScreenMode.CLEAR and view.camera.player_tail
                    if mode in (ScreenMode.READY, ScreenMode.PLAY) or player_tail:
                        args.player_camera = view.camera.player_effect
                        args.player_fov_scale = view.camera.player_fov_scale
                        args.player_camera_tail = player_tail
                self.BroadcastEvent(ClientEvent.AdrbSceneFrame, {
                    'id': screen_id, 'now': args.now, 'visible': True,
                    'map_offset': view.map_offset, 'map_reveal': view.map_reveal, 'transition': view.page_phase,
                })
            elif screen_id in self.visible:
                self.visible.remove(screen_id)
                view.hide()
                self.BroadcastEvent(ClientEvent.AdrbSceneFrame, {'id': screen_id, 'now': args.now, 'visible': False})
