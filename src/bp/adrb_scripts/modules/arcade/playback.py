# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


from bisect import bisect_right

from ...nuoyanlib.client import LvComp
from ...common.constant import ScreenMode
from .chart import CHARTS
from .layout import ORIENTATIONS, screen_center


class ScreenPlayback(object):
    """
    保存客户端收到的对局、时间基准和场景音频状态。
    """
    def __init__(self, state, now):
        self.state = state
        self.anchor = tuple(state['anchor'])
        self.center = screen_center(self.anchor)
        self.orientation = state['orientation']
        self.yaw = ORIENTATIONS[self.orientation][2]
        self.sound = ""
        self.menu_at = now - state['menu_elapsed']
        self._set_clock(state, now)

    def _set_clock(self, state, now):
        """
        计算本局的时钟与音频调度表。
        """
        self.start = now - state['elapsed']
        chart = CHARTS[state['world']]
        self.origin = chart.song_origin(state['first_step'])
        self.cues = chart.audio_cues(state['first_step'])
        self.cue_times = tuple(at for at, _ in self.cues)
        self.last_cue = -1
        self.local_failed = False

    def apply(self, state, now):
        """
        新一局重设时钟，同一局保留已有时间基准。
        """
        if state['run'] != self.state['run']:
            self.stop_sound()
            self._set_clock(state, now)
        if state['menu'] != self.state['menu'] or (
            state['mode'] == ScreenMode.SELECT and self.state['mode'] != ScreenMode.SELECT
        ):
            self.menu_at = now - state['menu_elapsed']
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

    def play_audio(self, now):
        """
        按绝对时刻发起预备音或乐段，观众可以在下一段接入。
        """
        if self.state['mode'] != ScreenMode.PLAY or self.local_failed:
            return
        elapsed = now - self.start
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
