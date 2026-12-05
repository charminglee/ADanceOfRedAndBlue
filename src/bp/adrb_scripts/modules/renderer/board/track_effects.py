# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
解析谱面地砖的外观、显隐、桥接、闪光和收集特效，按进砖时刻编译为可采样动画通道。
"""


import re
from collections import defaultdict

from ....lib.chart import TRACK_APPEARANCE_TYPES, _integer, _number
from ..camera.cues import boolean, choice, vector


FLASH_COLOR_CHANNELS = ('flash_r', 'flash_g', 'flash_b')
EFFECT_CHANNELS = ('appear', 'disappear', 'bridge', 'flash', 'collect') + FLASH_COLOR_CHANNELS
BRIDGE_FLASH_STEPS = 5
APPEAR_TYPES = ("None", "Fade", "Extend")
DISAPPEAR_TYPES = ("None", "Fade", "Retract")
ANIMATION_FIELDS = (
    ('track_animation', APPEAR_TYPES), ('track_disappear_animation', DISAPPEAR_TYPES),
)
HEX_COLOR = re.compile(r"#?([0-9a-fA-F]{6})([0-9a-fA-F]{2})?\Z")


class Tween(object):
    """
    保存地砖通道的一段补间及其缓动方式。
    """
    __slots__ = ('at', 'end', 'initial', 'target', 'ease')

    def __init__(self, at, end, initial, target, ease):
        self.at = at
        self.end = end
        self.initial = initial
        self.target = target
        self.ease = ease


class TileEffects(object):
    """
    保存只影响显示的地砖配色和按歌曲时钟采样的效果。
    """
    def __init__(self):
        self.color = None
        self.appear = self.disappear = 0
        self.arrival = self.departure = (0.0, 0.0)
        self.bridge_visible = True
        self.target = (0.0, 0.0)
        self.spin = 0.0
        self.tracks = {}


def tile_index(reference, floor, last):
    """
    将相对砖号裁切到轨道首尾。
    """
    offset, kind = reference
    offset = _integer(offset, "track tile offset", -(1 << 31), (1 << 31) - 1)
    origin = {'ThisTile': floor, 'Start': 0, 'End': last}[kind]
    return max(0, min(last, origin + offset))


def timed_range(action, entries, beats, last):
    """
    以理论进砖时刻和当前拍长解析定时动作及其目标砖。
    """
    kind, floor = action['event_type'], action['floor']
    start = tile_index(action.get('start_tile', (0, "ThisTile")), floor, last)
    end = tile_index(action.get('end_tile', (0, "ThisTile")), floor, last)
    low, high = sorted((start, end))
    gap = _integer(action.get('gap_length', 0), kind + ".gap_length", 0)
    beat = beats[floor]
    at = entries[floor] + _number(action.get('angle_offset', 0), kind + ".angle_offset") * beat / 180.0
    duration = _number(action.get('duration', 1), kind + ".duration", 0.0) * beat
    return at, duration, range(low, high + 1, gap + 1)


def _appearance(action):
    """
    读取此动作修改的配色或动画字段，省略的字段继续沿用。
    """
    fields = {}
    if 'track_color_type' in action:
        choice(action['track_color_type'], ("Single",), "track_color_type")
    if 'track_color' in action:
        color = action['track_color']
        fields['color'] = None if color is None else _rgba(color, "track_color")
    for field, names in ANIMATION_FIELDS:
        if field in action:
            value = action[field]
            if value not in names:
                raise ValueError(field + " is invalid: " + repr(value))
            fields[field] = names.index(value)
    for field in ('beats_ahead', 'beats_behind'):
        if field in action:
            fields[field] = _number(action[field], field, 0.0)
    return fields


def _rgba(color, field):
    """
    读取 RGB 或 RGBA 谱面颜色，省略的透明度默认为全不透明。
    """
    match = HEX_COLOR.match(color) if isinstance(color, (str, type(u""))) else None
    if not match:
        raise ValueError(field + " must be RRGGBB or RRGGBBAA")
    rgb, alpha = match.groups()
    return tuple(int(rgb[i:i + 2], 16) for i in (0, 2, 4)) + (int(alpha or "ff", 16),)


def _entrances_and_exits(appearances, effects, poses, entries, beats):
    """
    按砖处理配色与动画规则，并编译各砖独立的进出场时间。
    """
    rules = {
        'color': None, 'track_animation': 0, 'track_disappear_animation': 0,
        'beats_ahead': 3.0, 'beats_behind': 4.0,
    }
    last = len(poses) - 1
    for tile in range(len(poses)):
        local = rules.copy()
        for action in appearances.get(tile, ()):
            changes = _appearance(action)
            local.update(changes)
            if not boolean(action.get('just_this_tile', False), "just_this_tile"):
                rules.update(changes)
        color = local['color']
        appear, disappear = local['track_animation'], local['track_disappear_animation'] if tile < last else 0
        if color is None and not (appear or disappear):
            continue
        effect = effects[tile]
        effect.color = color
        effect.appear, effect.disappear = appear, disappear
        beat = beats[tile]
        duration = min(beat * 0.5, 0.5)
        if appear:
            at = max(0.0, entries[tile] - local['beats_ahead'] * beat)
            effect.tracks['appear'] = [Tween(at, at + duration, 0.0, 1.0, "Linear" if appear == 1 else "OutSine")]
            if appear == 2 and tile:
                effect.arrival = tuple(before - now for before, now in zip(poses[tile - 1][:2], poses[tile][:2]))
        if disappear:
            at = entries[tile + 1] + local['beats_behind'] * beat
            effect.tracks['disappear'] = [Tween(at, at + duration, 0.0, 1.0, "Linear" if disappear == 1 else "OutSine")]
            if disappear == 2:
                effect.departure = tuple(after - now for after, now in zip(poses[tile + 1][:2], poses[tile][:2]))


def _bridge(effect, at, duration, turn_off, brightness, color):
    """
    在当前透明度接续一次闪烁开关，保留触发前已播放的片段。
    """
    target = 0.0 if turn_off else 1.0
    if 'bridge' not in effect.tracks:
        effect.bridge_visible = turn_off
        effect.tracks['bridge'] = []
    visibility = effect.tracks['bridge']
    initial = float(effect.bridge_visible)
    for previous in reversed(visibility):
        if at >= previous.at:
            fraction = (at - previous.at) / (previous.end - previous.at) if at < previous.end else 1.0
            initial = previous.initial + (previous.target - previous.initial) * fraction
            break
    while visibility and visibility[-1].at >= at:
        visibility.pop()
    steps = BRIDGE_FLASH_STEPS if duration else 1
    for index in range(steps):
        source, destination = (initial, target) if index % 2 == 0 else (target, initial)
        start = at + duration * index / steps
        end = at + duration * (index + 1) / steps
        visibility.append(Tween(start, end, source, destination, "Linear"))

    # 后一次切换替换尚未播放的闪光。
    if color != (255, 255, 255) or 'flash_r' in effect.tracks:
        for channel, component in zip(FLASH_COLOR_CHANNELS, color):
            value = component / 255.0
            effect.tracks.setdefault(channel, []).append(Tween(at, at, value, value, "Linear"))
    flash = effect.tracks.setdefault('flash', [])
    while flash and flash[-1].at >= at:
        flash.pop()
    if duration and brightness:
        for pulse in range(3):
            start = at + duration * pulse / 3.0
            flash.append(Tween(start, start + duration / 6.0, brightness, 0.0, "Linear"))
    else:
        flash.append(Tween(at, at, 0.0, 0.0, "Linear"))


def compile_effects(chart, poses, entries, beats):
    """
    编译静态规则和定时地砖效果，逻辑轨迹继续使用原有姿态。
    """
    appearances = defaultdict(list)
    timed = []
    for action in chart.track_actions:
        kind = action['event_type']
        if kind in TRACK_APPEARANCE_TYPES:
            appearances[action['floor']].append(action)
        elif kind in ("LightBridge", "CollectTrack"):
            timed.append((timed_range(action, entries, beats, chart.length), action))

    effects = defaultdict(TileEffects)
    if appearances:
        _entrances_and_exits(appearances, effects, poses, entries, beats)
    for (at, duration, tiles), action in sorted(timed, key=lambda pair: pair[0][0]):
        if action['event_type'] == "LightBridge":
            turn_off = boolean(action.get('turn_off', False), "LightBridge.turn_off")
            brightness = _number(action.get('brightness', 0.5), "LightBridge.brightness", 0.0)
            if brightness > 1.0:
                raise ValueError("LightBridge.brightness must be at most 1")
            color = _rgba(action.get('color', "ffffff"), "LightBridge.color")
            brightness *= color[3] / 255.0
            for tile in tiles:
                _bridge(effects[tile], at, duration, turn_off, brightness, color[:3])
        else:
            target = vector(action['target_position'], "CollectTrack.target_position")
            if None in target:
                raise ValueError("CollectTrack.target_position requires both coordinates")
            if 'target_tile' in action:
                target_floor = tile_index(action['target_tile'], action['floor'], chart.length)
                target = tuple(base + offset for base, offset in zip(poses[target_floor][:2], target))
            spin = _number(action.get('rotation', 90), "CollectTrack.rotation")
            for tile in tiles:
                effect = effects[tile]
                if 'collect' not in effect.tracks:
                    effect.target, effect.spin = target, spin
                    effect.tracks['collect'] = [Tween(at, at + duration, 0.0, 1.0, "InCubic")]
    return dict(effects)
