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
用设计矩形组合可按压卡片的卡面、命中区域和内容。
"""


from .. import animations
from ..atlas import SOLID, glow
from ..theme import Surface, Tone, surface_color, tone_color
from .button import Button
from .geometry import HEIGHT, WIDTH
from .glow_frame import draw_glow_frame
from .image import draw_clipped_image
from .number import layout_number_row


class CardButton(Button):
    """
    用同一矩形定位卡面和命中区域。皮肤依次提供常态、悬停、闪光和可选的禁用卡面。
    """
    def __init__(self, key, rect, skin, action, value=None, enabled=True):
        x, y, width, height = rect
        bounds = x / WIDTH, y / HEIGHT, (x + width) / WIDTH, (y + height) / HEIGHT
        super(CardButton, self).__init__(key, bounds, None, action, value, enabled=enabled)
        self.rect = rect
        self.skin = (skin[0], glow(skin[1]), glow(skin[2])) + skin[3:]

    def pose(self, canvas, point, now, alpha, focus, pressed, offset=0.0, scale=1.0):
        """
        将悬停、按压回弹和闪光应用到卡面及其内容。
        """
        if self.key not in focus:
            focus[self.key] = animations.Transition(animations.FOCUS_DURATION)
        hover = focus[self.key]
        hover.set(float(self.enabled and self.hit(point)), now)
        press_at = pressed[1] if pressed[0] == self.key else None
        press_scale, flash = animations.press_pose(press_at, now)
        return CardPose(canvas, self, alpha, offset, scale * press_scale, hover.value(now), flash)


class CardPose(object):
    """
    让卡面与卡片内部的图块共用同一组动画变换。
    """
    def __init__(self, canvas, button, alpha, offset, scale, focus, flash):
        self.canvas = canvas
        self.key = button.key
        self.alpha = alpha
        self.scale = scale
        left, top, width, height = button.rect
        self.left = left + offset + width * (1.0 - scale) * 0.5
        lift, self.icon_scale = animations.focus_pose(focus)
        self.top = top + lift + height * (1.0 - scale) * 0.5

        skin = button.skin
        self.frame_rect = (-12, -12, width + 24, height + 24)
        variant = 3 if not button.enabled and len(skin) > 3 else 0
        self.frame("face", skin[variant], depth=2)
        self.frame("hover", skin[1], focus, depth=3)
        self.frame("flash", skin[2], flash, depth=4)

    def _place(self, key, region, rect, alpha=1.0, depth=5, tint=None):
        """
        在卡片相对坐标中放置带可选主题颜色的图块或文字。
        """
        x, y, width, height = rect
        bounds = (
            self.left + x * self.scale, self.top + y * self.scale, width * self.scale, height * self.scale,
        )
        draw_clipped_image(self.canvas, (self.key, key), region, bounds, self.alpha * alpha, depth, tint)

    def frame(self, key, region, alpha=1.0, depth=2):
        """
        用同一矩形绘制卡面的各层。
        """
        self._place(key, region, self.frame_rect, alpha, depth)

    def image(self, key, region, rect, alpha=1.0, depth=5):
        """
        在卡片相对坐标中放置图块或自带主题色的文字。
        """
        self._place(key, region, rect, alpha, depth)

    def text(self, key, label, rect, alpha=1.0, depth=6, tone=None):
        """
        在卡片相对坐标中放置文字，可按语义色调覆写字色。
        """
        tint = None if tone is None else tone_color(tone)
        self._place(key, label, rect, alpha, depth, tint)

    def surface(self, key, rect, surface, alpha=1.0, depth=5):
        """
        在卡片相对坐标中绘制主题语义纯色块。
        """
        self._place(key, SOLID, rect, alpha, depth, surface_color(surface))

    def outline(self, key, rect, surface=Surface.MUTED_OUTLINE, alpha=1.0, depth=6):
        """
        在卡片相对坐标中绘制 1 像素空心矩形框。
        """
        left, top, width, height = rect
        tint = surface_color(surface)
        edges = (
            (left, top, width, 1),
            (left, top + height - 1, width, 1),
            (left, top + 1, 1, height - 2),
            (left + width - 1, top + 1, 1, height - 2),
        )
        for index, edge in enumerate(edges):
            self._place((key, index), SOLID, edge, alpha, depth, tint)

    def glow_frame(self, key, rect, now, variant, phase_offset=0.0, alpha=1.0, depth=6.0):
        """
        在卡片相对坐标中按成就变体绘制流光边框。
        """
        def place(part_key, region, part_rect, tint, opacity=1.0, layer=depth):
            """
            将流光边框各图元换算到卡片局部坐标系并提交绘制。
            """
            self._place(part_key, region, part_rect, alpha * opacity, layer, tint)

        draw_glow_frame(place, key, rect, now, variant, phase_offset, depth)

    def number_row(self, key, text, left, top, alpha=1.0, depth=6, tone=Tone.MUTED):
        """
        在卡片相对坐标中沿同一行排版语义着色的数字与标点。
        """
        tint = tone_color(tone)
        for index, glyph, rect in layout_number_row(text, left, top):
            self._place((key, index), glyph, rect, alpha, depth, tint)

    def badge(self, key, badge, rect, alpha, depth):
        """
        为徽标底板叠加共用字形。
        """
        badge.draw(self.image, key, rect, alpha, depth)
