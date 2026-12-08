# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-08
#  ⠀
# =================================================


"""
使用模组的图集编码器构建单张谱面的预览贴图，返回 GPU 所需的 RGB 数据和寻址参数。
"""


from build_tracks import (
    ATLAS_WIDTH, CELL_BIAS, CELL_HASHES, CHART_HEADER, MAX_ATLAS_HEIGHT,
    _encode_effects, _hash_cells, _tile_cells, encode_effect_index, encode_flashes,
)


def compile_track_atlas(chart, layout, number):
    """
    为已编译的谱面分配图集地址，并保留模组使用的曲目编号。
    """
    # 按原版的曲目头部、动画、地砖和空间桶格式写入单张谱面。
    texels = [0] * (CHART_HEADER * number)
    effect_root, effect_tweens = _encode_effects(texels, layout)
    cells, addresses, tweens = _tile_cells(chart, layout, texels)
    keys = sorted(cells)
    bucket_count = 1 << (2 * len(keys) - 1).bit_length()
    probes, factors, buckets = min(
        _hash_cells(keys, bucket_count, value) for value in CELL_HASHES
        if (bucket_count - 1) * max(value) < 1 << 24
    )
    bucket_offset = len(texels)
    texels.extend([0] * (3 * bucket_count))
    max_tiles = 1
    for bucket, key in enumerate(buckets):
        if key is None:
            continue
        floors = cells[key]
        count = len(floors) // 2
        entry = bucket_offset + 3 * bucket
        x, y = key
        texels[entry:entry + 3] = [len(texels), x + CELL_BIAS, y + CELL_BIAS]
        texels.append(count)
        texels.extend(floors)
        max_tiles = max(max_tiles, count)

    # 判定标签根据当前地砖序号查找对应的姿态地址。
    ranks = len(texels)
    texels.extend(layout.judgment_ranks.get(floor, 0) for floor in range(len(addresses)))
    poses = len(texels)
    texels.extend(addresses[floor] for floor in layout.judgment_floors)
    header = (number - 1) * CHART_HEADER
    texels[header:header + CHART_HEADER] = [bucket_count, bucket_offset, *factors, ranks, poses]

    flash_root = encode_flashes(texels, chart, layout.screen_effects)
    padding = [0] * (number - 1)
    effects = encode_effect_index(texels, padding + [effect_root], padding + [flash_root])

    # 对齐 GPU 纹理尺寸后发送原始 RGB，省去生成和读取 PNG。
    rows = (len(texels) + ATLAS_WIDTH - 1) // ATLAS_WIDTH
    height = 1 << (rows - 1).bit_length()
    if height > MAX_ATLAS_HEIGHT:
        raise ValueError("预览轨道图集超过 {0}×{1}".format(ATLAS_WIDTH, MAX_ATLAS_HEIGHT))
    pixels = bytearray(ATLAS_WIDTH * height * 3)
    for index, value in enumerate(texels):
        pixels[index * 3:index * 3 + 3] = value.to_bytes(3, "little")
    return (ATLAS_WIDTH, height), pixels, (probes, max_tiles, tweens, max(1, effect_tweens)), effects
