# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


from ....common.constant import BlockId
from ....common.config import SCREEN_RANGE
from ....nuoyanlib.client import LvComp
from ...arcade.layout import ORIENTATIONS, screen_blocks
from ..packing import pack_render_word


JUDGMENTS_PER_PANEL = 16
JUDGMENT_POSITION_STEPS = 512.0


class BackgroundLayer(object):
    """
    管理着色器所在的屏幕底板及其方块模型。
    """
    def __init__(self, anchor, center, dimension, yaw):
        self.anchor = tuple(anchor)
        self.center = tuple(center)
        self.dimension = dimension
        self.yaw = yaw
        self.model_ready = False
        self.uniforms = ()
        orientation, facing = next((i, facing) for i, facing in enumerate(ORIENTATIONS) if facing[2] == yaw)
        self.parts = tuple(screen_blocks(self.anchor, orientation)[1:])
        self.normal = facing[:2]
        self.judgment_panels = 0

    def ready(self, player_pos, dimension):
        """
        检查观察距离，并在方块载入时初始化屏幕模型。
        """
        block_info = LvComp.BlockInfo
        in_dimension = self.dimension == dimension
        distance = sum((a - b) ** 2 for a, b in zip(player_pos, self.center))
        if not in_dimension or distance > SCREEN_RANGE ** 2:
            if self.uniforms and in_dimension:
                block_info.SetBlockEntityExtraUniforms(self.anchor, 1, (0.0, 0.0, 0.0, 0.0))
            if in_dimension:
                self.draw_judgments(())
            self.judgment_panels = 0
            self.uniforms = ()
            self.model_ready = False
            return False

        block = block_info.GetBlock(self.anchor)
        if not block or block[0] != BlockId.ADRB_SCREEN_ANCHOR:
            self.draw_judgments(())
            self.judgment_panels = 0
            self.uniforms = ()
            self.model_ready = False
            return False
        if not self.model_ready:
            self.model_ready = (
                block_info.SetBlockEntityModelPosOffset(self.anchor, (0.5, 0.0, 0.5))
                and block_info.SetBlockEntityModelRotation(self.anchor, -self.yaw, "y")
            )
        return self.model_ready

    def draw(self, frame):
        """
        将着色器参数写入底板并缓存成功提交的值。
        """
        block_info = LvComp.BlockInfo
        accepted = True
        for index, values in enumerate(frame):
            if index < len(self.uniforms) and values == self.uniforms[index]:
                continue
            accepted = block_info.SetBlockEntityExtraUniforms(self.anchor, index + 1, values) and accepted
        if accepted:
            self.uniforms = frame

    def draw_judgments(self, labels):
        """
        将判定写入屏幕附属方块。
        """
        block_info = LvComp.BlockInfo
        count = (len(labels) + JUDGMENTS_PER_PANEL - 1) // JUDGMENTS_PER_PANEL
        for part in self.parts[count:self.judgment_panels]:
            for slot in range(1, 5):
                block_info.SetBlockEntityExtraUniforms(part, slot, (1.0,) * 4)
        ready_panels = self.judgment_panels
        self.judgment_panels = 0
        for panel, part in enumerate(self.parts[:count]):
            # 对齐主面板，并偏向观察者以避免两个面共用深度。
            if panel >= ready_panels:
                nx, nz = self.normal
                x, y, z = self.center
                px, py, pz = part
                offset = (x - px + nx * 0.003, y - 1.0 - py, z - pz + nz * 0.003)
                if not (
                    block_info.SetBlockEntityModelPosOffset(part, offset)
                    and block_info.SetBlockEntityModelRotation(part, -self.yaw, "y")
                ):
                    break
            self.judgment_panels += 1
            first = panel * JUDGMENTS_PER_PANEL
            words = [
                pack_render_word((
                    int(round((x + 0.25) * JUDGMENT_POSITION_STEPS)),
                    int(round((y + 0.25) * JUDGMENT_POSITION_STEPS)),
                    int(grade) + 16 * max(1, int(round(opacity * 63.0))),
                ))
                for x, y, grade, opacity in labels[first:first + JUDGMENTS_PER_PANEL]
            ]
            words.extend([1.0] * (JUDGMENTS_PER_PANEL - len(words)))
            for slot in range(4):
                first_word = slot * 4
                block_info.SetBlockEntityExtraUniforms(part, slot + 1, tuple(words[first_word:first_word + 4]))
