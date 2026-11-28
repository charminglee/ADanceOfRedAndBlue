# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


import math
from collections import defaultdict
from pathlib import Path

from PIL import Image

from adrb_scripts.common.worlds import WORLD_IDS
from adrb_scripts.modules.arcade.menu import CALIBRATION_TILE, CONTINUE_TILE, EXIT_TILE, MAP_TILES, WORLD_TILES
from adrb_scripts.modules.renderer.camera.cues import tile_size
from adrb_scripts.modules.renderer.camera.easing import EASE_NAMES
from adrb_scripts.modules.renderer.board.track import (
    CHANNELS, CLOCK_MAX, CLOCK_RATE, CLOCK_ZERO, TRACK_CHART_BASE, TRACK_FLOOR_BASE, TRACK_PATHS,
    TRACK_WORD_BASE, TrackLayout, direction_code,
)
from adrb_scripts.modules.renderer.board.track_effects import EFFECT_CHANNELS
from track_shapes import (
    SHAPE_ANGLE_BASE, SHAPE_ANGLE_STEPS, SHAPE_INDEX_BASE, SHAPE_PIXELS, SHAPE_SHADOW, floor_polygon, shape_image,
)


ATLAS_PATH = Path("textures/entity/adrb/song_labels.png")
LAYOUT_PATH = Path("shaders/glsl/adrb_track_layout.h")
ATLAS_WIDTH = 512
MAX_ATLAS_HEIGHT = 4096
CELL_BIAS = 1 << 23
POSE_STEPS = 4096
CHART_HEADER = 8
CELL_HASHES = ((7, 13), (13, 31), (31, 13), (7, 67), (7, 433), (13, 101),
               (19, 137), (31, 37), (31, 313), (37, 557), (853, 137))


def _pose_word(value):
    """
    将有符号姿态写入一个 24 位数据像素。
    """
    word = round(value * POSE_STEPS) + CELL_BIAS
    if not 0 <= word < 1 << 24:
        raise ValueError("轨道姿态超出图集数据范围：{0}".format(value))
    return word


def _clock_word(seconds):
    """
    与运行时轨道时钟以相同频率量化起止时刻。
    """
    tick = round(seconds * CLOCK_RATE) + CLOCK_ZERO
    if not 0 <= tick <= CLOCK_MAX:
        raise ValueError("地砖动作时间超出图集时钟范围：{0}".format(seconds))
    return tick


def _channel_bounds(initial, variants, channel):
    """
    为原版曲线的回弹和弹性预留候选范围，包括切换通道时跳到的旧目标。
    """
    values = [initial]
    for variant in variants:
        for tween in variant.get(channel, ()):
            margin = 1.0 if "Elastic" in tween.ease else 0.2 if "Back" in tween.ease else 0.0
            span = abs(tween.target - tween.initial) * margin
            values.extend((min(tween.initial, tween.target) - span, max(tween.initial, tween.target) + span))
    return min(values), max(values)


def _encode_tweens(texels, variants, width):
    """
    每个分支保存通道地址，只序列化发生变化的通道。
    """
    if not any(variants):
        return 0, 0
    start = len(texels)
    texels.extend([0] * (len(variants) * width))
    longest = 0
    for index, variant in enumerate(variants):
        for channel, transitions in variant.items():
            texels[start + index * width + channel] = len(texels)
            texels.append(len(transitions))
            longest = max(longest, len(transitions))
            for motion in transitions:
                texels.extend((
                    _clock_word(motion.at), _clock_word(motion.end), _pose_word(motion.initial),
                    _pose_word(motion.target), EASE_NAMES.index(motion.ease),
                ))
    return start, longest


def _encode_effects(texels, layout):
    """
    写入按砖号索引的外观与特效补间，普通谱面不分配此段图集空间。
    """
    if not layout.effects:
        return 0, 0
    start = len(texels)
    texels.extend([0] * len(layout.poses))
    longest = 0
    for tile, effect in sorted(layout.effects.items()):
        tracks = {channel: effect.tracks[name] for channel, name in enumerate(EFFECT_CHANNELS) if name in effect.tracks}
        channels, count = _encode_tweens(texels, (tracks,), len(EFFECT_CHANNELS))
        longest = max(longest, count)
        texels[start + tile] = len(texels)
        red, green, blue, alpha = effect.color or (0, 0, 0, -1)
        mode = effect.appear + 4 * effect.disappear + 16 * effect.bridge_visible
        texels.extend((mode, channels, red + 256 * green + 65536 * blue, alpha + 1))
        texels.extend(map(_pose_word, effect.arrival + effect.departure + effect.target + (effect.spin,)))
    return start, longest


def _contour_geometry(chart, tile, marker, length, width, shapes):
    """
    编码进出角轮廓的旋转和图块编号，并返回用于空间索引的半径。
    """
    # scrLevelMaker：首砖从左侧入，末砖沿上一段延伸；中旋从入边折返。
    previous = chart.directions[tile - 1] if tile else 0.0
    entry = (previous + 180.0) % 360.0
    mid_spin = tile < chart.length and chart.arcs[tile].auto
    leave = chart.directions[tile] if tile < chart.length else previous
    if mid_spin:
        leave = entry
    turn = (leave - entry) % 360.0
    if turn >= 180.0:
        entry, turn = leave, 360.0 - turn
    key = length, width, round(turn, 7), mid_spin
    if key not in shapes:
        index = len(shapes)
        if index >= SHAPE_INDEX_BASE:
            raise ValueError("轨道轮廓数量超出图集编号范围")
        polygon = floor_polygon(length, width, math.radians(key[2]), mid_spin)
        outline = max(math.hypot(*vertex) for vertex in polygon) + SHAPE_SHADOW
        shapes[key] = index, polygon, outline
    shape, _, outline = shapes[key]
    rotation = round(entry * SHAPE_ANGLE_STEPS / 360.0) % SHAPE_ANGLE_STEPS
    return rotation + SHAPE_ANGLE_BASE * (shape + SHAPE_INDEX_BASE * marker), outline


def _tile_cells(chart, layout, texels, shapes):
    """
    每砖只写一次原始姿态，并记录空间格和砖号对应的姿态地址。
    """
    cells = defaultdict(list)
    addresses = []
    tile_shape = chart.track_settings.get('tile_shape', "Long")
    long_half_width = layout.half_width if tile_shape == "Long" else 0.0
    if long_half_width:
        # Long 使用改版前的切角板芯与两端连接段，包括首尾没有外接段的情况。
        directions = [0] + [direction_code(angle) for angle in chart.directions] + [0]
        proportion = long_half_width / 0.27
        long_outline = max(
            math.hypot(0.484 + SHAPE_SHADOW, long_half_width + SHAPE_SHADOW),
            math.hypot(0.36 * proportion + SHAPE_SHADOW, 0.24 * proportion),
        )
    else:
        spacing = layout.tile_size
        style = chart.track_settings.get('track_style', "Standard")
        if style not in ("Standard", "Basic", "Minimal", "Neon", "NeonLight"):
            raise ValueError("未支持的轨道网格样式：{0}".format(style))
        # SetTrackStyle 对 Standard 使用原始尺寸；Basic/Neon/NeonLight 扩充两轴，Minimal 只扩充宽度。
        length = 0.5 + (0.03 / spacing if style in ("Basic", "Neon", "NeonLight") else 0.0)
        width = layout.half_width + (0.0375 / spacing if style != "Standard" else 0.0)

    max_tweens = 1
    for tile, pose in enumerate(layout.poses):
        marker = chart.marks.get(tile, 0)
        if long_half_width:
            entry, leave = directions[tile:tile + 2]
            geometry = entry + 1024 * (leave + 1024 * marker)
            outline = long_outline
        else:
            geometry, outline = _contour_geometry(chart, tile, marker, length, width, shapes)
        variants = [track[tile] for track in layout.variants]
        motion, longest = _encode_tweens(texels, variants, len(CHANNELS))
        max_tweens = max(longest, max_tweens)
        address = len(texels)
        addresses.append(address)
        texels.extend((geometry, *map(_pose_word, pose), motion))
        x0, x1 = _channel_bounds(pose[0], variants, 0)
        y0, y1 = _channel_bounds(pose[1], variants, 1)
        if tile in layout.effects:
            effect = layout.effects[tile]
            dx, dy = zip(effect.arrival, effect.departure)
            x0, x1 = x0 + sum(min(0, v) for v in dx), x1 + sum(max(0, v) for v in dx)
            y0, y1 = y0 + sum(min(0, v) for v in dy), y1 + sum(max(0, v) for v in dy)
            if 'collect' in effect.tracks:
                target_x, target_y = effect.target
                x0, x1 = min(x0, target_x), max(x1, target_x)
                y0, y1 = min(y0, target_y), max(y1, target_y)
        scales = _channel_bounds(pose[3], variants, 3) + _channel_bounds(pose[4], variants, 4)
        # 使用原始轮廓的外接圆覆盖动画旋转和非等比缩放后的所有候选格。
        reach = max(map(abs, scales)) * outline + 2.0 / POSE_STEPS
        for col in range(math.floor(x0 - reach), math.floor(x1 + reach) + 1):
            for row in range(math.floor(y0 - reach), math.floor(y1 + reach) + 1):
                cells[col, row].extend((tile, address))
    return cells, addresses, max_tweens, _pose_word(long_half_width), _pose_word(layout.tile_size)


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
    # 曲目头部存储哈希表布局、地砖尺寸和两张判定索引的地址。
    if len(TRACK_PATHS) >= TRACK_CHART_BASE:
        raise ValueError("曲目数量超出轨道时钟字的曲目编号范围")
    texels = [0] * (CHART_HEADER * len(TRACK_PATHS))
    shapes = {}
    effect_roots = []
    max_probes, max_tiles, max_tweens, max_effect_tweens = 1, 1, 1, 1
    for index, path in enumerate(TRACK_PATHS):
        chart = charts[path]
        layout = TrackLayout(chart)
        root, effect_tweens = _encode_effects(texels, layout)
        effect_roots.append(root)
        cells, addresses, tweens, long_width, spacing = _tile_cells(chart, layout, texels, shapes)
        max_tweens = max(max_tweens, tweens)
        max_effect_tweens = max(max_effect_tweens, effect_tweens)
        keys = sorted(cells)
        size = 1 << (2 * len(cells) - 1).bit_length()
        # 选取连续冲突最短的表。每轴乘法限制在 highp float 的精确整数范围内。
        probes, factors, buckets = min(
            _hash_cells(keys, size, value) for value in CELL_HASHES
            if (size - 1) * max(value) < 1 << 24
        )
        offset = len(texels)
        texels.extend([0] * (3 * size))
        max_probes = max(max_probes, probes)

        # 桶内保存网格坐标和列表地址。曲目顺序决定重叠砖的遮挡顺序。
        for bucket, key in enumerate(buckets):
            if key is None:
                continue
            floors = cells[key]
            count = len(floors) // 2
            x, y = key
            entry = offset + 3 * bucket
            texels[entry:entry + 3] = [len(texels), x + CELL_BIAS, y + CELL_BIAS]
            texels.append(count)
            texels.extend(floors)
            max_tiles = max(max_tiles, count)

        # 空间索引紧随终点砖。判定索引放在其后，从当前砖号查落砖序号，再查姿态。
        ranks = len(texels)
        texels.extend(layout.judgment_ranks.get(floor, 0) for floor in range(len(addresses)))
        poses = len(texels)
        texels.extend(addresses[floor] for floor in layout.judgment_floors)
        header = index * CHART_HEADER
        texels[header:header + CHART_HEADER] = [size, offset, *factors, long_width, spacing, ranks, poses]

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
    effect_index = len(texels) if any(effect_roots) else 0
    if effect_index:
        texels.extend(effect_roots)
    map_layout = [
        "const highp float TRACK_EFFECT_INDEX = {0}.0;".format(effect_index),
        "const highp float MENU_MAP_OFFSET = {0}.0;".format(map_offset),
        "const highp vec2 MENU_MAP_ORIGIN = vec2({0}.0, {1}.0);".format(min_x, min_y),
        "const highp vec2 MENU_MAP_SIZE = vec2({0}.0, {1}.0);".format(map_width, map_height),
    ]
    for name, tile in (("RESUME", CONTINUE_TILE), ("CALIBRATION", CALIBRATION_TILE), ("EXIT", EXIT_TILE)):
        marker = (*tile, 1) if tile else (0, 0, 0)
        map_layout.append("const highp vec3 MENU_MAP_{0} = vec3({1}.0, {2}.0, {3}.0);".format(name, *marker))

    # 24 位地址可由 highp float 精确表示，两个尺寸均保持 2 的幂。
    rows = max(1, (len(texels) + ATLAS_WIDTH - 1) // ATLAS_WIDTH)
    shape_row = labels.height + rows
    shape_columns = ATLAS_WIDTH // SHAPE_PIXELS
    shape_rows = (len(shapes) + shape_columns - 1) // shape_columns
    # 留出一个完整采样边距，使双线性采样不接触图块外缘的阴影。
    extent = max((outline for _, _, outline in shapes.values()), default=SHAPE_SHADOW) * SHAPE_PIXELS / (SHAPE_PIXELS - 2)
    height = 1 << (shape_row + shape_rows * SHAPE_PIXELS - 1).bit_length()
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
    for index, polygon, _ in shapes.values():
        origin = index % shape_columns * SHAPE_PIXELS, shape_row + index // shape_columns * SHAPE_PIXELS
        atlas.paste(shape_image(polygon, extent), origin)
    atlas.save(target, optimize=True)

    layout = stage / LAYOUT_PATH
    layout.parent.mkdir(parents=True, exist_ok=True)
    layout.write_text(
        "// 由 tools/build_tracks.py 生成。\n"
        "const highp vec2 TRACK_ATLAS_SIZE = vec2({0}.0, {1}.0);\n"
        "const highp float TRACK_LABEL_ROWS = {2}.0;\n"
        "const int TRACK_BUCKET_PROBES = {3};\n"
        "const int TRACK_CELL_TILES = {4};\n".format(ATLAS_WIDTH, height, labels.height, max_probes, max_tiles)
        + "const int TRACK_CHANNEL_TWEENS = {0};\n".format(max_tweens)
        + "const int TRACK_EFFECT_TWEENS = {0};\n".format(max_effect_tweens)
        + "const highp float TRACK_CHART_HEADER = {0}.0;\n".format(CHART_HEADER)
        + "const highp float TRACK_WORLD_REFERENCE_SIZE = {0};\n".format(tile_size("Long"))
        + "const highp float TRACK_POSE_STEPS = {0}.0;\n".format(POSE_STEPS)
        + "const highp float TRACK_SHAPE_ROW = {0}.0;\n".format(shape_row)
        + "const highp float TRACK_SHAPE_PIXELS = {0}.0;\n".format(SHAPE_PIXELS)
        + "const highp float TRACK_SHAPE_EXTENT = {0:.9f};\n".format(extent)
        + "const highp float TRACK_SHAPE_ANGLE_BASE = {0}.0;\n".format(SHAPE_ANGLE_BASE)
        + "const highp float TRACK_SHAPE_ANGLE_STEPS = {0}.0;\n".format(SHAPE_ANGLE_STEPS)
        + "const highp float TRACK_SHAPE_INDEX_BASE = {0}.0;\n".format(SHAPE_INDEX_BASE)
        + "const highp float TRACK_CHART_BASE = {0}.0;\n".format(TRACK_CHART_BASE)
        + "const highp float TRACK_WORD_BASE = {0}.0;\n".format(TRACK_WORD_BASE)
        + "const highp float TRACK_FLOOR_BASE = {0}.0;\n".format(TRACK_FLOOR_BASE)
        + "\n".join(map_layout) + "\n",
        encoding="utf-8",
    )
    return (ATLAS_PATH, LAYOUT_PATH)
