# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
组合街机页面状态，并把画布中的精灵提交为街机粒子。
"""


from ....common.constant import Data, ScreenMode
from ....nuoyanlib import client as nyl
from ...arcade.layout import ORIENTATIONS
from ...arcade.page_transition import TILE_DOMINO
from .calibration import CalibrationUI
from .combo import ComboHUD
from .domino import domino_sprites
from .hud import reload_notice, song_hud
from .pages import map_numbers, page_buttons
from .settings import SettingsMenu
from .song_select import SongSelect
from .timeline import smooth
from .widgets import Canvas


VARIABLES = (
    "width", "height", "u", "v", "u_size", "v_size", "red", "green", "blue", "alpha",
)


class ParticleSurface(object):
    """
    将标准屏幕坐标内的矩形映射到街机正面，按控件键复用微软粒子发射器。
    """
    def __init__(self, component, center, orientation):
        self.component = component
        self.center = center
        self.nx, self.nz, yaw = ORIENTATIONS[orientation]
        self.rotation = (0.0, float(180 - yaw), 0.0)
        self.emitters = {}

    def draw(self, sprites):
        """
        提交本帧可见的粒子，清理离开画面的控件。
        """
        visible = {
            key: sprite for key, sprite in sprites.items()
            if sprite.color[3] > 0.0
            and max(sprite.bounds[0], 0.0) < min(sprite.bounds[2], 1.0)
            and max(sprite.bounds[1], 0.0) < min(sprite.bounds[3], 1.0)
        }
        # 粒子材质按深度遮挡，新增底层图元时仍可复用前景发射器。
        for key, (emitter, atlas, _, _) in self.emitters.items():
            if key not in visible or visible[key].region.atlas != atlas:
                self.component.Remove(emitter)
                del self.emitters[key]
        for key, sprite in sorted(visible.items(), key=lambda item: item[1].depth):
            self._draw_sprite(key, sprite, self.emitters.get(key, ()))

    def _draw_sprite(self, key, sprite, prior):
        """
        在显示面内裁剪矩形，并同步变化的图集坐标、颜色和位置。
        """
        region, bounds, color, layer = sprite
        left, top, right, bottom = bounds
        a, b, c, d = max(left, 0.0), max(top, 0.0), min(right, 1.0), min(bottom, 1.0)

        atlas = region.atlas
        # 缩进半个像素，避免相邻的字图被双线性采样混入。
        u = (region.x + 0.5 + (a - left) / (right - left) * (region.width - 1.0)) / atlas.width
        v = (region.y + 0.5 + (b - top) / (bottom - top) * (region.height - 1.0)) / atlas.height
        du = (c - a) / (right - left) * (region.width - 1.0) / atlas.width
        dv = (d - b) / (bottom - top) * (region.height - 1.0) / atlas.height
        variables = ((c - a) * 1.5, d - b, u, v, du, dv) + color

        x, y, z = self.center
        horizontal = (a + c - 1.0) * 1.5
        depth = 0.512 + 0.004 * layer
        pos = (x + self.nz * horizontal + self.nx * depth, y + 1.0 - b - d,
               z - self.nx * horizontal + self.nz * depth)
        if prior:
            emitter, _, old_pos, old_variables = prior
            if pos != old_pos:
                self.component.SetPos(emitter, pos)
        else:
            # 引擎会把 0 分配给首个发射器，也会用 0 报告创建失败。
            occupied_zero = self.component.Exist(0)
            emitter = self.component.Create(atlas.effect, pos, self.rotation)
            if emitter == 0 and (occupied_zero or not self.component.Exist(0)):
                raise RuntimeError("unable to create particle UI emitter: " + atlas.effect)
            old_variables = (None,) * len(variables)

        for name, value, previous in zip(VARIABLES, variables, old_variables):
            if value != previous:
                self.component.SetVariable(emitter, "variable.ui_" + name, value)
        if not prior:
            self.component.EmitManually(emitter)
        self.emitters[key] = (emitter, atlas, pos, variables)


class ScreenUI(object):
    """
    保存一台街机的界面状态、输入反馈和粒子寿命。
    """
    def __init__(self, component, args, chart):
        self.surface = ParticleSurface(component, args.center, args.state['orientation'])
        self.menu = SettingsMenu()
        self.pressed = (None, 0.0)
        self.calibration = None
        self.combo = ComboHUD()
        self.songs = None
        self.songs_local = False
        self.state = args.state
        self.sprites = {}
        self.departure = {}
        self.apply(args, chart)

    def apply(self, args, chart):
        """
        同步页面、谱面和时钟。
        """
        state = args.state
        new_run = state['run'] != self.state['run']
        if state['mode'] != self.state['mode'] or new_run:
            self.departure = self.sprites if args.get('transition') else {}
        self.combo.sync(state, args.now, new_run)
        self.state = state
        if self.state['mode'] != ScreenMode.CALIBRATION:
            self.calibration = None
        if self.songs:
            if self.state['mode'] == ScreenMode.SONGS and self.state['world'] == self.songs.world:
                self.songs.sync(self.state, args.now)
            else:
                self.songs = None
        self.chart = chart
        self.start = args.start
        self.origin = args.origin

    def press(self, args):
        """
        优先将点击交给菜单，并复用当前页面控件的命中区域。
        """
        if self.songs and self.songs.busy:
            return True, ()
        if args.kind != "press":
            return self.keyboard(args)
        handled, action = self.menu.press(self.state, args.point, args.now)
        if handled or not args.page_buttons or args.point is None:
            return handled, action
        if self.songs:
            return self.songs.press(args.point, args.now)
        for button in page_buttons(self.state, args.calibration):
            if button.hit(args.point):
                self.pressed = (button.key, args.now)
                return True, (button.action, button.value)
        return False, ()

    def keyboard(self, args):
        """
        先处理模态菜单，再分发选曲和校准快捷键。
        """
        kind, now = args.kind, args.now
        mode = self.state['mode']
        if kind in ("back", "pause"):
            if kind == "pause" or self.menu.page or mode in (ScreenMode.SELECT, ScreenMode.PLAY):
                return True, self.menu.toggle(self.state, now)
            return True, ("back", None)

        if self.menu.page:
            if not self.menu.pending:
                step = {"decrease": -1, "increase": 1}.get(kind, 0)
                row_step = {"up": -1, "down": 1}.get(kind, 0)
                button = self.menu.selected(self.state, step, row_step)
                if kind == "confirm":
                    return self.menu.press(self.state, button.center, now)
            return True, ()
        if mode == ScreenMode.SONGS:
            if self.songs:
                row_step = {"up": -1, "down": 1}.get(kind, 0)
                switch_step = {"decrease": -1, "increase": 1}.get(kind, 0)
                button = self.songs.selected(row_step, switch_step)
                if kind in ("previous", "next"):
                    button = self.songs.pager[int(kind == "next")]
                elif kind in ("auto", "no_fail"):
                    button = self.songs.switches[int(kind == "no_fail")]
                elif kind != "confirm":
                    return True, ()
                return self.songs.press(button.center, now)
            return True, ()
        delta = {"previous": -10, "next": 10, "decrease": -1, "increase": 1}.get(kind)
        if delta is not None:
            for button in page_buttons(self.state, args.calibration):
                if button.value == delta:
                    self.pressed = (button.key, now)
                    return True, (button.action, delta)
        return False, ()

    def advance(self, now):
        """
        在当前页面的退场动画完成时交回街机操作。
        """
        action = self.menu.advance(now)
        if action or not self.songs:
            return action
        return self.songs.advance(now)

    def draw(self, args, local):
        """
        将基础页面和设置菜单组合后提交给粒子面。
        """
        now = args.now
        state = self.state
        canvas = Canvas()
        mode = state['mode']
        calibration = local.calibration if local else ()
        song_mode = local.song_mode if local else ""
        keyboard = local and local.keyboard
        point = self.menu.selected(state).center if keyboard and self.menu.page else None
        transition = args.get('transition')

        if mode in (ScreenMode.IDLE, ScreenMode.SELECT):
            map_numbers(canvas, state, args.map_offset, args.map_reveal)
        elif mode == ScreenMode.SONGS:
            if not self.songs or self.songs_local != bool(local):
                self.songs_local = bool(local)
                progress, last_chart = {}, ""
                if local:
                    progress = nyl.read_setting(Data.PROGRESS_STORE, {}, True)
                    last = nyl.read_setting(Data.LAST_RUN_STORE, {}, True)
                    last_chart = last.get('chart', "").rsplit(".", 1)[-1]
                self.songs = SongSelect(state, now, progress, last_chart, song_mode)
            song_point = self.songs.selected().center if keyboard and not self.menu.page else None
            self.songs.draw(canvas, song_point, now, song_mode)
        elif mode == ScreenMode.CALIBRATION:
            if not self.calibration:
                self.calibration = CalibrationUI()
            self.calibration.draw(canvas, calibration, now, point if not self.menu.page else None,
                                  self.pressed, keyboard, local and local.mobile)
        elif self.chart and not (
            mode in (ScreenMode.READY, ScreenMode.CLEAR) and local and self.menu.is_visible(now)
        ):
            song_hud(
                canvas, state, self.chart, now, self.start, self.origin,
                local.input_offset if local else 0.0, self.combo,
            )

        if local:
            reload_notice(canvas, local.reload_status)
            # 离场时由页面转场带走入口。回到地图后重新播放淡入。
            entry_alpha = args.map_reveal if mode == ScreenMode.SELECT and not transition else 0.0
            self.menu.draw_entry(canvas, local.map_point, now, entry_alpha)
            offset_ms = int(round(local.input_offset * 1000.0))
            self._draw_menu(canvas, point, now, offset_ms)
        self.sprites = canvas.sprites
        if not transition:
            self.departure = {}
            self.surface.draw(self.sprites)
            return

        effect, progress = transition
        if effect == TILE_DOMINO:
            self.surface.draw(domino_sprites(self.departure, self.sprites, progress))
            return

        if progress < 0.5:
            sprites = self.departure
            alpha = 1.0 - smooth(progress / 0.44)
        else:
            sprites = self.sprites
            alpha = smooth((progress - 0.56) / (1.0 - 0.56))
        self.surface.draw({
            key: sprite._replace(color=sprite.color[:3] + (sprite.color[3] * alpha,))
            for key, sprite in sprites.iteritems()
        } if alpha > 0.0 else {})

    def _draw_menu(self, canvas, point, now, offset_ms):
        """
        将设置菜单整组放到基础页面之前，保留组内层级和正面投影尺寸。
        """
        overlay = Canvas()
        self.menu.draw(overlay, self.state, self.chart, point, now, offset_ms)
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
        self.combo.reset()
        self.sprites = self.departure = {}
        self.surface.draw({})
