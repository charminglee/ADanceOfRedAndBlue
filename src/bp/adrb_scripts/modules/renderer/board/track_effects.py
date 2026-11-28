# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


import re
from collections import defaultdict, namedtuple

from ....lib.chart import TRACK_APPEARANCE_TYPES, _integer, _number
from ..camera.cues import boolean, choice, vector


Tween = namedtuple('Tween', 'at end initial target ease')
EFFECT_CHANNELS = ('appear', 'disappear', 'bridge', 'flash', 'collect')
APPEAR_TYPES = ("None", "Fade", "Extend")
DISAPPEAR_TYPES = ("None", "Fade", "Retract")
ANIMATION_FIELDS = (
    ('track_animation', APPEAR_TYPES), ('track_disappear_animation', DISAPPEAR_TYPES),
)
HEX_COLOR = re.compile(r"#?([0-9a-fA-F]{6})([0-9a-fA-F]{2})?\Z")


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
        if color is None:
            fields['color'] = None
        else:
            match = HEX_COLOR.match(color) if isinstance(color, (str, type(u""))) else None
            if not match:
                raise ValueError("track_color must be RRGGBB, RRGGBBAA or null")
            rgb, alpha = match.groups()
            fields['color'] = tuple(int(rgb[i:i + 2], 16) for i in (0, 2, 4)) + (int(alpha or "ff", 16),)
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


def _bridge(effect, at, duration, turn_off, brightness):
    """
    从当前透明度接续一次光桥切换，让三次闪光在过渡结束时归零。
    """
    target = 0.0 if turn_off else 1.0
    if 'bridge' not in effect.tracks:
        effect.bridge_visible = turn_off
        effect.tracks['bridge'] = []
    visibility = effect.tracks['bridge']
    initial = float(effect.bridge_visible)
    if visibility:
        previous = visibility[-1]
        fraction = (at - previous.at) / (previous.end - previous.at) if at < previous.end else 1.0
        initial = previous.initial + (previous.target - previous.initial) * fraction
    visibility.append(Tween(at, at + duration, initial, target, "Linear"))

    # 后一次切换替换尚未播放的闪光。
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
            for tile in tiles:
                _bridge(effects[tile], at, duration, turn_off, brightness)
        else:
            target = vector(action['target_position'], "CollectTrack.target_position")
            if None in target:
                raise ValueError("CollectTrack.target_position requires both coordinates")
            spin = _number(action.get('rotation', 90), "CollectTrack.rotation")
            for tile in tiles:
                effect = effects[tile]
                if 'collect' not in effect.tracks:
                    effect.target, effect.spin = target, spin
                    effect.tracks['collect'] = [Tween(at, at + duration, 0.0, 1.0, "InCubic")]
    return dict(effects)
