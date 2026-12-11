# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-06
#  ⠀
# =================================================


import math
import re
from ..common.config import COUNT_IN


BACKGROUND_NAME = re.compile(r"^[a-z][a-z0-9_]*\Z")
BACKGROUND_TIME_STEPS = (1 << 14) - 1


def countdown_stage(song_time, opening, count_in, arc):
    """
    由歌曲时钟计算开场和停顿段的倒数阶段。
    """
    stage = 0
    if opening and count_in and song_time < opening.target:
        # 进入开场倒数前显示「预备」。
        left = int(math.ceil((opening.target - song_time) / opening.initial_beat - 1e-8))
        if left > min(count_in, 4):
            stage = 4
        elif left > 0:
            stage = left - 1 or 5
    if arc and arc.countdown and arc.start <= song_time < arc.motion_start:
        left = int(math.ceil((arc.motion_start - song_time) / arc.initial_beat - 1e-8))
        if 0 < left <= min(arc.countdown, 4):
            stage = left
    return stage


def song_tick(position, start, end):
    """
    把指定范围内的原曲秒数量化到现有 14 位屏幕时钟。
    """
    progress = min(1.0, max(0.0, float(position - start) / float(end - start)))
    return int(BACKGROUND_TIME_STEPS * progress + 0.5)


START_LEAD = 0.45
CHART_SOUND_PREFIX = "adrb.chart."
EVENT_TYPES = ("SetSpeed", "Twirl", "Checkpoint", "Pause")
TRACK_APPEARANCE_TYPES = ("ColorTrack", "AnimateTrack", "ChangeTrack")
TRACK_EFFECT_TYPES = TRACK_APPEARANCE_TYPES + ("LightBridge", "CollectTrack")
TRACK_EVENT_TYPES = ("PositionTrack", "MoveTrack") + TRACK_EFFECT_TYPES
SCREEN_EFFECT_TYPES = ("Flash", "SetFilter", "Bloom")
CAMERA_EVENT_TYPES = (
    "MoveCamera", "ShakeScreen", "RepeatEvents", "SetConditionalEvents", "SetInputEvent",
    "JerkCamera", "RestoreCamera", "SetCameraPulse", "RotateCamera",
)
CAMERA_SETTING_FIELDS = (
    'relative_to', 'position', 'rotation', 'zoom', 'pulse_on_floor', 'start_cam_low_vfx',
    'legacy_cam_relative_to', 'tile_shape', 'player_rotation_and_shake', 'player_pulse_on_floor',
    'camera_rotation_target', 'camera_shake_target', 'camera_pulse_target',
    'camera_size', 'pulse_magnitude', 'follow_speed_changes',
)
COUNTERCLOCKWISE_MARK = 1
CHECKPOINT_MARK = 2
SPEED_UP_MARK = 3
CLOCKWISE_MARK = 4
SLOW_DOWN_MARK = 5
PAUSE_MARK = 6


def _number(value, field, minimum=None):
    """
    校验用于坐标和时间计算的有限数值。
    """
    if type(value) not in (int, float) or math.isnan(value) or math.isinf(value):
        raise ValueError(field + " must be a finite number")
    if minimum is not None and value < minimum:
        raise ValueError("{0} must be at least {1}".format(field, minimum))
    return float(value)


def _integer(value, field, minimum, maximum=None):
    """
    校验砖号和倒数。
    """
    if type(value) is not int or value < minimum or (maximum is not None and value > maximum):
        raise ValueError("{0} is out of range".format(field))
    return value


class Arc(object):
    """
    记录一段的起落角、分段转速、停顿和绝对时间。
    """
    __slots__ = (
        'heading', 'exit_angle', 'sweep', 'turn', 'start', 'motion_start', 'target',
        'beat', 'initial_beat', 'speed_parts', 'countdown', 'auto', 'clockwise',
    )

    def __init__(self, heading, turn, clockwise, start, motion_start, changes, countdown, auto):
        self.heading = heading
        self.exit_angle = (heading - clockwise * turn) % 360.0
        self.sweep = clockwise * turn
        self.turn = turn % 360.0
        self.start = start
        self.motion_start = motion_start
        self.countdown = countdown
        self.auto = auto
        self.clockwise = clockwise

        # 同一组分段速度同时用于推进相位和计算尾端按键窗口。
        at = motion_start
        self.speed_parts = []
        self.initial_beat = 60.0 / changes[0][1]
        for (angle, bpm), (end, _) in zip(changes, changes[1:] + [(turn, 0.0)]):
            self.speed_parts.append((at, angle, bpm * 3.0))
            at += (end - angle) / (bpm * 3.0)
        self.target = at
        self.beat = 60.0 / changes[-1][1]

    def phase(self, song_time):
        """
        返回绕行方向及已经转过的角度，停顿期间停在入段方向。
        """
        if song_time < self.motion_start:
            return self.heading, 0.0
        for at, angle, speed in reversed(self.speed_parts):
            if song_time >= at:
                break
        moved = angle + (song_time - at) * speed
        return self.heading - self.clockwise * moved, moved


class Chart(object):
    """
    将作者谱面编译成游玩、渲染和音频共用的时间轴。
    """
    def __init__(self, module_path, data):
        self.path = module_path
        self.id = module_path.rsplit(".", 1)[-1]
        try:
            self._compile(data)
        except (KeyError, TypeError, ValueError, OverflowError) as error:
            raise ValueError("{0}: {1}".format(module_path, error))

    def _compile(self, data):
        """
        以出段所在的砖号挂动作，计算每段落点和每个检查点恢复位置。
        """
        settings = data['settings']
        self.artist = settings.get('artist', "")
        if not isinstance(self.artist, str):
            raise ValueError("settings.artist must be a string")
        bg = settings.get('background')
        if bg is None:
            self.background = None
        else:
            if not isinstance(bg, (tuple, list)) or len(bg) != 2:
                raise ValueError("settings.background must be a 2-item pair")
            bg_name, bg_duration = bg
            if not isinstance(bg_name, str) or not BACKGROUND_NAME.match(bg_name):
                raise ValueError("settings.background[0] must be a valid background identifier")
            bg_duration = _number(bg_duration, "settings.background[1]", 0.0)
            if bg_duration <= 0.0:
                raise ValueError("settings.background[1] must be positive")
            self.background = (bg_name, bg_duration)
        angles = [_number(angle, "angle_data[{0}]".format(i)) for i, angle in enumerate(data['angle_data'])]
        first_direction = next((angle for angle in angles if angle != 999.0), None)
        if first_direction is None:
            raise ValueError("angle_data requires at least one playable angle")
        self.length = len(angles)
        self.offset = _number(settings.get('offset', 0), "settings.offset") / 1000.0
        self.count_in = _integer(settings.get('countdown_ticks', COUNT_IN), "settings.countdown_ticks", 0)
        self.separate_countdown_time = settings.get('separate_countdown_time', True)
        if type(self.separate_countdown_time) is not bool:
            raise ValueError("settings.separate_countdown_time must be a boolean")
        bpm = _number(settings['bpm'], "settings.bpm", 0.0)
        if not 0.0 < bpm * 3.0 < float("inf") or math.isinf(60.0 / bpm):
            raise ValueError("settings.bpm must be positive and finite")
        self.base_beat = 60.0 / bpm
        # 原曲自带倒数时，第一拍在音源的倒数之后；独立倒数的音源从第一拍开始。
        if not self.separate_countdown_time:
            self.offset += self.count_in * self.base_beat

        # 镜头动作沿用源谱面顺序，也可以挂在最后一块砖上。
        self.camera_settings = {
            key: settings[key]
            for key in CAMERA_SETTING_FIELDS
            if key in settings
        }
        self.track_settings = {
            key: settings[key]
            for key in ('tile_shape', 'stick_to_floors')
            if key in settings
        }
        camera_actions, track_actions, screen_actions = [], [], []
        events = [[] for _ in angles]
        for action in data.get('actions', ()):
            kind = action['event_type']
            if kind in TRACK_EVENT_TYPES:
                _integer(action['floor'], kind + ".floor", 0, self.length)
                if action.get('active', True):
                    track_actions.append(action)
                continue
            if kind in SCREEN_EFFECT_TYPES:
                _integer(action['floor'], kind + ".floor", 0, self.length)
                if action.get('active', True):
                    screen_actions.append(action)
                continue
            if kind in CAMERA_EVENT_TYPES:
                _integer(action['floor'], kind + ".floor", 0, self.length)
                if action.get('active', True):
                    camera_actions.append(action)
                continue
            floor = _integer(action['floor'], kind + ".floor", 0, self.length - 1)
            if kind not in EVENT_TYPES:
                raise ValueError("floor {0}: unsupported event {1}".format(floor, kind))
            events[floor].append(action)
        self.track_actions = tuple(track_actions)
        self.camera_actions = tuple(camera_actions)
        self.screen_actions = tuple(screen_actions)
        self.has_camera = bool(self.camera_settings or any(
            action['event_type'] != "RepeatEvents" or not screen_actions for action in self.camera_actions
        ))
        self.has_camera_input = any(action['event_type'] == "SetInputEvent" for action in camera_actions)

        self.arcs = []
        self.tiles = [(0.0, 0.0)]
        self.directions = []
        self.marks = {}
        self.checkpoint_targets = {}
        previous = first_direction % 360.0
        clockwise = 1
        target = self.offset - self.base_beat

        for floor, raw_angle in enumerate(angles):
            heading = (previous + 180.0) % 360.0
            auto = raw_angle == 999.0
            direction = heading if auto else raw_angle % 360.0
            actions = events[floor]
            twirls = sum(action['event_type'] == "Twirl" for action in actions)
            if twirls % 2:
                clockwise = -clockwise
                self.marks[floor] = CLOCKWISE_MARK if clockwise == 1 else COUNTERCLOCKWISE_MARK

            pause = 0.0
            countdown = 0
            for action in actions:
                kind = action['event_type']
                field = "floor {0} {1}".format(floor, kind)
                if kind == "Checkpoint":
                    offset = _integer(action.get('tile_offset', 0), field + ".tile_offset", -floor, self.length - floor - 1)
                    self.checkpoint_targets[floor] = floor + offset
                    self.marks[floor] = CHECKPOINT_MARK
                if kind == "Pause":
                    if auto:
                        raise ValueError(field + " cannot start on a midspin")
                    pause += _number(action['duration'], field + ".duration", 0.0)
                    countdown = _integer(action.get('countdown_ticks', 0), field + ".countdown_ticks", 0)
                    self.marks.setdefault(floor, PAUSE_MARK)

            # 中旋沿入段折返，普通 0° 转角保留一整圈。
            turn = 0.0 if auto else (clockwise * (heading - direction)) % 360.0 or 360.0
            changes = self._speed_changes(actions, floor, turn, bpm)
            new_bpm = changes[-1][1]
            if new_bpm != bpm and self.marks.get(floor) != CHECKPOINT_MARK:
                self.marks[floor] = SPEED_UP_MARK if new_bpm > bpm else SLOW_DOWN_MARK
            bpm = new_bpm
            elapsed_pause = pause * (60.0 / changes[0][1])
            arc = Arc(heading, turn, clockwise, target, target + elapsed_pause, changes, countdown, auto)
            if math.isinf(arc.target):
                raise ValueError("floor {0}: timing is out of range".format(floor))
            self.arcs.append(arc)
            target = arc.target

            x, y = self.tiles[-1]
            radians = math.radians(direction)
            self.tiles.append((x + math.cos(radians), y + math.sin(radians)))
            self.directions.append(direction)
            previous = direction

        self.next_steps = [self.length] * (self.length + 1)
        for step in range(self.length - 2, -1, -1):
            self.next_steps[step] = self.next_steps[step + 1] if self.arcs[step + 1].auto else step + 1
        self.first_step = self.next_steps[0] if self.arcs[0].auto else 0
        playable = sum(not arc.auto for arc in self.arcs)
        if 'note_count' in settings:
            self.note_count = _integer(settings['note_count'], "settings.note_count", 1)
            if self.note_count != playable:
                raise ValueError("settings.note_count does not match playable arcs")
        else:
            self.note_count = playable
        self.checkpoint_targets = {
            trigger: self.next_steps[step] if self.arcs[step].auto else step
            for trigger, step in self.checkpoint_targets.items()
        }
        self.checkpoints = frozenset(self.checkpoint_targets.values())
        if self.length in self.checkpoints:
            raise ValueError("checkpoint must resume at a playable floor")

        self.source_music = settings.get('song_filename', "")
        if self.source_music:
            if "/" in self.source_music or chr(92) in self.source_music or not self.source_music.lower().endswith(".ogg"):
                raise ValueError("settings.song_filename must be an OGG filename")
            if 'audio_segments' in settings:
                raise ValueError("settings uses both song_filename and audio_segments")
            self.music = self._generated_music()
        else:
            timing = settings.get('audio_segment_timing', "target")
            if timing not in ("target", "entry"):
                raise ValueError("settings.audio_segment_timing must be target or entry")
            # 同曲的自动音轨按入口单独命名，包含早期配置中共用同一切片的入口。
            prefix = "{0}{1}.".format(CHART_SOUND_PREFIX, self.id)
            self.music = tuple(
                (
                    _integer(step, "settings.audio_segments.floor", 0, self.length - 1),
                    self._audio_entry_time(step) if timing == "entry" else self.arcs[step].target,
                    prefix + str(step) if sound.startswith(prefix) else sound,
                )
                for step, sound in settings['audio_segments']
            )
        starts = [step for step, _, _ in self.music]
        if starts != sorted(set(starts)) or any(step not in starts for step in self.checkpoints | {self.first_step}):
            raise ValueError("audio segments must be ordered and include the start and every checkpoint")

    @staticmethod
    def _speed_changes(actions, floor, turn, bpm):
        """
        将同角度事件按声明顺序应用，并按出段已转角度分段。
        """
        changes = [(0.0, bpm)]
        field = "floor {0} SetSpeed".format(floor)
        speeds = sorted(
            ((_number(action.get('angle_offset', 0), field + ".angle_offset", 0.0), i, action)
             for i, action in enumerate(actions) if action['event_type'] == "SetSpeed"),
        )
        for angle, _, action in speeds:
            if angle > turn:
                raise ValueError(field + ".angle_offset exceeds the outgoing arc")
            speed_type = action['speed_type']
            if speed_type == "bpm":
                bpm = _number(action['beats_per_minute'], field + ".beats_per_minute", 0.0)
            elif speed_type == "multiplier":
                bpm *= _number(action['bpm_multiplier'], field + ".bpm_multiplier", 0.0)
            else:
                raise ValueError(field + ".speed_type must be bpm or multiplier")
            if not 0.0 < bpm * 3.0 < float("inf") or math.isinf(60.0 / bpm):
                raise ValueError(field + " BPM must be positive and finite")
            if angle == changes[-1][0]:
                changes[-1] = (angle, bpm)
            else:
                changes.append((angle, bpm))
        return changes

    def _audio_entry_time(self, step):
        """
        返回开局或进入指定砖时对应的原曲时刻。
        """
        return 0.0 if step == self.first_step else max(0.0, self.arcs[step].start)

    def _generated_music(self):
        """
        为开局和每个检查点生成各自的音轨入口。
        """
        return tuple(
            (step, self._audio_entry_time(step), "{0}{1}.{2}".format(CHART_SOUND_PREFIX, self.id, step))
            for step in sorted(self.checkpoints | {self.first_step})
        )

    def resume_music_start(self, first_step, music_start):
        """
        检查点续播按当时的拍长预播原曲，渐入至原曲入点。
        """
        if first_step == self.first_step or not self.count_in:
            return music_start

        arc = self.arcs[first_step]
        return min(music_start, max(0.0, arc.motion_start - self.count_in * arc.initial_beat))

    def song_origin(self, first_step):
        """
        返回本次开场的谱面时刻，音轨收录从最早的预播或倒数开始。
        """
        arc = self.arcs[first_step]
        opening = arc.target - self.count_in * arc.initial_beat
        start = next(at for step, at, _ in self.music if step == first_step)
        start = self.resume_music_start(first_step, start)
        return min((opening, start) + self.count_in_cues(first_step))

    def count_in_cues(self, first_step):
        """
        生成开场和各段停顿的倒数音。
        """
        first = self.arcs[first_step]
        opening = first.target - self.count_in * first.initial_beat
        # 开局复用原曲已有的倒数，检查点重试仍需生成独立倒数。
        cues = (
            [opening + i * first.initial_beat for i in range(self.count_in)]
            if self.separate_countdown_time or first_step != self.first_step else []
        )
        for arc in self.arcs[first_step:]:
            wait = arc.motion_start - arc.start
            ticks = min(arc.countdown, int(round(wait / arc.initial_beat, 8)))
            cues.extend(arc.motion_start - i * arc.initial_beat for i in range(ticks, 0, -1))
        return tuple(sorted(set(cues)))


_loaded_charts = {}


def load_chart(path, import_module):
    """
    通过 ModSDK 按需加载并缓存谱面，客户端和服务端各自使用自己的导入器。
    """
    key = (import_module, path)
    if key not in _loaded_charts:
        module = import_module(path)
        try:
            data = module.CHART
        except AttributeError:
            raise ValueError(path + ": missing module or CHART")
        _loaded_charts[key] = Chart(path, data)
    return _loaded_charts[key]
