# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-24
#  ⠀
# =================================================


from ...common.constant import ScreenMode, FAILED_GRADES, REJECTED_GRADES, WRONG_INPUT_GRADES, BeatGrade
from ..world.menu import MENU_SPAWN
from ..world.worlds import WORLD_IDS
from .chart import CHARTS, START_LEAD
from .rhythm import is_hit, x_score


def initial_run():
    """
    创建街机的初始对局字段。
    """
    return {
        'mode': ScreenMode.IDLE,
        'world': WORLD_IDS[0],
        'menu': MENU_SPAWN,
        'menu_at': 0.0,
        'menu_intro': False,
        'resume_world': 0,
        'run': 0,
        'step': 0,
        'first_step': 0,
        'grade': BeatGrade.NONE,
        'wrong_input': (),
        'checkpoint': 0,
        'checkpoint_score': 0,
        'x_score': 0,
        'start': 0.0,
        'finished_at': 0.0,
    }


def reset_run(screen):
    """
    清空对局进度，保留单调递增的对局编号。
    """
    screen['mode'] = ScreenMode.IDLE
    screen['world'] = WORLD_IDS[0]
    screen['menu'] = MENU_SPAWN
    screen['menu_at'] = 0.0
    screen['menu_intro'] = False
    screen['resume_world'] = 0
    screen['step'] = 0
    screen['first_step'] = 0
    screen['grade'] = BeatGrade.NONE
    screen['wrong_input'] = ()
    screen['checkpoint'] = 0
    screen['checkpoint_score'] = 0
    screen['x_score'] = 0
    screen['finished_at'] = 0.0


def start_run(screen, from_beginning, now):
    """
    调度新一局。检查点重试恢复已完成段落的步数和分数。
    """
    if from_beginning:
        screen['checkpoint'] = 0
        screen['checkpoint_score'] = 0
    screen['step'] = screen['checkpoint']
    screen['first_step'] = screen['checkpoint']
    screen['x_score'] = screen['checkpoint_score']
    screen['mode'] = ScreenMode.PLAY
    screen['run'] += 1
    screen['start'] = now + START_LEAD
    screen['grade'] = BeatGrade.NONE
    screen['wrong_input'] = ()
    screen['finished_at'] = 0.0


def accept_judgment(screen, step, grade, elapsed, pressed, feedback_grade, now):
    """
    按本局地砖顺序合并命中、无效输入及失败。
    """
    chart = CHARTS[screen['world']]
    if is_hit(grade) and step == screen['step'] + 1 and step <= chart.length:
        screen['step'] = step
        screen['x_score'] += x_score(grade)
        if step in chart.checkpoints:
            screen['checkpoint'] = step
            screen['checkpoint_score'] = screen['x_score']
        if step == chart.length:
            screen['mode'] = ScreenMode.CLEAR
    elif step == screen['step'] and grade in FAILED_GRADES:
        screen['mode'] = ScreenMode.FAIL
    elif step != screen['step'] or grade not in REJECTED_GRADES:
        return False

    screen['grade'] = BeatGrade.MULTIPRESS if is_hit(grade) and feedback_grade == BeatGrade.MULTIPRESS else grade
    server_elapsed = now - screen['start']
    if (
        pressed and grade in WRONG_INPUT_GRADES
        and isinstance(elapsed, (int, float)) and 0.0 <= elapsed <= server_elapsed
    ):
        screen['wrong_input'] = (step, elapsed)
    if screen['mode'] != ScreenMode.PLAY:
        screen['finished_at'] = server_elapsed
    return True
