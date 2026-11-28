# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


from collections import defaultdict, namedtuple

from ....common.worlds import WORLDS
from ....lib.chart import _integer, _number
from ..camera.cues import boolean, choice, floor_beat, floor_entries, tile_size, vector
from ..camera.easing import EASE_NAMES, ease_value


ANGLE_TICKS = 1020
TRACK_PATHS = tuple(sorted({path for world in WORLDS for _, path in world['charts']}))
TRACK_NUMBERS = {path: index + 1 for index, path in enumerate(TRACK_PATHS)}
HALF_WIDTHS = {"Short": 0.413 / 1.0, "Long": 0.4125 / 1.5}
CLOCK_RATE = 256
CLOCK_ZERO = 8 * CLOCK_RATE
TRACK_CHART_BASE = 16
TRACK_WORD_BASE = 128
# 512×4096 的图集中每块地砖至少占用 8 个像素。
TRACK_FLOOR_BASE = 1 << 18
CLOCK_MAX = (1 << 24) // TRACK_WORD_BASE - 1
CHANNELS = ('x', 'y', 'rotation', 'scale_x', 'scale_y', 'opacity')
Tween = namedtuple('Tween', 'at end initial target ease')


def direction_code(angle):
    """
    量化砖边的连接方向，0 留给轨道首尾的空连接。
    """
    return 1 + int(round(angle * ANGLE_TICKS / 360.0)) % ANGLE_TICKS


def _tile_index(reference, floor, last):
    """
    按 IDFromTile 的参照和首尾裁切规则解析砖号。
    """
    offset, kind = reference
    offset = _integer(offset, "track tile offset", -(1 << 31), (1 << 31) - 1)
    origin = {'ThisTile': floor, 'Start': 0, 'End': last}[kind]
    return max(0, min(last, origin + offset))


def _positioned_floors(chart):
    """
    按 ApplyEventsToFloors 的当前砖与后续砖状态分别应用预摆。
    """
    events = defaultdict(list)
    for action in chart.track_actions:
        if action['event_type'] == "PositionTrack" and not boolean(action.get('editor_only', False), "editor_only"):
            events[action['floor']].append(action)

    bases = list(chart.tiles)
    positions = list(bases)
    initial_stick = boolean(chart.track_settings.get('stick_to_floors', True), "stick_to_floors")
    persistent = [0.0, 0.0, 0.0, 1.0, 1.0, initial_stick]
    props = ('rotation', 'scale', 'opacity')
    poses, sticking = [], []
    for floor, (x, y) in enumerate(bases):
        local = persistent[:]
        for action in events[floor]:
            single = boolean(action.get('just_this_tile', False), "just_this_tile")
            if 'position_offset' in action:
                dx, dy = vector(action['position_offset'], "PositionTrack.position_offset")
                dx = _number(dx, "PositionTrack.position_offset.x")
                dy = _number(dy, "PositionTrack.position_offset.y")
                local[0] += dx
                local[1] += dy
                reference = _tile_index(action.get('relative_to', (0, "ThisTile")), floor, chart.length)
                if reference != floor:
                    ref_x, ref_y = positions[reference]
                    local[0] += ref_x - x - persistent[0]
                    local[1] += ref_y - y - persistent[1]
                if not single:
                    persistent[:2] = local[:2]
            for index, name in enumerate(props, 2):
                if name in action:
                    local[index] = _number(action[name], "PositionTrack." + name) / (1.0 if index == 2 else 100.0)
                    if not single:
                        persistent[index] = local[index]
            if 'stick_to_floors' in action:
                local[5] = boolean(action['stick_to_floors'], "PositionTrack.stick_to_floors")
                if not single:
                    persistent[5] = local[5]
        dx, dy, rotation, scale, opacity, stick = local
        positions[floor] = (x + dx, y + dy)
        poses.append(positions[floor] + (rotation, scale, scale, opacity))
        sticking.append(stick)
    return tuple(poses), tuple(sticking)


def _movement(action, entries, beats, last):
    """
    读取 ffxMoveFloorPlus 的范围、歌曲时刻和六个独立补间通道。
    """
    floor = action['floor']
    start = _tile_index(action.get('start_tile', (0, "ThisTile")), floor, last)
    end = _tile_index(action.get('end_tile', (0, "ThisTile")), floor, last)
    low, high = sorted((start, end))
    gap = _integer(action.get('gap_length', 0), "MoveTrack.gap_length", 0)
    beat = beats[floor]
    at = entries[floor] + _number(action.get('angle_offset', 0), "MoveTrack.angle_offset") * beat / 180.0
    duration = _number(action.get('duration', 1), "MoveTrack.duration", 0.0) * beat
    ease = choice(action.get('ease', "Linear"), EASE_NAMES, "MoveTrack.ease")
    dx, dy = vector(action.get('position_offset', (None, None)), "MoveTrack.position_offset")
    sx, sy = vector(action.get('scale', (None, None)), "MoveTrack.scale")
    rotation = _number(action['rotation_offset'], "MoveTrack.rotation_offset") if 'rotation_offset' in action else None
    opacity = _number(action['opacity'], "MoveTrack.opacity") / 100.0 if 'opacity' in action else None
    return at, floor, duration, ease, range(low, high + 1, 1 + gap), (
        dx, dy, rotation, sx / 100.0 if sx is not None else None, sy / 100.0 if sy is not None else None, opacity,
    )


def _timelines(poses, moves):
    """
    烘焙各砖独立通道；接管时按 Kill(complete: true) 从上一条目标开始。
    """
    tracks = [{} for _ in poses]
    for at, _, duration, ease, tiles, targets in sorted(moves, key=lambda move: move[:2]):
        for tile in tiles:
            for channel, target in enumerate(targets):
                if target is None:
                    continue
                track = tracks[tile].setdefault(channel, [])
                if channel < 2:
                    target += poses[tile][channel]
                initial = track[-1].target if track else poses[tile][channel]
                # 同一拍内上一条已完成，保留最后一条作为该时刻可见的补间。
                if track and track[-1].at == at:
                    track.pop()
                track.append(Tween(at, at + duration, initial, target, ease))
    return tuple(tracks)


def _position_at(pose, track, at):
    """
    采样当前承载星球的砖中心；未贴砖时使用预摆后的起始位置。
    """
    point = list(pose[:2])
    for axis in (0, 1):
        if axis not in track:
            continue
        for tween in reversed(track[axis]):
            if at < tween.at:
                continue
            if at >= tween.end:
                point[axis] = tween.target
            else:
                progress = ease_value(tween.ease, (at - tween.at) / (tween.end - tween.at))
                point[axis] = tween.initial + (tween.target - tween.initial) * progress
            break
    return tuple(point)


class TrackLayout(object):
    """
    为 CPU 星球位置和 GPU 轨道图集共享原版预摆与定时 MoveTrack 数据。
    """
    def __init__(self, chart):
        shape = choice(chart.track_settings.get('tile_shape', "Long"), tuple(HALF_WIDTHS), "settings.tile_shape")
        self.tile_size = tile_size(shape)
        self.half_width = HALF_WIDTHS[shape]
        self.poses, self.sticking = _positioned_floors(chart)
        self.judgment_floors = tuple(step for step, arc in enumerate(chart.arcs) if not arc.auto) + (chart.length,)
        self.judgment_ranks = {floor: rank for rank, floor in enumerate(self.judgment_floors)}
        self.entries = floor_entries(chart)
        self.checkpoints = ()
        automatic = []
        resets = defaultdict(list)
        beats = tuple(floor_beat(arc) for arc in chart.arcs) + (chart.arcs[-1].beat,)
        recovery_tags = {
            action['floor']: action.get('on_checkpoint_tag') for action in chart.camera_actions
            if action['event_type'] == "SetConditionalEvents"
        }
        for action in chart.track_actions:
            if action['event_type'] != "MoveTrack":
                continue
            # 街机固定使用完整特效模式；max_vfx_only 不会屏蔽此处的动作。
            boolean(action.get('max_vfx_only', False), "MoveTrack.max_vfx_only")
            move = _movement(action, self.entries, beats, chart.length)
            tag = action.get('event_tag', "")
            floor = action['floor']
            if not tag:
                automatic.append(move)
            elif tag == recovery_tags.get(floor):
                resets[floor].append(move)
            else:
                raise ValueError("MoveTrack on floor {0}: bake hit-triggered actions before loading".format(floor))

        self.moves = bool(automatic or resets)
        self.variants = [_timelines(self.poses, automatic)]
        if resets:
            self.checkpoints = tuple(sorted(set(chart.checkpoints) - {chart.first_step}))
            if len(self.checkpoints) >= TRACK_WORD_BASE // TRACK_CHART_BASE:
                raise ValueError("too many MoveTrack checkpoint variants")
            for checkpoint in self.checkpoints:
                # 恢复时只加入最近一道保留恢复事件的砖。
                candidates = [tile for tile in resets if tile <= checkpoint]
                self.variants.append(_timelines(self.poses, automatic + resets[max(candidates)]) if candidates else self.variants[0])

    def frame(self, chart_id, at, first_step):
        """
        在现有曲目编号通道打包有界歌曲时钟和检查点轨道分支。
        """
        variant = self.checkpoints.index(first_step) + 1 if first_step in self.checkpoints else 0
        if variant:
            at = max(at, self.entries[first_step])
        if not chart_id or not self.moves:
            return float(chart_id), at, variant
        ticks = max(0, min(CLOCK_MAX, int(round(at * CLOCK_RATE)) + CLOCK_ZERO))
        return float(chart_id + variant * TRACK_CHART_BASE + ticks * TRACK_WORD_BASE), (ticks - CLOCK_ZERO) / float(CLOCK_RATE), variant

    def position(self, floor, at, variant):
        """
        星球贴砖时跟随渲染砖，否则留在预摆后的逻辑中心。
        """
        pose = self.poses[floor]
        return _position_at(pose, self.variants[variant][floor], at) if self.sticking[floor] else pose[:2]
