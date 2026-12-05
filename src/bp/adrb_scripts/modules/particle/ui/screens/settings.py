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


from .....common.constant import ScreenMode
from .. import animations
from .pause import (
    BACK,
    draw_context, draw_description, draw_heading, draw_mask, is_pause_page, main_cards,
)
from .song_select_art import MENU_ICON, MODE_ACTIVE, MODE_BUTTON, MODE_ICON_RECT, NO_FAIL_RECT
from ..widgets.card_button import CardButton
from ..widgets.geometry import HEIGHT, WIDTH, centered
from ..widgets.offset_adjustment import OffsetAdjustment
from ..widgets.offset_button import OffsetButton
from ..widgets.theme import BODY_SIZE


ENTRY = CardButton("settings_entry", NO_FAIL_RECT, (MODE_ACTIVE,) + MODE_BUTTON[1:], "menu")
PAUSE_OFFSET_BUTTONS = tuple(
    OffsetButton(
        ("pause_offset", delta), centered(x / WIDTH, 382.0 / HEIGHT, 34.0 / WIDTH, 34.0 / HEIGHT),
        delta, BODY_SIZE, "calibration_offset",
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
        self.details = animations.Transition(animations.DETAILS_DURATION)
        self.focus = {}
        self.hovered_at = {}
        self.pressed = (None, 0.0)
        self.footer_at = None
        self.pending = None
        self.adjustment = OffsetAdjustment(PAUSE_OFFSET_BUTTONS, "pause_milliseconds", compact=True)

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
                # 与翻页键一样，等按压和闪光播完再切换界面。
                self.pressed = (ENTRY.key, now)
                self.opened_at += animations.PAGE_EXIT
            self.closed_at = None
            self.details = animations.Transition(animations.DETAILS_DURATION)
            self.focus.clear()
            self.hovered_at.clear()
            self.footer_at = None
            self.adjustment = OffsetAdjustment(PAUSE_OFFSET_BUTTONS, "pause_milliseconds", compact=True)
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
                self.pending = (button.action, now + animations.PRESS_DURATION)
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
            return animations.MENU_FOOTER(age) >= 0.5
        return animations.staggered_card_pose(index, len(buttons), age, 0.0)[0] >= 0.5

    def is_visible(self, now):
        """
        菜单的入场、子页与退场共用同一个可见时段。
        """
        end = now if self.closed_at is None else self.closed_at
        return self.opened_at is not None and self.opened_at <= end and now - end < animations.CLOSE_DURATION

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
            self.pending = (action, now + animations.CLOSE_DURATION)
            return ()
        self.close(now)
        return action, None

    def _draw_card(self, canvas, button, alpha, shift, offset, scale, point, now):
        """
        将焦点、按压与锁定反馈应用到同一张卡片。
        """
        focus, frame = animations.sequence_focus(
            self.focus, self.hovered_at, button.key, button.enabled and button.hit(point), now, animations.MENU_ICONS,
        )
        pressed, pressed_at = self.pressed
        press_at = pressed_at if button.enabled and button.key == pressed else None
        press_scale, flash = animations.press_pose(press_at, now)
        button.draw(canvas, alpha, shift, offset, scale * press_scale, focus if button.enabled else 0.0, flash, frame)

    def _draw_main(self, canvas, state, chart, point, now, opened, closing, detail, offset_ms):
        """
        合成暂停首页及其入场、退场和切页动画。
        """
        shift, opacity, text_alpha = animations.panel_departure(detail, closing)
        pause_page = is_pause_page(state)
        drop, title_offset, spread, diamond, context = animations.MENU_HEADING(opened)
        draw_heading(canvas, 0 if pause_page else 1, text_alpha, shift, drop, title_offset, spread, diamond)
        draw_context(canvas, state, chart, text_alpha * context, shift)

        # 只有当前上层页面的卡片接受输入焦点。
        hover = point if self.page == "main" and detail <= 0.45 and self.closed_at is None else None
        buttons = main_cards(state)
        for index, button in enumerate(buttons):
            alpha, offset, scale = animations.staggered_card_pose(index, len(buttons), opened, closing)
            if alpha:
                self._draw_card(canvas, button, alpha * opacity, shift, offset, scale,
                                hover if alpha > 0.5 else None, now)

        footer = animations.MENU_FOOTER(opened)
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
            warning = animations.footer_warning(now, self.footer_at, self.opened_at)
            if warning:
                description = "restart"
                shake, footer_flash = warning
                shift += shake
        if description:
            draw_description(canvas, description, alpha, shift, footer_flash)

    def draw_entry(self, canvas, now, alpha):
        """
        将菜单开关时间交给翻页按钮的显隐与按压函数。
        """
        alpha *= animations.menu_entry_opacity(now, self.opened_at, self.closed_at)
        card = ENTRY.pose(canvas, None, now, alpha, self.focus, self.pressed)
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
            opacity, shift = animations.panel_arrival(detail)
            hover = point if self.page == "details" and detail >= 0.55 else None
            draw_heading(canvas, 2, opacity, shift)
            self._draw_card(canvas, BACK, opacity, shift, 0.0, 1.0, hover, now)
