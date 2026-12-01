# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-02
#  ⠀
# =================================================


"""
创建和重置街机的共享对局状态，定义客户端与服务端同步的运行字段，并保留会话编号和菜单位置。
"""


from ...common.constant import BeatGrade, ScreenMode
from ...common.worlds import WORLD_IDS
from .menu import MENU_SPAWN


RUN_SYNC_FIELDS = (
    'mode', 'world', 'chart', 'menu', 'menu_intro', 'song_page', 'song_error', 'run',
    'step', 'first_step', 'grade', 'wrong_input', 'checkpoint', 'checkpoint_score', 'x_score', 'elapsed', 'result',
    'interrupted',
)


def initial_run():
    """
    创建街机状态。谱面只有在选曲后才绑定。
    """
    return {
        'mode': ScreenMode.IDLE,
        'world': WORLD_IDS[0],
        'chart': "",
        'menu': MENU_SPAWN,
        'menu_at': 0.0,
        'menu_intro': False,
        'resume_world': 0,
        'song_page': 0,
        'song_parent': ScreenMode.SELECT,
        'song_error': False,
        'run': 0,
        'step': 0,
        'first_step': 0,
        'grade': BeatGrade.NONE,
        'wrong_input': (),
        'checkpoint': -1,
        'checkpoint_score': 0,
        'x_score': 0,
        'elapsed': 0.0,
        'result': (),
        'interrupted': False,
    }


def reset_run(screen):
    """
    重置会话，保留单调递增的对局编号。
    """
    run = screen['run']
    screen.update(initial_run())
    screen['run'] = run
