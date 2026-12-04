# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
运行谱面镜头时间表，按同一时钟取样街机镜头和本地玩家镜头。
"""


from bisect import bisect_right
from heapq import heappop, heappush
from itertools import chain
import math
import random

from ...arcade.menu import DIRECTIONS
from .cues import LAST_REFERENCES, CameraCue
from .easing import ease_value


CAMERA_FOLLOW_RATE = 16.0
PULSE_DURATION = 1.0
FLOOR_ROTATION_DURATION = 5.0
PLAYER_SHAKE_PITCH_SCALE = 0.35
PLAYER_SHAKE_DEGREES = 10.0
ZERO = (0.0, 0.0)
NO_TIME = float("-inf")


def menu_camera_offset(menu, elapsed):
    """
    取开始地图的镜头位置，供页面和双球的落点共用。
    """
    x, y, direction, turn = menu
    travel = min(1.0, elapsed / 0.18)
    remaining = 1.0 - travel * travel * (3.0 - 2.0 * travel) if turn else 0.0
    dx, dy = DIRECTIONS[direction]
    horizontal = x - remaining * dx
    vertical = y - remaining * dy
    return (
        round(horizontal - min(1.0, max(-3.0, horizontal)), 4),
        round(vertical - min(2.0, max(0.0, vertical)), 4),
    )


def _lerp(start, end, ratio):
    """
    在两个值之间插值，允许缓动曲线越过端点。
    """
    return start + (end - start) * ratio


class Tween(object):
    """
    保存一个可按歌曲时刻取样的标量通道。
    """
    __slots__ = ('start', 'end', 'at', 'duration', 'ease')

    def __init__(self, start, end, at=NO_TIME, duration=0.0, ease="Linear"):
        self.start = start
        self.end = end
        self.at = at
        self.duration = duration
        self.ease = ease

    def value(self, at):
        """
        返回当前值，零时长的事件立即到达终点。
        """
        if not self.duration or at >= self.at + self.duration:
            return self.end
        return _lerp(self.start, self.end, ease_value(self.ease, (at - self.at) / self.duration))


class FollowCamera(object):
    """
    为未编排镜头的曲目提供街机原有的临界阻尼跟随。
    """
    def __init__(self):
        self.reset()

    def reset(self):
        """
        下次显示时对准当前砖。
        """
        self.focus = ()
        self.velocity = ZERO
        self.at = 0.0

    def frame(self, now, tile, next_tile):
        """
        用分帧时间推进跟随，限制卡帧时的追赶量。
        """
        target = tuple(_lerp(a, b, 0.6) for a, b in zip(tile, next_tile))
        if self.focus:
            dt = min(0.05, max(0.0, now - self.at))
            decay = math.exp(-CAMERA_FOLLOW_RATE * dt)
            focus, velocity = [], []
            for end, start, speed in zip(target, self.focus, self.velocity):
                offset = start - end
                travel = (speed + CAMERA_FOLLOW_RATE * offset) * dt
                focus.append(end + (offset + travel) * decay)
                velocity.append((speed - CAMERA_FOLLOW_RATE * travel) * decay)
            self.focus, self.velocity = tuple(focus), tuple(velocity)
        else:
            self.focus = target
        self.at = now
        return self.focus


class _Shake(object):
    """
    在可重放的随机方向上插值，并按强度、频率和曲线衰减。
    """
    def __init__(self, cue, at, rng):
        self.at = at
        self.duration = cue.duration
        self.ease = cue.ease
        action = cue.action
        self.strength = action['strength'] if 'strength' in action else 0.0
        self.player_strength = action['player_strength'] if 'player_strength' in action else 0.0
        count = max(2, int(round(20.0 * action['intensity']) * cue.duration))
        fade = action['fade_out']
        direction = rng.uniform(0.0, 360.0)
        self.points = [ZERO]
        self.times = [0.0]
        for index in range(1, count + 1):
            if index == count:
                self.points.append(ZERO)
            else:
                radians = math.radians(direction)
                yaw = math.radians(rng.uniform(-90.0, 90.0))
                size = 1.0 - (index - 1.0) / count if fade else 1.0
                self.points.append((math.cos(radians) * math.cos(yaw) * size, math.sin(radians) * size))
                direction += rng.uniform(90.0, 270.0)
            self.times.append(index * (index + 1.0) / (count * (count + 1.0)) if fade else index / float(count))

    def value(self, at):
        """
        按段插值抖动路径，并施加全局进入、退出或先入后出的包络。
        """
        progress = (at - self.at) / self.duration
        if progress <= 0.0 or progress >= 1.0:
            return ZERO
        index = bisect_right(self.times, progress) - 1
        fraction = (progress - self.times[index]) / (self.times[index + 1] - self.times[index])
        weight = ease_value("OutQuad", fraction)
        envelope = 1.0
        if self.ease != "Linear":
            eased = ease_value(self.ease, progress)
            if self.ease.startswith("InOut"):
                envelope = 1.0 - abs(1.0 - 2.0 * eased)
            elif self.ease.startswith("Out"):
                envelope = 1.0 - eased
            else:
                envelope = eased
        return tuple(
            _lerp(a, b, weight) * envelope for a, b in zip(self.points[index], self.points[index + 1])
        )


class CameraMotion(object):
    """
    以同一歌曲时钟推进镜头跟随、补间和震动。
    """
    def __init__(self, track, first_step, minimum_vfx=False):
        self.track = track
        self.minimum_vfx = minimum_vfx
        self.following = True
        self.reference = "Player"
        self.tile_floor = 0
        self.relative_position = ZERO
        self.parent = [Tween(0.0, 0.0), Tween(0.0, 0.0)]
        self.rotation = Tween(0.0, 0.0)
        self.floor_rotation = Tween(0.0, 0.0)
        self.zoom = Tween(1.0, 1.0)
        self.size = Tween(track.size, track.size)
        self.pulsing = track.pulse
        self.pulse_magnitude = track.pulse_magnitude
        self.shake = None
        self.player_roll = Tween(0.0, 0.0)
        self.player_fov_offset = Tween(0.0, 0.0)
        self.player_shake = None
        self.player_effect = (0.0, 0.0, 0.0)
        self.player_fov_scale = 1.0
        self.player_tail = False
        self.clear_framing = None
        self.rng = random.Random(0)
        self.player_rng = random.Random(0)
        self.next_cue = 0
        self.pending = []
        self.sequence = 0
        self.step = track.first_step
        self.player = track.tiles[self.step]
        self.follow = tuple(Tween(axis, axis) for axis in self.player)
        self.landings = {}
        self.pulse_at = NO_TIME
        self.at = NO_TIME
        self._start_effect(CameraCue(NO_TIME, 0, 0.0, 0.0, "Linear", track.initial), NO_TIME)

        # 续玩先把旧事件推进至检查点，再把跟随对象定位到恢复砖。
        if first_step != track.first_step:
            checkpoint = track.checkpoints[first_step]
            self._advance(checkpoint, first_step)
            # 续关直接恢复起始砖及此前地砖的累计目标角度。
            angle = sum(delta for floor, delta in track.floor_rotations.items() if floor <= first_step)
            self.floor_rotation = Tween(angle, angle)
            self.follow = tuple(Tween(axis, axis) for axis in self.player)
            self.pulse_at = NO_TIME
            for cue in track.checkpoint_effects(first_step):
                self._start_effect(cue, checkpoint)

    def _landing(self, step, at):
        """
        换支点时从当前跟随位置向新的落点追赶两拍。
        """
        self.step = step
        self.player = self.track.tiles[step]
        if self.track.floor_rotations:
            # 零度砖也会从当前角度重开向累计目标的补间。
            rotation = self.floor_rotation
            target = rotation.end + self.track.floor_rotations.get(step, 0.0)
            self.floor_rotation = Tween(rotation.value(at), target, at, FLOOR_ROTATION_DURATION)
        if self.following:
            duration = 2.0 * (self.track.beats[step] if self.track.follow_speed_changes else self.track.base_beat)
            self.follow = tuple(
                Tween(channel.value(at), target, at, duration) for channel, target in zip(self.follow, self.player)
            )
        if self.pulsing and not self.minimum_vfx:
            self.pulse_at = at
            self.size = Tween(self.track.size, self.track.size)
        self.trigger(self.track.hit_cues.get(step, ()), at)

    def _start_effect(self, cue, at, scheduled=True):
        """
        在给定时刻启动镜头运动或震动。
        """
        action = cue.action
        kind = action['event_type']
        if kind == "MoveCamera":
            min_only = action['min_vfx_only']
            allowed = (min_only or action['dont_disable']) if self.minimum_vfx else not min_only
            if allowed or not scheduled:
                if any(key in action for key in ('relative_to', 'position', 'rotation', 'zoom')):
                    self._move(cue, at)
                # 玩家镜头从当前画面接续同一通道的补间。
                if 'player_roll' in action:
                    self.player_roll = Tween(
                        self.player_roll.value(at), action['player_roll'], at, cue.duration, cue.ease,
                    )
                if 'player_fov_offset' in action:
                    self.player_fov_offset = Tween(
                        self.player_fov_offset.value(at), action['player_fov_offset'], at, cue.duration, cue.ease,
                    )
        elif kind == "ShakeScreen" and not self.minimum_vfx and cue.duration:
            if 'strength' in action:
                self.shake = _Shake(cue, at, self.rng)
            if 'player_strength' in action:
                self.player_shake = self.shake if 'strength' in action else _Shake(cue, at, self.player_rng)
        elif kind == "JerkCamera" and not self.minimum_vfx:
            # 原场景在命中砖锁定镜头，用一秒从指定尺寸收缩 0.3。
            self.following = False
            self.reference = "Tile"
            self.tile_floor = cue.floor
            self.parent = [Tween(axis, axis) for axis in self.track.tiles[cue.floor]]
            self.pulsing = False
            self.pulse_at = NO_TIME
            self.size = Tween(action['size'], action['size'] - 0.3, at, 1.0)
            if action['should_skew_angle']:
                self.rotation = Tween(2.5, 5.0, at, 1.0)
        elif kind == "RestoreCamera":
            focus = tuple(channel.value(at) for channel in self.parent)
            if self.following:
                focus = tuple(axis + channel.value(at) for axis, channel in zip(focus, self.follow))
            duration = 2.0 * (self.track.beats[cue.floor] if self.track.follow_speed_changes else self.track.base_beat)
            self.following = True
            self.reference = "Player"
            self.parent = [Tween(0.0, 0.0), Tween(0.0, 0.0)]
            self.follow = tuple(Tween(axis, target, at, duration) for axis, target in zip(focus, self.player))
            self.rotation = Tween(0.0, 0.0)
            self.size = Tween(self.track.size, self.track.size)
            self.pulsing = True
            self.pulse_at = at
        elif kind == "SetCameraPulse" and not self.minimum_vfx:
            self.pulsing = True
            self.pulse_magnitude = action['magnitude']
            self.pulse_at = at
            self.size = Tween(self.track.size, self.track.size)

    def _move(self, cue, at):
        """
        根据参照系与启用的分量建立独立补间。
        """
        action = cue.action
        placement = action.get('relative_to')
        position = action.get('position')
        if (
            placement == self.reference and placement in ("Player", "Tile") and position is not None
            and None in position and (placement != "Tile" or cue.floor == self.tile_floor)
        ):
            placement = None

        # 同一通道被覆盖时，先完成前一条补间。未被写入的另一轴仍按原曲线运动。
        has_position = position is not None
        axes = tuple(bool(placement) or value is not None for value in (position if has_position else (None, None)))
        parent = tuple(channel.end if used else channel.value(at) for channel, used in zip(self.parent, axes))
        rotate = 'rotation' in action or placement in LAST_REFERENCES
        angle = self.rotation.end if rotate else self.rotation.value(at)
        reference = placement or self.reference
        if placement and has_position:
            position = tuple(0.0 if value is None else value for value in position)

        legacy = self.track.legacy and not placement
        if legacy or reference in LAST_REFERENCES:
            origin = parent
            offset = position if has_position else ZERO
        else:
            offset = position if has_position else tuple(a - b for a, b in zip(self.relative_position, parent))
            if reference == "Player":
                if not self.following:
                    parent = tuple(value - axis for value, axis in zip(parent, self.player))
                    self.follow = tuple(Tween(axis, axis) for axis in self.player)
                    self.following = True
                origin = ZERO
            else:
                if self.following:
                    parent = tuple(value + channel.value(at) for value, channel in zip(parent, self.follow))
                    self.following = False
                origin = self.track.tiles[cue.floor] if reference == "Tile" else ZERO
                self.relative_position = origin
                if reference == "Tile":
                    self.tile_floor = cue.floor

        if placement:
            self.reference = placement
        for index, used in enumerate(axes):
            if used:
                end = origin[index] + offset[index]
                self.parent[index] = Tween(parent[index], end, at, cue.duration, cue.ease)
        if rotate:
            relative = angle if reference == "LastPosition" and not legacy else 0.0
            self.rotation = Tween(angle, relative + action.get('rotation', 0.0), at, cue.duration, cue.ease)
        if 'zoom' in action:
            self.zoom = Tween(self.zoom.end, action['zoom'], at, cue.duration, cue.ease)

    def _advance(self, at, step):
        """
        将落砖、自动动作及手动动作按时刻合并。落砖先于同刻的镜头动作。
        """
        automatic = self.track.automatic
        while True:
            cue = automatic[self.next_cue] if self.next_cue < len(automatic) else None
            landing = float("inf")
            if self.step < step:
                next_step = self.step + 1
                landing = min(at, self.landings.get(next_step, self.track.entries[next_step]))
            scheduled = cue.at if cue else float("inf")
            manual = self.pending[0][0] if self.pending else float("inf")
            next_at = min(landing, scheduled, manual)
            if next_at > at:
                break
            when = max(self.at, next_at)
            if next_at == landing:
                self._landing(next_step, when)
                self.landings.pop(next_step, None)
            elif next_at == scheduled:
                self.next_cue += 1
                self._start_effect(cue, when)
            else:
                _, _, effect = heappop(self.pending)
                self._start_effect(effect, when, scheduled=False)
        self.at = at

    def trigger(self, cues, at, use_offset=True):
        """
        将手动触发的效果安排到歌曲时钟，保持同刻的声明顺序。
        """
        for cue in cues:
            self.sequence += 1
            heappush(self.pending, (at + cue.delay if use_offset else at, self.sequence, cue))

    def judgment(self, previous, step, condition, at):
        """
        用实际按键时刻推进随动，并调度对应判定的镜头标签。
        """
        if step > previous and step > self.step:
            for floor in range(max(self.step, previous) + 1, step + 1):
                self.landings[floor] = at
        if condition >= 0:
            self.trigger(self.track.judgment_effects(step, condition), at, use_offset=condition < 5)

    def input(self, state, targets, at):
        """
        处理当前绑定的输入标签，返回是否触发或取消打拍。
        """
        effects, matched, ignore = self.track.input_effects(at, state, targets)
        self.trigger(effects, at)
        return matched, ignore

    def _framing(self, at):
        """
        取样街机取景的焦点、转角和正交倍率。
        """
        follow = tuple(channel.value(at) for channel in self.follow) if self.following else ZERO
        focus = tuple(channel.value(at) + axis for channel, axis in zip(self.parent, follow))
        zoom = self.zoom.value(at) * (self.size.value(at) / 5.0)
        return focus, self.rotation.value(at), zoom

    def _pulse_scale(self, at):
        """
        取样当前落砖脉冲的视野范围倍率。
        """
        pulse = max(0.0, 1.0 - (at - self.pulse_at) / PULSE_DURATION)
        return 1.0 - pulse * self.pulse_magnitude / self.track.size

    def _player_tail_active(self, at):
        """
        玩家镜头的尾奏效果结束后归还结算页视角。
        """
        track = self.track
        if self.player_fov_scale != 1.0:
            return True
        if (
            self.player_shake and self.player_shake.player_strength
            and at < self.player_shake.at + self.player_shake.duration
        ):
            return True
        if (
            track.shake_target != "Arcade" and self.shake and self.shake.strength
            and at < self.shake.at + self.shake.duration
        ):
            return True

        channels = (self.player_roll, self.player_fov_offset)
        if track.rotation_target != "Arcade":
            channels += (self.rotation, self.floor_rotation)
        if any(
            channel.at + channel.duration > at and abs(channel.start - channel.end) >= 0.01
            for channel in channels
        ):
            return True

        # 有些尾奏动作含正角偏移，需要等到原谱安排的时刻再触发。
        for cue in chain(track.automatic[self.next_cue:], (item[2] for item in self.pending)):
            action = cue.action
            kind = action['event_type']
            if (
                kind == "ShakeScreen" and not self.minimum_vfx and cue.duration
                and (action.get('player_strength', 0.0) or track.shake_target != "Arcade" and action.get('strength', 0.0))
            ):
                return True
            if 'player_roll' in action or 'player_fov_offset' in action:
                return True
            if track.rotation_target != "Arcade" and (
                'rotation' in action or action.get('should_skew_angle') or kind == "RestoreCamera"
            ):
                return True
            if track.pulse_target != "Arcade" and kind in ("SetCameraPulse", "RestoreCamera"):
                return True
        return False

    def frame(self, song_time, step, clear_age=None):
        """
        同步取样两端镜头，结算时固定取景并播放剩余的玩家效果。
        """
        # 结算固定街机取景。仅街机模式继续采用原来的定格震动和脉冲。
        if clear_age is not None and self.clear_framing is None:
            end = max(self.at, song_time)
            self._advance(end, step)
            self.clear_framing = (self._framing(end), self.shake, self._pulse_scale(end), end)
        at = max(self.at, song_time + (clear_age or 0.0))
        self._advance(at, step)
        pulse_scale = self._pulse_scale(at)
        if clear_age is None:
            framing, board_shake, board_pulse, board_time = self._framing(at), self.shake, pulse_scale, at
        else:
            framing, board_shake, board_pulse, board_time = self.clear_framing
        focus, rotation, zoom = framing

        # 双端使用同一时刻的抖动、转镜和脉冲，街机的取景中心仍由谱面控制。
        track = self.track
        floor_rotation = self.floor_rotation.value(at)
        current_rotation = self.rotation.value(at) + floor_rotation
        if track.rotation_target == "Arcade":
            rotation += floor_rotation
        else:
            rotation = current_rotation if track.rotation_target == "Both" else 0.0
        if track.shake_target == "Both":
            board_shake, board_time = self.shake, at
        if track.shake_target != "Player" and board_shake:
            strength = board_shake.strength / track.tile_size
            focus = tuple(axis + delta * strength for axis, delta in zip(focus, board_shake.value(board_time)))
        if track.pulse_target != "Player":
            zoom *= pulse_scale if track.pulse_target == "Both" else board_pulse
        self.player_fov_scale = pulse_scale if track.pulse_target != "Arcade" else 1.0

        # 原谱转镜的正方向与玩家横滚相反，换号保留画面中的转向。
        player_roll = self.player_roll.value(at)
        roll, pitch = ZERO
        if track.rotation_target != "Arcade":
            player_roll -= current_rotation
        shake_direction = self.shake.value(at) if self.shake else ZERO
        if track.shake_target != "Arcade" and self.shake:
            strength = self.shake.strength * PLAYER_SHAKE_DEGREES
            roll, pitch = (axis * strength for axis in shake_direction)

        # 玩家端的两种震动都通过横滚和俯仰表达。
        if self.player_shake:
            player_shake = self.player_shake
            x, y = shake_direction if player_shake is self.shake else player_shake.value(at)
            roll += x * player_shake.player_strength
            pitch += y * player_shake.player_strength
        self.player_effect = (
            pitch * PLAYER_SHAKE_PITCH_SCALE, player_roll + roll, self.player_fov_offset.value(at),
        )
        self.player_tail = clear_age is not None and self._player_tail_active(at)
        return focus, rotation, zoom
