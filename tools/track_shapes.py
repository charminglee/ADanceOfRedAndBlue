# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-27
#  ⠀
# =================================================


import math

from PIL import Image


SHAPE_PIXELS = 128
SHAPE_ANGLE_STEPS = 7200
SHAPE_ANGLE_BASE = 8192
SHAPE_INDEX_BASE = 256
SHAPE_SHADOW = 0.042


def _offset(point, angle, distance):
    return point[0] + math.cos(angle) * distance, point[1] + math.sin(angle) * distance


def _intersection(a, b, c, d):
    ax, ay = a[0] - b[0], a[1] - b[1]
    cx, cy = c[0] - d[0], c[1] - d[1]
    ab = a[0] * b[1] - a[1] * b[0]
    cd = c[0] * d[1] - c[1] * d[0]
    det = ax * cy - ay * cx
    return (ab * cx - ax * cd) / det, (ab * cy - ay * cd) / det


def _arc(center, start, end, radius, count):
    start %= math.tau
    end %= math.tau
    if start > end:
        start -= math.tau
    return tuple(_offset(center, start + (end - start) * i / (count - 1), radius) for i in range(count))


def floor_polygon(length, width, angle, mid_spin):
    """
    移植 FloorMesh.GetPositions / GeneratePolygon 的 mainPolygon0；首边固定为 0°。
    """
    length = max(length, width)
    zero = angle < 0.0001
    straight = abs(angle - math.pi) < 0.0001
    origin = (0.0, 0.0)
    if zero:
        origin = _offset(origin, angle, -length / 12.0)
        length *= 2.0 / 3.0

    # 两个端面各自垂直于轨道方向，侧边交点决定外角和内角。
    quarter = math.pi / 2.0
    start = _offset(origin, 0.0, length)
    end = _offset(origin, angle, length)
    start_more = _offset(start, quarter, width)
    start_less = _offset(start, -quarter, width)
    end_more = _offset(end, angle + quarter, width)
    end_less = _offset(end, angle - quarter, width)
    if straight:
        return start_more, end_less, end_more, start_less

    start_more_back = _offset(start_more, math.pi, width * 0.01)
    start_less_back = _offset(start_less, -math.pi, width * 0.01)
    end_more_back = _offset(end_more, angle + math.pi, width * 0.01)
    end_less_back = _offset(end_less, angle - math.pi, width * 0.01)
    cw = origin if zero else _intersection(start_less, start_less_back, end_more, end_more_back)
    ccw = origin if zero else _intersection(start_more, start_more_back, end_less, end_less_back)

    # 对齐原版分段的外角圆角半径及弧线采样数。
    rounding = 1.0
    for lower, upper, begin, finish, power in (
        (5, 30, 1.0, 0.83, 0.5), (30, 45, 0.83, 0.77, 1.0),
        (45, 90, 0.77, 0.15, 0.7), (90, 120, 0.15, 0.0, 0.5),
    ):
        if angle < math.radians(lower):
            break
        progress = min(1.0, (angle - math.radians(lower)) / math.radians(upper - lower))
        rounding = begin + (finish - begin) * progress ** power
    if rounding < 0.001:
        rounding = 0.0
    corner = (cw,)
    if angle < 2.0942953:
        center = tuple(a + (b - a) * rounding for a, b in zip(cw, origin))
        corner = _arc(center, angle + quarter, -quarter, width * rounding, 3 if mid_spin else 40)
    if zero:
        return (start_more, *corner, end_less)
    if math.dist(origin, start_more) >= math.dist(origin, ccw):
        return (start_more, ccw, end_less, end_more, *corner, start_less)

    # 锐角的内侧边在端面之外相交时，改用实际重叠轮廓。
    return (
        start_more, _intersection(end_less, end_more, start_more, start_more_back), end_more,
        *corner, start_less, _intersection(start_less, start_more, end_less, end_less_back),
        end_less, _intersection(start_less, start_more, end_less, end_more),
    )


def shape_image(polygon, extent):
    """
    将有符号轮廓距离烘焙成单通道；正值在砖外，边界为 128。
    """
    edges = []
    for (ax, ay), (bx, by) in zip(polygon, polygon[1:] + polygon[:1]):
        dx, dy = bx - ax, by - ay
        size = dx * dx + dy * dy
        if size > 0.0:
            edges.append((ax, ay, by, dx, dy, 1.0 / size))
    grid = [(2.0 * (i + 0.5) / SHAPE_PIXELS - 1.0) * extent for i in range(SHAPE_PIXELS)]
    pixels = bytearray()
    for y in grid:
        for x in grid:
            inside, distance = False, math.inf
            for ax, ay, by, dx, dy, inverse_size in edges:
                px, py = x - ax, y - ay
                if (ay > y) != (by > y) and px < dx * py / dy:
                    inside = not inside
                t = max(0.0, min(1.0, (px * dx + py * dy) * inverse_size))
                sx, sy = px - t * dx, py - t * dy
                distance = min(distance, sx * sx + sy * sy)
            signed = math.sqrt(distance) * (-1.0 if inside else 1.0)
            pixels.append(max(0, min(255, round(128 + signed * 1024))))
    return Image.frombytes("L", (SHAPE_PIXELS, SHAPE_PIXELS), bytes(pixels))
