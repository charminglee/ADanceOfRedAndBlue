# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
实现街机暂停菜单与设置子页，统一管理主卡片、详情页、移动端入口及所有控件的焦点和按压动画。
"""


from ....common.constant import ScreenMode
from .atlas import GEAR
from .pause import (
    BACK, CLOSE_DURATION, ICON_FRAME_COUNT, ICON_FRAME_DURATION, card_pose, draw_context,
    draw_footer, draw_heading, draw_mask, is_pause_page, main_cards, shake_offset,
)
from .song_select_art import SONG_ENTRY, image as song_image
from .timeline import PRESS_DURATION, Transition, press_scale, smooth, unit
from .widgets import Button


ENTRY = Button("settings_entry", (0.885, 0.04, 0.972, 0.17), (GEAR, 0.044, 0.069), "menu")
ICON_DURATION = ICON_FRAME_COUNT * ICON_FRAME_DURATION


class SettingsMenu(object):
    """
    管理本地设置菜单、详情页和所有控件的入场、焦点及按压动画。
    """
    def __init__(self):
        self.page = ""
        self.opened_at = None
        self.closed_at = None
        self.details = Transition(0.20)
        self.focus = {}
        self.hovered_at = {}
        self.pressed = (None, 0.0)
        self.footer_at = None
        self.pending = None

    def toggle(self, state, now):
        """
        切换菜单或从设置返回首页。暂停后 Esc 提醒玩家选择一项操作。
        """
        if self.pending:
            return ()
        if self.page == "details":
            self.page = "main"
            self.details.set(0.0, now)
            return ()
        if state['interrupted']:
            self.footer_at = now
            return ()
        if self.page:
            self.close(now)
        else:
            self.page = "main"
            self.opened_at = now
            self.closed_at = None
            self.details = Transition(0.20)
            self.focus.clear()
            self.hovered_at.clear()
            self.footer_at = None
        return "menu", bool(self.page)

    def close(self, now):
        """
        开始退场并清掉待执行的控件操作。
        """
        self.page = ""
        self.pending = None
        if self.closed_at is None:
            self.closed_at = now

    def press(self, state, point, mobile, now):
        """
        优先处理角落入口与模态控件，返回是否消费点击以及即时操作。
        """
        if mobile and not state['interrupted'] and ENTRY.hit(point):
            self.pressed = (ENTRY.key, now)
            return True, self.toggle(state, now)
        if not self.page:
            return False, ()
        age = now - self.opened_at
        if self.pending or age < 0.18:
            return True, ()
        detail = self.details.value(now)
        if (self.page == "details" and detail < 0.55) or (self.page == "main" and detail > 0.45):
            return True, ()
        buttons = (BACK,) if self.page == "details" else main_cards(state)
        for index, button in enumerate(buttons):
            if not button.enabled or not button.hit(point):
                continue
            if self.page == "main" and card_pose(index, len(buttons), age, 0.0)[0] < 0.5:
                continue
            self.pressed = (button.key, now)
            self.pending = (button.action, now + PRESS_DURATION)
            break
        return True, ()

    def is_visible(self, now):
        """
        菜单的入场、子页与退场共用同一个可见时段。
        """
        return self.opened_at is not None and (
            self.closed_at is None or now - self.closed_at < CLOSE_DURATION
        )

    def pointer_target(self, state, point, mobile, now):
        """
        返回设置层是否遮挡页面，以及准星是否命中可交互控件。
        """
        if mobile and not state['interrupted'] and ENTRY.hit(point):
            return True, True
        closing = now - self.closed_at if self.closed_at is not None else 0.0
        if not self.page:
            return self.closed_at is not None and closing < CLOSE_DURATION, False
        buttons = (BACK,) if self.page == "details" else main_cards(state)
        for button in buttons:
            if not button.enabled or not button.hit(point):
                continue
            return True, True
        return True, False

    def advance(self, now):
        """
        让按压完整播放，再触发切页或街机操作。
        """
        if not self.pending or now < self.pending[1]:
            return ()
        action, _ = self.pending
        if action in ("details", "back"):
            self.pending = None
            self.page = "details" if action == "details" else "main"
            self.details.set(float(self.page == "details"), now)
            return ()
        if self.closed_at is None:
            self.closed_at = now
            self.pending = (action, now + CLOSE_DURATION)
            return ()
        self.close(now)
        return action, None

    def _focus(self, key, hovered, now):
        """
        过渡焦点亮度，并在每次进入命中区时开始一轮序列帧。
        """
        if key not in self.focus:
            self.focus[key] = Transition(0.12)
        focus = self.focus[key]
        started = self.hovered_at.get(key, now - ICON_DURATION)
        if hovered and not focus.target and now >= started + ICON_DURATION:
            started = now
            self.hovered_at[key] = started
        frame = int((now - started) / ICON_FRAME_DURATION + 1e-8)
        focus.set(float(hovered), now)
        return focus.value(now), frame if frame < ICON_FRAME_COUNT else 0

    def _draw_card(self, canvas, button, alpha, shift, offset, scale, point, now):
        """
        将焦点、按压与锁定反馈应用到同一张卡片。
        """
        focus, frame = self._focus(button.key, button.enabled and button.hit(point), now)
        pressed, pressed_at = self.pressed
        flash = 0.0
        if button.enabled and button.key == pressed:
            age = now - pressed_at
            scale *= press_scale(now, pressed_at)
            flash = min(smooth(age / 0.06), 1.0 - smooth((age - 0.06) / 0.14))
        button.draw(canvas, alpha, shift, offset, scale, focus if button.enabled else 0.0, flash, frame, now)

    def _draw_main(self, canvas, state, chart, point, mobile, now, opened, closing, detail):
        """
        合成暂停首页及其入场、退场和切页动画。
        """
        shift = -40.0 * detail
        opacity = 1.0 - 2.0 * detail
        text_alpha = opacity * (1.0 - smooth(closing / 0.22))
        show_interrupt_notice = state['interrupted'] or state['mode'] == ScreenMode.CLEAR
        pause_page = is_pause_page(state)
        drop = 1.0 - (1.0 - unit((opened - 0.04) / 0.30)) ** 3
        spread = 1.0 - (1.0 - unit((opened - 0.08) / 0.32)) ** 3
        draw_heading(canvas, 0 if pause_page else 1, text_alpha, shift, drop,
                     spread, smooth((opened - 0.26) / 0.20))
        draw_context(canvas, state, chart, text_alpha * smooth((opened - 0.14) / 0.26), shift)

        # 只有当前上层页面的卡片接受准星焦点。
        hover = point if self.page == "main" and detail <= 0.45 and self.closed_at is None else None
        buttons = main_cards(state)
        for index, button in enumerate(buttons):
            alpha, offset, scale = card_pose(index, len(buttons), opened, closing)
            if alpha:
                self._draw_card(canvas, button, alpha * opacity, shift, offset, scale,
                                hover if alpha > 0.5 else None, now)

        if not pause_page:
            return
        footer_flash = 0.0
        if self.footer_at is not None:
            age = now - self.footer_at
            shift += shake_offset(age)
            footer_flash = 1.0 - abs(2.0 * unit(age / 0.50) - 1.0)
        draw_footer(canvas, 0 if show_interrupt_notice else 1 + int(mobile),
                    text_alpha * smooth((opened - 0.50) / 0.26),
                    shift, footer_flash)

    def draw(self, canvas, state, chart, point, mobile, now):
        """
        绘制屏内遮罩、菜单页与现有移动端入口。
        """
        closing = now - self.closed_at if self.closed_at is not None else 0.0
        if self.opened_at is not None and closing < CLOSE_DURATION:
            opened = (now - closing) - self.opened_at
            detail = self.details.value(now)
            draw_mask(canvas, opened, closing)
            # 两页共用粒子深度，先淡出旧页，再淡入新页。
            if detail < 0.5:
                self._draw_main(canvas, state, chart, point, mobile, now, opened, closing, detail)
            elif detail > 0.5:
                opacity = 2.0 * detail - 1.0
                shift = 40.0 * (1.0 - detail)
                hover = point if self.page == "details" and detail >= 0.55 else None
                draw_heading(canvas, 2, opacity, shift)
                self._draw_card(canvas, BACK, opacity, shift, 0.0, 1.0, hover, now)
                draw_footer(canvas, 3 + int(mobile), opacity, shift)

        if mobile and not state['interrupted']:
            pressed, at = self.pressed
            scale = press_scale(now, at) if pressed == ENTRY.key else 1.0
            if state['mode'] == ScreenMode.SONGS:
                left, top, right, bottom = ENTRY.bounds
                size = 53.0 * scale
                rect = ((left + right) * 384.0 - size * 0.5, (top + bottom) * 256.0 - size * 0.5, size, size)
                opened = self.opened_at is not None and closing < CLOSE_DURATION
                song_image(canvas, ENTRY.key, SONG_ENTRY[int(opened)], rect, depth=13)
                return
            focus, _ = self._focus(ENTRY.key, ENTRY.hit(point) or pressed == ENTRY.key and now - at < PRESS_DURATION, now)
            ENTRY.draw(canvas, scale=scale, focus=focus, depth=13)
