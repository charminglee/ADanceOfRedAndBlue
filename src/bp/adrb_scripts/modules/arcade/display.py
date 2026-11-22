# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-23
#  ⠀
# =================================================


import math
from bisect import bisect_right

from ...nuoyanlib.client import LvComp
from .chart import CHART, COUNT_IN
from .config import SCREEN_ANCHOR, SCREEN_RANGE, ScreenMode
from .layout import ORIENTATIONS, screen_center
from .rhythm import FAILED_GRADES, BeatGrade


def _pack(values, base):
    """
    将短方向序列编码到着色器参数，最低位对应离当前砖最近的一项。
    """
    result = 0
    for value in reversed(values):
        result = result * base + value
    return result


def _track_window(tile):
    """
    编排镜头附近的前后地砖及当前四格内的事件标记。
    """
    directions = CHART.directions
    behind = directions[max(0, tile - 3):tile][::-1]
    marks = [CHART.marks.get(index, 0) for index in range(tile, tile + 4)]
    return (
        float(_pack(behind, 5)),
        float(_pack(directions[tile:tile + 4], 5)),
        float(_pack(directions[tile + 4:tile + 8], 5)),
        float(_pack(marks, 4)),
    )


TRACK_WINDOWS = tuple(_track_window(tile) for tile in range(CHART.length + 1))


class ScreenView(object):
    """
    根据共享曲目时钟更新屏幕、双星和场景音源。
    """
    def __init__(self, state, now):
        self.state = state
        self.anchor = tuple(state['anchor'])
        self.center = screen_center(self.anchor)
        self.orientation = state['orientation']
        self.start = now - state['elapsed']
        self.cues = CHART.audio_cues(state['first_step'])
        self.cue_times = tuple(at for at, _ in self.cues)
        self.last_cue = -1
        self.sound = ""
        self.frame = ()
        self.model_ready = False
        self.focus = ()
        self.drawn_at = now
        self.feedback_at = now

    def apply(self, state, now):
        """
        新一局重设时钟，同一局保留原有基准并刷新判定反馈。
        """
        if state['run'] != self.state['run']:
            self.stop_sound()
            self.start = now - state['elapsed']
            self.cues = CHART.audio_cues(state['first_step'])
            self.cue_times = tuple(at for at, _ in self.cues)
            self.last_cue = -1
            self.focus = ()
        if state['grade'] != BeatGrade.NONE:
            self.feedback_at = now
        if state['mode'] in (ScreenMode.IDLE, ScreenMode.SELECT, ScreenMode.FAIL):
            self.stop_sound()
        self.state = state

    def stop_sound(self):
        """
        停止屏幕当前播出的音频。
        """
        if self.sound:
            LvComp.CustomAudio.StopCustomMusicById(self.sound)
            self.sound = ""

    def _play_audio(self, elapsed):
        """
        按绝对时刻发起预备音或乐段，观众可以在下一段接入。
        """
        index = bisect_right(self.cue_times, elapsed) - 1
        if index <= self.last_cue:
            return
        self.last_cue = index
        at, sound_name = self.cues[index]
        if elapsed - at > 0.14:
            return
        self.stop_sound()
        sound = LvComp.CustomAudio.PlayCustomMusic(sound_name, self.center)
        if sound and not sound.startswith("-"):
            self.sound = sound

    def _board_frame(self, now, local_run):
        """
        生成停在地砖中心的星、绕行星和镜头偏移。
        """
        mode = self.state['mode']
        step = self.state['step']
        grade = self.state['grade']
        feedback = self.feedback_at
        elapsed = now - self.start if mode == ScreenMode.PLAY else self.state['elapsed']
        if local_run and mode == ScreenMode.PLAY:
            step = local_run.step
            grade = local_run.last_grade
            feedback = self.start + local_run.last_feedback_at
            if local_run.finished:
                elapsed = local_run.last_feedback_at

        first_step = self.state['first_step']
        song_time = elapsed + CHART.song_origin(first_step)
        # 命中后以谱面时刻交接绕行，提前落点时停在新砖的入段方向。
        if step < CHART.length:
            arc = CHART.arcs[step]
            sweep = max(0.0, song_time - arc.target + abs(arc.sweep) / 180.0 * arc.beat)
            turn = math.copysign(sweep / arc.beat * 180.0, arc.sweep)
            angle = arc.heading - turn
        else:
            angle = (CHART.directions[-1] - 1) * 90 + 180

        x, y = CHART.tiles[step]
        next_x, next_y = CHART.tiles[min(step + 1, CHART.length)]
        focus_x = x + 0.6 * (next_x - x)
        focus_y = y + 0.6 * (next_y - y)
        if self.focus:
            fraction = min(1.0, max(0.0, (now - self.drawn_at) * 16.0))
            focus_x = self.focus[0] + (focus_x - self.focus[0]) * fraction
            focus_y = self.focus[1] + (focus_y - self.focus[1]) * fraction
        self.focus = (focus_x, focus_y)
        self.drawn_at = now

        countdown = 0
        if mode == ScreenMode.PLAY and step == first_step:
            opening = CHART.arcs[first_step]
            # 最后一声预备音结束后才进入打拍提示。
            countdown = max(0, min(COUNT_IN, int(math.ceil((opening.target - song_time) / opening.beat))))
        glow = max(0.0, min(1.0, 1.0 - (now - feedback) / 0.42))
        has_checkpoint = bool(self.state['checkpoint'])
        feedback_value = round(glow, 3) if mode == ScreenMode.PLAY else float(self.state['x_score'])
        return (
            (2.0, float(mode), float(step) / CHART.length, float(step % 2)),
            (float(grade), feedback_value, float(countdown), float(has_checkpoint)),
            TRACK_WINDOWS[step],
            tuple(round(value, 4) for value in (
                math.cos(math.radians(angle)), math.sin(math.radians(angle)),
                focus_x - x, focus_y - y,
            )),
        )

    def tick(self, player_pos, dimension, now, local_run):
        """
        只在观察范围内刷新资源，等方块实体载入后再写参数。
        """
        in_dimension = self.state['dimension'] == dimension
        distance = sum((a - b) ** 2 for a, b in zip(player_pos, self.center))
        if not in_dimension or distance > SCREEN_RANGE ** 2:
            if self.frame and in_dimension:
                LvComp.BlockInfo.SetBlockEntityExtraUniforms(self.anchor, 1, (0.0, 0.0, 0.0, 0.0))
            self.frame = ()
            self.model_ready = False
            self.focus = ()
            self.stop_sound()
            return

        block_info = LvComp.BlockInfo
        block = block_info.GetBlock(self.anchor)
        if not block or block[0] != SCREEN_ANCHOR:
            self.frame = ()
            self.model_ready = False
            self.stop_sound()
            return
        if not self.model_ready:
            yaw = ORIENTATIONS[self.orientation][2]
            self.model_ready = (
                block_info.SetBlockEntityModelPosOffset(self.anchor, (0.5, 0.0, 0.5))
                and block_info.SetBlockEntityModelRotation(self.anchor, -yaw, "y")
            )
            if not self.model_ready:
                return

        mode = self.state['mode']
        if mode == ScreenMode.PLAY and local_run and local_run.last_grade in FAILED_GRADES:
            self.stop_sound()
        elif mode == ScreenMode.PLAY:
            self._play_audio(now - self.start)

        # 静态页面和已稳定的轨道窗口复用上次参数。
        if mode in (ScreenMode.PLAY, ScreenMode.CLEAR, ScreenMode.FAIL):
            frame = self._board_frame(now, local_run)
        else:
            frame = ((2.0, float(mode), 0.0, 0.0),)
        accepted = True
        for index, values in enumerate(frame):
            if index < len(self.frame) and values == self.frame[index]:
                continue
            accepted = block_info.SetBlockEntityExtraUniforms(self.anchor, index + 1, values) and accepted
        if accepted:
            self.frame = frame
