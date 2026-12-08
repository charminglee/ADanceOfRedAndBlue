# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-08
#  ⠀
# =================================================


"""
将谱面闪光、滤镜和辉光编译到同一原曲时间轴，供街机构建和玩家后处理取样。
"""


from bisect import bisect_right
from collections import defaultdict
from math import cos, radians, sin

from ...lib.chart import _number
from .background.config import SONG_BACKGROUNDS
from .board.track_effects import Tween, _rgba
from .camera.cues import _condition_tags, boolean, choice, floor_beat, floor_entries, floor_entry_beats, repeat_placements
from .camera.easing import EASE_NAMES, ease_value


FLASH_PLANES = ("Background", "Foreground")
DISTORTION_FILTERS = ("Fisheye", "Waves", "LightWater", "Aberration", "Glitch", "MotionBlur")
COLOR_FILTERS = ("Grayscale", "Sepia", "Invert", "Contrast", "Posterize", "Drawing", "OilPaint")
ATMOSPHERE_FILTERS = ("VHS", "Static", "Grain", "Compression", "EightiesTV", "Rain", "Blizzard", "PixelSnow")
FILTERS = DISTORTION_FILTERS + COLOR_FILTERS + ATMOSPHERE_FILTERS
DISTORTION = "adrb_chart_distortion"
COLOR = "adrb_chart_color"
ATMOSPHERE = "adrb_chart_atmosphere"
BLOOM = "adrb_chart_bloom"


def _sample(tween, at):
    """
    在曲目时钟上取样参数补间，完成后保持目标值。
    """
    if tween.end <= at:
        return tween.target
    amount = ease_value(tween.ease, (at - tween.at) / (tween.end - tween.at))
    return tuple(start + (end - start) * amount for start, end in zip(tween.initial, tween.target))


def _filter_parameters(filters, names):
    """
    分开编码强度和开关，保留强度为零或负数的已启用滤镜。
    """
    active = sum(1 << index for index, name in enumerate(names) if name in filters)
    return tuple(filters.get(name, 0.0) for name in names), float(active)


def post_process_parameters(filters, bloom, at, motion, pixel):
    """
    按共享 GLSL 的 EXTRA_VECTOR 顺序生成游戏和编辑器使用的后处理参数。
    """
    distortion, distortion_mask = _filter_parameters(filters, DISTORTION_FILTERS)
    color, color_mask = _filter_parameters(filters, COLOR_FILTERS)
    atmosphere, atmosphere_mask = _filter_parameters(filters, ATMOSPHERE_FILTERS)
    return (
        (DISTORTION, (
            ('low', distortion[:4]), ('high', distortion[4:] + (at, distortion_mask)), ('view', motion + pixel),
        ) if distortion_mask else ()),
        (COLOR, (
            ('low', color[:4]), ('high', color[4:] + (color_mask,)), ('pixel', pixel),
        ) if color_mask else ()),
        (ATMOSPHERE, (
            ('low', atmosphere[:4]), ('high', atmosphere[4:]), ('time', (at, atmosphere_mask)),
        ) if atmosphere_mask else ()),
        (BLOOM, (
            ('settings', (max(0.0, bloom[0]), max(0.0, bloom[1])) + pixel),
            ('tint', tuple(max(0.0, min(1.0, channel)) for channel in bloom[2:])),
        ) if bloom else ()),
    )


def camera_motion(previous, current):
    """
    从同一对局相邻时刻的街机镜头样本计算单帧运动模糊方向。
    """
    if not previous or not current or current[0] != previous[0] or not 0.0 < current[1] - previous[1] <= 0.15:
        return 0.0, 0.0
    focus, rotation, zoom = current[2]
    if zoom <= 0.0:
        return 0.0, 0.0
    offset_x, offset_y = (a - b for a, b in zip(focus, previous[2][0]))
    angle = radians(rotation)
    c, s = cos(angle), sin(angle)
    scale = 0.112 / (1.5 * zoom * 60.0 * (current[1] - previous[1]))
    dx = (c * offset_x + s * offset_y) * scale / 1.5
    dy = (s * offset_x - c * offset_y) * scale
    return max(-0.04, min(0.04, dx)), max(-0.04, min(0.04, dy))


class ScreenEffects(object):
    """
    保存街机闪光曲线及玩家滤镜和辉光的可查询状态。
    """
    def __init__(self, chart):
        entries = floor_entries(chart)
        beats = tuple(floor_beat(arc) for arc in chart.arcs) + (chart.arcs[-1].beat,)
        entry_beats = floor_entry_beats(chart, beats)
        repeats = defaultdict(dict)
        bound = defaultdict(set)
        for action in chart.camera_actions:
            kind, floor = action['event_type'], action['floor']
            if kind == "RepeatEvents":
                for tag in action['tag'].split():
                    repeats[floor][tag] = action
            elif kind == "SetConditionalEvents":
                bound[floor].update(_condition_tags(action))
            elif kind == "SetInputEvent":
                bound[floor].add(action['target_event_tag'])

        # 每个时刻按谱面声明的先后应用事件，包括同一砖的重复副本。
        cues = []
        for action in chart.screen_actions:
            kind = action['event_type']
            field = "floor {0} {1}.".format(action['floor'], kind)
            tag = action.get('event_tag', "")
            if tag and bound[action['floor']].intersection((tag,) + tuple(tag.split())):
                raise ValueError(field + "event_tag must refer to a timed screen effect")
            angle = _number(action.get('angle_offset', 0.0), field + 'angle_offset')
            duration = _number(action.get('duration', 1.0 if kind == "Flash" else 0.0), field + 'duration', 0.0)
            ease = choice(action.get('ease', "Linear"), EASE_NAMES, field + 'ease')
            for floor, offset in repeat_placements(action, repeats, entry_beats):
                beat = beats[floor]
                at = _number(entries[floor] + (angle + offset) * beat / 180.0, field + 'time')
                end = _number(at + duration * beat, field + 'end')
                cues.append((at, end, ease, action, field))
        cues.sort(key=lambda item: item[0])

        self.flash = ([], [])
        self.flash_range = ()
        self.motion_blur = False
        self.filter_times, self.filters = [], []
        self.bloom_times, self.bloom = [], []
        active_filters = {}
        bloom_target = (0.5, 0.0, 1.0, 1.0, 1.0)
        for at, end, ease, action, field in cues:
            kind = action['event_type']
            if kind == "Flash":
                plane = choice(action.get('plane', "Background"), FLASH_PLANES, field + 'plane')
                first = _rgba(action.get('start_color', "ffffff"), field + 'start_color')[:3]
                last = _rgba(action.get('end_color', "ffffff"), field + 'end_color')[:3]
                start_alpha = min(100.0, _number(action.get('start_opacity', 100.0), field + 'start_opacity', 0.0))
                end_alpha = min(100.0, _number(action.get('end_opacity', 0.0), field + 'end_opacity', 0.0))
                self.flash[FLASH_PLANES.index(plane)].append(Tween(
                    at, end, first + (start_alpha / 100.0,), last + (end_alpha / 100.0,), ease,
                ))
            elif kind == "SetFilter":
                name = action.get('filter', "Grayscale")
                if name not in FILTERS:
                    raise ValueError(field + "filter is unsupported: " + repr(name))
                strength = _number(action.get('intensity', 100.0), field + 'intensity') / 100.0
                enabled = boolean(action.get('enabled', True), field + 'enabled')
                previous = active_filters.get(name)
                if boolean(action.get('disable_others', False), field + 'disable_others'):
                    active_filters.clear()
                if enabled:
                    initial = previous.target if previous else (0.5 if name == "Aberration" else 0.0,)
                    active_filters[name] = Tween(at, end, initial, (strength,), ease)
                    self.motion_blur = self.motion_blur or name == "MotionBlur"
                else:
                    active_filters.pop(name, None)
                self.filter_times.append(at)
                self.filters.append(tuple(active_filters.items()))
            else:
                enabled = boolean(action.get('enabled', True), field + 'enabled')
                threshold = _number(action.get('threshold', 50.0), field + 'threshold', 0.0) / 100.0
                strength = _number(action.get('intensity', 100.0), field + 'intensity', 0.0) / 100.0
                tint = _rgba(action.get('color', "ffffff"), field + 'color')[:3]
                target = (threshold, strength) + tuple(channel / 255.0 for channel in tint)
                self.bloom_times.append(at)
                self.bloom.append(Tween(at, end, bloom_target, target, ease) if enabled else None)
                bloom_target = target

        # 有逐曲背景时共用同一个时钟字，构建器记录背景原点在其中的位置。
        flashes = self.flash[0] + self.flash[1]
        if flashes:
            start = min(chart.song_origin(step) for step in chart.checkpoints | {chart.first_step})
            start = min(0.0, start, min(flash.at for flash in flashes))
            background_end = SONG_BACKGROUNDS[chart.path][1] if chart.path in SONG_BACKGROUNDS else 0.0
            end = max(background_end, max(flash.end for flash in flashes), start + 1.0 / 256.0)
            _number(end - start, "Flash.clock_span")
            self.flash_range = start, end

    def post_process_at(self, at):
        """
        恢复指定原曲位置的全屏参数，支持倒退、检查点和同刻覆盖。
        """
        index = bisect_right(self.filter_times, at) - 1
        filters = {name: _sample(tween, at)[0] for name, tween in self.filters[index]} if index >= 0 else {}
        index = bisect_right(self.bloom_times, at) - 1
        bloom = self.bloom[index] if index >= 0 else None
        return filters, _sample(bloom, at) if bloom else ()
