# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-03
#  ⠀
# =================================================


"""
按街机页面的进出路径选择过渡，统一输入和渲染使用的时间基准。
"""


from ...common.constant import ScreenMode
from .menu import CONTINUE_TILE


BALL_FLIGHT = 1
TILE_DOMINO = 2
_DURATIONS = {BALL_FLIGHT: 0.60, TILE_DOMINO: 1.9 * 60.0 / 140.0}
_ROUTES = {
    (ScreenMode.SELECT, ScreenMode.READY): BALL_FLIGHT,
    (ScreenMode.SONGS, ScreenMode.READY): BALL_FLIGHT,
    (ScreenMode.PLAY, ScreenMode.READY): BALL_FLIGHT,
    (ScreenMode.READY, ScreenMode.READY): BALL_FLIGHT,
    (ScreenMode.READY, ScreenMode.SELECT): BALL_FLIGHT,
    (ScreenMode.PLAY, ScreenMode.SELECT): BALL_FLIGHT,
    (ScreenMode.FAIL, ScreenMode.SELECT): BALL_FLIGHT,
    (ScreenMode.CLEAR, ScreenMode.SELECT): BALL_FLIGHT,
    (ScreenMode.SELECT, ScreenMode.CALIBRATION): TILE_DOMINO,
    (ScreenMode.CALIBRATION, ScreenMode.SELECT): TILE_DOMINO,
    (ScreenMode.SELECT, ScreenMode.SONGS): TILE_DOMINO,
    (ScreenMode.SONGS, ScreenMode.SELECT): TILE_DOMINO,
}


def page_transition(previous, state, now):
    """
    返回页面或对局切换时使用的动效、开始时刻和时长。
    """
    source, target = previous['mode'], state['mode']
    route = (source, target)
    if route not in _ROUTES:
        return ()
    if source == ScreenMode.PLAY and not previous['interrupted']:
        return ()
    if target == ScreenMode.READY:
        if source == ScreenMode.SELECT and tuple(state['menu'][:2]) != CONTINUE_TILE:
            return ()
        if source in (ScreenMode.READY, ScreenMode.PLAY) and state['run'] == previous['run']:
            return ()
    effect = _ROUTES[route]
    return effect, now, _DURATIONS[effect]


def page_progress(transition, now):
    """
    给出从起始页到目标页的进度，结束时精确返回 1。
    """
    _, started, duration = transition
    if now >= started + duration:
        return 1.0
    return max(0.0, (now - started) / duration)
