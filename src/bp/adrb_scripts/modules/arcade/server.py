# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-23
#  ⠀
# =================================================


import time

from mod.common.minecraftEnum import Facing

from ...common.constant import ServerEvent
from ...nuoyanlib import server as nyl
from ...nuoyanlib.server import CF, LvComp
from .._base.server import BaseServer
from .chart import BEAT_COUNT, START_LEAD, BeatGrade
from .config import (
    CLIENT_SYSTEM, SCREEN_ANCHOR,
    SCREEN_BLOCKS, SCREEN_ITEM, SCREEN_PART, SCREEN_STORE, ScreenMode,
)
from .layout import facing_player, screen_blocks


client_event = nyl.event(sys_name=CLIENT_SYSTEM)


FRONT_FACES = (Facing.North, Facing.East, Facing.South, Facing.West)
AIR = {'name': "minecraft:air", 'aux': 0}


# region Arcade Server ==================================================


class ArcadeServer(BaseServer):
    """
    管理成组屏幕、玩家占用与共享对局状态。
    """
    def __init__(self, namespace, system_name):
        super(ArcadeServer, self).__init__(namespace, system_name)
        self.screens = {}
        self.parts = {}
        self.player_screens = {}

        # 恢复世界存档中的屏幕。对局从空闲状态重新开始。
        saved = LvComp.ExtraData.GetExtraData(SCREEN_STORE)
        if saved:
            for dimension, anchor, orientation in saved:
                self._register(dimension, tuple(anchor), orientation)

    def _register(self, dimension, anchor, orientation):
        """
        建立屏幕与方块之间的索引。
        """
        screen_id = "{0}:{1}:{2}:{3}".format(dimension, *anchor)
        screen = {
            'id': screen_id,
            'dimension': dimension,
            'anchor': anchor,
            'orientation': int(orientation),
            'player': "",
            'mode': ScreenMode.IDLE,
            'run': 0,
            'step': 0,
            'grade': BeatGrade.NONE,
            'start': 0.0,
        }
        self.screens[screen_id] = screen
        for block in screen_blocks(anchor, orientation):
            self.parts[(dimension, block)] = screen_id
        return screen

    def _save_screens(self):
        """
        保存屏幕的尺寸定位信息。
        """
        LvComp.ExtraData.SetExtraData(SCREEN_STORE, [
            (screen['dimension'], screen['anchor'], screen['orientation'])
            for screen in self.screens.values()
        ])

    def _publish(self, screen, player_id=""):
        """
        同步屏幕状态和当前乐曲时间。
        """
        data = dict(screen)
        del data['start']
        data['mode'] = int(screen['mode'])
        data['grade'] = int(screen['grade'])
        data['elapsed'] = time.time() - screen['start'] if screen['mode'] == ScreenMode.PLAY else 0.0
        message = {'kind': "state", 'screen': data}
        if player_id:
            self.NotifyToClient(player_id, ServerEvent.AdrbScreenUpdate.value, message)
        else:
            self.BroadcastToAllClient(ServerEvent.AdrbScreenUpdate.value, message)

    def _place(self, player_id, dimension, ground):
        """
        检查六格空间并成组放置屏幕。
        """
        anchor = (ground[0], ground[1] + 1, ground[2])
        orientation = facing_player(anchor, CF(player_id).Pos.GetPos())
        parts = screen_blocks(anchor, orientation)

        # 任一格不可用时保留世界原状。
        for pos in parts:
            block = LvComp.BlockInfo.GetBlockNew(pos, dimension)
            if not block or block['name'] != AIR['name']:
                self.NotifyToClient(player_id, ServerEvent.AdrbScreenUpdate.value, {'kind': "space"})
                return False

        for index, pos in enumerate(parts):
            name = SCREEN_ANCHOR if index == 0 else SCREEN_PART
            if not LvComp.BlockInfo.SetBlockNew(pos, {'name': name, 'aux': 0}, dimensionId=dimension):
                # 引擎拒绝后续放置时撤销本次已经写入的格子。
                for placed in parts[:index]:
                    LvComp.BlockInfo.SetBlockNew(placed, AIR, dimensionId=dimension)
                return False

        screen = self._register(dimension, anchor, orientation)
        self._save_screens()
        self._publish(screen)
        return True

    def _enter(self, player, screen):
        """
        为一块空闲屏幕授予单人操作权。
        """
        if player in self.player_screens:
            return False
        if screen['player']:
            self.NotifyToClient(player, ServerEvent.AdrbScreenUpdate.value, {'kind': "busy"})
            return False
        screen['player'] = player
        screen['mode'] = ScreenMode.SELECT
        self.player_screens[player] = screen['id']
        self._publish(screen)
        return True

    def _release(self, screen):
        """
        结束当前会话并释放操作权。
        """
        player_id = screen['player']
        if player_id:
            del self.player_screens[player_id]
        screen['player'] = ""
        screen['mode'] = ScreenMode.IDLE
        screen['step'] = 0
        screen['grade'] = BeatGrade.NONE

    # region Engine Events ==================================================

    @nyl.event
    def ServerItemUseOnEvent(self, args):
        """
        在点击地面的顶面时放出屏幕。
        """
        item = args.itemDict
        if not item or item['newItemName'] != SCREEN_ITEM:
            return
        if args.entityId in self.player_screens or args.face != Facing.Up:
            return
        args.ret = True
        dimension = CF(args.entityId).Dimension.GetEntityDimensionId()
        self._place(args.entityId, dimension, (args.x, args.y, args.z))

    @nyl.event
    def ServerBlockUseEvent(self, args):
        """
        从屏幕正面进入选曲界面。
        """
        key = (args.dimensionId, (args.x, args.y, args.z))
        if key not in self.parts:
            return
        args.cancel = True
        screen = self.screens[self.parts[key]]
        if args.face == FRONT_FACES[screen['orientation']]:
            self._enter(args.playerId, screen)

    @nyl.event
    def DestroyBlockEvent(self, args):
        """
        玩家挖掉一格时拆除整组并广播中断。
        """
        broken = (args.x, args.y, args.z)
        key = (args.dimensionId, broken)
        if key not in self.parts:
            return
        screen = self.screens.pop(self.parts[key])
        self._release(screen)
        for pos in screen_blocks(screen['anchor'], screen['orientation']):
            del self.parts[(args.dimensionId, pos)]
            if pos != broken:
                block = LvComp.BlockInfo.GetBlockNew(pos, args.dimensionId)
                if block and block['name'] in SCREEN_BLOCKS:
                    LvComp.BlockInfo.SetBlockNew(pos, AIR, dimensionId=args.dimensionId)
        self._save_screens()
        self.BroadcastToAllClient(ServerEvent.AdrbScreenUpdate.value, {'kind': "removed", 'id': screen['id']})

    @nyl.event
    def DelServerPlayerEvent(self, args):
        """
        玩家掉线时结束其屏幕的对局。
        """
        if args.id in self.player_screens:
            screen = self.screens[self.player_screens[args.id]]
            self._release(screen)
            self._publish(screen)

    # endregion

    # region Custom Events ==================================================

    @client_event
    def AdrbArcadeAction(self, args):
        """
        处理画面同步、选曲、退出与打拍结果。
        """
        player = args.player
        if args.action == "sync":
            for screen in self.screens.values():
                self._publish(screen, player)
            return
        if player not in self.player_screens:
            return
        screen = self.screens[self.player_screens[player]]
        if args.screen != screen['id']:
            return
        if args.action == "exit":
            self._release(screen)
        elif args.action == "start" and screen['mode'] in (ScreenMode.SELECT, ScreenMode.CLEAR, ScreenMode.FAIL):
            screen['mode'] = ScreenMode.PLAY
            screen['run'] += 1
            screen['start'] = time.time() + START_LEAD
            screen['step'] = 0
            screen['grade'] = BeatGrade.NONE
        elif args.action == "judge" and screen['mode'] == ScreenMode.PLAY and args.run == screen['run']:
            if args.grade == BeatGrade.HIT and args.step == screen['step'] + 1:
                screen['step'] = args.step
                screen['grade'] = BeatGrade.HIT
                if args.step == BEAT_COUNT:
                    screen['mode'] = ScreenMode.CLEAR
            elif args.grade in (BeatGrade.EARLY, BeatGrade.LATE, BeatGrade.MISS) and args.step == screen['step']:
                screen['grade'] = args.grade
                screen['mode'] = ScreenMode.FAIL
            else:
                return
        else:
            return
        self._publish(screen)

    # endregion


# endregion
