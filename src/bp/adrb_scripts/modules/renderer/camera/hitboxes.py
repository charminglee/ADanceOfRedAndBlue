# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


import math

from ....lib.chart import _integer, _number
from .cues import DECORATION_REFERENCES, boolean, choice, vector
from .motion import NO_TIME, Tween, ZERO


CAMERA_PLACEMENTS = ("Camera", "CameraAspect")
SHAPES = ("Box", "Circle", "Capsule")
DETECT_TARGETS = ("Planet", "Decoration")
PLANET_TARGETS = ("Any", "Center", "Orbiting")
TRIGGERS = ("Once", "PerTouch", "Repeat")


def _rotate(x, y, angle):
    """
    将局部点绕 Z 轴旋转到谱面坐标。
    """
    radians = math.radians(angle)
    cosine, sine = math.cos(radians), math.sin(radians)
    return x * cosine - y * sine, x * sine + y * cosine


def _overlaps(left, right):
    """
    以顶点、边法线和圆角半径检验两个凸形状是否相交。
    """
    a, radius_a = left
    b, radius_b = right
    axes = [(x - u, y - v) for x, y in a for u, v in b]
    for polygon in (a, b):
        if len(polygon) > 1:
            axes.extend((y - v, u - x) for (x, y), (u, v) in zip(polygon, polygon[1:] + polygon[:1]))
    for x, y in axes:
        span = math.hypot(x, y) * (radius_a + radius_b)
        first = [x * u + y * v for u, v in a]
        second = [x * u + y * v for u, v in b]
        if min(first) - max(second) > span or min(second) - max(first) > span:
            return False
    return True


class Hitbox(object):
    """
    解码参与镜头标签触发的装饰碰撞体，并维护它的变换。
    """
    def __init__(self, spec, track):
        floor = _integer(spec['floor'], "hitbox.floor", 0, len(track.tiles) - 1)
        self.tile = track.tiles[floor]
        self.tile_size = track.tile_size
        self.tags = frozenset(spec.get('tag', "").split())
        self.event_tags = tuple(spec.get('hitbox_event_tag', "").split())
        self.deco_tags = frozenset(spec.get('hitbox_deco_tag', "").split())
        self.detector = choice(spec.get('hitbox_detect_target', "Planet"), DETECT_TARGETS, "hitbox.detect_target")
        self.planet = choice(spec.get('hitbox_target_planet', "Any"), PLANET_TARGETS, "hitbox.target_planet")
        self.trigger = choice(spec.get('hitbox_trigger_type', "Once"), TRIGGERS, "hitbox.trigger_type")
        self.interval = _number(spec.get('hitbox_repeat_interval', 0.0), "hitbox.repeat_interval", 0.0) / 1000.0
        self.shape = choice(spec.get('fail_hitbox_type', "Box"), SHAPES, "hitbox.shape")
        self.dimensions = vector(spec['size'], "hitbox.size")
        if min(self.dimensions) <= 0.0:
            raise ValueError("hitbox.size must be positive")
        self.offset = tuple(axis / self.tile_size for axis in vector(spec.get('fail_hitbox_offset', ZERO), "hitbox.offset"))
        self.shape_scale = vector(spec.get('fail_hitbox_scale', (100, 100)), "hitbox.shape_scale")
        self.shape_rotation = _number(spec.get('fail_hitbox_rotation', 0), "hitbox.shape_rotation")
        self.lock_rotation = boolean(spec.get('lock_rotation', False), "hitbox.lock_rotation")
        self.lock_scale = boolean(spec.get('lock_scale', False), "hitbox.lock_scale")
        self.start_zoom = track.initial['zoom']
        if self.lock_scale and not self.start_zoom:
            raise ValueError("hitbox.lock_scale requires a positive initial zoom")
        self.scale_multiplier = _number(spec.get('scale_multiplier', 1.0), "hitbox.scale_multiplier", 0.0)

        self.placement = choice(spec.get('relative_to', "Tile"), DECORATION_REFERENCES, "hitbox.relative_to")
        self.base = vector(spec.get('position', ZERO), "hitbox.position")
        self.params = {}
        for name, default in (
            ('position', self.base), ('pivot_offset', ZERO), ('parallax', ZERO),
            ('parallax_offset', ZERO), ('scale', (100, 100)),
        ):
            self.params[name] = [Tween(axis, axis) for axis in vector(spec.get(name, default), "hitbox." + name)]
        self.start_rotation = _number(spec.get('rotation', 0.0), "hitbox.rotation")
        self.rotation = Tween(0.0, 0.0)
        self.hit = False
        self.touching = False
        self.last_hit = NO_TIME

    def move(self, cue, at):
        """
        在装饰标签命中时按各轴更新碰撞体变换。
        """
        action = cue.action
        relative = action.get('relative_to')
        if relative and relative != "LastPosition":
            self.placement = relative
        for source, name in (
            ('position_offset', 'position'), ('pivot_offset', 'pivot_offset'),
            ('scale', 'scale'), ('parallax', 'parallax'), ('parallax_offset', 'parallax_offset'),
        ):
            if source not in action:
                continue
            channels = self.params[name]
            for index, axis in enumerate(action[source]):
                if axis is None:
                    continue
                start = channels[index].end
                if name == 'position':
                    base = channels[index].value(at) if relative == "LastPosition" else self.base[index]
                    axis += base
                channels[index] = Tween(start, axis, at, cue.duration, cue.ease)
        if 'rotation' in action:
            self.rotation = Tween(self.rotation.end, action['rotation'], at, cue.duration, cue.ease)

    def geometry(self, at, planets, active_color, pose):
        """
        将框、圆或胶囊变成世界里的凸多边形及圆角。
        """
        focus, camera_angle, zoom = pose
        x, y = (channel.value(at) for channel in self.params['position'])
        pivot_x, pivot_y = (channel.value(at) for channel in self.params['pivot_offset'])
        sx, sy = (channel.value(at) * (self.scale_multiplier / 100.0) for channel in self.params['scale'])
        angle = self.start_rotation + self.rotation.value(at)
        if self.lock_rotation:
            angle += camera_angle
        if self.lock_scale:
            sx, sy = sx * zoom / self.start_zoom, sy * zoom / self.start_zoom
        if self.placement in CAMERA_PLACEMENTS:
            # 屏幕坐标单位是窗口高度的 1/20。Camera 的横轴还乘窗口宽高比。
            span = 0.5 * zoom / self.tile_size
            aspect = 1.5 if self.placement == "Camera" else 1.0
            x, y = _rotate((x + pivot_x) * span * aspect, (y + pivot_y) * span, camera_angle)
            x, y = x + focus[0], y + focus[1]
        else:
            if self.placement == "Tile":
                x, y = x + self.tile[0], y + self.tile[1]
            elif self.placement in ("RedPlanet", "BluePlanet"):
                color = 0 if self.placement == "RedPlanet" else 1
                px, py = planets[0 if color == active_color else 1]
                x, y = x + px, y + py
            elif self.placement == "GreenPlanet":
                return None
            parallax = [channel.value(at) / 100.0 for channel in self.params['parallax']]
            ox, oy = (channel.value(at) for channel in self.params['parallax_offset'])
            x += (focus[0] - x) * parallax[0] + ox
            y += (focus[1] - y) * parallax[1] + oy
            ux, uy = _rotate(pivot_x, pivot_y, angle)
            x, y = x + ux, y + uy
        hx, hy = _rotate(self.offset[0] * sx, self.offset[1] * sy, angle + self.shape_rotation)
        center = (x + hx, y + hy)
        box_x, box_y = (abs(size * scale / 200.0) for size, scale in zip(self.dimensions, self.shape_scale))
        if self.shape == "Circle":
            radius = math.hypot(*self.shape_scale) * self.dimensions[0] * max(abs(sx), abs(sy)) / 200.0
            return (center,), radius

        if self.shape == "Capsule":
            horizontal = self.shape_scale[0] > self.shape_scale[1]
            half, side = (box_x * abs(sx), box_y * abs(sy)) if horizontal else (box_y * abs(sy), box_x * abs(sx))
            span = max(0.0, half - side)
            dx, dy = _rotate(span if horizontal else 0.0, span if not horizontal else 0.0, angle + self.shape_rotation)
            return ((center[0] - dx, center[1] - dy), (center[0] + dx, center[1] + dy)), min(half, side)

        corners = []
        for u, v in ((-box_x, -box_y), (box_x, -box_y), (box_x, box_y), (-box_x, box_y)):
            dx, dy = _rotate(u * sx, v * sy, angle + self.shape_rotation)
            corners.append((center[0] + dx, center[1] + dy))
        return tuple(corners), 0.0

    def contact(self, touching, at):
        """
        在接触开始、首次命中或重复间隔到达时触发。
        """
        if self.trigger == "Once":
            fire = touching and not self.hit
        elif self.trigger == "PerTouch":
            fire = touching and not self.touching
        else:
            fire = touching and at > self.last_hit and at - self.last_hit >= self.interval
        self.touching = touching
        if fire:
            self.hit = True
            self.last_hit = at
        return fire


class CameraHitboxes(object):
    """
    用街机的两个星球及谱面装饰检测镜头标签碰撞。
    """
    def __init__(self, track):
        self.boxes = tuple(Hitbox(spec, track) for spec in track.decorations)
        self.radius = 0.3 / track.tile_size

    def move(self, cue, at):
        """
        将 MoveDecorations 应用到同标签的碰撞体。
        """
        targets = frozenset(cue.action['tag'].split())
        for box in self.boxes:
            if box.tags & targets:
                box.move(cue, at)

    def contacts(self, at, planets, pose, active_color):
        """
        返回本帧产生的碰撞标签。
        """
        placed = [(box, box.geometry(at, planets, active_color, pose)) for box in self.boxes]
        for box, geometry in placed:
            if not box.event_tags or geometry is None:
                continue
            if box.detector == "Planet":
                targets = planets if box.planet == "Any" else planets[:1] if box.planet == "Center" else planets[1:]
                touching = any(_overlaps(geometry, ((point,), self.radius)) for point in targets)
            else:
                touching = any(
                    other is not box and other_shape is not None and box.deco_tags & other.tags
                    and _overlaps(geometry, other_shape)
                    for other, other_shape in placed
                )
            if box.contact(touching, at):
                yield box.event_tags
