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
from ...arcade.menu import CONTINUE_TILE, WORLD_TILES
from .calibration import OFFSET_BUTTONS
from .widgets import INK, MUTED, Button, label


RETURN_TO_MAP = label("return_to_map", 134, 29, 19)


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


def map_numbers(canvas, state, camera, unfold):
    """
    绘制世界入口和继续地砖的数字，文字由屏幕着色器绘制。
    """
    if not unfold:
        return
    for tile, world in WORLD_TILES.items():
        x, y = _map_point(tile, camera)
        canvas.number((tile, "number"), WORLD_IDS.index(world) + 1, x, y - 0.168, 0.024, 0.044,
                      INK, unfold)
    world = state['resume_world']
    if CONTINUE_TILE and world:
        x, y = _map_point(CONTINUE_TILE, camera)
        canvas.number("resume_number", world, x + 0.043, y - 0.092, 0.021, 0.041, MUTED, unfold)
