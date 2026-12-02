# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-03
#  ⠀
# =================================================


"""
供客户端和资源构建脚本共用的曲目背景目录。
"""


# 谱面路径对应曲名标识和原曲秒数。由原曲的采样数除以采样率取得秒数。
SONG_BACKGROUNDS = {
    'adrb_scripts.lib.charts.test_chart12': ("artificial_chariot", 4401728 / 44100.0),
}
BACKGROUND_TIME_STEPS = (1 << 14) - 1
