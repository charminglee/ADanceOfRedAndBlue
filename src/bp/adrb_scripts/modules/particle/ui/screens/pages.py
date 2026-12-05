# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
提供校准页输入控件与开始地图数字标注，将地图格和世界入口投影到粒子界面坐标。
"""


from .....common.constant import ScreenMode
from .....common.worlds import WORLD_IDS
from ....arcade.calibration import CalibrationPhase
from ....arcade.menu import CONTINUE_TILE, WORLD_TILES
from .calibration import OFFSET_BUTTONS
from ..widgets.number import draw_number
from ..widgets.theme import INK, MUTED


def page_buttons(state, calibration):
    """
    提供校准准备页的输入偏移按钮。
    """
    if state['mode'] == ScreenMode.CALIBRATION and calibration and calibration[0] == CalibrationPhase.READY:
        return OFFSET_BUTTONS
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
        draw_number(
            canvas, (tile, "number"), WORLD_IDS.index(world) + 1, x, y - 0.168, 16.0 / 768, 22.0 / 512, INK, unfold,
        )
    world = state['resume_world']
    if CONTINUE_TILE and world:
        x, y = _map_point(CONTINUE_TILE, camera)
        draw_number(canvas, "resume_number", world, x + 0.028, y - 0.092, 16.0 / 768, 22.0 / 512, MUTED, unfold)
