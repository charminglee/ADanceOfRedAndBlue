# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
实现街机菜单入口、暂停菜单和设置子页，管理各控件的焦点和按压动画。
"""


from ....common.constant import ScreenMode
from .atlas import MENU_ICON
from .pause import (
    BACK, CLOSE_DURATION, HEIGHT, ICON_FRAME_COUNT, ICON_FRAME_DURATION, WIDTH, OffsetAdjustment, OffsetButton,
    card_pose, draw_context, draw_description, draw_heading, draw_mask, is_pause_page, main_cards, shake_offset,
)
from .song_select_art import (
    CARD_FOCUS_DURATION, COMPACT_FRAME_CAP, MODE_ICON_RECT, NO_FAIL_RECT, PAGER, PAGER_ENTER_DURATION, PAGER_LEAVE_DELAY,
    PAGER_LEAVE_DURATION, SongButton,
)
from .timeline import PRESS_DURATION, Transition, press_scale, smooth, unit
from .widgets import BODY_SIZE, centered


ENTRY = SongButton("settings_entry", NO_FAIL_RECT, PAGER, "menu", frame_cap=COMPACT_FRAME_CAP)
ICON_DURATION = ICON_FRAME_COUNT * ICON_FRAME_DURATION
FOOTER_ENTER_DELAY = 0.50
FOOTER_FADE_DURATION = 0.26
PAUSE_OFFSET_BUTTONS = tuple(
    OffsetButton(
        ("pause_offset", delta), centered(x / WIDTH, 382.0 / HEIGHT, 34.0 / WIDTH, 34.0 / HEIGHT), delta, BODY_SIZE,
    )
    for delta, x in ((-10, 290.0), (-1, 332.0), (1, 436.0), (10, 478.0))
)


class SettingsMenu(object):
    """
    管理本地设置菜单、详情页和所有控件的入场、焦点及按压动画。
    """
    def __init__(self):
        self.row = 0
        self.indices = [0, 0]
        self.page = ""
        self.opened_at = None
        self.closed_at = None
        self.details = Transition(0.20)
        self.entry_focus = Transition(CARD_FOCUS_DURATION)
        self.entry_opacity = Transition(PAGER_ENTER_DURATION)
        self.focus = {}
        self.hovered_at = {}
        self.pressed = (None, 0.0)
        self.footer_at = None
        self.pending = None
        self.adjustment = OffsetAdjustment(PAUSE_OFFSET_BUTTONS, compact=True)

    def toggle(self, state, now):
        """
        切换菜单或从设置返回首页。中断歌曲后，返回操作重播提示动画。
        """
        if self.pending:
            return ()
        if self.page == "details":
            self.row = 0
            self.indices = [0, 0]
            self.page = "main"
            self.details.set(0.0, now)
            return ()
        if state['interrupted']:
            self.footer_at = now
            return ()
        if self.page:
            self.close(now)
        else:
            self.row = 0
            self.indices = [0, 0]
            self.page = "main"
            self.opened_at = now
            if state['mode'] == ScreenMode.SELECT:
                # 由 Esc 或点击打开时，先播放同一次按钮按压。
                self.pressed = (ENTRY.key, now)
                self.opened_at += PRESS_DURATION
            self.closed_at = None
            self.details = Transition(0.20)
            self.focus.clear()
            self.hovered_at.clear()
            self.footer_at = None
            self.adjustment = OffsetAdjustment(PAUSE_OFFSET_BUTTONS, compact=True)
        return "menu", bool(self.page)

    def close(self, now):
        """
        开始退场并清掉待执行的控件操作。
        """
        self.page = ""
        self.pending = None
        if self.closed_at is None:
            self.closed_at = now

    def press(self, state, point, now):
        """
        优先处理角落入口与模态控件，返回是否消费点击以及即时操作。
        """
        if (
            state['mode'] == ScreenMode.SELECT and not self.page and not self.is_visible(now)
            and not state['interrupted'] and ENTRY.hit(point)
        ):
            return True, self.toggle(state, now)
        if not self.page:
            return False, ()
        for buttons in self.rows(state):
            for index, button in enumerate(buttons):
                if not button.hit(point) or not self.can_press(index, buttons, now):
                    continue
                self.pressed = (button.key, now)
                if buttons is PAUSE_OFFSET_BUTTONS:
                    return True, (button.action, button.value)
                self.pending = (button.action, now + PRESS_DURATION)
                return True, ()
        return True, ()

    def can_press(self, index, buttons, now):
        """
        控件开始接受确认输入时，才在 HUD 上显示确认键。
        """
        age = now - self.opened_at
        if self.pending or age < 0.18 or not buttons[index].enabled:
            return False
        detail = self.details.value(now)
        if self.page == "details":
            return detail >= 0.55
        if detail > 0.45:
            return False
        if buttons is PAUSE_OFFSET_BUTTONS:
            return age >= FOOTER_ENTER_DELAY + FOOTER_FADE_DURATION * 0.5
        return card_pose(index, len(buttons), age, 0.0)[0] >= 0.5

    def is_visible(self, now):
        """
        菜单的入场、子页与退场共用同一个可见时段。
        """
        end = now if self.closed_at is None else self.closed_at
        return self.opened_at is not None and self.opened_at <= end and now - end < CLOSE_DURATION

    def rows(self, state):
        """
        提供当前菜单页的控件行，供触屏、键盘和快捷键提示共用。
        """
        if self.page == "details":
            return ((BACK,),)
        cards = (main_cards(state),)
        return cards + (PAUSE_OFFSET_BUTTONS,) if is_pause_page(state) else cards

    def selected(self, state, step=0, row_step=0):
        """
        换行时按横向距离选中最近的可用按钮，行内按显示顺序移动焦点。
        """
        rows = self.rows(state)
        last_row = len(rows) - 1
        current_row = min(self.row, last_row)
        target_row = max(0, min(last_row, current_row + row_step))
        enabled = [button for button in rows[current_row] if button.enabled]
        index = self.indices[current_row] % len(enabled)
        if target_row != current_row:
            x = enabled[index].center[0]
            enabled = [button for button in rows[target_row] if button.enabled]
            index = min(range(len(enabled)), key=lambda candidate: abs(enabled[candidate].center[0] - x))
        elif last_row == 0:
            step += row_step
        self.row = target_row
        index = (index + step) % len(enabled)
        self.indices[self.row] = index
        return enabled[index]

    def advance(self, now):
        """
        让按压完整播放，再触发切页或街机操作。
        """
        if not self.pending or now < self.pending[1]:
            return ()
        action, _ = self.pending
        if action in ("details", "back"):
            self.pending = None
            self.row = 0
            self.indices = [0, 0]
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
        button.draw(canvas, alpha, shift, offset, scale, focus if button.enabled else 0.0, flash, frame)

    def _draw_main(self, canvas, state, chart, point, now, opened, closing, detail, offset_ms):
        """
        合成暂停首页及其入场、退场和切页动画。
        """
        shift = -40.0 * detail
        opacity = 1.0 - 2.0 * detail
        text_alpha = opacity * (1.0 - smooth(closing / 0.22))
        pause_page = is_pause_page(state)
        drop = 1.0 - (1.0 - unit((opened - 0.04) / 0.30)) ** 3
        spread = 1.0 - (1.0 - unit((opened - 0.08) / 0.32)) ** 3
        draw_heading(canvas, 0 if pause_page else 1, text_alpha, shift, drop,
                     spread, smooth((opened - 0.26) / 0.20))
        draw_context(canvas, state, chart, text_alpha * smooth((opened - 0.14) / 0.26), shift)

        # 只有当前上层页面的卡片接受输入焦点。
        hover = point if self.page == "main" and detail <= 0.45 and self.closed_at is None else None
        buttons = main_cards(state)
        for index, button in enumerate(buttons):
            alpha, offset, scale = card_pose(index, len(buttons), opened, closing)
            if alpha:
                self._draw_card(canvas, button, alpha * opacity, shift, offset, scale,
                                hover if alpha > 0.5 else None, now)

        footer = smooth((opened - FOOTER_ENTER_DELAY) / FOOTER_FADE_DURATION)
        alpha = text_alpha * footer
        offset_point = hover if footer >= 0.5 else None
        if pause_page:
            self.adjustment.draw(canvas, offset_ms, now, offset_point, self.pressed, alpha, shift)
        if self.closed_at is not None and not self.pending:
            draw_description(canvas, "close_menu", text_alpha, shift)
            return

        description = self.pending[0] if self.pending else next(
            (button.action for button in buttons if button.enabled and button.hit(hover)), None,
        )
        if description == "map" and state['mode'] == ScreenMode.SELECT:
            description = "close_menu"
        elif pause_page and not description:
            if any(
                button.hit(offset_point) or (point is None and button.key == self.pressed[0])
                for button in PAUSE_OFFSET_BUTTONS
            ):
                description = "calibration_offset"
            elif point is None and (state['interrupted'] or state['mode'] == ScreenMode.CLEAR):
                description = "restart"

        footer_flash = 0.0
        if pause_page and self.footer_at is not None:
            # 入场时按下返回，让抖动和闪烁等提示文字亮起后再播放。
            age = now - max(self.footer_at, self.opened_at + FOOTER_ENTER_DELAY + FOOTER_FADE_DURATION)
            if age < 0.50:
                description = "restart"
                shift += shake_offset(age)
                footer_flash = 1.0 - abs(2.0 * unit(age / 0.50) - 1.0)
        if description:
            draw_description(canvas, description, alpha, shift, footer_flash)

    def draw_entry(self, canvas, point, now, alpha):
        """
        用翻页按钮的时间和缓动完成入口的入场、按压和退场。
        """
        opening = self.page and self.closed_at is None
        fade_at = self.opened_at + PAGER_LEAVE_DELAY - PRESS_DURATION if opening else now
        if not alpha or opening and now >= fade_at:
            self.entry_opacity.set(0.0, fade_at if alpha else now, PAGER_LEAVE_DURATION, unit)
            point = None
        elif opening or not self.is_visible(now):
            self.entry_opacity.set(1.0, now, PAGER_ENTER_DURATION)
            if opening:
                point = ENTRY.center
        else:
            point = None

        opacity = alpha * self.entry_opacity.value(now)
        if not opacity:
            self.entry_focus.set(0.0, now)
            return
        card = ENTRY.pose(canvas, point, now, opacity, self.entry_focus, self.pressed)
        card.image("icon", MENU_ICON, MODE_ICON_RECT, depth=6)

    def draw(self, canvas, state, chart, point, now, offset_ms=0):
        """
        绘制屏内遮罩和当前菜单页。
        """
        if not self.is_visible(now):
            return
        closing = now - self.closed_at if self.closed_at is not None else 0.0
        opened = (now - closing) - self.opened_at
        detail = self.details.value(now)
        draw_mask(canvas, opened, closing)
        # 两页共用粒子深度，先淡出旧页，再淡入新页。
        if detail < 0.5:
            self._draw_main(canvas, state, chart, point, now, opened, closing, detail, offset_ms)
        elif detail > 0.5:
            opacity = 2.0 * detail - 1.0
            shift = 40.0 * (1.0 - detail)
            hover = point if self.page == "details" and detail >= 0.55 else None
            draw_heading(canvas, 2, opacity, shift)
            self._draw_card(canvas, BACK, opacity, shift, 0.0, 1.0, hover, now)
