# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-28
#  ⠀
# =================================================


from ..arcade.config import FAIL_COLLISION_TIME


SHRINK_DELAY = 0.3


def failure_orbit(heading, radius, velocity, age, orbit_radius):
    """
    从失败时的球位继续旋转并收拢到支点中心，供球体与拖尾共同采样。
    """
    age = min(FAIL_COLLISION_TIME, max(0.0, age))
    progress = max(0.0, (age - SHRINK_DELAY) / (FAIL_COLLISION_TIME - SHRINK_DELAY))
    remaining = (1.0 - progress) ** 2 * (1.0 + 2.0 * progress)
    heading += velocity * age * (1.0 + 0.125 * age / FAIL_COLLISION_TIME)
    return heading, radius * remaining
