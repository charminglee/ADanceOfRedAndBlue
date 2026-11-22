# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-23
#  ⠀
# =================================================


import math

from ...nuoyanlib.common.enum import IntEnum, auto


# 原创测试曲《方块节拍》，四拍预备后进入十二格谱面。
SONG_ID = "block_beat"
BEAT_SECONDS = 0.6
COUNT_IN = 4
HIT_WINDOW = 0.14
START_LEAD = 0.45
CELLS = (
    (0, 0), (1, 0), (2, 0), (3, 0), (4, 0),
    (4, 1), (3, 1), (2, 1), (1, 1),
    (1, 2), (2, 2), (3, 2),
)
BEAT_COUNT = len(CELLS)
PREPARE_SOUND = "adrb.count"
MUSIC_SOUNDS = (
    "adrb.beat_c",
    "adrb.beat_a",
    "adrb.beat_f",
    "adrb.beat_g",
)


class BeatGrade(IntEnum):
    """
    单拍输入或超时检查的结果。
    """
    NONE = auto()
    HIT = auto()
    EARLY = auto()
    LATE = auto()
    MISS = auto()


def judge_beat(step, elapsed, pressed):
    """
    根据本地曲目时钟判定一次按键或一次超时检查。
    """
    target = (COUNT_IN + step) * BEAT_SECONDS
    error = elapsed - target
    if not pressed:
        return BeatGrade.MISS if error > HIT_WINDOW else BeatGrade.NONE
    if step == 0 and elapsed < (COUNT_IN - 0.5) * BEAT_SECONDS:
        return BeatGrade.NONE
    if error < -HIT_WINDOW:
        return BeatGrade.EARLY
    if error > HIT_WINDOW:
        return BeatGrade.LATE
    return BeatGrade.HIT


def sound_for_slot(slot):
    """
    预备音之后按小节循环播放原创打击与和弦。
    """
    if slot < COUNT_IN:
        return PREPARE_SOUND
    return MUSIC_SOUNDS[((slot - COUNT_IN) // 4) % len(MUSIC_SOUNDS)]


def song_slot(elapsed):
    """
    返回当前乐拍下标，预备播放前保留负拍。
    """
    return int(math.floor(elapsed / BEAT_SECONDS))
