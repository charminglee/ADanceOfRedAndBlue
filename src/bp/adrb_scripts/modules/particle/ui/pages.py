# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


from ....common.constant import ScreenMode
from ....common.worlds import WORLD_IDS
from ...arcade.calibration import CalibrationPhase
from ...arcade.config import FAIL_ANIMATION_DURATION, FAIL_MAP_BUTTON
from ...arcade.menu import CALIBRATION_TILE, CONTINUE_TILE, EXIT_TILE, WORLD_TILES
from .calibration import OFFSET_BUTTONS
from .font import label
from .widgets import BLUE, COPPER, INK, MUTED, RED, TEAL, Button, centered


RETURN_TO_MAP = label("return_to_map", 134, 29, 19)
WORLD = label("world", 138, 25, 18)
RESUME = label("resume", 180, 29, 23)
NO_PROGRESS = label("no_progress", 131, 23, 18)
CALIBRATION = label("calibration", 162, 29, 23)
CALIBRATION_HINT = label("unavailable", 138, 24, 18)
EXIT = label("exit", 161, 27, 24)


def page_buttons(state, calibration, auto_play, now, start):
    """
    生成校准和失败页的命中与绘制布局。
    """
    mode = state['mode']
    if mode == ScreenMode.FAIL:
        if now - start - state['elapsed'] < FAIL_ANIMATION_DURATION:
            return ()
        return (Button("legacy_map", FAIL_MAP_BUTTON, (RETURN_TO_MAP, 0.174, 0.056), "map"),)
    if mode == ScreenMode.CALIBRATION:
        return OFFSET_BUTTONS if calibration and calibration[0] == CalibrationPhase.READY else ()
    return ()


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
    if not unfold:
        return
    for tile, world in WORLD_TILES.items():
        x, y = _map_point(tile, camera)
        canvas.panel((tile, "sign"), centered(x, y - 0.19, 0.111, 0.116), (0.15, 0.11, 0.12), unfold)
        canvas.image((tile, "world"), WORLD, centered(x, y - 0.215, 0.18, 0.048), COPPER, unfold)
        canvas.number((tile, "number"), WORLD_IDS.index(world) + 1, x, y - 0.168, 0.024, 0.044, INK, unfold)
    if CONTINUE_TILE:
        x, y = _map_point(CONTINUE_TILE, camera)
        canvas.image("map_resume", RESUME, centered(x, y - 0.14, 0.235, 0.056), TEAL, unfold)
        world = state['resume_world']
        if world:
            canvas.image("resume_world", WORLD, centered(x - 0.021, y - 0.092, 0.157, 0.044), MUTED, unfold)
            canvas.number("resume_number", world, x + 0.043, y - 0.092, 0.021, 0.041, MUTED, unfold)
        else:
            canvas.image("map_no_save", NO_PROGRESS, centered(x, y - 0.092, 0.17, 0.044), MUTED, unfold)
    if CALIBRATION_TILE:
        x, y = _map_point(CALIBRATION_TILE, camera)
        canvas.image("map_calibration", CALIBRATION, centered(x, y + 0.13, 0.211, 0.056), BLUE, unfold)
        if state['menu'][:2] == CALIBRATION_TILE:
            canvas.image("calibration_hint", CALIBRATION_HINT, centered(x, y + 0.18, 0.180, 0.047), MUTED, unfold)
    if EXIT_TILE:
        x, y = _map_point(EXIT_TILE, camera)
        canvas.image("map_exit", EXIT, centered(x, y + 0.13, 0.21, 0.053), RED, unfold)
