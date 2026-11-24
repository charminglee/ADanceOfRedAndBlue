# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


# o 普通地砖，x 起点，# 校准，> 继续，w 世界入口，空格留空。
# x 对应坐标原点。w 按从上到下、每行从左到右的顺序关联 WORLDS。
START_MAP_LAYOUT = [
    "  ooooo",
    "> ooooo",
    "ooooxoo",
    "# ooooo  w",
    "  ooooooooooooo",
]


# 按布局中 w 的出现顺序排列。id 用于存档，更新配置时保持不变。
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
