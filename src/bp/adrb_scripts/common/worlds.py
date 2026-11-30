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
    "# ooooo  w",
    "  ooooooooooooo",
    "    <",
)


# 曲目依次填写显示名、谱面模块路径。世界 id 和谱面模块名用于存档。
WORLDS = (
    {
        'id': "copper_circuit",
        'name': "铜线回路",
        'charts': (
            ("A Dance of Fire and Ice", "adrb_scripts.lib.charts.test_chart1"),
            ("Offbeats", "adrb_scripts.lib.charts.test_chart2"),
            ("3-X THE WIND-UP", "adrb_scripts.lib.charts.test_chart3"),
            ("Love Letters", "adrb_scripts.lib.charts.test_chart4"),
            ("5-X The Midnight Train", "adrb_scripts.lib.charts.test_chart5"),
            ("PULSE", "adrb_scripts.lib.charts.test_chart6"),
            ("Spin 2 Win", "adrb_scripts.lib.charts.test_chart7"),
            ("Jungle City", "adrb_scripts.lib.charts.test_chart8"),
            ("Classic Pursuit", "adrb_scripts.lib.charts.test_chart9"),
            ("Butterfly Planet", "adrb_scripts.lib.charts.test_chart10"),
            ("Heracles", "adrb_scripts.lib.charts.test_chart11"),
            ("Artificial Chariot", "adrb_scripts.lib.charts.test_chart12"),
        ),
    },
)


WORLD_IDS = tuple(world['id'] for world in WORLDS)
WORLD_CHARTS = {world['id']: world['charts'] for world in WORLDS}
SONG_COVER_EFFECT_PREFIX = "nuoyan:adrb_ui_song_cover_"


SONG_ARTISTS = {
    'test_chart1': "Hafiz Azman",
    'test_chart2': "Hafiz Azman",
    'test_chart3': "Hafiz Azman",
    'test_chart4': "Jade Kim",
    'test_chart5': "Jade Kim",
    'test_chart6': "Jade Kim",
    'test_chart7': "Cadence Hira",
    'test_chart8': "Jade Kim & Hafiz Azman",
    'test_chart9': "cYsmix",
    'test_chart10': "Riya",
    'test_chart11': "Yooh",
    'test_chart12': "Riya",
}


# 与选曲着色器索引对应。多世界引用同一曲名时共用字图行。
SONG_AUTO_PLAY_LABEL = "自动模式"
SONG_LABELS = (
    "选曲",
    "上一页",
    "下一页",
    "本世界暂无谱面",
    "谱面加载失败",
) + tuple(
    name
    for entry in WORLDS
    for name, _ in entry['charts']
) + (
    SONG_AUTO_PLAY_LABEL,
)
SONG_LABEL_ROWS = 1 << (len(SONG_LABELS) - 1).bit_length()
SONG_LABEL_INDEX = {name: index for index, name in enumerate(SONG_LABELS)}


# 选曲字图按世界与曲目顺序排版，单个曲目的列表和封面字图共享一行。
SONG_UI_ORDER = tuple(
    (world, index)
    for world in WORLD_IDS
    for index in range(len(WORLD_CHARTS[world]))
)
SONG_UI_LABEL_WIDTH = 1024
SONG_UI_DETAIL_HEIGHT = 128
SONG_UI_WORLD_HEIGHT = 88
SONG_UI_LABEL_HEIGHT = 1 << (len(SONG_UI_ORDER) * SONG_UI_DETAIL_HEIGHT + len(WORLDS) * SONG_UI_WORLD_HEIGHT - 1).bit_length()
