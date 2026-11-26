# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-11-27
#  ⠀
# =================================================


from ...common.constant import BeatGrade, FAILED_GRADES, ScreenMode
from ...lib.chart import START_LEAD
from .rhythm import is_hit, x_score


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


def apply_judgment(screen, run, grade):
    """
    将本地判定写入进度，记录跨越的中旋砖和检查点分数。
    """
    if is_hit(grade):
        previous = screen['step']
        screen['step'] = run.step
        screen['x_score'] += x_score(grade)
        for floor in range(previous + 1, run.step + 1):
            screen['scores'][floor] = screen['x_score']
            if floor in run.chart.checkpoint_targets:
                target = run.chart.checkpoint_targets[floor]
                if target > max(run.chart.first_step, screen['checkpoint']):
                    screen['checkpoint'] = target
                    screen['checkpoint_score'] = screen['scores'][target] if target <= floor else screen['x_score']

    screen['grade'] = run.feedback_grade
    screen['wrong_input'] = run.wrong_input
    if run.finished:
        screen['mode'] = ScreenMode.FAIL if grade in FAILED_GRADES else ScreenMode.CLEAR
        screen['elapsed'] = run.last_feedback_at
