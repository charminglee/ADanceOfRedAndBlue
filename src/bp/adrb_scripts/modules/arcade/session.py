# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-26
#  ⠀
# =================================================


from ...common.constant import ScreenMode, FAILED_GRADES, REJECTED_GRADES, WRONG_INPUT_GRADES, BeatGrade
from ...common.worlds import WORLD_IDS
from .menu import MENU_SPAWN
from ...lib.chart import START_LEAD
from .rhythm import is_hit, x_score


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
        'song_error': False,
        'run': 0,
        'step': 0,
        'first_step': 0,
        'grade': BeatGrade.NONE,
        'wrong_input': (),
        'checkpoint': -1,
        'checkpoint_score': 0,
        'x_score': 0,
        'scores': {},
        'start': 0.0,
        'finished_at': 0.0,
    }


def reset_run(screen):
    """
    重置会话，保留单调递增的对局编号。
    """
    run = screen['run']
    screen.update(initial_run())
    screen['run'] = run


def start_run(screen, chart, from_beginning, now):
    """
    开始或重试曲目，恢复到检查点对应的谱面与分数位置。
    """
    if from_beginning:
        screen['checkpoint'] = -1
        screen['checkpoint_score'] = 0
    first_step = max(chart.first_step, screen['checkpoint'])
    screen['step'] = first_step
    screen['first_step'] = first_step
    screen['x_score'] = screen['checkpoint_score']
    screen['scores'] = {first_step: screen['x_score']}
    screen['chart'] = chart.path
    screen['mode'] = ScreenMode.PLAY
    screen['run'] += 1
    screen['start'] = now + START_LEAD
    screen['grade'] = BeatGrade.NONE
    screen['wrong_input'] = ()
    screen['finished_at'] = 0.0


def start_saved_run(screen, chart, checkpoint, score, now):
    """
    从有效的存档点续玩，存档与当前谱面不符时从头开始。
    """
    if (
        type(checkpoint) is int and checkpoint in chart.checkpoints and checkpoint > chart.first_step
        and type(score) is int and 0 <= score <= 2 * sum(not arc.auto for arc in chart.arcs[:checkpoint])
    ):
        screen['checkpoint'] = checkpoint
        screen['checkpoint_score'] = score
        start_run(screen, chart, from_beginning=False, now=now)
    else:
        start_run(screen, chart, from_beginning=True, now=now)


def accept_judgment(screen, chart, step, grade, elapsed, pressed, feedback_grade, now):
    """
    只接受下一次人工命中可达的位置，并结算途中自动经过的中旋砖。
    """
    previous = screen['step']
    if is_hit(grade) and step == chart.next_steps[previous]:
        screen['step'] = step
        screen['x_score'] += x_score(grade)
        for floor in range(previous + 1, step + 1):
            screen['scores'][floor] = screen['x_score']
            if floor in chart.checkpoint_targets:
                target = chart.checkpoint_targets[floor]
                if target > max(chart.first_step, screen['checkpoint']):
                    screen['checkpoint'] = target
                    screen['checkpoint_score'] = screen['scores'][target] if target <= floor else screen['x_score']
        if step == chart.length:
            screen['mode'] = ScreenMode.CLEAR
    elif step == previous and grade in FAILED_GRADES:
        screen['mode'] = ScreenMode.FAIL
    elif step != previous or grade not in REJECTED_GRADES:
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
