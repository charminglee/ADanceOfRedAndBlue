# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-02
#  ⠀
# =================================================


"""
以 768×512 设计坐标绘制校准文字、控件与采样反馈，场景继续绘制双球和轨道。
"""


import math

from ...arcade.calibration import CalibrationPhase
from ...arcade.config import CALIBRATION_OFFSET_BUTTONS, CALIBRATION_ORBIT_CENTER
from .atlas import Atlas, Region, SOLID, glow
from .font_layout import FONT_SIZE
from .pause import DIVIDER, LIGHTS, WHITE, _image, _perimeter, shake_offset
from .texts import CALIBRATION_RANKS
from .timeline import Transition, press_scale, smooth, unit
from .widgets import BODY_SIZE, GLYPHS, SUBTITLE_SIZE, TITLE_SIZE, Button, Label, label


ATLAS = Atlas("nuoyan:adrb_ui_calibration", 1024, 512)
PANEL_LEFT = 388.0
PANEL_TOP = 156.0
PANEL_CENTER = 491.0
PANEL_RIGHT = 594.0
ORBIT_X = CALIBRATION_ORBIT_CENTER[0] * 768.0
ORBIT_Y = CALIBRATION_ORBIT_CENTER[1] * 512.0
ORBIT_RADIUS = 0.168 * 512.0
INK = (242.0 / 255, 242.0 / 255, 235.0 / 255)
TEAL = (102.0 / 255, 219.0 / 255, 176.0 / 255)
EMPTY_PIP = (34.0 / 255, 41.0 / 255, 56.0 / 255)
EXIT_DURATION = 0.12
ENTER_DURATION = 0.20


def _region(x, y, width, height):
    """
    按设计像素读取 2 倍分辨率的透明字图。
    """
    return Region(ATLAS, x * 2, y * 2, width * 2, height * 2)


TITLE = label("calibration", 104, 48, TITLE_SIZE, shadow=True)
START_PREFIX = label("press_key", 40, 28, BODY_SIZE, align=1.0)
SPACE_KEY = label("space_key", 40, 24, BODY_SIZE)
START_ACTION = label("calibration_start", 80, 28, BODY_SIZE, align=0.0)
MOBILE_START = label("calibration_start_mobile", 120, 28, BODY_SIZE)
BUTTON_FACE = _region(108, 0, 68, 68)
BUTTON_FOCUS = tuple(glow(_region(x, 0, 68, 68)) for x in (180, 252))
BUTTON_FLASH = tuple(glow(_region(x, 0, 68, 68)) for x in (324, 396))
MARKS = (_region(468, 20, 9, 9), _region(484, 20, 9, 9))
OUTLIER_PIP = _region(500, 20, 10, 10)
HEADS = {
    CalibrationPhase.SAMPLING: (label("calibration_sampling", 206, 30, SUBTITLE_SIZE, align=0.0), INK),
    CalibrationPhase.COMPLETE: (label("calibration_complete", 206, 30, SUBTITLE_SIZE, align=0.0), TEAL),
    CalibrationPhase.OVERLOAD: (label("calibration_overload", 206, 30, SUBTITLE_SIZE, align=0.0), (0.85, 0.35, 1.0)),
    CalibrationPhase.OBSERVING: (label("calibration_observing", 206, 30, SUBTITLE_SIZE, align=0.0), (0.62, 0.69, 0.75)),
}
OVERLOAD_TIPS = tuple(
    label(key, 260, 22, BODY_SIZE, align=0.0)
    for key in ("calibration_overload_tip", "calibration_single_press")
)
OFFSET_LABELS = tuple(label(key, 96, 22, BODY_SIZE, align=0.0) for key in ("average_offset", "input_offset"))
STABILITY = label("stability", 96, 22, BODY_SIZE, align=0.0)
COUNT_PREFIX = label("samples", 40, 22, BODY_SIZE, align=0.0)
COUNT_SUFFIX = label("sample_limit", 40, 22, BODY_SIZE, align=0.0)
COUNT_DIGITS = tuple(Label(str(index), 12, 22, BODY_SIZE, align=0.0) for index in range(10))
RANKS = tuple(Label(rank, 32, 36, SUBTITLE_SIZE, align=1.0) for rank in CALIBRATION_RANKS)
RANK_TINTS = ((0.62, 0.69, 0.75),) * 3 + (INK, (0.50, 0.74, 0.92), INK, (0.62, 0.69, 0.75))
OFFSET_GLYPHS = {glyph: Label(glyph, 40, 44, TITLE_SIZE, align=0.0) for glyph in u"+-0123456789—"}
UNIT = label("milliseconds", 26, 44, BODY_SIZE, align=0.0)
UNIT_GAP = 4.0
MUTED = (0.62, 0.69, 0.75)


def _offset_label(delta):
    """
    两个十毫秒按钮共用数字位置，并对齐符号的可见左缘。
    """
    if delta != 10:
        return Label("%+d" % delta, 44, 44, SUBTITLE_SIZE)
    text = Label("-10", 44, 44, SUBTITLE_SIZE)
    _, left, top, right, bottom = text.placements[0]
    # 字体图集中，加号的首列笔画比减号靠右 3 像素。
    bearing = 3.0 * SUBTITLE_SIZE / FONT_SIZE
    text.placements[0] = (GLYPHS[u"+"], left - bearing, top, right - bearing, bottom)
    return text


OFFSET_BUTTONS = tuple(
    Button(("offset", delta), bounds, (_offset_label(delta), 44.0 / 768.0, 44.0 / 512.0),
           "calibration_offset", delta)
    for delta, bounds in CALIBRATION_OFFSET_BUTTONS
)


def _place(canvas, key, region, left, top, alpha, tint=WHITE):
    """
    用设计稿左上角坐标放置字图。
    """
    _image(canvas, key, region, left + region.width * 0.25, top + region.height * 0.25, alpha, tint=tint)


def _ease_out(value):
    """
    在停止前衰减入场位移。
    """
    return 1.0 - (1.0 - unit(value)) ** 3


def _milliseconds(canvas, value, x, y, alpha, roll=(0.0, 1.0)):
    """
    用字形的实际进位将偏移值和毫秒单位作为一组居中。
    """
    if value is None:
        text = u"—"
    else:
        text = u"%+d" % value if value > 0 else u"%d" % value
    glyphs = [OFFSET_GLYPHS[char] for char in text]
    width = sum(glyph.advance for glyph in glyphs) + UNIT_GAP + UNIT.advance
    left = x - width * 0.5
    for index, glyph in enumerate(glyphs):
        _place(canvas, ("milliseconds", index), glyph, left, y + roll[0], alpha * roll[1])
        left += glyph.advance
    _place(canvas, "milliseconds_unit", UNIT, left + UNIT_GAP, y + 7.0, alpha, MUTED)


def _draw_header(canvas, age, alpha):
    """
    准备页使用与暂停页相同的错色标题、分隔线和红蓝端点。
    """
    drop = _ease_out((age - 0.04) / 0.30)
    _place(canvas, "calibration_title", TITLE, 332.0, 92.0 - 12.0 * (1.0 - drop), alpha * drop)
    spread = _ease_out((age - 0.08) / 0.32)
    if spread:
        _image(canvas, "calibration_divider", DIVIDER, 384.0, 152.0, alpha, size=(224.0 * spread, 2.0))
        for index, direction in enumerate((-1, 1)):
            _image(canvas, ("calibration_cap", index), LIGHTS[index],
                   384.0 + direction * 115.0 * spread, 152.0, alpha * spread, 10)
    _image(canvas, "calibration_diamond", LIGHTS[2], 384.0, 152.0, alpha * smooth((age - 0.26) / 0.20), 11)


class CalibrationUI(object):
    """
    在同一组屏内坐标上切换校准阶段，并跟踪输入反馈。
    """
    def __init__(self):
        self.current = None
        self.previous = None
        self.phase = None
        self.changed_at = 0.0
        self.enter_at = 0.0
        self.drawn_at = 0.0
        self.sample_at = 0.0
        self.axis_angle = 0.0
        self.offset_roll = (0, 0.0)
        self.focus = tuple(Transition(0.12) for _ in OFFSET_BUTTONS)

    def draw(self, canvas, calibration, now, point, pressed, keyboard=True, mobile=False):
        """
        先同步采样反馈，再按当前面板的入场或退场姿态绘制。
        """
        phase = calibration[0] if calibration else CalibrationPhase.OBSERVING
        if phase != self.phase:
            self.previous = self.current
            self.phase = phase
            self.changed_at = now
            self.enter_at = now if self.previous is None else now + EXIT_DURATION
            self.offset_roll = (0, now)
        elif phase == CalibrationPhase.READY and calibration[1] != self.current[1]:
            self.offset_roll = (1 if calibration[1] > self.current[1] else -1, now)
        elif phase == CalibrationPhase.SAMPLING and calibration[5] != self.current[5]:
            self.sample_at = now

        # 标记跟随原轨道，面板动画不改变它们的参考点。
        elapsed = now - self.drawn_at if self.current is not None else 0.0
        self.current = calibration
        self.drawn_at = now
        if phase in (CalibrationPhase.SAMPLING, CalibrationPhase.COMPLETE, CalibrationPhase.OVERLOAD):
            self._draw_samples(canvas, calibration, now, elapsed)

        if now < self.enter_at:
            self._draw_panel(canvas, self.previous, now, 1.0, unit((self.enter_at - now) / EXIT_DURATION),
                             0.0, point, pressed, keyboard, mobile)
            return
        self.previous = None
        arrival = _ease_out((now - self.enter_at) / ENTER_DURATION)
        self._draw_panel(canvas, calibration, now, now - self.changed_at, arrival,
                         12.0 * (1.0 - arrival), point, pressed, keyboard, mobile)

    def _draw_panel(self, canvas, calibration, now, age, alpha, shift, point, pressed, keyboard, mobile):
        """
        准备页独立居中，其他阶段共用右侧面板的布局。
        """
        phase = calibration[0] if calibration else CalibrationPhase.OBSERVING
        if phase == CalibrationPhase.READY:
            _draw_header(canvas, age, alpha)
            direction, at = self.offset_roll
            roll = _ease_out((now - at) / 0.15) if direction else 1.0
            _milliseconds(canvas, calibration[1], 384.0 + shift, 224.0, alpha, (direction * 10.0 * (1.0 - roll), roll))
            self._draw_buttons(canvas, point, pressed, now, alpha, shift)
            y = 344.0
            if keyboard:
                # 两侧文字按实际字宽居中，键帽沿用快捷键提示的灰蓝边框和加厚底边。
                x = 384.0 + shift + (START_PREFIX.advance - START_ACTION.advance) * 0.5
                _image(canvas, "start_prefix", START_PREFIX, x - 46.0, y, alpha, tint=MUTED)
                _image(canvas, "space_key_edge", SOLID, x, y, alpha, size=(40.0, 24.0), tint=(0.396, 0.447, 0.529))
                _image(canvas, "space_key_face", SOLID, x, y - 1.0, alpha, 10, size=(36.0, 18.0),
                       tint=(0.094, 0.118, 0.161))
                _image(canvas, "space_key", SPACE_KEY, x, y - 1.0, alpha, 11, tint=INK)
                _image(canvas, "start_action", START_ACTION, x + 66.0, y, alpha, tint=MUTED)
            elif mobile:
                _image(canvas, "mobile_start", MOBILE_START, 384.0 + shift, y, alpha, tint=MUTED)
            return

        if phase == CalibrationPhase.OVERLOAD:
            shift += shake_offset(age)
        left = PANEL_LEFT + shift
        heading, tint = HEADS[phase]
        _place(canvas, "calibration_head", heading, left, PANEL_TOP, alpha, tint)
        if phase == CalibrationPhase.SAMPLING:
            self._draw_progress(canvas, calibration[5], left, alpha)
        if phase in (CalibrationPhase.SAMPLING, CalibrationPhase.COMPLETE):
            complete = phase == CalibrationPhase.COMPLETE
            measured = complete or len(calibration[5]) >= 4
            _place(canvas, "calibration_offset", OFFSET_LABELS[complete], left, 245.0, alpha, MUTED)
            _milliseconds(canvas, calibration[1] if measured else None, PANEL_CENTER + shift, 271.0, alpha)
            _place(canvas, "calibration_stability", STABILITY, left, 332.0, alpha, MUTED)
            rank = calibration[2] if measured else 6
            _place(canvas, "rank_value", RANKS[rank], PANEL_RIGHT + shift - 32.0, 325.0, alpha, RANK_TINTS[rank])
        elif phase == CalibrationPhase.OVERLOAD:
            for index, region in enumerate(OVERLOAD_TIPS):
                _place(canvas, ("overload_tip", index), region, left, 199.0 + index * 25.0, alpha, MUTED)

    @staticmethod
    def _draw_progress(canvas, samples, left, alpha):
        """
        用十五格进度区分有效样本与离群样本。
        """
        top = 192.0
        _place(canvas, "sample_prefix", COUNT_PREFIX, left, top, alpha, MUTED)
        x = left + COUNT_PREFIX.advance + 4.0
        for index, digit in enumerate(str(len(samples))):
            glyph = COUNT_DIGITS[int(digit)]
            _place(canvas, ("sample_count", index), glyph, x, top, alpha)
            x += glyph.advance
        _place(canvas, "sample_limit", COUNT_SUFFIX, x + 4.0, top, alpha, MUTED)
        for index in range(15):
            x = left + 5.0 + index * 14.0
            if index < len(samples) and samples[index][1]:
                _image(canvas, ("sample_pip", index), OUTLIER_PIP, x, 228.0, alpha)
            else:
                tint = INK if index < len(samples) else EMPTY_PIP
                _image(canvas, ("sample_pip", index), SOLID, x, 228.0, alpha, size=(10.0, 10.0), tint=tint)

    def _draw_samples(self, canvas, calibration, now, elapsed):
        """
        显示青色平均轴和采样点，沿用着色器的中心与半径。
        """
        phase = calibration[0]
        samples = calibration[5]
        self.axis_angle += (calibration[4] - self.axis_angle) * (1.0 - math.exp(-elapsed / 0.08))
        if len(samples) >= 4 and phase != CalibrationPhase.OVERLOAD:
            dx = ORBIT_RADIUS * math.cos(self.axis_angle)
            dy = -ORBIT_RADIUS * math.sin(self.axis_angle)
            for index in range(-8, 9):
                # 粒子在屏面前方，跳过会落在原中心球体上的点。
                if abs(index) < 3:
                    continue
                fraction = index / 8.0
                _image(canvas, ("average_axis", index), SOLID, ORBIT_X + dx * fraction, ORBIT_Y + dy * fraction,
                       0.75, size=(3.0, 3.0), tint=TEAL)
        alpha = 0.35 if phase == CalibrationPhase.OVERLOAD else 1.0
        for index, (angle, outlier) in enumerate(samples):
            x = ORBIT_X + ORBIT_RADIUS * math.cos(angle)
            y = ORBIT_Y - ORBIT_RADIUS * math.sin(angle)
            scale = 1.0
            if index == len(samples) - 1 and phase == CalibrationPhase.SAMPLING:
                progress = unit((now - self.sample_at) / 0.18)
                scale = (
                    1.35 * _ease_out(progress / 0.60) if progress < 0.60
                    else 1.35 - 0.35 * smooth((progress - 0.60) / 0.40)
                )
            _image(canvas, ("mark", index), MARKS[outlier], x, y, alpha, 10, scale)

    def _draw_buttons(self, canvas, point, pressed, now, alpha, shift):
        """
        加减按钮共用刻角边框，命中后播放浮起、环绕光点与按压反馈。
        """
        pressed_key, pressed_at = pressed
        for index, button in enumerate(OFFSET_BUTTONS):
            focus = self.focus[index]
            accent = int(button.value > 0)
            focus.set(float(button.hit(point)), now)
            lit = focus.value(now)
            left, top, right, bottom = button.bounds
            x = (left + right) * 384.0 + shift
            y = (top + bottom) * 256.0 - 4.0 * lit
            elapsed = now - pressed_at
            scale = press_scale(now, pressed_at) if pressed_key == button.key else 1.0
            _image(canvas, (button.key, "face"), BUTTON_FACE, x, y, alpha, 9, scale)
            if lit:
                _image(canvas, (button.key, "focus"), BUTTON_FOCUS[accent], x, y, alpha * lit, 10, scale)
            if pressed_key == button.key and elapsed < 0.20:
                flash = smooth(elapsed / 0.06) * (1.0 - smooth((elapsed - 0.06) / 0.14))
                _image(canvas, (button.key, "flash"), BUTTON_FLASH[accent], x, y, alpha * flash, 11, scale)
            _image(canvas, (button.key, "sign"), button.label[0], x, y, alpha, 12, scale)
            if lit:
                size = 44.0 * scale
                distance = now % 1.6 / 1.6 * 4.0 * size + size
                for dot in range(2):
                    dx, dy = _perimeter(size, size, distance + (1 - dot) * 2.0 * size)
                    _image(canvas, (button.key, "light", dot), LIGHTS[3 + dot],
                           x - size * 0.5 + dx, y - size * 0.5 + dy, alpha * lit, 13, scale)
