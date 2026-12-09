# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


# o 普通地砖，x 起点，# 校准，> 继续，< 退出，w 世界入口，空格留空。
# #、>、< 各最多一个；w 按从上到下、从左到右的顺序关联世界。
START_MAP_LAYOUT = (
    "  ooooo",
    "> ooooo",
    "ooooxoo",
    "# ooooo  w w w",
    "  ooooooooooooo",
    "    <",
)


# 曲目依次填写显示名、谱面模块路径。世界 id 和谱面模块名用于存档。
WORLDS = (
    {
        'id': "copper_circuit",
        'name': "铜线回路",
        'charts': (
            ("3-X THE WIND-UP", "adrb_scripts.lib.charts.test_chart3"),
            ("Heracles", "adrb_scripts.lib.charts.test_chart11"),
            ("Artificial Chariot", "adrb_scripts.lib.charts.test_chart12"),
        ),
    },
    {
        'id': "classical",
        'name': "古典",
        'charts': (
        ),
    },
    {
        'id': "agile_electronic",
        'name': "灵动电子",
        'charts': (
            ("Get After It", "adrb_scripts.lib.charts.get_after_it"),
        ),
    },
)


WORLD_IDS = tuple(world['id'] for world in WORLDS)
WORLD_CHARTS = {world['id']: world['charts'] for world in WORLDS}
SONG_COVER_EFFECT_PREFIX = "nuoyan:adrb_ui_song_cover_"
