# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


import math
import time

import mod.server.extraServerApi as server_api

from mod.common.minecraftEnum import Facing

from ...common.constant import BlockId, Data, ItemId, ScreenMode, ServerEvent
from ...nuoyanlib import server as nyl
from ...nuoyanlib.server import CF, LvComp
from .._base.server import BaseServer
from .menu import (
    CALIBRATION_TILE, CONTINUE_TILE, DIRECTIONS, EXIT_TILE, INTRO_DURATION, MAP_TILES, MENU_SPAWN, TITLE_HEADING,
    WORLD_TILES,
    adjacent_tile, landing_direction,
)
from ...lib.chart import START_LEAD, load_chart
from ...common.worlds import WORLD_CHARTS, WORLD_IDS
from .config import CLIENT_SYSTEM, SONG_PAGE_SIZE
from .layout import facing_player, screen_blocks
from .session import accept_judgment, initial_run, reset_run, start_run, start_saved_run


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

    def _publish(self, screen, player_id="", camera_judgment=()):
        """
        同步屏幕状态和当前乐曲时间。
        """
        data = dict(screen)
        del data['start']
        del data['scores']
        menu_at = data.pop('menu_at')
        now = time.time()
        data['menu_elapsed'] = now - menu_at if menu_at else 0.0
        finished_at = data.pop('finished_at')
        data['mode'] = int(screen['mode'])
        data['grade'] = int(screen['grade'])
        if camera_judgment:
            data['camera_judgment'] = camera_judgment
        data['elapsed'] = now - screen['start'] if screen['mode'] == ScreenMode.PLAY else finished_at
        message = {'kind': "state", 'screen': data}
        if player_id:
            # 加入或重新同步屏幕时不重播之前的错误按键。
            data['wrong_input'] = ()
            self.NotifyToClient(player_id, ServerEvent.AdrbScreenUpdate, message)
        else:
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
        处理画面同步、选曲、退出与打拍结果。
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
        elif args.action == "song" and mode == ScreenMode.SONGS:
            songs = WORLD_CHARTS[screen['world']]
            index = args.index
            if (
                type(index) is not int or not 0 <= index < len(songs)
                or index // SONG_PAGE_SIZE != screen['song_page']
            ):
                return
            self._start_song(screen, songs[index][1], time.time())
        elif args.action == "start" and mode in (ScreenMode.CLEAR, ScreenMode.FAIL):
            chart = load_chart(screen['chart'], server_api.ImportModule)
            start_run(screen, chart, from_beginning=mode == ScreenMode.CLEAR, now=time.time())
        elif args.action == "restart" and screen['mode'] == ScreenMode.FAIL:
            chart = load_chart(screen['chart'], server_api.ImportModule)
            start_run(screen, chart, from_beginning=True, now=time.time())
        elif args.action == "audio_failed" and mode == ScreenMode.PLAY and args.run == screen['run']:
            screen['mode'] = ScreenMode.FAIL
            screen['finished_at'] = max(0.0, time.time() - screen['start'])
        elif args.action == "camera_input" and mode == ScreenMode.PLAY and args.run == screen['run']:
            if (
                args.edge in ("Down", "Up") and isinstance(args.elapsed, (int, float))
                and -START_LEAD <= args.elapsed <= time.time() - screen['start'] + START_LEAD
                and isinstance(args.targets, (tuple, list)) and len(args.targets) <= 2
                and all(target in ("Action1", "Action2", "Confirm", "Up", "Down", "Left", "Right") for target in args.targets)
            ):
                self.BroadcastToAllClient(ServerEvent.AdrbScreenUpdate, {
                    'kind': "camera_input", 'id': screen['id'], 'run': screen['run'],
                    'elapsed': args.elapsed, 'edge': args.edge, 'targets': args.targets,
                })
            return
        elif args.action == "judge" and screen['mode'] == ScreenMode.PLAY and args.run == screen['run']:
            chart = load_chart(screen['chart'], server_api.ImportModule)
            previous = screen['step']
            if not accept_judgment(
                screen, chart, args.step, args.grade, args.elapsed, args.pressed, args.feedback_grade, time.time(),
            ):
                return
            camera_judgment = ()
            if chart.has_camera and isinstance(args.elapsed, (int, float)):
                elapsed = min(time.time() - screen['start'], max(-START_LEAD, args.elapsed))
                camera_judgment = (previous, screen['step'], args.grade, elapsed)
            self._publish(screen, camera_judgment=camera_judgment)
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
        elif tile == CONTINUE_TILE and screen['resume_world']:
            world_id = WORLD_IDS[screen['resume_world'] - 1]
            path = args.get('chart')
            if any(song_path == path for _, song_path in WORLD_CHARTS[world_id]):
                screen['world'] = world_id
                screen['song_page'] = 0
                self._start_song(screen, path, now, args.get('checkpoint', -1), args.get('score', 0))
        return True

    def _start_song(self, screen, path, now, checkpoint=-1, score=0):
        """
        按所选世界的已配置模块开局，谱面有误时允许退回列表重选。
        """
        try:
            chart = load_chart(path, server_api.ImportModule)
        except (ImportError, SyntaxError, ValueError) as error:
            print("[ADRB] {0}".format(error))
            screen['mode'] = ScreenMode.SONGS
            screen['song_error'] = True
            return

        screen['song_error'] = False
        start_saved_run(screen, chart, checkpoint, score, now)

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
