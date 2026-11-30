# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


from ....common.constant import ScreenMode
from .calibration import CalibrationUI
from .hud import reload_notice, song_hud
from .pages import map_page, page_buttons, song_page
from .settings import SettingsMenu
from .sprites import ParticleSurface
from .timeline import press_scale
from .widgets import Canvas


class ScreenUI(object):
    """
    保存一台街机的界面状态、输入反馈和粒子寿命。
    """
    def __init__(self, component, args, chart):
        self.surface = ParticleSurface(component, args.center, args.state['orientation'])
        self.menu = SettingsMenu()
        self.pressed = (None, 0.0)
        self.calibration = None
        self.apply(args, chart)

    def apply(self, args, chart):
        """
        同步页面、谱面和时钟。
        """
        self.state = args.state
        if self.state['mode'] != ScreenMode.CALIBRATION:
            self.calibration = None
        self.chart = chart
        self.start = args.start
        self.origin = args.origin

    def press(self, args):
        """
        优先将点击交给菜单，并复用当前页面控件的命中区域。
        """
        if args.kind == "escape":
            return True, self.menu.toggle(self.state, args.now)
        handled, action = self.menu.press(self.state, args.point, args.mobile, args.now)
        if handled or not args.page_buttons or args.point is None:
            return handled, action
        for button in page_buttons(self.state, args.calibration, args.auto_play, args.now, self.start):
            if button.hit(args.point):
                self.pressed = (button.key, args.now)
                return True, (button.action, button.value)
        return False, ()

    def hover(self, args):
        """
        判断准星是否命中设置菜单或当前页面上的可交互按钮。
        """
        point = args.point
        if point is None:
            return False
        covered, hovered = self.menu.pointer_target(self.state, point, args.mobile, args.now)
        if covered:
            return hovered
        if not args.page_buttons:
            return False
        return any(
            button.enabled and button.hit(point)
            for button in page_buttons(self.state, args.calibration, args.auto_play, args.now, self.start)
        )

    def draw(self, args, local):
        """
        将基础页面和设置菜单组合后提交给粒子面。
        """
        now = args.now
        state = self.state
        canvas = Canvas()
        mode = state['mode']
        calibration = local.calibration if local else ()
        auto_play = local.auto_play if local else False
        point = local.point if local else None

        if mode in (ScreenMode.IDLE, ScreenMode.SELECT):
            map_page(canvas, state, args.map_offset, args.map_reveal)
        elif mode == ScreenMode.SONGS:
            song_page(canvas, state)
        elif mode == ScreenMode.CALIBRATION:
            if not self.calibration:
                self.calibration = CalibrationUI()
            self.calibration.draw(canvas, calibration, now, point if not self.menu.page else None, self.pressed)
        elif self.chart:
            song_hud(canvas, state, self.chart, now, self.start, self.origin, local.input_offset if local else 0.0)

        buttons = () if mode == ScreenMode.CALIBRATION else page_buttons(state, calibration, auto_play, now, self.start)
        for button in buttons:
            key, pressed_at = self.pressed
            scale = press_scale(now, pressed_at) if key == button.key else 1.0
            button.draw(canvas, focus=float(not self.menu.page and button.hit(point)), scale=scale)
        if local:
            reload_notice(canvas, local.reload_status)
            self._draw_menu(canvas, point, local.mobile, now)
        self.surface.draw(canvas.sprites)

    def _draw_menu(self, canvas, point, mobile, now):
        """
        将设置菜单整组放到基础页面之前，保留组内层级和正面投影尺寸。
        """
        overlay = Canvas()
        self.menu.draw(overlay, self.state, self.chart, point, mobile, now)
        if not overlay.sprites:
            return

        page_top = max([sprite.depth for sprite in canvas.sprites.itervalues()] or [0])
        menu_bottom = min(sprite.depth for sprite in overlay.sprites.itervalues())
        lift = page_top + 1 - menu_bottom
        if lift <= 0:
            canvas.sprites.update(overlay.sprites)
            return

        # 每层向相机靠近 0.004 格，等比缩小屏面坐标以抵消透视放大。
        for key, sprite in overlay.sprites.iteritems():
            distance = 1.65 - (0.012 + 0.004 * sprite.depth)
            projection = (distance - 0.004 * lift) / distance
            bounds = tuple(0.5 + (edge - 0.5) * projection for edge in sprite.bounds)
            canvas.sprites[key] = sprite._replace(bounds=bounds, depth=sprite.depth + lift)

    def hide(self):
        """
        回收离开可见范围或被拆除的屏幕的所有粒子。
        """
        self.surface.draw({})
