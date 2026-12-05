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
绘制带有焦点光、可选图标和锁定标记的菜单卡片。
"""


from .. import animations
from ..atlas import glow
from ..theme import DISABLED_ALPHA
from .button import Button
from .geometry import HEIGHT, WIDTH
from .image import draw_overlay_image


class MenuCard(Button):
    """
    绑定菜单卡片的画面、命中区域和图标序列。
    """
    def __init__(self, key, bounds, label, surfaces, icon_frames=(), enabled=True, action=None, lock=None):
        super(MenuCard, self).__init__(key, bounds, label, action or key, enabled=enabled)
        self.surfaces = surfaces[:1] + tuple(glow(region) for region in surfaces[1:])
        self.icon_frames = icon_frames
        self.lock = lock

    def draw(self, canvas, alpha, shift, offset, scale, focus, flash, frame):
        """
        使卡面、文字和图标共用位置及缩放。
        """
        left, top, right, bottom = self.bounds
        x = (left + right) * WIDTH * 0.5 + shift
        lift, icon_scale = animations.focus_pose(focus)
        y = (top + bottom) * HEIGHT * 0.5 + offset + lift
        width, height = (right - left) * WIDTH * scale, (bottom - top) * HEIGHT * scale
        face_width = (right - left) * WIDTH + 24.0
        shadow_y = y - height * 0.5 - 12.0 * scale + self.surfaces[0].height * 0.25 * scale
        for index, opacity in enumerate((1.0, focus, flash)):
            if opacity:
                surface = self.surfaces[index]
                draw_overlay_image(
                    canvas, (self.key, "face", index), surface, x, shadow_y, alpha * opacity,
                    9 + index, scale, (face_width, surface.height * 0.5),
                )

        if not self.icon_frames:
            draw_overlay_image(canvas, (self.key, "label"), self.label, x, y, alpha, 12, scale)
        else:
            ink = alpha if self.enabled else alpha * DISABLED_ALPHA
            # 图标与名称组成一组，悬浮放大时也围绕卡片中心排布。
            gap = 6.0
            icon_size = 48.0 * icon_scale
            label_height = self.label.height * 0.5
            icon_y = y - (gap + label_height) * scale * 0.5
            label_y = y + (icon_size + gap) * scale * 0.5
            icon = self.icon_frames[frame]
            draw_overlay_image(canvas, (self.key, "icon"), icon, x, icon_y, ink, 12, scale, (icon_size, icon_size))
            draw_overlay_image(canvas, (self.key, "label"), self.label, x, label_y, ink, 12, scale)
            if not self.enabled and self.lock:
                draw_overlay_image(
                    canvas, (self.key, "lock"), self.lock, x + width * 0.5 - 16.0 * scale,
                    y - height * 0.5 + 18.0 * scale, alpha, 12, scale,
                )
