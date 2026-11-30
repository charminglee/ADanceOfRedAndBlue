# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-30
#  ⠀
# =================================================


import math

from ....common.constant import ScreenMode
from ....common.worlds import WORLD_CHARTS
from ...arcade.config import FAIL_ANIMATION_DURATION, FAIL_RESULT_TIME
from .font import Label, label
from .result import clear_result
from .timeline import smooth
from .widgets import INK, TEAL, centered


COUNTDOWN = tuple(Label(str(n), 65, 61, 54) for n in range(1, 4)) + (
    label("prepare", 130, 61, 54),
    label("start", 130, 61, 46),
)
READY = label("ready", 353, 92, 66)
COMPLETION = label("completion", 189, 87, 62)
DIGITS = {char: Label(char, 47, 87, 66) for char in "0123456789%"}
RELOAD_LABELS = (label("reload_ok", 109, 20, 14), label("reload_unchanged", 109, 20, 14))
SONG_NAMES = {
    name: Label(name, 668, 42, 38)
    for charts in WORLD_CHARTS.values()
    for name, _ in charts
}


def countdown_stage(song_time, opening, count_in, arc):
    """
    由歌曲时钟计算开场和停顿段的倒数阶段。
    """
    stage = 0
    if opening and count_in and song_time < opening.target:
        # 进入开场倒数前显示「预备」。
        left = int(math.ceil((opening.target - song_time) / opening.initial_beat - 1e-8))
        if left > min(count_in, 4):
            stage = 4
        elif left > 0:
            stage = left - 1 or 5
    if arc and arc.countdown and arc.start <= song_time < arc.motion_start:
        left = int(math.ceil((arc.motion_start - song_time) / arc.initial_beat - 1e-8))
        if 0 < left <= min(arc.countdown, 4):
            stage = left
    return stage


def song_hud(canvas, state, chart, now, start, origin, input_offset):
    """
    绘制歌曲名、就绪、倒数和结算界面。
    """
    mode = state['mode']
    if mode == ScreenMode.PLAY:
        if state['interrupted']:
            return
        step = state['step']
        arc = chart.arcs[step] if step < chart.length else None
        opening = arc if step == state['first_step'] else None
        stage = countdown_stage(now - start + origin - input_offset, opening, chart.count_in, arc)
        if stage:
            text = COUNTDOWN[stage - 1]
            bounds = centered(0.495, 0.277, text.width / 1536.0, 0.12)
            # 切换阶段时先设好新发射器的尺寸和 UV，再发射粒子。
            canvas.image(("countdown", stage), text, bounds, TEAL if stage == 5 else INK)
        return
    opacity = 1.0
    if mode == ScreenMode.FAIL:
        opacity = smooth((now - start - state['elapsed'] - FAIL_RESULT_TIME) / (FAIL_ANIMATION_DURATION - FAIL_RESULT_TIME))
        if not opacity:
            return
    name = next(name for name, path in WORLD_CHARTS[state['world']] if path == state['chart'])
    if mode == ScreenMode.CLEAR:
        clear_result(canvas, name, state['result'], now - start - state['elapsed'])
        return
    canvas.image("song_title", SONG_NAMES[name], centered(0.5, 0.084, 0.87, 0.082), alpha=opacity)
    if mode == ScreenMode.READY:
        canvas.image("ready", READY, (0.27, 0.28, 0.73, 0.46))
    elif mode == ScreenMode.FAIL:
        completion = (state['step'] - chart.first_step) * 100 // (chart.length - chart.first_step)
        text = str(completion) + "%"
        width = len(text) * 0.061
        x = 0.5 - (0.246 + 0.026) / 2.0
        for index, glyph in enumerate(text):
            canvas.image(("completion", index), DIGITS[glyph],
                         centered(x - width / 2.0 + (index + 0.5) * 0.061, 0.7305, 0.061, 0.171), alpha=opacity)
        canvas.image("failure", COMPLETION,
                     centered(0.5 + (width + 0.026) / 2.0, 0.7305, 0.246, 0.171), alpha=opacity)


def reload_notice(canvas, status):
    """
    显示现有着色器热更操作的反馈字图。
    """
    if status:
        canvas.image("reload", RELOAD_LABELS[status - 1], centered(0.5, 0.0625, 0.1422, 0.04))
