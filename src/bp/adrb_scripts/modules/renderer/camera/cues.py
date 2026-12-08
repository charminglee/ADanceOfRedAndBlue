# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-06
#  ⠀
# =================================================


"""
解析曲目中的镜头移动、震动、判定触发与输入条件，编译为可共享的 CameraTrack 时间表。
"""


from bisect import bisect_right
from collections import defaultdict

from ....lib.chart import _integer, _number
from .easing import EASE_NAMES


TILE_SIZE = 1.5
REFERENCES = ("Player", "Tile", "Global", "LastPosition", "LastPositionNoRotation")
LAST_REFERENCES = REFERENCES[3:]
INPUT_TARGETS = ("Any", "Action1", "Action2", "Confirm", "Up", "Down", "Left", "Right")
INPUT_STATES = ("Down", "Up")
CAMERA_TARGETS = ("Arcade", "Player", "Both")
MOVEMENT_TYPES = ("MoveCamera", "ShakeScreen")
HIT_MOVEMENT_TYPES = ("JerkCamera", "RestoreCamera", "SetCameraPulse")
CONDITIONS = (
    ('perfect_tag',),
    ('early_perfect_tag', 'hit_tag'),
    ('late_perfect_tag', 'hit_tag'),
    ('very_early_tag', 'barely_tag'),
    ('very_late_tag', 'barely_tag'),
    ('too_early_tag', 'miss_tag'),
    ('too_late_tag', 'miss_tag'),
    ('loss_tag',),
    ('on_checkpoint_tag',),
)
EMPTY_TAGS = frozenset(("", "NONE", "无", "無", "AUCUN", "ŽÁDNÝ", "NICHTS"))


class CameraCue(object):
    """
    保存编译后的镜头动作、触发时间和缓动参数。
    """
    __slots__ = ('at', 'floor', 'delay', 'duration', 'ease', 'action')

    def __init__(self, at, floor, delay, duration, ease, action):
        self.at = at
        self.floor = floor
        self.delay = delay
        self.duration = duration
        self.ease = ease
        self.action = action


def choice(value, choices, field):
    """
    读取谱面枚举，接受原格式使用的名称和编号。
    """
    if type(value) is int and 0 <= value < len(choices):
        return choices[value]
    if value not in choices:
        raise ValueError(field + " is invalid: " + repr(value))
    return value


def boolean(value, field):
    """
    读取导出谱面的布尔开关。
    """
    if type(value) is not bool:
        raise ValueError(field + " must be a boolean")
    return value


def vector(value, field):
    """
    读取坐标或统一的双轴数值。动画坐标允许单轴为空。
    """
    if type(value) in (int, float):
        value = (value, value)
    if not isinstance(value, (list, tuple)) or len(value) != 2:
        raise ValueError(field + " must have two coordinates")
    return tuple(None if axis is None else _number(axis, field) for axis in value)


def tile_size(shape="Long"):
    """
    校验砖型并返回 Long 砖长，用于坐标与震动强度换算。
    """
    choice(shape, ("Long",), "settings.tile_shape")
    return TILE_SIZE


def floor_beat(arc):
    """
    用砖内走完普通转角的平均速度计算特效拍长。
    """
    turn = abs(arc.sweep)
    if not turn or len(arc.speed_parts) == 1:
        return arc.initial_beat
    # 原作的 floor.speed 以普通出段角计算，停顿单独计时。
    for at, angle, speed in reversed(arc.speed_parts):
        if angle < turn:
            return (at - arc.motion_start + (turn - angle) / speed) * (180.0 / turn)


def floor_entries(chart):
    """
    按进入砖而不是离开砖的时刻安排谱面特效。
    """
    return (
        (chart.arcs[0].target - chart.count_in * chart.arcs[0].initial_beat,)
        + tuple(arc.start for arc in chart.arcs[1:]) + (chart.arcs[-1].target,)
    )


def floor_entry_beats(chart, beats):
    """
    计算 RepeatEvents 按砖重复时使用的累计拍数。
    """
    entry_beats = [-1.0, 0.0]
    for arc, beat in zip(chart.arcs[1:], beats[1:]):
        entry_beats.append(entry_beats[-1] + abs(arc.sweep) / 180.0 + (arc.motion_start - arc.start) / beat)
    return entry_beats


def repeat_placements(action, repeats, entry_beats):
    """
    按标签展开动作，依次提供触发砖和附加角偏移。
    """
    floor = action['floor']
    tagged = repeats.get(floor, {})
    repeat = next((tagged[tag] for tag in action.get('event_tag', "").split() if tag in tagged), None)
    count, interval, gap, execute_here = 0, 0.0, 1, False
    if repeat:
        by_beat = choice(repeat['repeat_type'], ("Beat", "Floor"), "RepeatEvents.repeat_type") == "Beat"
        count = _integer(repeat['repetitions' if by_beat else 'floor_count'], "RepeatEvents.count", 0)
        if by_beat:
            interval = _number(repeat['interval'], "RepeatEvents.interval", 0.0)
        gap = _integer(repeat.get('gap_length', 1), "RepeatEvents.gap_length", 0)
        execute_here = boolean(repeat.get('execute_on_current_floor', False), "RepeatEvents.execute_on_current_floor")

    for index in range(count + 1):
        target = floor if interval else floor + index * gap
        if target >= len(entry_beats):
            break
        offset = interval * index if interval else (0.0 if execute_here else entry_beats[target] - entry_beats[floor])
        yield target if execute_here else floor, offset * 180.0


def _condition_tags(action):
    """
    优先取各判定专用标签，再读取该判定组的共用标签。
    """
    return tuple(
        next((action[key] for key in fields if key in action and action[key] not in EMPTY_TAGS), "")
        for fields in CONDITIONS
    )


class CameraTrack(object):
    """
    编译一首曲子的镜头及触发时间。实例可供多局共用。
    """
    rotation_target = shake_target = pulse_target = "Player"

    def __init__(self, chart, tiles=None):
        settings = chart.camera_settings
        self.tiles = chart.tiles if tiles is None else tiles
        self.first_step = chart.first_step
        # 原有开关仍可显式选择街机目标，新参数可独立设置三个通道。
        move_to_player = boolean(settings.get('player_rotation_and_shake', True), "settings.player_rotation_and_shake")
        pulse_to_player = boolean(settings.get('player_pulse_on_floor', True), "settings.player_pulse_on_floor")
        movement_target = "Player" if move_to_player else "Arcade"
        self.rotation_target = choice(
            settings.get('camera_rotation_target', movement_target), CAMERA_TARGETS, "settings.camera_rotation_target",
        )
        self.shake_target = choice(
            settings.get('camera_shake_target', movement_target), CAMERA_TARGETS, "settings.camera_shake_target",
        )
        self.pulse_target = choice(
            settings.get('camera_pulse_target', "Player" if pulse_to_player else "Arcade"),
            CAMERA_TARGETS, "settings.camera_pulse_target",
        )
        self.pulse = boolean(settings.get('pulse_on_floor', True), "settings.pulse_on_floor")
        self.size = _number(settings.get('camera_size', 5.0), "settings.camera_size", 0.0)
        if not self.size:
            raise ValueError("settings.camera_size must be positive")
        self.pulse_magnitude = _number(settings.get('pulse_magnitude', 0.2), "settings.pulse_magnitude", 0.0)
        self.follow_speed_changes = boolean(settings.get('follow_speed_changes', True), "settings.follow_speed_changes")
        self.base_beat = chart.base_beat
        self.legacy = boolean(settings.get('legacy_cam_relative_to', False), "settings.legacy_cam_relative_to")
        self.tile_size = tile_size(settings.get('tile_shape', "Long"))
        self.beats = tuple(floor_beat(arc) for arc in chart.arcs) + (chart.arcs[-1].beat,)
        self.entries = floor_entries(chart)
        self.checkpoints = tuple(arc.motion_start for arc in chart.arcs)
        self.initial = {
            'event_type': "MoveCamera",
            'relative_to': choice(settings.get('relative_to', "Player"), REFERENCES, "settings.relative_to"),
            'position': vector(settings.get('position', (0, 0)), "settings.position"),
            'rotation': _number(settings.get('rotation', 0.0), "settings.rotation"),
            'zoom': _number(settings.get('zoom', 100.0), "settings.zoom", 0.0) / 100.0,
            'dont_disable': boolean(settings.get('start_cam_low_vfx', False), "settings.start_cam_low_vfx"),
            'min_vfx_only': False,
        }

        # 重复事件的 Floor 模式也需要按砖累计的拍数。
        entry_beats = floor_entry_beats(chart, self.beats)
        repeats = defaultdict(dict)
        conditions = {}
        for action in chart.camera_actions:
            kind = action['event_type']
            floor = action['floor']
            if kind == "RepeatEvents":
                for tag in action['tag'].split():
                    repeats[floor][tag] = action
            elif kind == "SetConditionalEvents":
                conditions[floor] = _condition_tags(action)

        self.automatic = []
        self.hit_cues = defaultdict(list)
        self.floor_rotations = {}
        self.tagged = defaultdict(list)
        self.conditions = {floor: [[] for _ in CONDITIONS] for floor in conditions}
        inputs = []
        for action in chart.camera_actions:
            kind = action['event_type']
            if kind == "SetInputEvent":
                inputs.append(self._cue(action, action['floor'], 0.0, chart.base_beat))
            elif kind in HIT_MOVEMENT_TYPES:
                self.hit_cues[action['floor']].append(self._cue(action, action['floor'], 0.0, chart.base_beat))
            elif kind == "RotateCamera":
                self.floor_rotations[action['floor']] = _number(action['rotation'], "RotateCamera.rotation")
            elif kind in MOVEMENT_TYPES:
                self._add_effect(action, repeats, conditions, entry_beats, chart.base_beat)

        # 输入绑定只选本砖的带标签效果，后一条同键绑定覆盖前一条。
        self.input_cues = defaultdict(list)
        manual = set()
        for cue in sorted(inputs, key=lambda cue: (cue.at, cue.floor)):
            action = cue.action
            target = choice(action['target'], INPUT_TARGETS, "SetInputEvent.target")
            state = choice(action['state'], INPUT_STATES, "SetInputEvent.state")
            ignore = boolean(action.get('ignore_input', False), "SetInputEvent.ignore_input")
            effects = tuple(x for x in self.tagged[action['target_event_tag']] if x.floor == cue.floor)
            self.input_cues[state, target].append((cue.at, effects, ignore))
            manual.update(id(effect) for effect in effects)
        self.condition_floors = sorted(self.conditions)
        # 普通标签只作分组；真正绑定输入的效果才退出自动时间轴。
        self.automatic = [cue for cue in self.automatic if id(cue) not in manual]
        self.automatic.sort(key=lambda cue: (cue.at, cue.floor))

    def _cue(self, action, floor, extra_angle, base_beat):
        """
        读取事件参数及自动、手动两条执行路径使用的角偏移。
        """
        action = dict(action)
        kind = action['event_type']
        field = "floor {0} {1}.".format(floor, kind)
        angle = _number(action.get('angle_offset', 0.0), field + 'angle_offset') + extra_angle
        duration = _number(action.get('duration', 1.0), field + 'duration', 0.0)
        ease = choice(action.get('ease', "Linear"), EASE_NAMES, field + 'ease')
        beat = self.beats[floor]
        if kind == "MoveCamera":
            if 'position' in action:
                action['position'] = vector(action['position'], field + 'position')
            if 'relative_to' in action:
                action['relative_to'] = choice(action['relative_to'], REFERENCES, field + 'relative_to')
            if 'rotation' in action:
                action['rotation'] = _number(action['rotation'], field + 'rotation')
            if 'zoom' in action:
                action['zoom'] = _number(action['zoom'], field + 'zoom', 0.0) / 100.0
            for key in ('player_roll', 'player_fov_offset'):
                if key in action:
                    action[key] = _number(action[key], field + key)
            for key in ('dont_disable', 'min_vfx_only'):
                action[key] = boolean(action.get(key, False), field + key)
        elif kind == "ShakeScreen":
            if 'player_strength' in action:
                action['player_strength'] = _number(action['player_strength'], field + 'player_strength', 0.0)
            else:
                action.setdefault('strength', 100.0)
            if 'strength' in action:
                action['strength'] = _number(action['strength'], field + 'strength', 0.0) / 100.0
            action['intensity'] = _number(action.get('intensity', 100.0), field + 'intensity', 0.0) / 100.0
            action['fade_out'] = boolean(action.get('fade_out', True), field + 'fade_out')
        elif kind == "JerkCamera":
            action['size'] = _number(action['size'], field + 'size', 0.3)
            action['should_skew_angle'] = boolean(action['should_skew_angle'], field + 'should_skew_angle')
        elif kind == "SetCameraPulse":
            action['magnitude'] = _number(action['magnitude'], field + 'magnitude', 0.0)

        # SetStartTime 用 floor.speed 作除数，StartEffectWithOffset 的延时用它作乘数。
        at = self.entries[floor] + angle * beat / 180.0
        delay = max(0.0, angle * (base_beat / beat) * (base_beat / 180.0))
        return CameraCue(at, floor, delay, duration * beat, ease, action)

    def _add_effect(self, action, repeats, conditions, entry_beats, base_beat):
        """
        按标签展开重复动作，并登记自动和手动触发入口。
        """
        floor = action['floor']
        tag = action.get('event_tag', "")
        tags = tag.split()
        matches = [i for i, name in enumerate(conditions.get(floor, ())) if name and name == tag]
        for target, angle in repeat_placements(action, repeats, entry_beats):
            cue = self._cue(action, target, angle, base_beat)
            if not matches:
                self.automatic.append(cue)
            for name in set(tags):
                self.tagged[name].append(cue)
            if matches:
                for condition in matches:
                    self.conditions[floor][condition].append(cue)
                break

    def input_effects(self, at, state, targets):
        """
        取得当前输入绑定、触发效果和按下是否应交给判定。
        """
        effects = []
        matched = False
        ignore = False
        for target in ("Any",) + tuple(targets):
            definitions = self.input_cues.get((state, target), ())
            index = bisect_right([item[0] for item in definitions], at) - 1
            if index >= 0:
                _, tagged, ignore_input = definitions[index]
                effects.extend(tagged)
                matched = matched or bool(tagged)
                ignore = ignore or (state == "Down" and ignore_input)
                if state == "Down":
                    break
        return effects, matched, ignore

    def judgment_effects(self, floor, condition):
        """
        从当前有效的判定规则读取对应镜头标签。
        """
        index = bisect_right(self.condition_floors, floor) - 1
        return self.conditions[self.condition_floors[index]][condition] if index >= 0 else ()

    def checkpoint_effects(self, floor):
        """
        按最近带有续玩动作的砖恢复镜头。
        """
        for candidate in reversed(self.condition_floors[:bisect_right(self.condition_floors, floor)]):
            if self.conditions[candidate][-1]:
                return self.conditions[candidate][-1]
        return ()
