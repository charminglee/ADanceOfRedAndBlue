# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
以 768×512 设计坐标绘制校准文字、控件与采样反馈，场景继续绘制双球和轨道。
"""


import math

from ....arcade.calibration import CalibrationPhase
from ....arcade.config import CALIBRATION_OFFSET_BUTTONS, CALIBRATION_ORBIT_CENTER
from .. import animations
from ..atlas import SOLID, calibration_region
from ..texts import CALIBRATION_RANKS
from ..theme import (
    AXIS_ALPHA, CALIBRATION_RANK_TONES, OVERLOAD_MARK_ALPHA, SUCCESS, SegmentState, TextRole, Tone,
)
from ..widgets.divider import draw_divider
from ..widgets.image import draw_overlay_image
from ..widgets.keycap import draw_keycap
from ..widgets.label import Label, label
from ..widgets.milliseconds import draw_milliseconds
from ..widgets.offset_adjustment import OffsetAdjustment
from ..widgets.offset_button import OffsetButton
from ..widgets.segment_bar import draw_segment_bar


PANEL_LEFT = 388.0
PANEL_TOP = 156.0
PANEL_CENTER = 491.0
PANEL_RIGHT = 594.0
ORBIT_X = CALIBRATION_ORBIT_CENTER[0] * 768.0
ORBIT_Y = CALIBRATION_ORBIT_CENTER[1] * 512.0
ORBIT_RADIUS = 0.168 * 512.0


TITLE = label("calibration", 104, 48, TextRole.TITLE)
START_PREFIX = label("press_key", 40, 28, TextRole.BODY, align=1.0)
SPACE_KEY = label("space_key", 40, 24, TextRole.BODY)
START_ACTION = label("calibration_start", 80, 28, TextRole.BODY, align=0.0)
MOBILE_START = label("calibration_start_mobile", 120, 28, TextRole.MUTED)
OFFSET_TIP = label("calibration_offset_tip", 420, 20, TextRole.CAPTION)
MARKS = (calibration_region(468, 20, 9, 9), calibration_region(484, 20, 9, 9))
OUTLIER_PIP = calibration_region(500, 20, 10, 10)
SEGMENT_REGIONS = {SegmentState.OUTLIER: OUTLIER_PIP}
HEADS = {
    CalibrationPhase.SAMPLING: label("calibration_sampling", 206, 30, TextRole.SUBTITLE, align=0.0),
    CalibrationPhase.COMPLETE: label("calibration_complete", 206, 30, TextRole.SUBTITLE, align=0.0, tone=Tone.SUCCESS),
    CalibrationPhase.OVERLOAD: label("calibration_overload", 206, 30, TextRole.SUBTITLE, align=0.0, tone=Tone.FAULT),
    CalibrationPhase.OBSERVING: label("calibration_observing", 206, 30, TextRole.SUBTITLE, align=0.0, tone=Tone.MUTED),
}
OVERLOAD_TIPS = tuple(
    label(key, 260, 22, TextRole.MUTED, align=0.0)
    for key in ("calibration_overload_tip", "calibration_single_press")
)
OFFSET_LABELS = tuple(label(key, 96, 22, TextRole.MUTED, align=0.0) for key in ("average_offset", "input_offset"))
STABILITY = label("stability", 96, 22, TextRole.MUTED, align=0.0)
COUNT_PREFIX = label("samples", 40, 22, TextRole.MUTED, align=0.0)
COUNT_SUFFIX = label("sample_limit", 40, 22, TextRole.MUTED, align=0.0)
COUNT_DIGITS = tuple(Label(str(index), 12, 22, TextRole.BODY, align=0.0) for index in range(10))
RANKS = tuple(
    Label(rank, 32, 36, TextRole.SUBTITLE, align=1.0, tone=tone)
    for rank, tone in zip(CALIBRATION_RANKS, CALIBRATION_RANK_TONES)
)
OFFSET_BUTTONS = tuple(
    OffsetButton(("offset", delta), bounds, delta, "calibration_offset")
    for delta, bounds in CALIBRATION_OFFSET_BUTTONS
)


def _place(canvas, key, region, left, top, alpha):
    """
    用设计稿左上角坐标放置字图。
    """
    draw_overlay_image(canvas, key, region, left + region.width * 0.25, top + region.height * 0.25, alpha)


def _draw_header(canvas, age, alpha):
    """
    准备页使用与暂停页相同的错色标题、分隔线和红蓝端点。
    """
    drop, title_offset, spread, diamond, _ = animations.MENU_HEADING(age)
    _place(canvas, "calibration_title", TITLE, 332.0, 92.0 + title_offset, alpha * drop)

    draw_divider(
        draw_overlay_image, canvas, ("calibration_divider", ("calibration_cap",), "calibration_diamond"),
        384.0, 152.0, alpha, spread, diamond, 9,
    )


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
        self.adjustment = OffsetAdjustment(OFFSET_BUTTONS, "milliseconds")

    def draw(self, canvas, calibration, now, point, pressed, keyboard=True, mobile=False):
        """
        先同步采样反馈，再按当前面板的入场或退场姿态绘制。
        """
        phase = calibration[0] if calibration else CalibrationPhase.OBSERVING
        if phase != self.phase:
            self.previous = self.current
            self.phase = phase
            self.changed_at = now
            self.enter_at = now if self.previous is None else now + animations.PANEL_FADE_OUT.duration
            self.adjustment.reset_value()
        elif phase == CalibrationPhase.SAMPLING and calibration[5] != self.current[5]:
            self.sample_at = now

        # 标记跟随原轨道，面板动画不改变它们的参考点。
        elapsed = now - self.drawn_at if self.current is not None else 0.0
        self.current = calibration
        self.drawn_at = now
        if phase in (CalibrationPhase.SAMPLING, CalibrationPhase.COMPLETE, CalibrationPhase.OVERLOAD):
            self._draw_samples(canvas, calibration, now, elapsed)

        if now < self.enter_at:
            alpha = animations.PANEL_FADE_OUT(self.enter_at - now)
            self._draw_panel(canvas, self.previous, now, 1.0, alpha, 0.0, point, pressed, keyboard, mobile)
            return
        self.previous = None
        alpha, shift = animations.PANEL_SLIDE_IN(now - self.enter_at)
        self._draw_panel(canvas, calibration, now, now - self.changed_at, alpha, shift, point, pressed, keyboard, mobile)

    def _draw_panel(self, canvas, calibration, now, age, alpha, shift, point, pressed, keyboard, mobile):
        """
        准备页独立居中，其他阶段共用右侧面板的布局。
        """
        phase = calibration[0] if calibration else CalibrationPhase.OBSERVING
        if phase == CalibrationPhase.READY:
            _draw_header(canvas, age, alpha)
            self.adjustment.draw(canvas, calibration[1], now, point, pressed, alpha, shift)
            draw_overlay_image(canvas, "calibration_offset_tip", OFFSET_TIP, 384.0 + shift, 320.0, alpha)
            y = 450.0
            if keyboard:
                # 两侧文字按实际字宽居中，键帽沿用快捷键提示的灰蓝边框和加厚底边。
                x = 384.0 + shift + (START_PREFIX.advance - START_ACTION.advance) * 0.5
                draw_overlay_image(canvas, "start_prefix", START_PREFIX, x - 46.0, y, alpha)
                draw_keycap(canvas, "space_key", SPACE_KEY, x, y, alpha, 40.0, 24.0)
                draw_overlay_image(canvas, "start_action", START_ACTION, x + 66.0, y, alpha)
            elif mobile:
                draw_overlay_image(canvas, "mobile_start", MOBILE_START, 384.0 + shift, y, alpha)
            return

        if phase == CalibrationPhase.OVERLOAD:
            shift += animations.REJECTION_SHAKE(age)
        left = PANEL_LEFT + shift
        _place(canvas, "calibration_head", HEADS[phase], left, PANEL_TOP, alpha)
        if phase == CalibrationPhase.SAMPLING:
            self._draw_progress(canvas, calibration[5], left, alpha)
        if phase in (CalibrationPhase.SAMPLING, CalibrationPhase.COMPLETE):
            complete = phase == CalibrationPhase.COMPLETE
            measured = complete or len(calibration[5]) >= 4
            _place(canvas, "calibration_offset", OFFSET_LABELS[complete], left, 245.0, alpha)
            draw_milliseconds(
                canvas, "milliseconds", calibration[1] if measured else None, PANEL_CENTER + shift, 293.0, alpha,
            )
            _place(canvas, "calibration_stability", STABILITY, left, 332.0, alpha)
            rank = calibration[2] if measured else 6
            _place(canvas, "rank_value", RANKS[rank], PANEL_RIGHT + shift - 32.0, 325.0, alpha)
        elif phase == CalibrationPhase.OVERLOAD:
            for index, region in enumerate(OVERLOAD_TIPS):
                _place(canvas, ("overload_tip", index), region, left, 199.0 + index * 25.0, alpha)

    @staticmethod
    def _draw_progress(canvas, samples, left, alpha):
        """
        用十五格进度区分有效样本与离群样本。
        """
        top = 192.0
        _place(canvas, "sample_prefix", COUNT_PREFIX, left, top, alpha)
        x = left + COUNT_PREFIX.advance + 4.0
        for index, digit in enumerate(str(len(samples))):
            glyph = COUNT_DIGITS[int(digit)]
            _place(canvas, ("sample_count", index), glyph, x, top, alpha)
            x += glyph.advance
        _place(canvas, "sample_limit", COUNT_SUFFIX, x + 4.0, top, alpha)
        states = [SegmentState.OUTLIER if outlier else SegmentState.FILLED for _, outlier in samples[:15]]
        states.extend([SegmentState.EMPTY] * (15 - len(states)))
        draw_segment_bar(canvas, "sample_pip", states, left + 5.0, 228.0, 14.0, (10.0, 10.0), alpha, SEGMENT_REGIONS)

    def _draw_samples(self, canvas, calibration, now, elapsed):
        """
        显示青色平均轴和采样点，沿用着色器的中心与半径。
        """
        phase = calibration[0]
        samples = calibration[5]
        self.axis_angle = animations.follow(self.axis_angle, calibration[4], elapsed, animations.AXIS_RESPONSE)
        if len(samples) >= 4 and phase != CalibrationPhase.OVERLOAD:
            dx = ORBIT_RADIUS * math.cos(self.axis_angle)
            dy = -ORBIT_RADIUS * math.sin(self.axis_angle)
            for index in range(-8, 9):
                # 粒子在屏面前方，跳过会落在原中心球体上的点。
                if abs(index) < 3:
                    continue
                fraction = index / 8.0
                draw_overlay_image(
                    canvas, ("average_axis", index), SOLID, ORBIT_X + dx * fraction, ORBIT_Y + dy * fraction,
                    AXIS_ALPHA, size=(3.0, 3.0), tint=SUCCESS,
                )
        alpha = OVERLOAD_MARK_ALPHA if phase == CalibrationPhase.OVERLOAD else 1.0
        for index, (angle, outlier) in enumerate(samples):
            x = ORBIT_X + ORBIT_RADIUS * math.cos(angle)
            y = ORBIT_Y - ORBIT_RADIUS * math.sin(angle)
            scale = 1.0
            if index == len(samples) - 1 and phase == CalibrationPhase.SAMPLING:
                scale = animations.rebound_scale(now - self.sample_at)
            draw_overlay_image(canvas, ("mark", index), MARKS[outlier], x, y, alpha, 10, scale)
