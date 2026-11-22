# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-23
#  ⠀
# =================================================


from ...nuoyanlib.client import LvComp
from .chart import BEAT_COUNT, BEAT_SECONDS, COUNT_IN, song_slot, sound_for_slot
from .config import SCREEN_ANCHOR, SCREEN_RANGE, ScreenMode
from .layout import ORIENTATIONS, screen_center


class ScreenView(object):
    """
    更新一块屏幕的材质参数以及场景音源。
    """
    def __init__(self, state, now):
        self.state = state
        self.anchor = tuple(state['anchor'])
        self.center = screen_center(self.anchor)
        self.orientation = state['orientation']
        self.start = now - state['elapsed']
        self.last_slot = -1
        self.sound = ""
        self.frame = ()
        self.model_ready = False

    def apply(self, state, now):
        """
        应用新的对局状态，同一首曲目继续使用原来的本地时钟。
        """
        if state['run'] != self.state['run']:
            self.stop_sound()
            self.start = now - state['elapsed']
            self.last_slot = -1
        if state['mode'] != ScreenMode.PLAY:
            self.stop_sound()
        self.state = state

    def stop_sound(self):
        """
        停止这块屏幕正在播放的拍点。
        """
        if self.sound:
            LvComp.CustomAudio.StopCustomMusicById(self.sound)
            self.sound = ""

    def tick(self, player_pos, dimension, now):
        """
        以同一局的开始时间更新画面和声音。
        """
        near = (
            self.state['dimension'] == dimension
            and sum((a - b) ** 2 for a, b in zip(player_pos, self.center)) <= SCREEN_RANGE ** 2
        )
        if not near:
            if self.frame and self.state['dimension'] == dimension:
                LvComp.BlockInfo.SetBlockEntityExtraUniforms(self.anchor, 1, (0.0, 0.0, 0.0, 0.0))
            self.frame = ()
            self.model_ready = False
            self.stop_sound()
            return

        block = LvComp.BlockInfo.GetBlock(self.anchor)
        if not block or block[0] != SCREEN_ANCHOR:
            self.frame = ()
            self.model_ready = False
            return

        # 主方块的实体随区块加载。实体就绪后再写旋转与材质。
        if not self.model_ready:
            yaw = ORIENTATIONS[self.orientation][2]
            # 方块实体模型的原点位于方块角，屏幕需要绕水平中心旋转。
            block_info = LvComp.BlockInfo
            self.model_ready = (
                block_info.SetBlockEntityModelPosOffset(self.anchor, (0.5, 0.0, 0.5))
                and block_info.SetBlockEntityModelRotation(self.anchor, -yaw, "y")
            )
            if not self.model_ready:
                return

        mode = self.state['mode']
        elapsed = now - self.start
        beat = elapsed / BEAT_SECONDS - COUNT_IN if mode == ScreenMode.PLAY else 0.0
        progress = (2.0, float(mode), float(self.state['step']), beat)
        grade = (float(self.state['grade']), 0.0, 0.0, 0.0)
        frame = (progress, grade)
        if frame != self.frame:
            LvComp.BlockInfo.SetBlockEntityExtraUniforms(self.anchor, 2, grade)
            if LvComp.BlockInfo.SetBlockEntityExtraUniforms(self.anchor, 1, progress):
                self.frame = frame

        # 把短音频分拍播放，走近的观众可以从下一拍接上。
        if mode == ScreenMode.PLAY:
            slot = song_slot(elapsed)
            if (
                0 <= slot < COUNT_IN + BEAT_COUNT
                and slot > self.last_slot
                and elapsed - slot * BEAT_SECONDS < 0.13
            ):
                self.last_slot = slot
                sound = LvComp.CustomAudio.PlayCustomMusic(sound_for_slot(slot), self.center)
                if sound and not sound.startswith("-"):
                    self.sound = sound
