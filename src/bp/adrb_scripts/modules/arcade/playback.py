# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


from bisect import bisect_right

from ...nuoyanlib.client import LvComp
from ...lib.chart import COUNT_SOUND
from ...common.constant import ScreenMode
from .layout import ORIENTATIONS, screen_center


class ScreenPlayback(object):
    """
    保存客户端对局、时间基准及场景音乐和倒数音的播放状态。
    """
    def __init__(self, state, chart, now):
        self.state = state
        self.chart = chart
        self.anchor = tuple(state['anchor'])
        self.center = screen_center(self.anchor)
        self.orientation = state['orientation']
        self.yaw = ORIENTATIONS[self.orientation][2]
        self.sound = ""
        self.count_sound = ""
        self.menu_at = now - state['menu_elapsed']
        self._set_clock(state, now)

    def _set_clock(self, state, now):
        """
        按同一个歌曲时钟安排切片和倒数。
        """
        self.start = now - state['elapsed']
        self.origin = 0.0
        self.music_times = ()
        self.music_sounds = ()
        self.count_times = ()
        self.resume_sound = ""
        self.resume_started = False
        self.last_music = -1
        self.last_count = -1
        self.local_failed = False
        if self.chart:
            first_step = state['first_step']
            self.origin = self.chart.song_origin(first_step)
            if self.chart.resume_audio:
                self.resume_sound = "adrb.resume.{0}.{1}".format(self.chart.id, first_step)
            self.music_times, self.music_sounds = zip(*self.chart.music_cues(first_step))
            self.count_times = self.chart.count_in_cues(first_step)

    def apply(self, state, chart, now):
        """
        新谱面和新对局建立新时钟，同一局保留已有基准。
        """
        if chart != self.chart or state['run'] != self.state['run']:
            self.stop_sound()
            self.chart = chart
            self._set_clock(state, now)
        if state['menu'] != self.state['menu'] or (
            state['mode'] == ScreenMode.SELECT and self.state['mode'] != ScreenMode.SELECT
        ):
            self.menu_at = now - state['menu_elapsed']
        if state['mode'] not in (ScreenMode.PLAY, ScreenMode.CLEAR):
            self.stop_sound()
        self.state = state

    def stop_sound(self):
        """
        停止该屏幕的音乐与倒数音。
        """
        if self.sound:
            LvComp.CustomAudio.StopCustomMusicById(self.sound)
            self.sound = ""
        if self.count_sound:
            LvComp.CustomAudio.StopCustomMusicById(self.count_sound)
            self.count_sound = ""

    def play_audio(self, now):
        """
        独立发起倒数和音乐，允许两者在同一时刻播放。
        """
        if self.state['mode'] != ScreenMode.PLAY or self.local_failed:
            return
        song_time = now - self.start + self.origin
        music = bisect_right(self.music_times, song_time) - 1
        if music > self.last_music:
            self.last_music = music
            if song_time - self.music_times[music] <= 0.14:
                self.sound = self._play_cue(self.music_sounds[music], self.sound)

        count = bisect_right(self.count_times, song_time) - 1
        if count > self.last_count:
            self.last_count = count
            if song_time - self.count_times[count] <= 0.14:
                self.count_sound = self._play_cue(COUNT_SOUND, self.count_sound)

    def play_resume_audio(self, submitted_at, output_delay):
        """
        按输出延迟提前提交续播，以预计出声时间建立本局的歌曲时钟。
        """
        if (
            self.state['mode'] != ScreenMode.PLAY or self.local_failed
            or self.resume_started or submitted_at < self.start - output_delay
        ):
            return
        self.resume_started = True
        self.sound = self._play_cue(self.resume_sound, self.sound)
        self.local_failed = not self.sound
        if self.sound:
            self.start = submitted_at + output_delay
        return not self.local_failed

    def _play_cue(self, name, prior):
        """
        用相同位置播放下一段并记录有效的实例 ID。
        """
        if prior:
            LvComp.CustomAudio.StopCustomMusicById(prior)
        sound = LvComp.CustomAudio.PlayCustomMusic(name, self.center)
        return sound if sound and not sound.startswith("-") else ""
