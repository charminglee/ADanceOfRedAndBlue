# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


# 左上角对应 (-3, 1)，每列向右、每行向下。o 是地砖，空格留空。
MAP_LAYOUT = [
    " oooo  o",
    "oooooooo",
    "o ooo   ",
]


# 按地图从左到右排列。id 用于存档，更新配置时保持不变。
# 乐段依次填写 BPM、走向和已注册的自定义音效；检查点落在乐段起点。
WORLDS = (
    {
        'id': "copper_circuit",
        'sections': (
            (150, "EEEENENEESSE", "adrb.circuit_01"),
            (150, "ENENEESESEEE", "adrb.circuit_02"),
            (150, "EESSEENEENEE", "adrb.circuit_03"),
            (165, "ENEESEENESSE", "adrb.circuit_04"),
            (165, "EESENEEENESE", "adrb.circuit_05"),
            (150, "ENENESEESENE", "adrb.circuit_06"),
            (150, "ENESEENEEESE", "adrb.circuit_07"),
            (150, "EESEENNESEEE", "adrb.circuit_08"),
        ),
        'twirl_tiles': (18, 31, 57, 77),
        'checkpoint_tiles': (24, 48, 72),
    },
)


WORLD_IDS = tuple(world['id'] for world in WORLDS)
