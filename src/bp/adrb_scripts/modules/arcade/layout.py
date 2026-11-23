# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-23
#  ⠀
# =================================================


from ...nuoyanlib.common.enum import IntEnum, auto


class ScreenFacing(IntEnum):
    """
    六格布局使用的水平朝向。
    """
    @staticmethod
    def _generate_next_value_(name, count, last_values):
        """
        朝向序号从零开始，与旋转表和存档中的朝向一致。
        """
        return count

    NORTH = auto()
    EAST = auto()
    SOUTH = auto()
    WEST = auto()


# 依次对应北、东、南、西。摄像机从正面朝向屏幕。
ORIENTATIONS = (
    (0, -1, 0),
    (1, 0, 90),
    (0, 1, 180),
    (-1, 0, -90),
)


def facing_player(anchor, player_position):
    """
    找到朝向放置者的水平面。
    """
    dx = player_position[0] - (anchor[0] + 0.5)
    dz = player_position[2] - (anchor[2] + 0.5)
    if abs(dx) > abs(dz):
        return ScreenFacing.EAST if dx > 0.0 else ScreenFacing.WEST
    return ScreenFacing.SOUTH if dz >= 0.0 else ScreenFacing.NORTH


def screen_blocks(anchor, orientation):
    """
    列出屏幕占用的六格，第一格为下排中间的主方块。
    """
    x, y, z = anchor
    nx, nz, _ = ORIENTATIONS[orientation]
    return [
        (x + nz * col, y + row, z - nx * col)
        for row in (0, 1)
        for col in (0, -1, 1)
    ]


def screen_center(anchor):
    """
    返回屏幕在世界中的中心高度和水平中心。
    """
    x, y, z = anchor
    return x + 0.5, y + 1.0, z + 0.5


def block_hit_uv(anchor, orientation, block_position, hit_offset):
    """
    将方块内的命中点换算为从屏幕左上角起算的坐标。
    """
    center_x, center_y, center_z = screen_center(anchor)
    x, y, z = block_position
    hit_x, hit_y, hit_z = hit_offset
    nx, nz, _ = ORIENTATIONS[orientation]
    dx = x + hit_x - center_x
    dy = y + hit_y - center_y
    dz = z + hit_z - center_z
    return 0.5 + (dx * nz - dz * nx) / 3.0, 0.5 - dy / 2.0


def inside_button(point, bounds):
    """
    判断屏幕坐标是否位于按钮内。
    """
    u, v = point
    left, top, right, bottom = bounds
    return left <= u <= right and top <= v <= bottom
