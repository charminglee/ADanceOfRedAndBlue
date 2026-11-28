# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


from .atlas import placeholder
from .timeline import PRESS_DURATION, Transition, enter_pose, press_scale
from .widgets import BLUE, RED, Button, centered


ENTRY = Button("settings_entry", (0.885, 0.04, 0.972, 0.17), (placeholder(6), 0.044, 0.069), "menu")
ACTIONS = (
    ("map", 1, RED), ("start_auto", 2, BLUE), ("versus", 3, RED), ("details", 4, BLUE), ("exit", 5, RED),
)


class SettingsMenu(object):
    """
    管理本地设置菜单、详情页和所有控件的入场、焦点及按压动画。
    """
    def __init__(self):
        self.page = ""
        self.visible = Transition(0.26)
        self.details = Transition(0.20)
        self.focus = {}
        self.pressed = (None, 0.0)
        self.pending = None

    def toggle(self, state, now):
        """
        切换菜单或从详情返回首页。中止对局时必须经返回按钮离开。
        """
        if self.pending or state['interrupted']:
            return ()
        if self.page == "details":
            self.page = "main"
            self.details.set(0.0, now)
            return ()
        if self.page:
            self.close(now)
        else:
            self.page = "main"
            self.visible.set(1.0, now)
        return "menu", bool(self.page)

    def close(self, now):
        """
        开始退场并清掉待执行的控件操作。
        """
        self.page = ""
        self.pending = None
        self.visible.set(0.0, now)

    def _buttons(self, state, details=False):
        """
        为首页、停歌曲内和详细设置页生成实际点击的控件。
        """
        if details:
            return (Button("settings_back", centered(0.5, 0.61, 0.16, 0.15),
                           (placeholder(1), 0.077, 0.057), "back"),)
        actions = ACTIONS[:1] if state['interrupted'] else ACTIONS
        actions = [entry for entry in actions if entry[0] != "start_auto" or state['chart']]
        return tuple(
            Button(action, centered(0.5 + (index - (len(actions) - 1) / 2.0) * 0.177, 0.53, 0.158, 0.221),
                   (placeholder(row), 0.127 if row in (2, 3) else 0.079, 0.058),
                   action, accent=accent, enabled=action != "versus")
            for index, (action, row, accent) in enumerate(actions)
        )

    def press(self, state, point, mobile, now):
        """
        优先处理角落入口与模态控件，返回是否消费点击以及即时操作。
        """
        if mobile and not state['interrupted'] and ENTRY.hit(point):
            self.pressed = (ENTRY.key, now)
            return True, self.toggle(state, now)
        if not self.page:
            return False, ()
        if self.pending or self.visible.value(now) < 0.7:
            return True, ()
        detail = self.details.value(now)
        if (self.page == "details" and detail < 0.55) or (self.page == "main" and detail > 0.45):
            return True, ()
        button = next((item for item in self._buttons(state, self.page == "details") if item.hit(point)), None)
        if button and button.enabled:
            self.pressed = (button.key, now)
            self.pending = (button.action, now + PRESS_DURATION)
        return True, ()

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
        if self.visible.target:
            self.visible.set(0.0, now)
            self.pending = (action, now + self.visible.duration)
            return ()
        self.close(now)
        return action, None

    def _draw_button(self, canvas, button, alpha, offset, point, now, depth):
        """
        应用按钮自身的焦点过渡及临时选中标记。
        """
        active_key, at = self.pressed
        target = float(button.enabled and (button.hit(point) or button.key == active_key and now - at < PRESS_DURATION))
        if button.key not in self.focus:
            self.focus[button.key] = Transition(0.12)
        focus = self.focus[button.key]
        focus.set(target, now)
        emphasis = focus.value(now)
        scale = press_scale(now, at) if button.key == active_key else 1.0
        button.draw(canvas, alpha, offset, scale, emphasis, depth)
        if emphasis and button.key != ENTRY.key:
            left, top, right, bottom = button.bounds
            canvas.image((button.key, "red"), placeholder(9), centered(left + 0.008, bottom - 0.01 + offset, 0.022, 0.033),
                         RED, alpha * emphasis, depth + 3)
            canvas.image((button.key, "blue"), placeholder(9), centered(right - 0.008, top + 0.01 + offset, 0.022, 0.033),
                         BLUE, alpha * emphasis, depth + 3)

    def draw(self, canvas, state, point, mobile, now):
        """
        绘制半透明黑底、当前页与移动端入口。
        """
        amount = self.visible.value(now)
        if amount > 0.0:
            canvas.panel("settings_background", (0.0, 0.0, 1.0, 1.0), (0.0, 0.0, 0.0), 0.68 * amount, 8)
            detail = self.details.value(now)
            for page, opacity in (("main", 1.0 - detail), ("details", detail)):
                if not opacity:
                    continue
                is_details = page == "details"
                canvas.image(("settings_title", page), placeholder(4 if is_details else 0),
                             centered(0.5, 0.25, 0.14 if is_details else 0.25, 0.102), alpha=amount * opacity, depth=9)
                buttons = self._buttons(state, is_details)
                for index, button in enumerate(buttons):
                    alpha, offset = enter_pose(amount, index, len(buttons))
                    self._draw_button(canvas, button, alpha * opacity, offset, point if page == self.page else None, now, 9)
        if mobile and not state['interrupted']:
            self._draw_button(canvas, ENTRY, 1.0, 0.0, point, now, 13)
