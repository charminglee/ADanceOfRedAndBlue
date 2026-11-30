# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


from ....common.constant import ScreenMode
from ....common.worlds import SONG_AUTO_PLAY_LABEL, WORLD_CHARTS, WORLD_IDS
from ...arcade.calibration import CalibrationPhase
from ...arcade.config import (
    FAIL_ANIMATION_DURATION, FAIL_MAP_BUTTON, MAP_BUTTON,
    SONG_AUTO_PLAY, SONG_NEXT, SONG_PAGE_SIZE, SONG_PREVIOUS, SONG_ROW, SONG_ROW_PITCH,
)
from ...arcade.menu import CALIBRATION_TILE, CONTINUE_TILE, EXIT_TILE, WORLD_TILES
from .atlas import TITLE_WORDMARK, map_label, screen_label, song_label
from .calibration import OFFSET_BUTTONS
from .widgets import BLUE, COPPER, INK, MUTED, RED, TEAL, Button, ToggleButton, centered


def page_buttons(state, calibration, auto_play, now, start):
    """
    生成选曲、校准和失败页共用的命中与绘制布局。
    """
    mode = state['mode']
    if mode == ScreenMode.FAIL:
        if now - start - state['elapsed'] < FAIL_ANIMATION_DURATION:
            return ()
        return (Button("legacy_map", FAIL_MAP_BUTTON, (map_label(4), 0.174, 0.056), "map"),)
    if mode == ScreenMode.CALIBRATION:
        return OFFSET_BUTTONS if calibration and calibration[0] == CalibrationPhase.READY else ()
    if mode != ScreenMode.SONGS:
        return ()
    buttons = [Button("legacy_map", MAP_BUTTON, (map_label(4), 0.174, 0.056), "map")]

    songs = WORLD_CHARTS[state['world']]
    page = state['song_page']
    first = page * SONG_PAGE_SIZE
    left, top, right, bottom = SONG_ROW
    for slot, (name, _) in enumerate(songs[first:first + SONG_PAGE_SIZE]):
        shift = slot * SONG_ROW_PITCH
        buttons.append(Button(("song", slot), (left, top + shift, right, bottom + shift),
                              (song_label(name), 0.64, 0.06), "song", first + slot, COPPER))
    if page:
        buttons.append(Button("previous", SONG_PREVIOUS, (song_label("上一页"), 0.44, 0.052), "song_page", page - 1))
    if first + SONG_PAGE_SIZE < len(songs):
        buttons.append(Button("next", SONG_NEXT, (song_label("下一页"), 0.44, 0.052), "song_page", page + 1))
    buttons.append(ToggleButton("song_auto", SONG_AUTO_PLAY, (song_label(SONG_AUTO_PLAY_LABEL), 0.43, 0.051),
                                "auto_play", auto_play))
    return buttons


def song_page(canvas, state):
    """
    绘制选曲标题、空列表和加载失败提示。
    """
    canvas.image("song_list", song_label("选曲"), centered(0.5, 0.115, 0.64, 0.068), COPPER)
    if not WORLD_CHARTS[state['world']]:
        canvas.image("empty", song_label("本世界暂无谱面"), centered(0.5, 0.46, 0.64, 0.06), MUTED)
    if state['song_error']:
        canvas.image("song_error", song_label("谱面加载失败"), centered(0.5, 0.753, 0.64, 0.06), RED)


def _map_point(tile, camera):
    """
    使用场景提供的地图机位，将格坐标投影到街机面板。
    """
    x, y = tile
    return 0.5 + (x - camera[0]) * (0.112 / 1.5), 265.0 / 512.0 - (y - camera[1]) * 0.112


def map_page(canvas, state, camera, unfold):
    """
    标注世界入口、继续、校准和退出地砖，随地图展开淡入。
    """
    if unfold < 1.0:
        canvas.image("title", TITLE_WORDMARK, (214.0 / 768.0, 50.0 / 512.0, 554.0 / 768.0, 122.0 / 512.0),
                     (1.0, 1.0, 1.0), 1.0 - unfold)
    if not unfold:
        return
    for tile, world in WORLD_TILES.items():
        x, y = _map_point(tile, camera)
        canvas.panel((tile, "sign"), centered(x, y - 0.19, 0.111, 0.116), (0.15, 0.11, 0.12), unfold)
        canvas.image((tile, "world"), map_label(7), centered(x, y - 0.215, 0.18, 0.048), COPPER, unfold)
        canvas.number((tile, "number"), WORLD_IDS.index(world) + 1, x, y - 0.168, 0.024, 0.044, INK, unfold)
    if CONTINUE_TILE:
        x, y = _map_point(CONTINUE_TILE, camera)
        canvas.image("map_resume", map_label(1), centered(x, y - 0.14, 0.235, 0.056), TEAL, unfold)
        world = state['resume_world']
        if world:
            canvas.image("resume_world", map_label(7), centered(x - 0.021, y - 0.092, 0.157, 0.044), MUTED, unfold)
            canvas.number("resume_number", world, x + 0.043, y - 0.092, 0.021, 0.041, MUTED, unfold)
        else:
            canvas.image("map_no_save", map_label(6), centered(x, y - 0.092, 0.17, 0.044), MUTED, unfold)
    if CALIBRATION_TILE:
        x, y = _map_point(CALIBRATION_TILE, camera)
        canvas.image("map_calibration", map_label(2), centered(x, y + 0.13, 0.211, 0.056), BLUE, unfold)
        if state['menu'][:2] == CALIBRATION_TILE:
            canvas.image("calibration_hint", map_label(3), centered(x, y + 0.18, 0.180, 0.047), MUTED, unfold)
    if EXIT_TILE:
        x, y = _map_point(EXIT_TILE, camera)
        canvas.image("map_exit", screen_label(5), centered(x, y + 0.13, 0.21, 0.053), RED, unfold)
