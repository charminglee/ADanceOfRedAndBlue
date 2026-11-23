# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-23
#  ⠀
# =================================================


from ...common.constant import COUNT_IN
from .song import CHECKPOINT_TILES, SECTIONS, TWIRL_TILES


START_LEAD = 0.45
COUNT_SOUND = "adrb.count"

# 方向编码供谱面及方块着色器共用。零表示没有地砖。
DIRECTIONS = {'E': 1, 'N': 2, 'W': 3, 'S': 4}
VECTORS = ((0, 0), (1, 0), (0, 1), (-1, 0), (0, -1))
COUNTERCLOCKWISE_MARK = 1
CHECKPOINT_MARK = 2
SPEED_UP_MARK = 3
CLOCKWISE_MARK = 4
SLOW_DOWN_MARK = 5


class Arc(object):
    """
    两次落脚之间的起始方向、带符号的旋转量及目标时刻。
    """
    __slots__ = ('heading', 'sweep', 'beat', 'target')

    def __init__(self, heading, sweep, beat, target):
        self.heading = heading
        self.sweep = sweep
        self.beat = beat
        self.target = target


class Chart(object):
    """
    将轨道走向及事件展开为共享的地砖坐标和绝对命中时间。
    """
    def __init__(self):
        self.directions = []
        self.tiles = [(0, 0)]
        self.arcs = []
        self.music = []
        self.checkpoints = frozenset(CHECKPOINT_TILES)
        self.marks = dict((tile, CHECKPOINT_MARK) for tile in self.checkpoints)

        previous = DIRECTIONS[SECTIONS[0][1][0]]
        clockwise = 1
        previous_bpm = SECTIONS[0][0]
        self.base_beat = 60.0 / previous_bpm
        target = -self.base_beat

        for number, (bpm, phrase) in enumerate(SECTIONS, 1):
            beat = 60.0 / bpm
            if bpm != previous_bpm:
                self.marks[len(self.arcs)] = SPEED_UP_MARK if bpm > previous_bpm else SLOW_DOWN_MARK
                previous_bpm = bpm

            for index, symbol in enumerate(phrase):
                tile = len(self.arcs)
                if tile in TWIRL_TILES:
                    clockwise = -clockwise
                    # 标记翻转后的旋向，保留同砖变速和检查点的优先级。
                    self.marks.setdefault(tile, CLOCKWISE_MARK if clockwise > 0 else COUNTERCLOCKWISE_MARK)
                direction = DIRECTIONS[symbol]
                # 行星从入段的反方向出发，沿当前旋转方向走到出段。
                heading = ((previous - 1) * 90 + 180) % 360
                sweep = (clockwise * (heading - (direction - 1) * 90)) % 360 or 360
                target += sweep / 180.0 * beat
                self.arcs.append(Arc(heading, clockwise * sweep, beat, target))
                self.directions.append(direction)

                x, y = self.tiles[-1]
                dx, dy = VECTORS[direction]
                self.tiles.append((x + dx, y + dy))
                if index == 0:
                    self.music.append((tile, target, "adrb.circuit_{:02d}".format(number)))
                previous = direction

        self.length = len(self.arcs)

    def song_origin(self, first_step):
        """
        返回本次开场第一声预备拍在曲目时间轴上的位置。
        """
        arc = self.arcs[first_step]
        return arc.target - COUNT_IN * arc.beat

    def audio_cues(self, first_step):
        """
        相对本局开场编排预备音和乐段，检查点从对应乐段接入。
        """
        origin = self.song_origin(first_step)
        beat = self.arcs[first_step].beat
        cues = [(index * beat, COUNT_SOUND) for index in range(COUNT_IN)]
        cues.extend((target - origin, sound) for tile, target, sound in self.music if tile >= first_step)
        return tuple(cues)


CHART = Chart()
