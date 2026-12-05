# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
实现街机服务端，管理屏幕分组放置、占用与释放，处理菜单和选曲操作，并向客户端广播共享对局状态。
"""


import math
import time

from mod.common.minecraftEnum import Facing

from ...common.constant import BlockId, Data, ItemId, ScreenMode, ServerEvent, ScreenFacing, ORIENTATIONS
from ...nuoyanlib import server as nyl
from ...nuoyanlib.server import CF, LvComp
from .._base.server import BaseServer
from .menu import (
    CALIBRATION_TILE, DIRECTIONS, EXIT_TILE, INTRO_DURATION, JUMP_TILES, MAP_TILES, MENU_SPAWN, TITLE_HEADING,
    WORLD_TILES, adjacent_tile, landing_direction, menu_jump_duration,
)
from ...common.worlds import WORLD_CHARTS, WORLD_IDS
from .config import CLIENT_SYSTEM, SONG_PAGE_SIZE
from .session import RUN_SYNC_FIELDS, initial_run, reset_run


client_event = nyl.event(sys_name=CLIENT_SYSTEM)


FRONT_FACES = (Facing.North, Facing.East, Facing.South, Facing.West)
AIR = {'name': "minecraft:air", 'aux': 0}


def screen_blocks(anchor, orientation):
    """
    列出屏幕占用的六格，第一格为下排中间的主方块。
    """
    x, y, z = anchor
    nx, nz, _ = ORIENTATIONS[orientation]
    return [
        (x + nz * col, y + row, z - nx * col)
        for row in (0, 1)
        for col in (0, -1, 1)
    ]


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
        data.pop('song_parent')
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
            if screen['mode'] == ScreenMode.PLAY and not screen['interrupted']:
                data['elapsed'] += now - sync_at
            elif screen['mode'] == ScreenMode.CLEAR:
                message['clear_age'] = max(0.0, now - sync_at)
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
        pos = CF(player_id).Pos.GetPos()
        dx = pos[0] - (anchor[0] + 0.5)
        dz = pos[2] - (anchor[2] + 0.5)
        if abs(dx) > abs(dz):
            orientation = ScreenFacing.EAST if dx > 0.0 else ScreenFacing.WEST
        else:
            orientation = ScreenFacing.SOUTH if dz >= 0.0 else ScreenFacing.NORTH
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

    def _release(self, screen, disconnected=False):
        """
        结束当前会话并释放操作权。
        """
        player_id = screen['player']
        if player_id:
            del self.player_screens[player_id]
        screen['player'] = ""
        reset_run(screen)
        if player_id and not disconnected:
            self.NotifyToClient(player_id, ServerEvent.AdrbArcadeExit, {'id': screen['id']})

    # region Engine Events ==================================================

    @nyl.event("ServerItemTryUseEvent")
    @nyl.event("StartDestroyBlockServerEvent")
    @nyl.event("ServerPlayerTryDestroyBlockEvent")
    @nyl.event("PlayerAttackEntityEvent")
    @nyl.event("PlayerInteractServerEvent")
    @nyl.event("ItemReleaseUsingServerEvent")
    @nyl.event("PlayerTrySleepServerEvent")
    @nyl.event("CommandBlockContainerOpenEvent")
    def _cancel_player_action(self, args):
        """
        按发起者的街机会话拦截原版操作。
        """
        if args.playerId in self.player_screens:
            args.cancel = True

    def ServerEntityTryPlaceBlockEvent(self, args):
        if args.entityId in self.player_screens:
            args.cancel = True

    def StartRidingServerEvent(self, args):
        if args.actorId in self.player_screens:
            args.cancel = True

    def OnPlayerActiveShieldServerEvent(self, args):
        if args.cancelable and args.playerId in self.player_screens:
            args.cancel = True

    def ServerItemUseOnEvent(self, args):
        """
        拦截街机内的物品使用，街机外允许用放置器在方块顶面放出屏幕。
        """
        if (
            args.entityId in self.player_screens
            or args.blockName in (BlockId.ADRB_SCREEN_ANCHOR, BlockId.ADRB_SCREEN_PART)
        ):
            args.ret = True
            return
        item = args.itemDict
        if not item or item['newItemName'] != ItemId.ADRB_SCREEN_PLACER:
            return
        if args.face != Facing.Up:
            return
        args.ret = True
        dimension = CF(args.entityId).Dimension.GetEntityDimensionId()
        self._place(args.entityId, dimension, (args.x, args.y, args.z))

    def ServerBlockUseEvent(self, args):
        """
        从屏幕正面进入选曲界面。
        """
        if args.playerId in self.player_screens:
            args.cancel = True
            return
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
            self._release(screen, disconnected=True)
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
        action = args.action
        if action == "back":
            # 等待切页期间重复按下的返回仍指向旧页，不能再退出新页。
            if args.mode != mode or mode in (ScreenMode.SELECT, ScreenMode.PLAY):
                return
            if mode == ScreenMode.IDLE:
                action = "exit"
        if action == "exit":
            self._release(screen)
        elif (
            action == "back"
            and mode in (ScreenMode.READY, ScreenMode.FAIL, ScreenMode.CLEAR)
            and screen['song_parent'] == ScreenMode.SONGS
        ):
            screen.update(mode=ScreenMode.SONGS, chart="", elapsed=0.0, interrupted=False, song_error=False)
        elif (action == "reveal" and mode == ScreenMode.IDLE) or action in ("map", "back"):
            if action == "reveal":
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
            elif mode == ScreenMode.IDLE:
                screen['menu'] = MENU_SPAWN
            elif mode == ScreenMode.SELECT or (mode == ScreenMode.PLAY and not screen['interrupted']):
                return
            else:
                menu = screen['menu']
                direction = (menu[2] + 2) % len(DIRECTIONS)
                tile = adjacent_tile(menu, direction)
                screen['menu'] = tile + (direction, menu[3] + 1) if tile in MAP_TILES else MENU_SPAWN
            screen['menu_intro'] = action == "reveal"
            screen['menu_from'] = ()
            screen['mode'] = ScreenMode.SELECT
            screen['chart'] = ""
            screen['interrupted'] = False
            screen['menu_at'] = time.time()
            world = args.resume_world
            screen['resume_world'] = WORLD_IDS.index(world) + 1 if world in WORLD_IDS else 0
        elif action == "move" and mode == ScreenMode.SELECT:
            if not self._move_on_map(screen, args):
                return
        elif action == "jump" and mode == ScreenMode.SELECT:
            if not self._jump_on_map(screen, args):
                return
        elif action == "song_page" and mode == ScreenMode.SONGS:
            page = args.page
            songs = WORLD_CHARTS[screen['world']]
            if type(page) is not int or not 0 <= page * SONG_PAGE_SIZE < len(songs):
                return
            screen['song_page'] = page
        elif action == "run_state":
            state = {key: args.state[key] for key in RUN_SYNC_FIELDS}
            if state['run'] < screen['run'] or state['world'] not in WORLD_CHARTS:
                return
            if state['run'] == screen['run'] and (
                screen['interrupted'] and not state['interrupted'] or not screen['chart'] and state['chart']
            ):
                return
            # 只允许转发注册过的谱面模块路径，不读取谱面或核对判定内容。
            if state['chart'] and not any(path == state['chart'] for _, path in WORLD_CHARTS[state['world']]):
                return
            # 重复开播消息也带着旧进度，整条忽略。
            audio_start = args.audio_start
            if audio_start and (
                state['mode'] != ScreenMode.PLAY or state['interrupted']
                or not state['chart'] or state['run'] <= screen['audio_run']
            ):
                return
            # 从选曲或地图「继续」进曲时记录上一页，重试沿用同一入口。
            if mode in (ScreenMode.SONGS, ScreenMode.SELECT) and state['mode'] in (ScreenMode.READY, ScreenMode.PLAY):
                screen['song_parent'] = mode
            now = time.time()
            if state['menu'] != screen['menu']:
                screen['menu_at'] = now
            if audio_start:
                screen['audio_run'] = state['run']
            screen.update(state, result_combo=args.state.get('result_combo', ()))
            screen['sync_at'] = now
            self._publish(
                screen, run_sync=True, judgment=args.judgment,
                clock_sync=args.clock_sync, audio_start=audio_start,
            )
            return
        elif (
            action == "camera_input" and mode == ScreenMode.PLAY
            and not screen['interrupted'] and args.run == screen['run']
        ):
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
        if screen['menu_from'] and now - screen['menu_at'] < menu_jump_duration(screen['menu_from'], menu[:2]):
            return False
        screen['menu'] = tile + (direction, menu[3] + 1)
        screen['menu_at'] = now
        screen['menu_intro'] = False
        screen['menu_from'] = ()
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

    def _jump_on_map(self, screen, args):
        """
        在开始地图内原地交换支点球并飞往地图中心或指定世界的入口下方。
        """
        menu = screen['menu']
        target = args.target
        heading = args.heading
        if (
            args.turn != menu[3]
            or type(target) is not int
            or target not in JUMP_TILES
            or type(heading) not in (int, float)
            or math.isnan(heading)
            or math.isinf(heading)
        ):
            return False
        tile = JUMP_TILES[target]
        if tuple(menu[:2]) == tile:
            return False

        now = time.time()
        if screen['menu_intro'] and now - screen['menu_at'] < INTRO_DURATION:
            return False
        if screen['menu_from'] and now - screen['menu_at'] < menu_jump_duration(screen['menu_from'], menu[:2]):
            return False
        heading = heading % (2.0 * math.pi)
        screen['menu'] = tile + (landing_direction(heading), menu[3] + 1)
        screen['menu_at'] = now
        screen['menu_intro'] = False
        screen['menu_from'] = (menu[0], menu[1], heading)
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
