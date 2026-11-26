# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


import math
from collections import defaultdict
from pathlib import Path

from PIL import Image

from adrb_scripts.common.worlds import WORLD_IDS
from adrb_scripts.modules.arcade.menu import CALIBRATION_TILE, CONTINUE_TILE, EXIT_TILE, MAP_TILES, WORLD_TILES
from adrb_scripts.modules.renderer.track import TRACK_PATHS, direction_code


ATLAS_PATH = Path("textures/entity/adrb/song_labels.png")
LAYOUT_PATH = Path("shaders/glsl/adrb_track_layout.h")
ATLAS_WIDTH = 512
MAX_ATLAS_HEIGHT = 4096
CELL_BIAS = 1 << 23
POSITION_STEPS = 1024
CELL_HASHES = ((7, 13), (13, 31), (31, 13), (7, 67), (7, 433), (13, 101),
               (19, 137), (31, 37), (31, 313), (37, 557), (853, 137))
# 连接器外缘包含 0.484 的半长、0.27 的半宽和 0.042 的外沿，取外接圆半径。
TILE_REACH = 0.62


def _tile_cells(chart):
    """
    按棋盘坐标列出每个网格可能覆盖该位置的地砖。
    """
    cells = defaultdict(list)
    directions = [0] + [direction_code(angle) for angle in chart.directions] + [0]
    for tile, (x, y) in enumerate(chart.tiles):
        entry, leave = directions[tile:tile + 2]
        marker = chart.marks.get(tile, 0)
        geometry = entry + 1024 * leave + 1048576 * marker
        for col in range(math.floor(x - TILE_REACH), math.floor(x + TILE_REACH) + 1):
            for row in range(math.floor(y - TILE_REACH), math.floor(y + TILE_REACH) + 1):
                px = round((x - col + 1.0) * POSITION_STEPS)
                py = round((y - row + 1.0) * POSITION_STEPS)
                cells[col, row].extend((tile, px + 4096 * py, geometry))
    return cells


def _hash_cells(keys, size, factors):
    """
    建立线性探测表，同时求出查找成功和失败共同使用的探测上限。
    """
    table = [None] * size
    col_factor, row_factor = factors
    for x, y in keys:
        slot = (x * col_factor + y * row_factor) % size
        while table[slot] is not None:
            slot = (slot + 1) % size
        table[slot] = (x, y)

    # 缺失格要读到连续区间后的空槽。首尾相接时也计入连续区间。
    empty = table.index(None)
    longest = occupied = 0
    for index in range(1, size + 1):
        if table[(empty + index) % size] is None:
            occupied = 0
        else:
            occupied += 1
            longest = max(longest, occupied)
    return longest + 1, factors, table


def build_tracks(charts, labels, stage):
    """
    在曲名字图后存放所有谱面的空间索引和完整开始地图，并输出着色器采样布局。
    """
    # 每张地图的头部记录桶数、桶区起点和两个哈希因子。
    texels = [0] * (4 * len(TRACK_PATHS))
    max_probes, max_tiles = 1, 1
    for index, path in enumerate(TRACK_PATHS):
        cells = _tile_cells(charts[path])
        keys = sorted(cells)
        size = 1 << (2 * len(cells) - 1).bit_length()
        # 选取连续冲突最短的表。每轴乘法限制在 highp float 的精确整数范围内。
        probes, factors, buckets = min(
            _hash_cells(keys, size, value) for value in CELL_HASHES
            if (size - 1) * max(value) < 1 << 24
        )
        offset = len(texels)
        texels[index * 4:index * 4 + 4] = [size, offset, *factors]
        texels.extend([0] * (3 * size))
        max_probes = max(max_probes, probes)

        # 桶内保存网格坐标和列表地址。曲目顺序决定重叠砖的遮挡顺序。
        for bucket, key in enumerate(buckets):
            if key is None:
                continue
            floors = cells[key]
            count = len(floors) // 3
            x, y = key
            entry = offset + 3 * bucket
            texels[entry:entry + 3] = [len(texels), x + CELL_BIAS, y + CELL_BIAS]
            texels.append(count)
            texels.extend(floors)
            max_tiles = max(max_tiles, count)

    # 开始地图直接按世界格坐标采样，不随镜头切换数据窗口。
    min_x, min_y = map(min, zip(*MAP_TILES))
    max_x, max_y = map(max, zip(*MAP_TILES))
    map_width, map_height = max_x - min_x + 1, max_y - min_y + 1
    map_offset = len(texels)
    worlds = {world: index for index, world in enumerate(WORLD_IDS, 2)}
    tile_codes = dict.fromkeys(MAP_TILES, 1)
    tile_codes.update((tile, worlds[world]) for tile, world in WORLD_TILES.items())
    texels.extend(
        tile_codes.get((x, y), 0)
        for y in range(min_y, max_y + 1)
        for x in range(min_x, max_x + 1)
    )
    map_layout = [
        "const highp float MENU_MAP_OFFSET = {0}.0;".format(map_offset),
        "const highp vec2 MENU_MAP_ORIGIN = vec2({0}.0, {1}.0);".format(min_x, min_y),
        "const highp vec2 MENU_MAP_SIZE = vec2({0}.0, {1}.0);".format(map_width, map_height),
    ]
    for name, tile in (("RESUME", CONTINUE_TILE), ("CALIBRATION", CALIBRATION_TILE), ("EXIT", EXIT_TILE)):
        marker = (*tile, 1) if tile else (0, 0, 0)
        map_layout.append("const highp vec3 MENU_MAP_{0} = vec3({1}.0, {2}.0, {3}.0);".format(name, *marker))

    # 24 位地址可由 highp float 精确表示，两个尺寸均保持 2 的幂。
    rows = max(1, (len(texels) + ATLAS_WIDTH - 1) // ATLAS_WIDTH)
    height = 1 << (labels.height + rows - 1).bit_length()
    if height > MAX_ATLAS_HEIGHT:
        raise ValueError("全轨道数据贴图超过 {0}×{1}，共 {2} 个数据像素".format(ATLAS_WIDTH, MAX_ATLAS_HEIGHT, len(texels)))
    data = bytearray(ATLAS_WIDTH * rows * 3)
    for index, value in enumerate(texels):
        data[3 * index:3 * index + 3] = value.to_bytes(3, "little")
    target = stage / ATLAS_PATH
    target.parent.mkdir(parents=True, exist_ok=True)
    atlas = Image.new("RGBA", (ATLAS_WIDTH, height))
    atlas.paste(labels, (0, 0))
    atlas.paste(Image.frombytes("RGB", (ATLAS_WIDTH, rows), bytes(data)), (0, labels.height))
    atlas.save(target, optimize=True)

    layout = stage / LAYOUT_PATH
    layout.parent.mkdir(parents=True, exist_ok=True)
    layout.write_text(
        "// 由 tools/build_tracks.py 生成。\n"
        "const highp vec2 TRACK_ATLAS_SIZE = vec2({0}.0, {1}.0);\n"
        "const highp float TRACK_LABEL_ROWS = {2}.0;\n"
        "const int TRACK_BUCKET_PROBES = {3};\n"
        "const int TRACK_CELL_TILES = {4};\n".format(ATLAS_WIDTH, height, labels.height, max_probes, max_tiles)
        + "\n".join(map_layout) + "\n",
        encoding="utf-8",
    )
    return (ATLAS_PATH, LAYOUT_PATH)
