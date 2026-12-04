# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
绘制局内 HUD，包括歌曲名、就绪与倒数提示、连击数、失败完成度、通关结算和着色器热更反馈。
"""


import math

from ....common.constant import ScreenMode
from ....common.worlds import WORLD_CHARTS
from ...arcade.config import FAIL_ANIMATION_DURATION, FAIL_RESULT_TIME
from .result import clear_result
from .timeline import smooth
from .widgets import BODY_SIZE, INK, TEAL, TITLE_SIZE, Label, centered, label


COUNTDOWN = tuple(Label(str(n), 65, 61, 54) for n in range(1, 4)) + (
    label("prepare", 130, 61, 54),
    label("start", 130, 61, 46),
)
READY = label("ready", 353, 92, TITLE_SIZE)
COMPLETION = label("completion", 189, 87, TITLE_SIZE)
DIGITS = {char: Label(char, 47, 87, TITLE_SIZE) for char in "0123456789%"}
RELOAD_LABELS = (label("reload_ok", 128, 22, BODY_SIZE), label("reload_unchanged", 128, 22, BODY_SIZE))
SONG_NAMES = {
    name: Label(name, 668, 42, TITLE_SIZE)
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


def song_hud(canvas, state, chart, now, start, origin, input_offset, combo=None):
    """
    绘制歌曲名、就绪、倒数、连击和结算界面。
    """
    mode = state['mode']
    if mode == ScreenMode.PLAY:
        if state['interrupted']:
            return
        if combo:
            combo.draw(canvas, now)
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
        clear_result(
            canvas, name, state['result'], now - start - state['elapsed'], state.get('result_combo', ()),
        )
        return
    canvas.image("song_title", SONG_NAMES[name], centered(0.5, 0.084, 668.0 / 768, 42.0 / 512), alpha=opacity)
    if mode == ScreenMode.READY:
        canvas.image("ready", READY, centered(0.5, 0.37, 353.0 / 768, 92.0 / 512))
    elif mode == ScreenMode.FAIL:
        completion = (state['step'] - chart.first_step) * 100 // (chart.length - chart.first_step)
        text = str(completion) + "%"
        width = sum(DIGITS[glyph].advance for glyph in text)
        gap = 12.0
        left = 384.0 - (width + gap + COMPLETION.advance) * 0.5
        for index, glyph in enumerate(text):
            digit = DIGITS[glyph]
            canvas.image(("completion", index), digit, centered(
                (left + digit.advance * 0.5) / 768, 0.7305, digit.width / 1536.0, digit.height / 1024.0,
            ), alpha=opacity)
            left += digit.advance
        canvas.image("failure", COMPLETION, centered(
            (left + gap + COMPLETION.advance * 0.5) / 768, 0.7305, COMPLETION.width / 1536.0, COMPLETION.height / 1024.0,
        ), alpha=opacity)


def reload_notice(canvas, status):
    """
    显示现有着色器热更操作的反馈字图。
    """
    if status:
        canvas.image("reload", RELOAD_LABELS[status - 1], centered(0.5, 0.0625, 128.0 / 768, 22.0 / 512))
