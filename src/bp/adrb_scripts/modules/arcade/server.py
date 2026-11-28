# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


import math
import time

from mod.common.minecraftEnum import Facing

from ...common.constant import BlockId, Data, ItemId, ScreenMode, ServerEvent
from ...nuoyanlib import server as nyl
from ...nuoyanlib.server import CF, LvComp
from .._base.server import BaseServer
from .menu import (
    CALIBRATION_TILE, DIRECTIONS, EXIT_TILE, INTRO_DURATION, MAP_TILES, MENU_SPAWN, TITLE_HEADING,
    WORLD_TILES,
    adjacent_tile, landing_direction,
)
from ...common.worlds import WORLD_CHARTS, WORLD_IDS
from .config import CLIENT_SYSTEM, SONG_PAGE_SIZE
from .layout import facing_player, screen_blocks
from .screen_state import RUN_SYNC_FIELDS, initial_run, reset_run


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
        saved = LvComp.ExtraData.GetExtraData(Data.SCREEN_STORE)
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
            'sync_at': 0.0,
            'audio_run': -1,
        }
        screen.update(initial_run())
        self.screens[screen_id] = screen
        for block in screen_blocks(anchor, orientation):
            self.parts[(dimension, block)] = screen_id
        return screen

    def _save_screens(self):
        """
        保存屏幕的尺寸定位信息。
        """
        LvComp.ExtraData.SetExtraData(Data.SCREEN_STORE, [
            (screen['dimension'], screen['anchor'], screen['orientation'])
            for screen in self.screens.values()
        ])

    def _publish(
        self, screen, player_id="", run_sync=False, judgment=(), clock_sync=False, audio_start=False,
    ):
        """
        同步屏幕状态和当前乐曲时间。
        """
        data = dict(screen)
        sync_at = data.pop('sync_at')
        data.pop('audio_run')
        menu_at = data.pop('menu_at')
        now = time.time()
        data['menu_elapsed'] = now - menu_at if menu_at else 0.0
        data['mode'] = int(screen['mode'])
        data['grade'] = int(screen['grade'])
        if judgment:
            data['judgment'] = judgment
        message = {'kind': "run_state" if run_sync else "state", 'screen': data}
        if clock_sync:
            message['clock_sync'] = True
        if player_id:
            # 加入或重新同步屏幕时不重播之前的错误按键。
            data['wrong_input'] = ()
            if screen['mode'] == ScreenMode.PLAY:
                data['elapsed'] += now - sync_at
            self.NotifyToClient(player_id, ServerEvent.AdrbScreenUpdate, message)
        else:
            if audio_start:
                message['audio_start'] = True
            self.BroadcastToAllClient(ServerEvent.AdrbScreenUpdate, message)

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
                self.NotifyToClient(player_id, ServerEvent.AdrbScreenUpdate, {'kind': "space"})
                return False

        for index, pos in enumerate(parts):
            name = BlockId.ADRB_SCREEN_ANCHOR.value if index == 0 else BlockId.ADRB_SCREEN_PART
            if not LvComp.BlockInfo.SetBlockNew(pos, {'name': name, 'aux': 0}, dimensionId=dimension):
                # 引擎拒绝后续放置时撤销本次已经写入的格子。
                for placed in parts[:index]:
                    LvComp.BlockInfo.SetBlockNew(placed, AIR, dimensionId=dimension)
                return False

        screen = self._register(dimension, anchor, orientation)
        self._save_screens()
        self._publish(screen)
        return True

    def _enter(self, player, screen, face):
        """
        为一块空闲屏幕授予单人操作权。
        """
        if face != FRONT_FACES[screen['orientation']] or player in self.player_screens:
            return False
        if screen['player']:
            self.NotifyToClient(player, ServerEvent.AdrbScreenUpdate, {'kind': "busy"})
            return False

        # 旧存档补建的附属方块实体没有有效 ID，客户端不会绘制判定文字。
        block_info = LvComp.BlockInfo
        dimension = screen['dimension']
        for pos in screen_blocks(screen['anchor'], screen['orientation'])[1:]:
            block = block_info.GetBlockNew(pos, dimension)
            if not block or block['name'] != BlockId.ADRB_SCREEN_PART:
                continue
            entity = block_info.GetBlockEntityData(dimension, pos)
            if entity and entity['_uniqueId']['__value__'] == -1:
                if block_info.SetBlockNew(pos, AIR, dimensionId=dimension):
                    block_info.SetBlockNew(pos, block, dimensionId=dimension)

        screen['player'] = player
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
        reset_run(screen)

    # region Engine Events ==================================================

    def ServerItemUseOnEvent(self, args):
        """
        屏蔽对屏幕的物品使用，在点击其他方块的顶面时允许放出屏幕。
        """
        if args.blockName in (BlockId.ADRB_SCREEN_ANCHOR, BlockId.ADRB_SCREEN_PART):
            args.ret = True
            return
        item = args.itemDict
        if not item or item['newItemName'] != ItemId.ADRB_SCREEN_PLACER:
            return
        if args.entityId in self.player_screens or args.face != Facing.Up:
            return
        args.ret = True
        dimension = CF(args.entityId).Dimension.GetEntityDimensionId()
        self._place(args.entityId, dimension, (args.x, args.y, args.z))

    def ServerBlockUseEvent(self, args):
        """
        从屏幕正面进入选曲界面。
        """
        key = (args.dimensionId, (args.x, args.y, args.z))
        if key not in self.parts:
            return
        args.cancel = True
        screen = self.screens[self.parts[key]]
        self._enter(args.playerId, screen, args.face)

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
                if block and block['name'] in (BlockId.ADRB_SCREEN_ANCHOR, BlockId.ADRB_SCREEN_PART):
                    LvComp.BlockInfo.SetBlockNew(pos, AIR, dimensionId=args.dimensionId)
        self._save_screens()
        self.BroadcastToAllClient(ServerEvent.AdrbScreenUpdate, {'kind': "removed", 'id': screen['id']})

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
        处理菜单与占用操作，转发客户端生成的对局快照。
        """
        if args.action == "enter":
            self._enter_from_item_use(args)
            return
        player = args['__id__']
        if args.action == "sync":
            for screen in self.screens.values():
                self._publish(screen, player)
            return
        if player not in self.player_screens:
            return
        screen = self.screens[self.player_screens[player]]
        if args.screen != screen['id']:
            return
        mode = screen['mode']
        if args.action == "exit" and mode != ScreenMode.PLAY:
            self._release(screen)
        elif (args.action == "reveal" and mode == ScreenMode.IDLE) or (
            args.action == "map"
            and mode in (ScreenMode.SONGS, ScreenMode.CLEAR, ScreenMode.FAIL, ScreenMode.CALIBRATION)
        ):
            if mode == ScreenMode.IDLE:
                heading = args.heading
                if type(heading) not in (int, float) or not TITLE_HEADING - 2.0 * math.pi <= heading <= TITLE_HEADING:
                    return
                direction = landing_direction(heading)
                tile = adjacent_tile(MENU_SPAWN, direction)
                if tile not in MAP_TILES:
                    return
                if tile == EXIT_TILE:
                    self._release(screen)
                    self._publish(screen)
                    return
                screen['menu'] = tile + (direction, 1)
            else:
                menu = screen['menu']
                direction = (menu[2] + 2) % len(DIRECTIONS)
                screen['menu'] = adjacent_tile(menu, direction) + (direction, menu[3] + 1)
            screen['menu_intro'] = mode == ScreenMode.IDLE
            screen['mode'] = ScreenMode.SELECT
            screen['chart'] = ""
            screen['menu_at'] = time.time()
            world = args.resume_world
            screen['resume_world'] = WORLD_IDS.index(world) + 1 if world in WORLD_IDS else 0
        elif args.action == "move" and mode == ScreenMode.SELECT:
            if not self._move_on_map(screen, args):
                return
        elif args.action == "song_page" and mode == ScreenMode.SONGS:
            page = args.page
            songs = WORLD_CHARTS[screen['world']]
            if type(page) is not int or not 0 <= page * SONG_PAGE_SIZE < len(songs):
                return
            screen['song_page'] = page
        elif args.action == "run_state":
            state = {key: args.state[key] for key in RUN_SYNC_FIELDS}
            if state['run'] < screen['run'] or state['world'] not in WORLD_CHARTS:
                return
            # 只允许转发注册过的谱面模块路径，不读取谱面或核对判定内容。
            if state['chart'] and not any(path == state['chart'] for _, path in WORLD_CHARTS[state['world']]):
                return
            # 重复开播消息也带着旧进度，整条忽略。
            audio_start = args.audio_start
            if audio_start and (
                state['mode'] != ScreenMode.PLAY or not state['chart'] or state['run'] <= screen['audio_run']
            ):
                return
            now = time.time()
            if state['menu'] != screen['menu']:
                screen['menu_at'] = now
            if audio_start:
                screen['audio_run'] = state['run']
            screen.update(state)
            screen['sync_at'] = now
            self._publish(
                screen, run_sync=True, judgment=args.judgment,
                clock_sync=args.clock_sync, audio_start=audio_start,
            )
            return
        elif args.action == "camera_input" and mode == ScreenMode.PLAY and args.run == screen['run']:
            self.BroadcastToAllClient(ServerEvent.AdrbScreenUpdate, {
                'kind': "camera_input", 'id': screen['id'], 'run': screen['run'],
                'elapsed': args.elapsed, 'edge': args.edge, 'targets': args.targets,
            })
            return
        else:
            return
        self._publish(screen)

    def _move_on_map(self, screen, args):
        """
        只允许落到相邻可走的地砖，并打开对应的入口。
        """
        menu = screen['menu']
        direction = args.direction
        if args.turn != menu[3] or type(direction) is not int or not 0 <= direction < len(DIRECTIONS):
            return False
        tile = adjacent_tile(menu, direction)
        if tile not in MAP_TILES:
            return False

        now = time.time()
        if screen['menu_intro'] and now - screen['menu_at'] < INTRO_DURATION:
            return False
        screen['menu'] = tile + (direction, menu[3] + 1)
        screen['menu_at'] = now
        screen['menu_intro'] = False
        if tile == EXIT_TILE:
            self._release(screen)
        elif tile == CALIBRATION_TILE:
            screen['mode'] = ScreenMode.CALIBRATION
        elif tile in WORLD_TILES:
            screen['world'] = WORLD_TILES[tile]
            screen['mode'] = ScreenMode.SONGS
            screen['song_page'] = 0
            screen['song_error'] = False
        return True

    def _enter_from_item_use(self, args):
        player = args['__id__']
        block = args.get('block')
        if not isinstance(block, (tuple, list)) or len(block) != 3 or any(type(coord) is not int for coord in block):
            return
        comp = CF(player)
        screen_id = self.parts.get((comp.Dimension.GetEntityDimensionId(), tuple(block)))
        if screen_id is None:
            return
        pos = comp.Pos.GetPos()
        reach = comp.Player.GetPlayerInteracteRange()
        if sum(max(lo - p, p - lo - 1, 0) ** 2 for p, lo in zip(pos, block)) <= reach ** 2:
            self._enter(player, self.screens[screen_id], args.get('face'))

    # endregion


# endregion
