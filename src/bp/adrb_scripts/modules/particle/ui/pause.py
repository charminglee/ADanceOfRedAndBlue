# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


from ....common.constant import ScreenMode
from ....common.worlds import WORLD_CHARTS
from . import pause_atlas as art
from .atlas import song_label
from .timeline import smooth, unit
from .widgets import Button, centered


WIDTH, HEIGHT = 768.0, 512.0
WHITE = (1.0, 1.0, 1.0)
# 相机正对街机时，抵消粒子层比屏面更靠近相机造成的放大。
PERSPECTIVE_SCALE = 0.973
CLOSE_DURATION = 0.36
SHAKE_DURATION = 0.28
TOAST_DURATION = 1.6
CONTEXTS = {ScreenMode.SONGS: 1, ScreenMode.CALIBRATION: 2}
CARD_ACTIONS = ("map", "start_auto", "versus", "details", "exit")
MENU_ROWS = (0, 2, 3, 4)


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
    def __init__(self, key, bounds, label, surfaces, icon_row=None, enabled=True, action=None):
        super(PauseCard, self).__init__(key, bounds, label, action or key, enabled=enabled)
        self.surfaces = surfaces
        self.icon_row = icon_row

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

        if self.icon_row is None:
            _image(canvas, (self.key, "label"), self.label, x, y, alpha, 12, scale)
        else:
            ink = alpha if self.enabled else alpha * 0.38
            # 图标与名称组成一组，悬浮放大时也围绕卡片中心排布。
            gap = 6.0
            icon_size = 48.0 * (1.0 + 0.08 * focus)
            label_height = self.label.height * 0.5
            icon_y = y - (gap + label_height) * scale * 0.5
            label_y = y + (icon_size + gap) * scale * 0.5
            icon = art.ICONS[self.icon_row][frame]
            _image(canvas, (self.key, "icon"), icon, x, icon_y, ink, 12, scale, (icon_size, icon_size))
            _image(canvas, (self.key, "label"), self.label, x, label_y, ink, 12, scale)
            if not self.enabled:
                _image(canvas, (self.key, "lock"), art.LOCK, x + width * 0.5 - 16.0 * scale,
                       y - height * 0.5 + 18.0 * scale, alpha, 12, scale)

        if focus:
            perimeter = 2.0 * (width + height)
            distance = now % 1.6 / 1.6 * perimeter + width
            for index in range(2):
                dx, dy = _perimeter(width, height, distance + (1 - index) * perimeter * 0.5)
                _image(canvas, (self.key, "light", index), art.LIGHTS[3 + index],
                       x - width * 0.5 + dx, y - height * 0.5 + dy, alpha * focus, 13, scale)


def _card(index, count, row):
    """
    根据当前页的卡片数量居中排布，沿用各操作的图标、配色与锁定状态。
    """
    action = CARD_ACTIONS[row]
    enabled = action != "versus"
    accent = row % 2
    bounds = centered(0.5 + (index - (count - 1) * 0.5) * 0.177, 0.53, 0.158, 0.221)
    surfaces = (art.CARD_ART[accent], art.CARD_ART[4 + accent], art.CARD_ART[6 + accent])
    if not enabled:
        surfaces = (art.CARD_ART[2 + accent],)
    return PauseCard(action, bounds, art.CARD_LABELS[row], surfaces, row, enabled)


CARDS = tuple(_card(row, len(CARD_ACTIONS), row) for row in range(len(CARD_ACTIONS)))
MENU_CARDS = tuple(_card(index, len(MENU_ROWS), row) for index, row in enumerate(MENU_ROWS))
BACK = PauseCard("settings_back", centered(0.5, 0.61, 0.16, 0.15), art.BACK_LABEL, art.BACK_ART, action="back")


def is_pause_page(state):
    """
    从进入曲目到离开结算，统一使用暂停页。
    """
    return bool(state['chart'])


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
    _image(canvas, "pause_mask", art.MASK, 384.0, 256.0, alpha, 8, size=(728, 472))


def draw_heading(canvas, title, alpha, shift, drop=1.0, spread=1.0, diamond=1.0):
    """
    绘制错色标题和从中心展开的红蓝分隔线。
    """
    center = 384.0 + shift
    _image(canvas, (title, "title"), art.TITLES[title], center, 116.0 - 12.0 * (1.0 - drop), alpha * drop)
    if spread:
        _image(canvas, (title, "divider"), art.DIVIDER, center, 152.0, alpha, size=(224.0 * spread, 2.0))
        for index, direction in enumerate((-1, 1)):
            _image(canvas, (title, "cap", index), art.LIGHTS[index],
                   center + direction * 115.0 * spread, 152.0, alpha * spread, 10)
    _image(canvas, (title, "diamond"), art.LIGHTS[2], center, 152.0, alpha * diamond, 11)


def draw_context(canvas, state, chart, alpha, shift):
    """
    显示当前曲名及冻结的谱面进度，或尚未选曲时的页面状态。
    """
    center, y = 384.0 + shift, 174.0
    if not chart:
        _image(canvas, "pause_context", art.CONTEXTS[CONTEXTS.get(state['mode'], 0)], center, y, alpha)
        return

    name = next(name for name, path in WORLD_CHARTS[state['world']] if path == state['chart'])
    name_color = (242.0 / 255, 242.0 / 255, 235.0 / 255)
    if not state['interrupted']:
        _image(canvas, "pause_song", song_label(name), center, y, alpha, size=(256, 16), tint=name_color)
        return

    completion = (state['step'] - chart.first_step) * 100 // (chart.length - chart.first_step)
    digits = str(completion) + "%"
    # 曲名字图以整行居中存放，按 Terrarum 的半宽与全宽字估算拼接位置。
    title = name.decode("utf-8") if isinstance(name, bytes) else name
    name_width = min(256.0, sum(9.6 if ord(char) > 127 else 4.8 for char in title))
    glyph_advance = 5.40625
    suffix_width = 30.0 + len(digits) * glyph_advance + 56.40625
    start = center - (name_width + suffix_width) * 0.5
    _image(canvas, "pause_song", song_label(name), start + name_width * 0.5, y, alpha, size=(256, 16), tint=name_color)
    x = start + name_width
    _image(canvas, "progress_prefix", art.PROGRESS_PREFIX, x + 21.0, y, alpha)
    x += 30.0
    for index, digit in enumerate(digits):
        _image(canvas, ("progress", index), art.PROGRESS_DIGITS[digit], x + 4.5, y, alpha)
        x += glyph_advance
    _image(canvas, "progress_suffix", art.PROGRESS_SUFFIX, x + 42.5, y, alpha)


def draw_footer(canvas, index, alpha, shift, flash=0.0):
    """
    按当前页面显示底部提示。
    """
    tint = (1.0, 1.0 - 0.42 * flash, 1.0 - 0.35 * flash)
    _image(canvas, ("pause_footer", index), art.FOOTERS[index], 384.0 + shift, 407.0, alpha, tint=tint)


def draw_versus_toast(canvas, age, alpha):
    """
    点击多人对战卡片时短暂提示暂未开放。
    """
    fade = min(smooth(age / 0.18), 1.0 - smooth((age - TOAST_DURATION) / 0.18)) * alpha
    _image(canvas, "pause_toast", art.VERSUS_TOAST, 384.0, 370.0 + 8.0 * (1.0 - fade), fade, 14)
