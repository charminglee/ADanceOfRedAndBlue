# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
绘制暂停菜单覆盖层，以及暂停页和校准页共用的偏移控件。
"""


from ....common.constant import ScreenMode
from ....common.worlds import WORLD_CHARTS
from .atlas import Atlas, Region, glow
from .font_layout import FONT_SIZE
from .timeline import Transition, press_scale, smooth, unit
from .widgets import (
    BODY_SIZE, GLYPHS, MUTED, SMALL_BODY_SIZE, TITLE_SIZE, Button, Label, SONG_SUBTITLES, centered, label,
)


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
DIVIDER = _region(0, 652, 224, 2)
LIGHTS = tuple(glow(_region(232 + index * 36, 638, 32, 32)) for index in range(3))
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


WIDTH, HEIGHT = 768.0, 512.0
WHITE = (1.0, 1.0, 1.0)
# 相机正对街机时，抵消粒子层比屏面更靠近相机造成的放大。
PERSPECTIVE_SCALE = 0.973
CLOSE_DURATION = 0.36
SHAKE_DURATION = 0.28
PAUSE_KEYS = ("restart", "restart_checkpoint", "start_auto", "start_no_fail", "details", "exit")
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


class PauseCard(Button):
    """
    绑定暂停页刻角卡片的画面、命中区域和图标序列。
    """
    def __init__(self, key, bounds, label, surfaces, icon_frames=(), enabled=True, action=None):
        super(PauseCard, self).__init__(key, bounds, label, action or key, enabled=enabled)
        self.surfaces = surfaces[:1] + tuple(glow(region) for region in surfaces[1:])
        self.icon_frames = icon_frames

    def draw(self, canvas, alpha, shift, offset, scale, focus, flash, frame):
        """
        使卡面、文字和图标共用位置及缩放。
        """
        left, top, right, bottom = self.bounds
        x = (left + right) * WIDTH * 0.5 + shift
        y = (top + bottom) * HEIGHT * 0.5 + offset - 4.0 * focus
        width, height = (right - left) * WIDTH * scale, (bottom - top) * HEIGHT * scale
        face_width = (right - left) * WIDTH + 24.0
        shadow_y = y - height * 0.5 - 12.0 * scale + self.surfaces[0].height * 0.25 * scale
        for index, opacity in enumerate((1.0, focus, flash)):
            if opacity:
                surface = self.surfaces[index]
                _image(
                    canvas, (self.key, "face", index), surface, x, shadow_y, alpha * opacity,
                    9 + index, scale, (face_width, surface.height * 0.5),
                )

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
    return PauseCard(key, bounds, CARD_LABELS[key], surfaces, ICONS[key], enabled, action)


PAUSE_CARDS = tuple(
    _card(index, len(PAUSE_KEYS), key, action="map" if key == "exit" else key)
    for index, key in enumerate(PAUSE_KEYS)
)
LOCKED_CHECKPOINT = _card(1, len(PAUSE_KEYS), "restart_checkpoint", enabled=False)
STOP_AUTO = _card(2, len(PAUSE_KEYS), "stop_auto")
STOP_NO_FAIL = _card(3, len(PAUSE_KEYS), "stop_no_fail")
MENU_CARDS = tuple(_card(index, len(MENU_KEYS), key) for index, key in enumerate(MENU_KEYS))
BACK = PauseCard("settings_back", centered(0.5, 0.61, 0.16, 0.15), BACK_LABEL, BACK_ART, action="back")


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


def card_pose(index, count, opened, closing):
    """
    入场按从左到右的顺序上浮，退场从右到左下沉。
    """
    arrival = smooth((opened - 0.06 - index * 0.08) / 0.26)
    fade = 0.20
    stagger = min(0.04, (CLOSE_DURATION - fade) / max(1, count - 1))
    departure = smooth((closing - (count - 1 - index) * stagger) / fade)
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


def draw_description(canvas, key, alpha, shift, flash=0.0):
    """
    在菜单底部绘制当前按钮的说明。
    """
    tint = (1.0, 1.0 - 0.42 * flash, 1.0 - 0.35 * flash)
    _image(canvas, "pause_description", MENU_DESCRIPTIONS[key], 384.0 + shift, 450.0, alpha, tint=tint)


# region Input Offset ==================================================


CALIBRATION_ATLAS = Atlas("nuoyan:adrb_ui_calibration", 1024, 512)


def calibration_region(x, y, width, height):
    """
    从校准图集读取两倍分辨率的区域。
    """
    return Region(CALIBRATION_ATLAS, x * 2, y * 2, width * 2, height * 2)


BUTTON_FACE = calibration_region(108, 0, 68, 68)
BUTTON_FOCUS = tuple(glow(calibration_region(x, 0, 68, 68)) for x in (180, 252))
BUTTON_FLASH = tuple(glow(calibration_region(x, 0, 68, 68)) for x in (324, 396))
OFFSET_GLYPHS = {char: Label(char, 40, 44, TITLE_SIZE, align=0.0) for char in u"+-0123456789—"}
SMALL_OFFSET_GLYPHS = {char: Label(char, 40, 44, BODY_SIZE, align=0.0) for char in OFFSET_GLYPHS}
UNIT = label("milliseconds", 26, 44, BODY_SIZE, align=0.0)
SMALL_UNIT = label("milliseconds", 26, 44, SMALL_BODY_SIZE, align=0.0)
UNIT_GAP = 4.0


class OffsetButton(Button):
    """
    绑定步长、命中区域和刻角按键反馈。
    """
    def __init__(self, key, bounds, delta, size):
        sign = Label("-10" if delta == 10 else "%+d" % delta, 44, 44, size)
        if delta == 10:
            # 十毫秒按钮共用数字位置，对齐加减号的可见左缘。
            _, left, top, right, bottom = sign.placements[0]
            bearing = 3.0 * size / FONT_SIZE
            sign.placements[0] = (GLYPHS[u"+"], left - bearing, top, right - bearing, bottom)
        super(OffsetButton, self).__init__(key, bounds, sign, "calibration_offset", delta)
        # 图集中的 68 像素包含四周留白，实际按钮面为 44 像素。
        face_size = (bounds[2] - bounds[0]) * WIDTH * (68.0 / 44.0)
        self.face_size = (face_size, face_size)

    def draw(self, canvas, alpha, shift, focus, pressed, now):
        """
        绘制按钮面、焦点光与按压反馈，文字沿用各页面的字号。
        """
        x, y = self.center
        x = x * WIDTH + shift
        y = y * HEIGHT - 4.0 * focus
        pressed_key, pressed_at = pressed
        scale = press_scale(now, pressed_at) if pressed_key == self.key else 1.0
        accent = int(self.value > 0)
        _image(canvas, (self.key, "face"), BUTTON_FACE, x, y, alpha, 9, scale, self.face_size)
        if focus:
            _image(canvas, (self.key, "focus"), BUTTON_FOCUS[accent], x, y, alpha * focus, 10, scale, self.face_size)
        elapsed = now - pressed_at
        if pressed_key == self.key and elapsed < 0.20:
            flash = smooth(elapsed / 0.06) * (1.0 - smooth((elapsed - 0.06) / 0.14))
            _image(canvas, (self.key, "flash"), BUTTON_FLASH[accent], x, y, alpha * flash, 11, scale, self.face_size)
        _image(canvas, (self.key, "sign"), self.label, x, y, alpha, 12, scale)


def draw_milliseconds(canvas, value, x, y, alpha, roll=(0.0, 1.0), compact=False):
    """
    将带符号的偏移值和毫秒单位作为一组居中，并对齐文字基线。
    """
    if value is None:
        text = u"—"
    else:
        text = u"%+d" % value if value > 0 else u"%d" % value
    number_glyphs, suffix = (SMALL_OFFSET_GLYPHS, SMALL_UNIT) if compact else (OFFSET_GLYPHS, UNIT)
    glyphs = [number_glyphs[char] for char in text]
    width = sum(glyph.advance for glyph in glyphs) + UNIT_GAP + suffix.advance
    left = x - width * 0.5
    key = "pause_milliseconds" if compact else "milliseconds"
    for index, glyph in enumerate(glyphs):
        _image(canvas, (key, index), glyph, left + glyph.width * 0.25, y + roll[0], alpha * roll[1])
        left += glyph.advance
    unit_y = y + (1.25 if compact else 7.0)
    _image(canvas, key + "_unit", suffix, left + UNIT_GAP + suffix.width * 0.25, unit_y, alpha, tint=MUTED)


class OffsetAdjustment(object):
    """
    让偏移控件共用焦点过渡和数值变动动画。
    """
    def __init__(self, buttons, compact=False):
        self.buttons = buttons
        self.compact = compact
        self.focus = tuple(Transition(0.12) for _ in buttons)
        self.reset_value()

    def reset_value(self):
        """
        切换面板时从当前偏移值开始，清除上一面板的滚动状态。
        """
        self.last_value = None
        self.roll = (0, 0.0)

    def draw(self, canvas, value, now, point, pressed, alpha, shift):
        """
        以按钮高度为基准居中排版，并在数值变化时播放滚动。
        """
        if self.last_value is not None and value != self.last_value:
            self.roll = (1 if value > self.last_value else -1, now)
        self.last_value = value
        direction, at = self.roll
        progress = 1.0 - (1.0 - unit((now - at) / 0.15)) ** 3 if direction else 1.0
        distance = 5.0 if self.compact else 10.0
        roll = (direction * distance * (1.0 - progress), progress)
        draw_milliseconds(
            canvas, value, WIDTH * 0.5 + shift, self.buttons[0].center[1] * HEIGHT, alpha, roll, self.compact,
        )

        for button, focus in zip(self.buttons, self.focus):
            focus.set(float(button.hit(point)), now)
            button.draw(canvas, alpha, shift, focus.value(now), pressed, now)


# endregion
