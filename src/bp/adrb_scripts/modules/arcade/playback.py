# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
维护客户端对局的歌曲时钟与音轨播放状态，负责开局、续关、同步时钟和停止播放。
"""


from ...nuoyanlib.client import LvComp
from ...common.constant import ScreenMode, ORIENTATIONS
from .page_transition import page_transition


# ModSDK 在开播后几帧内按 ID 停止可能永久失效，按文档留出至少 15 个客户端 tick。
SOUND_STOP_DELAY = 0.55


class ScreenPlayback(object):
    """
    保存客户端对局的歌曲时钟和音轨播放状态。
    """
    def __init__(self, state, chart, now, clock):
        self.clock = clock
        self.state = state
        self.chart = chart
        self.anchor = tuple(state['anchor'])
        self.center = self.anchor[0] + 0.5, self.anchor[1] + 1.0, self.anchor[2] + 0.5
        self.orientation = state['orientation']
        self.yaw = ORIENTATIONS[self.orientation][2]
        self.sound = ""
        self.sound_started_at = 0.0
        self.menu_at = now - state['menu_elapsed']
        self.transition = ()
        self._set_clock(state, now)

    def _set_clock(self, state, now):
        """
        为本次开局或续关选定音轨和时间基准。
        """
        self.start = now - state['elapsed']
        self.origin = 0.0
        self.sound_name = ""
        self.audio_submitted = False
        if self.chart:
            first_step = state['first_step']
            self.origin = self.chart.song_origin(first_step)
            self.sound_name = next(sound for step, _, sound in self.chart.music if step == first_step)

    def apply(self, state, chart, now, clock_sync=False):
        """
        新对局重置播放状态，同一局按实际开播时刻更新时钟。
        """
        new_run = state['run'] != self.state['run']
        if chart != self.chart or new_run:
            self.stop_sound()
            self.chart = chart
            self._set_clock(state, now)
        elif clock_sync:
            self.start = now - state['elapsed']
        if state['mode'] != self.state['mode'] or new_run:
            self.transition = page_transition(self.state, state, now)
        if state['menu'] != self.state['menu'] or (
            state['mode'] == ScreenMode.SELECT and self.state['mode'] != ScreenMode.SELECT
        ):
            self.menu_at = now - state['menu_elapsed']
        if state['interrupted'] or state['mode'] not in (ScreenMode.PLAY, ScreenMode.CLEAR):
            self.stop_sound()
        self.state = state

    def stop_sound(self):
        """
        停止该屏幕的音轨。
        """
        if not self.sound:
            return
        sound, self.sound = self.sound, ""
        stop = LvComp.CustomAudio.StopCustomMusicById
        delay = self.sound_started_at + SOUND_STOP_DELAY - self.clock()
        if delay > 0.0:
            LvComp.Game.AddTimer(delay, stop, sound)
        else:
            stop(sound)

    def play_song(self, submitted_at, from_broadcast=False):
        """
        每局提交一次音轨。游玩端以提交时刻建立时钟，旁观端沿用广播的同步时钟。
        """
        if (
            self.state['mode'] != ScreenMode.PLAY
            or self.state['interrupted']
            or self.audio_submitted
            or (not from_broadcast and submitted_at < self.start)
        ):
            return
        self.audio_submitted = True
        sound = LvComp.CustomAudio.PlayCustomMusic(self.sound_name, self.center)
        if sound and not sound.startswith("-"):
            self.sound = sound
            self.sound_started_at = self.clock()
            if not from_broadcast:
                self.start = submitted_at
        return bool(self.sound)
