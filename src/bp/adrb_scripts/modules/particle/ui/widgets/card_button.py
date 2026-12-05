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
from ..atlas import glow
from .button import Button
from .geometry import HEIGHT, WIDTH
from .image import draw_clipped_image
from .theme import WHITE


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

    def frame(self, key, region, alpha=1.0, depth=2):
        """
        用同一矩形绘制卡面的各层。
        """
        self.image(key, region, self.frame_rect, alpha, depth)

    def image(self, key, region, rect, alpha=1.0, depth=5, tint=WHITE):
        """
        在卡片相对坐标中放置一个图块。
        """
        x, y, width, height = rect
        bounds = (
            self.left + x * self.scale, self.top + y * self.scale, width * self.scale, height * self.scale,
        )
        draw_clipped_image(self.canvas, (self.key, key), region, bounds, self.alpha * alpha, depth, tint)

    def badge(self, key, badge, rect, alpha, depth):
        """
        为徽标底板叠加共用字形。
        """
        badge.draw(self.image, key, rect, alpha, depth)
