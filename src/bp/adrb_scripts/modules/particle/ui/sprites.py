# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-29
#  ⠀
# =================================================


from collections import namedtuple

from ...arcade.layout import ORIENTATIONS


Atlas = namedtuple("Atlas", "effect width height")
Region = namedtuple("Region", "atlas x y width height")
Sprite = namedtuple("Sprite", "region bounds color depth")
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
        new_depths = [
            sprite.depth for key, sprite in visible.items()
            if key not in self.emitters or self.emitters[key][1] != sprite.region.atlas
        ]
        first_new_depth = min(new_depths) if new_depths else None
        # 混合粒子按创建顺序叠加。先释放旧图元，再按从底到顶的顺序创建。
        for key, (emitter, atlas, _, _) in self.emitters.items():
            if (
                key not in visible
                or visible[key].region.atlas != atlas
                or (first_new_depth is not None and visible[key].depth > first_new_depth)
            ):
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
