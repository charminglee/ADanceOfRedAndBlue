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
        float(_pack(marks, 6)),
    )


def _orbit_heading(arc, song_time, opening):
    """
    返回绕行球的弧度方向和已绕行的时间。
    """
    # 开场从第一声预备拍起转。后续提前落脚时，等到谱面时刻再转。
    turn_beats = COUNT_IN if opening else abs(arc.sweep) / 180.0
    duration = turn_beats * arc.beat
    remaining = min(duration, arc.target - song_time)
    # 从目标拍的出段方向倒推角度，保持落脚与节拍对齐。
    turn = remaining / arc.beat * math.copysign(180.0, arc.sweep)
    return math.radians(arc.heading - arc.sweep + turn), duration - remaining


TRACK_WINDOWS = tuple(_track_window(tile) for tile in range(CHART.length + 1))
CAMERA_FOLLOW_RATE = 16.0
# 轨道虚线的转速依据 scrRing.Update，分段数与 screen.fragment 一致。
ORBIT_DASH_COUNT = 20
ORBIT_DASHES_PER_SECOND = 30.0 * ORBIT_DASH_COUNT / 360.0
ORBIT_HANDOFF_DURATION = 0.1
SMOKE_LIFETIME = 0.18
SMOKE_ARC_LIMIT = 1.56
WRONG_INPUT_DURATION = 0.42
TEMPO_ICON_FPS = 5
TEMPO_ICON_LOOP_FRAMES = 20
TEMPO_FRAME_STRIDE = 16 * (COUNT_IN + 2)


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
        self.focus_velocity = (0.0, 0.0)
        self.orbit_dash_phase = 0.0
        self.orbit_handoff = ()
        self.drawn_at = now
        self.feedback_at = now
        self.smoke = ()
        self.departing_smoke = ()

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
            self.orbit_dash_phase = 0.0
        if state['grade'] != BeatGrade.NONE:
            self.feedback_at = now
        if state['mode'] != ScreenMode.PLAY or state['run'] != self.state['run']:
            self.smoke = ()
            self.departing_smoke = ()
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
        wrong_input = self.state['wrong_input']
        feedback = self.feedback_at
        elapsed = now - self.start if mode == ScreenMode.PLAY else self.state['elapsed']
        if local_run and mode == ScreenMode.PLAY:
            step = local_run.step
            grade = local_run.feedback_grade
            wrong_input = local_run.wrong_input
            feedback = self.start + local_run.last_feedback_at
            if local_run.finished:
                elapsed = local_run.last_feedback_at

        first_step = self.state['first_step']
        origin = CHART.song_origin(first_step)
        if step < CHART.length:
            arc = CHART.arcs[step]
            heading, moving_time = _orbit_heading(arc, elapsed + origin, step == first_step)
        else:
            heading = math.radians((CHART.directions[-1] - 1) * 90 + 180)

        trail_span, old_heading, old_span, old_age = (0.0, 0.0, 0.0, 0.0)
        orbiting = mode == ScreenMode.PLAY and step < CHART.length and not (local_run and local_run.finished)
        if orbiting:
            trail_span, old_heading, old_span, old_age = self._smoke_frame(step, now, heading, moving_time, arc)

        x, y = CHART.tiles[step]
        next_x, next_y = CHART.tiles[min(step + 1, CHART.length)]
        focus_x = x + 0.6 * (next_x - x)
        focus_y = y + 0.6 * (next_y - y)
        anchor_color = step % 2
        orbit_radius = 1.0
        if self.focus:
            elapsed_frame = max(0.0, now - self.drawn_at)
            # 换向只改变虚线的转速符号，沿用上一帧的相位。
            if orbiting:
                dash_delta = math.copysign(elapsed_frame * ORBIT_DASHES_PER_SECOND, arc.sweep)
                self.orbit_dash_phase = (self.orbit_dash_phase - dash_delta) % 1.0

            # 两个圈按 scrRing.Switch 线性过渡，交接时从各自的当前半径继续。
            previous_color, started_at, start_radius = self.orbit_handoff
            handoff = min(1.0, max(0.0, (now - started_at) / ORBIT_HANDOFF_DURATION))
            orbit_radius = start_radius + (1.0 - start_radius) * handoff
            if anchor_color != previous_color:
                orbit_radius = 1.0 - orbit_radius
                self.orbit_handoff = (anchor_color, now, orbit_radius)

            # 临界阻尼保留转向前的速度，卡帧恢复时限制单帧追赶量。
            frame_time = min(0.05, elapsed_frame)
            decay = math.exp(-CAMERA_FOLLOW_RATE * frame_time)
            focus = []
            velocity = []
            for target, position, speed in zip((focus_x, focus_y), self.focus, self.focus_velocity):
                offset = position - target
                travel = (speed + CAMERA_FOLLOW_RATE * offset) * frame_time
                focus.append(target + (offset + travel) * decay)
                velocity.append((speed - CAMERA_FOLLOW_RATE * travel) * decay)
            focus_x, focus_y = focus
            self.focus_velocity = tuple(velocity)
        else:
            self.focus_velocity = (0.0, 0.0)
            self.orbit_handoff = (anchor_color, now, orbit_radius)
        self.focus = (focus_x, focus_y)
        self.drawn_at = now

        # 四声预备音分别对应「预备、3、2、1」，首个目标拍显示「开始！」。
        opening_stage = 0
        if mode == ScreenMode.PLAY:
            beat = CHART.arcs[first_step].beat
            if elapsed < COUNT_IN * beat:
                cue_count = bisect_right(self.cue_times, elapsed, 0, COUNT_IN)
                opening_stage = COUNT_IN + 1 - max(1, cue_count)
            elif elapsed < (COUNT_IN + 1) * beat:
                opening_stage = COUNT_IN + 1
        tempo_frame = int(max(0.0, elapsed) * TEMPO_ICON_FPS) % TEMPO_ICON_LOOP_FRAMES
        glow = max(0.0, min(1.0, 1.0 - (now - feedback) / 0.42))
        has_checkpoint = bool(self.state['checkpoint'])
        feedback_value = round(glow, 3) if mode == ScreenMode.PLAY else float(self.state['x_score'])
        track = TRACK_WINDOWS[step]
        if wrong_input:
            wrong_step, wrong_elapsed = wrong_input
            age = max(0.0, now - self.start - wrong_elapsed) / WRONG_INPUT_DURATION
            if age < 1.0:
                wrong_x, wrong_y = CHART.tiles[wrong_step]
                wrong_heading, _ = _orbit_heading(
                    CHART.arcs[wrong_step], wrong_elapsed + origin, wrong_step == first_step,
                )
                # 轨道整数部分照常解码，小数部分携带红叉相对当前砖的坐标和淡出量。
                track = (
                    track[0] + 0.25 + (wrong_x - x + math.cos(wrong_heading)) / 32.0,
                    track[1] + 0.25 + (wrong_y - y + math.sin(wrong_heading)) / 32.0,
                    track[2] + (1.0 - age) * 0.5,
                    track[3],
                )
        # 复用屏幕有效标记的尾数传递单段虚线内的相位。
        signature = 2.0 + self.orbit_dash_phase * 0.5
        # 绕行向量的长度额外携带正在缩小的轨道圈半径。
        moving_extent = 2.0 - orbit_radius
        # 游玩模式和球色各用不足半格的偏移传弧长，保持旧着色器的页面、球色和坐标读取。
        return (
            (signature, float(mode) + trail_span * 0.25, float(step) / CHART.length, anchor_color + old_span * 0.25),
            (
                # 打包变速图标帧、开场提示和判定等级，供着色器取整解码。
                float(grade) + 16.0 * opening_stage + TEMPO_FRAME_STRIDE * tempo_frame,
                feedback_value, -old_age,
                old_heading if mode == ScreenMode.PLAY else float(has_checkpoint),
            ),
            track,
            tuple(round(value, 4) for value in (
                math.cos(heading) * moving_extent, math.sin(heading) * moving_extent, focus_x - x, focus_y - y,
            )),
        )

    def _smoke_frame(self, step, now, heading, moving_time, arc):
        """
        保留刚交接一侧的弧段，让已经留下的烟雾在原轨迹上散去。
        """
        if self.smoke and self.smoke[0] == step:
            started_at = self.smoke[1]
        else:
            started_at = now
            self.departing_smoke = self.smoke[2:] if self.smoke and self.smoke[0] == step - 1 else ()

        # 提前落脚后球会先停在入段方向，只在实际绕行过的部分生成烟雾。
        duration = min(SMOKE_LIFETIME, moving_time, now - started_at)
        arc_length = min(SMOKE_ARC_LIMIT, duration * math.pi / arc.beat)
        span = -math.copysign(arc_length, arc.sweep)
        self.smoke = (step, started_at, now, heading, span)
        if self.departing_smoke:
            stopped_at, old_heading, old_span = self.departing_smoke
            old_age = (now - stopped_at) / SMOKE_LIFETIME
            if old_age < 1.0:
                return span, old_heading, old_span, old_age
            self.departing_smoke = ()
        return span, 0.0, 0.0, 0.0

    def tick(self, player_pos, dimension, now, local_run, reload_status):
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
            self.smoke = ()
            self.departing_smoke = ()
            self.stop_sound()
            return

        block_info = LvComp.BlockInfo
        block = block_info.GetBlock(self.anchor)
        if not block or block[0] != SCREEN_ANCHOR:
            self.frame = ()
            self.model_ready = False
            self.focus = ()
            self.smoke = ()
            self.departing_smoke = ()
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
        # 进度只占 [0, 1]，每两格携带一种热更结果。
        if reload_status:
            signature, mode, progress, ball = frame[0]
            frame = ((signature, mode, progress + 2.0 * reload_status, ball),) + frame[1:]
        accepted = True
        for index, values in enumerate(frame):
            if index < len(self.frame) and values == self.frame[index]:
                continue
            accepted = block_info.SetBlockEntityExtraUniforms(self.anchor, index + 1, values) and accepted
        if accepted:
            self.frame = frame
