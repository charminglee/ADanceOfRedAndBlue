# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


import math

from ....common.constant import ScreenMode
from ....common.worlds import SONG_AUTO_PLAY_LABEL, WORLD_CHARTS, WORLD_IDS
from ...arcade.calibration import CalibrationPhase
from ...arcade.config import (
    CALIBRATION_OFFSET_BUTTONS, FAIL_ANIMATION_DURATION, FAIL_MAP_BUTTON, MAP_BUTTON,
    SONG_AUTO_PLAY, SONG_NEXT, SONG_PAGE_SIZE, SONG_PREVIOUS, SONG_ROW, SONG_ROW_PITCH,
)
from ...arcade.menu import CALIBRATION_TILE, CONTINUE_TILE, EXIT_TILE, WORLD_TILES
from .atlas import LABELS, TITLE_WORDMARK, map_label, placeholder, screen_label, song_label
from .sprites import Region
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
    if mode not in (ScreenMode.SONGS, ScreenMode.CALIBRATION):
        return ()
    buttons = [Button("legacy_map", MAP_BUTTON, (map_label(4), 0.174, 0.056), "map")]
    if mode == ScreenMode.CALIBRATION:
        if calibration and calibration[0] == CalibrationPhase.READY:
            buttons.extend(
                Button(("offset", direction), bounds, (placeholder(7 if direction > 0 else 8), 0.023, 0.038),
                       "calibration_offset", direction)
                for direction, bounds in CALIBRATION_OFFSET_BUTTONS
            )
        return buttons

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


def _calibration_label(canvas, key, row, x, y, height, tint=INK):
    """
    放置校准专用图集标签。
    """
    canvas.image(key, Region(LABELS, 0, row * 64, 112, 32), centered(x, y, height * 7.0 / 3.0, height), tint)


def _milliseconds(canvas, x, y, milliseconds):
    """
    同时显示有符号的偏移值与毫秒单位。
    """
    canvas.number("milliseconds", milliseconds, x - 0.023, y, 0.034, 0.071)
    _calibration_label(canvas, "milliseconds_unit", 9, x + 0.077, y, 0.044, MUTED)


def calibration_page(canvas, calibration):
    """
    绘制校准阶段文字、偏移、采样及评级。公转双球由场景绘制。
    """
    canvas.image("calibration_title", map_label(2), centered(0.5, 0.155, 0.43, 0.084), BLUE)
    phase = calibration[0] if calibration else CalibrationPhase.OBSERVING
    if phase == CalibrationPhase.READY:
        _calibration_label(canvas, "calibration_start", 0, 0.5, 0.291, 0.078)
        _calibration_label(canvas, "offset", 6, 0.30, 0.43, 0.070, MUTED)
        _milliseconds(canvas, 0.61, 0.43, calibration[1])
        _calibration_label(canvas, "shortcuts", 8, 0.61, 0.53, 0.05, MUTED)
    elif phase == CalibrationPhase.SAMPLING:
        _calibration_label(canvas, "sample_hint", 1, 0.5, 0.265, 0.065)
        samples = calibration[5]
        if len(samples) >= 4:
            _milliseconds(canvas, 0.5, 0.785, calibration[1])
            angle = calibration[4]
            for index in range(-8, 9):
                fraction = index / 8.0
                x, y = 0.5 + 0.112 * fraction * math.cos(angle), 0.517 - 0.168 * fraction * math.sin(angle)
                canvas.image(("average_axis", index), placeholder(9), centered(x, y, 0.005, 0.0075), TEAL, 0.56)
        for index, (angle, outlier) in enumerate(samples):
            x, y = 0.5 + 0.112 * math.cos(angle), 0.517 - 0.168 * math.sin(angle)
            canvas.image(("mark", index), placeholder(9), centered(x, y, 0.012, 0.018), RED if outlier else INK)
    elif phase == CalibrationPhase.COMPLETE:
        _calibration_label(canvas, "calibration_complete", 2, 0.5, 0.32, 0.089, TEAL)
        _calibration_label(canvas, "offset", 6, 0.38, 0.46, 0.071, MUTED)
        _milliseconds(canvas, 0.62, 0.46, calibration[1])
        _calibration_label(canvas, "rank", 10, 0.38, 0.58, 0.071, MUTED)
        canvas.image("rank_value", Region(LABELS, calibration[2] * 18, 768, 18, 32),
                     centered(0.62, 0.58, 0.043, 0.096), TEAL)
        _calibration_label(canvas, "calibration_continue", 5, 0.5, 0.738, 0.062)
    elif phase == CalibrationPhase.OVERLOAD:
        _calibration_label(canvas, "calibration_overload", 3, 0.5, 0.41, 0.105, RED)
        _calibration_label(canvas, "calibration_retry", 4, 0.5, 0.60, 0.070)
    else:
        _calibration_label(canvas, "calibration_observe", 11, 0.5, 0.47, 0.08, MUTED)
