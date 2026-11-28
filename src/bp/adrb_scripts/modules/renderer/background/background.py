# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


from ....common.constant import BlockId
from ....common.config import SCREEN_RANGE
from ....nuoyanlib.client import LvComp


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
            self.uniforms = ()
            self.model_ready = False
            return False

        block = block_info.GetBlock(self.anchor)
        if not block or block[0] != BlockId.ADRB_SCREEN_ANCHOR:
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
