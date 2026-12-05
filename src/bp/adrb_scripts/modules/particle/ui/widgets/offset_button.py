# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Copyright (c) 2026 Nuoyan
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
绘制带正负步长和按压反馈的偏移调节按钮。
"""


from .. import animations
from ..atlas import calibration_region, glow
from ..font_layout import FONT_SIZE
from ..theme import BODY_SIZE, SUBTITLE_SIZE, TextRole
from .button import Button
from .geometry import HEIGHT, WIDTH
from .image import draw_overlay_image
from .label import GLYPHS, Label


BUTTON_FACE = calibration_region(108, 0, 68, 68)
BUTTON_FOCUS = tuple(glow(calibration_region(x, 0, 68, 68)) for x in (180, 252))
BUTTON_FLASH = tuple(glow(calibration_region(x, 0, 68, 68)) for x in (324, 396))


class OffsetButton(Button):
    """
    绑定步长、命中区域和刻角按键反馈。
    """
    def __init__(self, key, bounds, delta, action, compact=False):
        role = TextRole.BODY if compact else TextRole.SUBTITLE
        size = BODY_SIZE if compact else SUBTITLE_SIZE
        sign = Label("-10" if delta == 10 else "%+d" % delta, 44, 44, role)
        if delta == 10:
            # 十毫秒按钮共用数字位置，对齐加减号的可见左缘。
            _, left, top, right, bottom = sign.placements[0]
            bearing = 3.0 * size / FONT_SIZE
            sign.placements[0] = (GLYPHS[u"+"], left - bearing, top, right - bearing, bottom)
        super(OffsetButton, self).__init__(key, bounds, sign, action, delta)
        # 图集中的 68 像素包含四周留白，实际按钮面为 44 像素。
        face_size = (bounds[2] - bounds[0]) * WIDTH * (68.0 / 44.0)
        self.face_size = (face_size, face_size)

    def draw(self, canvas, alpha, shift, focus, pressed, now):
        """
        绘制按钮面、焦点光与按压反馈，文字沿用主题密度字号。
        """
        x, y = self.center
        x = x * WIDTH + shift
        lift, _ = animations.focus_pose(focus)
        y = y * HEIGHT + lift
        pressed_key, pressed_at = pressed
        scale, flash = animations.press_pose(pressed_at if pressed_key == self.key else None, now)
        accent = int(self.value > 0)
        draw_overlay_image(canvas, (self.key, "face"), BUTTON_FACE, x, y, alpha, 9, scale, self.face_size)
        if focus:
            draw_overlay_image(
                canvas, (self.key, "focus"), BUTTON_FOCUS[accent], x, y, alpha * focus, 10, scale, self.face_size,
            )
        if pressed_key == self.key and now - pressed_at < animations.PRESS_FLASH_DURATION:
            draw_overlay_image(
                canvas, (self.key, "flash"), BUTTON_FLASH[accent], x, y, alpha * flash, 11, scale, self.face_size,
            )
        draw_overlay_image(canvas, (self.key, "sign"), self.label, x, y, alpha, 12, scale)
