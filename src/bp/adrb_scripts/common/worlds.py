# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-25
#  ⠀
# =================================================


# o 普通地砖，x 起点，# 校准，> 继续，< 退出，w 世界入口，空格留空。
# #、>、< 各最多一个；w 按从上到下、从左到右的顺序关联世界。
START_MAP_LAYOUT = (
    "  ooooo",
    "> ooooo",
    "ooooxoo",
    "# ooooo  w",
    "  ooooooooooooo",
    "    <",
)


# 曲目依次填写显示名、谱面模块路径。世界 id 和谱面模块名用于存档。
WORLDS = (
    {
        'id': "copper_circuit",
        'charts': (
            ("铜线回路", "adrb_scripts.lib.charts.copper_circuit"),
            ("测试谱面", "adrb_scripts.lib.charts.test_chart"),
            ("测试谱面2", "adrb_scripts.lib.charts.test_chart2"),
        ),
    },
)


WORLD_IDS = tuple(world['id'] for world in WORLDS)
WORLD_CHARTS = {world['id']: world['charts'] for world in WORLDS}


# 与选曲着色器索引对应。多世界引用同一曲名时共用字图行。
SONG_LABELS = ("选曲", "上一页", "下一页", "本世界暂无谱面", "谱面加载失败") + tuple(
    name for entry in WORLDS for name, _ in entry['charts']
)
SONG_LABEL_ROWS = 1 << (len(SONG_LABELS) - 1).bit_length()
SONG_LABEL_INDEX = {name: index for index, name in enumerate(SONG_LABELS)}
