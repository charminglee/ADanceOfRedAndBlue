# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
实现暂停和菜单覆盖层，管理主卡片、设置子页、图标序列帧、焦点、入场退场与移动端入口交互。
"""


from ....common.constant import ScreenMode
from ....common.worlds import WORLD_CHARTS
from .atlas import Atlas, Region
from .timeline import smooth, unit
from .widgets import BODY_SIZE, TITLE_SIZE, Button, Label, SONG_SUBTITLES, centered, label


ATLAS = Atlas("nuoyan:adrb_ui_pause", 1024, 2048)
ICON_FRAME_DURATION = 0.05
ICON_FRAME_COUNT = 6


def _region(x, y, width, height):
    """
    按 2 倍分辨率的图集取出设计稿像素区域。
    """
    return Region(ATLAS, x * 2, y * 2, width * 2, height * 2)


CARD_ART = tuple(_region(index % 3 * 148, index // 3 * 140, 146, 138) for index in range(8))
BACK_ART = tuple(_region(index * 148, 914, 147, 101) for index in range(3))
# 图集中的每一行对应一个图标的六帧。
ICON_ROWS = ("map", "start_auto", "restart", "details", "exit", "restart_checkpoint")
ICONS = {
    key: tuple(_region(frame * 34, 424 + row * 34, 32, 32) for frame in range(ICON_FRAME_COUNT))
    for row, key in enumerate(ICON_ROWS)
}
LOCK = _region(232, 424, 14, 16)
CARD_LABELS = {
    'map': label("back", 96, 22, BODY_SIZE),
    'start_auto': label("automatic", 96, 22, BODY_SIZE),
    'restart': label("restart", 96, 22, BODY_SIZE),
    'details': label("settings", 96, 22, BODY_SIZE),
    'exit': label("exit", 96, 22, BODY_SIZE),
    'restart_checkpoint': label("restart_checkpoint", 96, 22, BODY_SIZE),
}
BACK_LABEL = label("back_with_arrow", 96, 24, BODY_SIZE)
TITLES = tuple(label(key, 104, 48, TITLE_SIZE, shadow=True) for key in ("pause", "menu", "settings"))
DIVIDER = _region(0, 652, 224, 2)
LIGHTS = tuple(_region(232 + index * 36, 638, 32, 32) for index in range(5))
MASK = _region(0, 680, 364, 6)
FOOTERS = tuple(
    label(key, 384, 22, BODY_SIZE)
    for key in ("pause_blocked", "close_menu", "close_menu_mobile", "previous_menu", "previous_menu_mobile")
)
ESC_KEY = label("esc", 32, 22, BODY_SIZE)
ESC_CAP = _region(162, 712, 25, 18)
MAP_CONTEXT = label("pause_map", 256, 22, BODY_SIZE)
PAGE_CONTEXTS = {
    ScreenMode.SONGS: label("pause_songs", 256, 22, BODY_SIZE),
    ScreenMode.CALIBRATION: label("calibration", 256, 22, BODY_SIZE),
}
PROGRESS_PREFIX = label("pause_progress", 64, 22, BODY_SIZE)
PROGRESS_SUFFIX = label("pause_interrupted", 112, 22, BODY_SIZE)
CONTEXT_INK = (242.0 / 255, 242.0 / 255, 235.0 / 255)
CONTEXT_MUTED = (158.0 / 255, 176.0 / 255, 191.0 / 255)


WIDTH, HEIGHT = 768.0, 512.0
WHITE = (1.0, 1.0, 1.0)
# 相机正对街机时，抵消粒子层比屏面更靠近相机造成的放大。
PERSPECTIVE_SCALE = 0.973
CLOSE_DURATION = 0.36
SHAKE_DURATION = 0.28
PAUSE_KEYS = ("restart", "restart_checkpoint", "start_auto", "details", "exit")
MENU_KEYS = ("map", "details", "exit")


def _image(canvas, key, region, x, y, alpha, depth=9, scale=1.0, size=None, tint=WHITE):
    """
    在 768×512 设计坐标中绘制一个居中的图块。
    """
    width, height = size or (region.width * 0.5, region.height * 0.5)
    bounds = centered(
        0.5 + (x / WIDTH - 0.5) * PERSPECTIVE_SCALE,
        0.5 + (y / HEIGHT - 0.5) * PERSPECTIVE_SCALE,
        width / WIDTH * scale * PERSPECTIVE_SCALE,
        height / HEIGHT * scale * PERSPECTIVE_SCALE,
    )
    canvas.image(key, region, bounds, tint, alpha, depth)


def _perimeter(width, height, distance):
    """
    求红蓝光点沿卡片边缘顺时针移动的位置。
    """
    distance %= 2.0 * (width + height)
    if distance < width:
        return distance, 0.0
    if distance < width + height:
        return width, distance - width
    if distance < 2.0 * width + height:
        return 2.0 * width + height - distance, height
    return 0.0, 2.0 * (width + height) - distance


class PauseCard(Button):
    """
    绑定暂停页刻角卡片的画面、命中区域和图标序列。
    """
    def __init__(self, key, bounds, label, surfaces, icon_frames=(), enabled=True, action=None):
        super(PauseCard, self).__init__(key, bounds, label, action or key, enabled=enabled)
        self.surfaces = surfaces
        self.icon_frames = icon_frames

    def draw(self, canvas, alpha, shift, offset, scale, focus, flash, frame, now):
        """
        使卡面、文字、序列帧和光点共用位置及缩放。
        """
        left, top, right, bottom = self.bounds
        x = (left + right) * WIDTH * 0.5 + shift
        y = (top + bottom) * HEIGHT * 0.5 + offset - 4.0 * focus
        width, height = (right - left) * WIDTH * scale, (bottom - top) * HEIGHT * scale
        shadow_x = x - width * 0.5 - 12.0 * scale + self.surfaces[0].width * 0.25 * scale
        shadow_y = y - height * 0.5 - 12.0 * scale + self.surfaces[0].height * 0.25 * scale
        for index, opacity in enumerate((1.0, focus, flash)):
            if opacity:
                _image(canvas, (self.key, "face", index), self.surfaces[index],
                       shadow_x, shadow_y, alpha * opacity, 9 + index, scale)

        if not self.icon_frames:
            _image(canvas, (self.key, "label"), self.label, x, y, alpha, 12, scale)
        else:
            ink = alpha if self.enabled else alpha * 0.38
            # 图标与名称组成一组，悬浮放大时也围绕卡片中心排布。
            gap = 6.0
            icon_size = 48.0 * (1.0 + 0.08 * focus)
            label_height = self.label.height * 0.5
            icon_y = y - (gap + label_height) * scale * 0.5
            label_y = y + (icon_size + gap) * scale * 0.5
            icon = self.icon_frames[frame]
            _image(canvas, (self.key, "icon"), icon, x, icon_y, ink, 12, scale, (icon_size, icon_size))
            _image(canvas, (self.key, "label"), self.label, x, label_y, ink, 12, scale)
            if not self.enabled:
                _image(canvas, (self.key, "lock"), LOCK, x + width * 0.5 - 16.0 * scale,
                       y - height * 0.5 + 18.0 * scale, alpha, 12, scale)

        if focus:
            perimeter = 2.0 * (width + height)
            distance = now % 1.6 / 1.6 * perimeter + width
            for index in range(2):
                dx, dy = _perimeter(width, height, distance + (1 - index) * perimeter * 0.5)
                _image(canvas, (self.key, "light", index), LIGHTS[3 + index],
                       x - width * 0.5 + dx, y - height * 0.5 + dy, alpha * focus, 13, scale)


def _card(index, count, key, action=None, enabled=True):
    """
    根据当前页的卡片数量居中排布，按顺序交替配色。
    """
    accent = index % 2
    bounds = centered(0.5 + (index - (count - 1) * 0.5) * 0.177, 0.53, 0.158, 0.221)
    surfaces = (CARD_ART[accent], CARD_ART[4 + accent], CARD_ART[6 + accent])
    if not enabled:
        surfaces = (CARD_ART[2 + accent],)
    return PauseCard(key, bounds, CARD_LABELS[key], surfaces, ICONS[key], enabled, action)


PAUSE_CARDS = tuple(
    _card(index, len(PAUSE_KEYS), key, action="map" if key == "exit" else key)
    for index, key in enumerate(PAUSE_KEYS)
)
PAUSE_CARDS_WITHOUT_CHECKPOINT = (
    PAUSE_CARDS[0],
    _card(1, len(PAUSE_KEYS), "restart_checkpoint", enabled=False),
) + PAUSE_CARDS[2:]
MENU_CARDS = tuple(_card(index, len(MENU_KEYS), key) for index, key in enumerate(MENU_KEYS))
BACK = PauseCard("settings_back", centered(0.5, 0.61, 0.16, 0.15), BACK_LABEL, BACK_ART, action="back")


def is_pause_page(state):
    """
    从进入曲目到离开结算，统一使用暂停页。
    """
    return bool(state['chart'])


def main_cards(state):
    """
    为绘制和输入选取同一组卡片，根据本轮进度启用检查点操作。
    """
    if not is_pause_page(state):
        return MENU_CARDS
    if state['mode'] == ScreenMode.CLEAR or state['checkpoint'] < 0:
        return PAUSE_CARDS_WITHOUT_CHECKPOINT
    return PAUSE_CARDS


def card_pose(index, count, opened, closing):
    """
    入场按从左到右的顺序上浮，退场从右到左下沉。
    """
    arrival = smooth((opened - 0.06 - index * 0.08) / 0.26)
    departure = smooth((closing - (count - 1 - index) * 0.04) / 0.20)
    return (
        arrival * (1.0 - departure),
        16.0 * (1.0 - arrival) + 12.0 * departure,
        (0.96 + 0.04 * arrival) * (1.0 - 0.04 * departure),
    )


def shake_offset(age):
    """
    依次经过预览中的四个左右抖动关键帧。
    """
    offsets = (0.0, -3.0, 3.0, -2.0, 2.0, 0.0)
    progress = unit(age / SHAKE_DURATION) * 5
    index = min(4, int(progress))
    return offsets[index] + (offsets[index + 1] - offsets[index]) * (progress - index)


def draw_mask(canvas, opened, closing):
    """
    只在发光外框以内叠加渐变遮罩，透出当前街机画面。
    """
    alpha = smooth(opened / 0.26) * (1.0 - smooth((closing - 0.10) / 0.22))
    _image(canvas, "pause_mask", MASK, 384.0, 256.0, alpha, 8, size=(728, 472))


def draw_heading(canvas, title, alpha, shift, drop=1.0, spread=1.0, diamond=1.0):
    """
    绘制错色标题和从中心展开的红蓝分隔线。
    """
    center = 384.0 + shift
    _image(canvas, (title, "title"), TITLES[title], center, 116.0 - 12.0 * (1.0 - drop), alpha * drop)
    if spread:
        _image(canvas, (title, "divider"), DIVIDER, center, 152.0, alpha, size=(224.0 * spread, 2.0))
        for index, direction in enumerate((-1, 1)):
            _image(canvas, (title, "cap", index), LIGHTS[index],
                   center + direction * 115.0 * spread, 152.0, alpha * spread, 10)
    _image(canvas, (title, "diamond"), LIGHTS[2], center, 152.0, alpha * diamond, 11)


def draw_context(canvas, state, chart, alpha, shift):
    """
    显示当前曲名及冻结的谱面进度，或尚未选曲时的页面状态。
    """
    center, y = 384.0 + shift, 174.0
    if not chart:
        _image(canvas, "pause_context", PAGE_CONTEXTS.get(state['mode'], MAP_CONTEXT),
               center, y, alpha, tint=CONTEXT_MUTED)
        return

    name = next(name for name, path in WORLD_CHARTS[state['world']] if path == state['chart'])
    song = SONG_SUBTITLES[name]
    cleared = state['mode'] == ScreenMode.CLEAR
    if not state['interrupted'] and not cleared:
        _image(canvas, "pause_song", song, center, y, alpha, tint=CONTEXT_INK)
        return

    completion = 0 if cleared else (state['step'] - chart.first_step) * 100 // (chart.length - chart.first_step)
    progress = Label(str(completion) + "%", 40, 22, BODY_SIZE)
    parts = (song, PROGRESS_PREFIX, progress, PROGRESS_SUFFIX)
    left = center - sum(part.advance for part in parts) * 0.5
    for index, part in enumerate(parts):
        _image(canvas, ("pause_context", index), part, left + part.advance * 0.5, y, alpha,
               tint=CONTEXT_MUTED if index else CONTEXT_INK)
        left += part.advance


def draw_footer(canvas, index, alpha, shift, flash=0.0):
    """
    按当前页面显示底部提示。
    """
    tint = (1.0, 1.0 - 0.42 * flash, 1.0 - 0.35 * flash) if index == 0 else CONTEXT_MUTED
    center = 384.0 + shift
    footer = FOOTERS[index]
    if index in (1, 3):
        key_x = center - (footer.advance + 6.0) * 0.5
        _image(canvas, "pause_esc_cap", ESC_CAP, key_x, 407.0, alpha, size=(32, 22))
        _image(canvas, "pause_esc_key", ESC_KEY, key_x, 407.0, alpha, 10, tint=CONTEXT_INK)
        center += 15.5
    _image(canvas, ("pause_footer", index), footer, center, 407.0, alpha, tint=tint)
