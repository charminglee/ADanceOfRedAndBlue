# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
绘制暂停菜单的遮罩、标题、场景说明与操作卡片。
"""


from .....common.constant import ScreenMode
from .....common.worlds import WORLD_CHARTS
from .. import animations
from ..atlas import MENU_ATLAS, Region
from ..widgets.divider import draw_divider
from ..widgets.geometry import centered
from ..widgets.image import draw_overlay_image
from ..widgets.label import Label, label
from ..widgets.menu_card import MenuCard
from ..widgets.theme import BODY_SIZE, TITLE_SIZE


SONG_SUBTITLES = {
    name: Label(name, 256, 22, BODY_SIZE)
    for charts in WORLD_CHARTS.values()
    for name, _ in charts
}


ICON_FRAME_COUNT = animations.MENU_ICONS.frame_count


def _region(x, y, width, height):
    """
    按 2 倍分辨率的图集取出设计稿像素区域。
    """
    return Region(MENU_ATLAS, x * 2, y * 2, width * 2, height * 2)


CARD_ART = tuple(_region(index % 3 * 148, index // 3 * 140, 146, 138) for index in range(8))
BACK_ART = tuple(_region(index * 148, 914, 147, 101) for index in range(3))
# 图集中的每一行对应一个图标的六帧。
ICON_ROWS = ("map", "start_auto", "restart", "details", "exit", "restart_checkpoint")
ICONS = {
    key: tuple(_region(frame * 34, 424 + row * 34, 32, 32) for frame in range(ICON_FRAME_COUNT))
    for row, key in enumerate(ICON_ROWS)
}
ICONS['stop_auto'] = ICONS['start_auto']
ICONS['start_no_fail'] = tuple(_region(frame * 34, 748, 32, 32) for frame in range(ICON_FRAME_COUNT))
ICONS['stop_no_fail'] = ICONS['start_no_fail']
LOCK = _region(232, 424, 14, 16)
CARD_LABELS = {
    'map': label("back", 96, 22, BODY_SIZE),
    'start_auto': label("automatic", 96, 22, BODY_SIZE),
    'stop_auto': label("stop_auto", 112, 22, BODY_SIZE),
    'start_no_fail': label("no_fail", 96, 22, BODY_SIZE),
    'stop_no_fail': label("stop_no_fail", 112, 22, BODY_SIZE),
    'restart': label("restart", 96, 22, BODY_SIZE),
    'details': label("settings", 96, 22, BODY_SIZE),
    'exit': label("exit", 96, 22, BODY_SIZE),
    'restart_checkpoint': label("restart_checkpoint", 96, 22, BODY_SIZE),
}
BACK_LABEL = label("back_with_arrow", 96, 24, BODY_SIZE)
TITLES = tuple(label(key, 104, 48, TITLE_SIZE, shadow=True) for key in ("pause", "menu", "settings"))
MASK = _region(0, 680, 364, 6)
MENU_DESCRIPTIONS = {
    key: label(text, 384, 22, BODY_SIZE)
    for key, text in (
        ("restart", "pause_blocked"),
        ("restart_checkpoint", "pause_restart_checkpoint"),
        ("start_auto", "pause_start_auto"),
        ("stop_auto", "pause_stop_auto"),
        ("start_no_fail", "pause_start_no_fail"),
        ("stop_no_fail", "pause_stop_no_fail"),
        ("details", "pause_details"),
        ("map", "menu_return_map"),
        ("exit", "menu_exit"),
        ("close_menu", "close_menu"),
        ("calibration_offset", "pause_input_offset"),
    )
}
MAP_CONTEXT = label("pause_map", 256, 22, BODY_SIZE)
PAGE_CONTEXTS = {
    ScreenMode.SONGS: label("pause_songs", 256, 22, BODY_SIZE),
    ScreenMode.CALIBRATION: label("calibration", 256, 22, BODY_SIZE),
}
PROGRESS_PREFIX = label("pause_progress", 64, 22, BODY_SIZE)
PROGRESS_SUFFIX = label("pause_interrupted", 112, 22, BODY_SIZE)
CONTEXT_INK = (242.0 / 255, 242.0 / 255, 235.0 / 255)
CONTEXT_MUTED = (158.0 / 255, 176.0 / 255, 191.0 / 255)


PAUSE_KEYS = ("restart", "restart_checkpoint", "start_auto", "start_no_fail", "details", "exit")
MENU_KEYS = ("map", "details", "exit")


def _card(index, count, key, action=None, enabled=True):
    """
    根据当前页的卡片数量居中排布，按顺序交替配色。
    """
    accent = index % 2
    spacing = min(0.177, 0.725 / max(1, count - 1))
    bounds = centered(0.5 + (index - (count - 1) * 0.5) * spacing, 0.53, spacing - 0.019, 0.221)
    surfaces = (CARD_ART[accent], CARD_ART[4 + accent], CARD_ART[6 + accent])
    if not enabled:
        surfaces = (CARD_ART[2 + accent],)
    return MenuCard(key, bounds, CARD_LABELS[key], surfaces, ICONS[key], enabled, action, LOCK)


PAUSE_CARDS = tuple(
    _card(index, len(PAUSE_KEYS), key, action="map" if key == "exit" else key)
    for index, key in enumerate(PAUSE_KEYS)
)
LOCKED_CHECKPOINT = _card(1, len(PAUSE_KEYS), "restart_checkpoint", enabled=False)
STOP_AUTO = _card(2, len(PAUSE_KEYS), "stop_auto")
STOP_NO_FAIL = _card(3, len(PAUSE_KEYS), "stop_no_fail")
MENU_CARDS = tuple(_card(index, len(MENU_KEYS), key) for index, key in enumerate(MENU_KEYS))
BACK = MenuCard("settings_back", centered(0.5, 0.61, 0.16, 0.15), BACK_LABEL, BACK_ART, action="back")


def is_pause_page(state):
    """
    从进入曲目到离开结算，统一使用暂停页。
    """
    return bool(state['chart'])


def main_cards(state):
    """
    为绘制和输入选取同一组卡片，同步检查点和游玩模式。
    """
    if not is_pause_page(state):
        return MENU_CARDS
    restart, checkpoint, auto, no_fail, details, exit_card = PAUSE_CARDS
    if state['mode'] == ScreenMode.CLEAR or state['checkpoint'] < 0:
        checkpoint = LOCKED_CHECKPOINT
    if state['auto_play']:
        auto = STOP_AUTO
    if state.get('no_fail'):
        no_fail = STOP_NO_FAIL
    return restart, checkpoint, auto, no_fail, details, exit_card


def draw_mask(canvas, opened, closing):
    """
    只在发光外框以内叠加渐变遮罩，透出当前街机画面。
    """
    alpha = animations.mask_opacity(opened, closing)
    draw_overlay_image(canvas, "pause_mask", MASK, 384.0, 256.0, alpha, 8, size=(728, 472))


def draw_heading(canvas, title, alpha, shift, drop=1.0, title_offset=0.0, spread=1.0, diamond=1.0):
    """
    绘制错色标题和从中心展开的红蓝分隔线。
    """
    center = 384.0 + shift
    draw_overlay_image(canvas, (title, "title"), TITLES[title], center, 116.0 + title_offset, alpha * drop)

    draw_divider(
        draw_overlay_image, canvas, ((title, "divider"), (title, "cap"), (title, "diamond")),
        center, 152.0, alpha, spread, diamond, 9,
    )


def draw_context(canvas, state, chart, alpha, shift):
    """
    显示当前曲名及冻结的谱面进度，或尚未选曲时的页面状态。
    """
    center, y = 384.0 + shift, 174.0
    if not chart:
        draw_overlay_image(
            canvas, "pause_context", PAGE_CONTEXTS.get(state['mode'], MAP_CONTEXT), center, y, alpha, tint=CONTEXT_MUTED,
        )
        return

    name = next(name for name, path in WORLD_CHARTS[state['world']] if path == state['chart'])
    song = SONG_SUBTITLES[name]
    cleared = state['mode'] == ScreenMode.CLEAR
    if not state['interrupted'] and not cleared:
        draw_overlay_image(canvas, "pause_song", song, center, y, alpha, tint=CONTEXT_INK)
        return

    completion = 0 if cleared else (state['step'] - chart.first_step) * 100 // (chart.length - chart.first_step)
    progress = Label(str(completion) + "%", 40, 22, BODY_SIZE)
    parts = (song, PROGRESS_PREFIX, progress, PROGRESS_SUFFIX)
    left = center - sum(part.advance for part in parts) * 0.5
    for index, part in enumerate(parts):
        draw_overlay_image(
            canvas, ("pause_context", index), part, left + part.advance * 0.5, y, alpha,
            tint=CONTEXT_MUTED if index else CONTEXT_INK,
        )
        left += part.advance


def draw_description(canvas, key, alpha, shift, flash=0.0):
    """
    在菜单底部绘制当前按钮的说明。
    """
    tint = animations.warning_tint(flash)
    draw_overlay_image(canvas, "pause_description", MENU_DESCRIPTIONS[key], 384.0 + shift, 450.0, alpha, tint=tint)
