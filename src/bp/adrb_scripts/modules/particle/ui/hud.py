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
from ....common.worlds import WORLD_CHARTS
from ...arcade.config import FAIL_ANIMATION_DURATION, FAIL_RESULT_TIME
from .atlas import LABELS, song_label
from .sprites import Region
from .timeline import smooth
from .widgets import INK, TEAL, centered


def countdown_stage(song_time, opening, count_in, arc):
    """
    由歌曲时钟计算开场和停顿段的倒数阶段。
    """
    stage = 0
    if opening and song_time < opening.target:
        left = int(math.ceil((opening.target - song_time) / opening.initial_beat - 1e-8))
        if 0 < left <= min(count_in, 4):
            stage = left - 1 or 5
    if arc and arc.countdown and arc.start <= song_time < arc.motion_start:
        left = int(math.ceil((arc.motion_start - song_time) / arc.initial_beat - 1e-8))
        if 0 < left <= min(arc.countdown, 4):
            stage = left
    return stage


def _clear_result(canvas, result):
    """
    绘制通关印章、六项判定数、准确率和检查点次数。
    """
    canvas.image("clear_stamp", Region(LABELS, 384, 1088, 128, 64), (0.325, 0.26, 0.675, 0.473))
    for index, value in enumerate(result):
        if index < 6:
            x, y = (0.37, 0.53, 0.70)[index % 3], 0.644 + (index // 3) * 0.059
        else:
            x, y = (0.39 if index == 6 else 0.71), 0.761
        canvas.image(("result_label", index), Region(LABELS, 384, 1152 + index * 32, 128, 32),
                     centered(x - 0.077, y, 0.151, 0.059))
        if value < 0:
            text = "-"
        elif index == 6:
            text = "{0:.2f}%".format(value / 100.0)
        else:
            text = str(value)
        canvas.number(("result_value", index), text, x + 0.008 * len(text), y, 0.017, 0.060)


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
        opening = arc if step == state['first_step'] and chart.count_in else None
        stage = countdown_stage(now - start + origin - input_offset, opening, chart.count_in, arc)
        if stage:
            # 在图集中心对称裁剪，避开和「3」共用一行的就绪提示。
            width = 64 if stage <= 3 else 128
            row = 28 if stage == 5 else 26 - stage
            label = Region(LABELS, (LABELS.width - width) // 2, row * 64, width, 64)
            bounds = centered(0.495, 0.277, width * 0.68 / LABELS.width, 0.12)
            # 切换阶段时先设好新发射器的尺寸和 UV，再发射粒子。
            canvas.image(("countdown", stage), label, bounds, TEAL if stage == 5 else INK)
        return
    opacity = 1.0
    if mode == ScreenMode.FAIL:
        opacity = smooth((now - start - state['elapsed'] - FAIL_RESULT_TIME) / (FAIL_ANIMATION_DURATION - FAIL_RESULT_TIME))
        if not opacity:
            return
    name = next(name for name, path in WORLD_CHARTS[state['world']] if path == state['chart'])
    canvas.image("song_title", song_label(name), centered(0.5, 0.084, 0.87, 0.082), alpha=opacity)
    if mode == ScreenMode.READY:
        canvas.image("ready", Region(LABELS, 0, 1472, 224, 64), (0.27, 0.28, 0.73, 0.46))
    elif mode == ScreenMode.CLEAR:
        _clear_result(canvas, state['result'])
    elif mode == ScreenMode.FAIL:
        completion = (state['step'] - chart.first_step) * 100 // (chart.length - chart.first_step)
        text = str(completion) + "%"
        width = len(text) * 0.061
        x = 0.5 - (0.246 + 0.026) / 2.0
        for index, glyph in enumerate(text):
            glyph_index = 10 if glyph == "%" else int(glyph)
            sprite = Region(LABELS, glyph_index * 32, 1664, 32, 64)
            canvas.image(("completion", index), sprite,
                         centered(x - width / 2.0 + (index + 0.5) * 0.061, 0.7305, 0.061, 0.171), alpha=opacity)
        canvas.image("failure", Region(LABELS, 352, 1664, 160, 64),
                     centered(0.5 + (width + 0.026) / 2.0, 0.7305, 0.246, 0.171), alpha=opacity)


def reload_notice(canvas, status):
    """
    显示现有着色器热更操作的反馈字图。
    """
    if status:
        canvas.image("reload", Region(LABELS, 384, 1856 + (status - 1) * 24, 128, 24),
                     centered(0.5, 0.0625, 0.1422, 0.04))
