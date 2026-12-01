# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
组织一局游戏的开始、检查点续关和判定结算，汇总判定统计、X-Accuracy 与通关结果。
"""


from ...common.constant import BeatGrade, FAILED_GRADES, ScreenMode
from ...lib.chart import START_LEAD
from .rhythm import is_hit, x_score


def start_run(screen, chart, from_beginning, now, checkpoint_statistics=()):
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
    if first_step > chart.first_step:
        if not checkpoint_statistics:
            stats = screen['run_stats']
            checkpoint_statistics = (stats['checkpoints_used'], stats['checkpoint_counts'])
        checkpoints_used, counts = checkpoint_statistics
        counts = tuple(counts)
        if checkpoints_used >= 0:
            checkpoints_used += 1
    else:
        checkpoints_used, counts = 0, (0,) * int(BeatGrade.TOO_LATE)
    screen['run_stats'] = {
        'counts': counts, 'checkpoints_used': checkpoints_used, 'checkpoint_counts': counts,
        'by_step': {first_step: (screen['x_score'], counts)},
    }
    screen['result'] = ()
    screen['chart'] = chart.path
    screen['mode'] = ScreenMode.PLAY
    screen['run'] += 1
    screen['start'] = now + START_LEAD
    screen['grade'] = BeatGrade.NONE
    screen['wrong_input'] = ()
    screen['interrupted'] = False


def start_saved_run(screen, chart, checkpoint, score, now, checkpoint_statistics=(-1, ())):
    """
    从有效的存档点续玩，存档与当前谱面不符时从头开始。
    """
    if (
        type(checkpoint) is int and checkpoint in chart.checkpoints and checkpoint > chart.first_step
        and type(score) is int and 0 <= score <= 2 * sum(not arc.auto for arc in chart.arcs[:checkpoint])
    ):
        screen['checkpoint'] = checkpoint
        screen['checkpoint_score'] = score
        start_run(screen, chart, from_beginning=False, now=now, checkpoint_statistics=checkpoint_statistics)
    else:
        start_run(screen, chart, from_beginning=True, now=now)


def _clear_result(counts, checkpoints_used):
    """
    汇总六项判定，并将 X-Accuracy 四舍五入到百分比小数点后两位。
    """
    # 旧存档只保存 X-Score，无法从分数还原检查点前的判定分布。
    if not counts:
        return (0, 0, 0, 0, 0, 0, -1, -1)
    too_early, very_early, slight_early, minus, perfect, plus, slight_late, very_late, too_late = counts
    centered = minus + perfect + plus
    weight = (
        100 * centered + 75 * (slight_early + slight_late)
        + 40 * (very_early + very_late) + 20 * (too_early + too_late)
    )
    accuracy = int(round(weight * 100.0 / sum(counts) * 0.9875 ** checkpoints_used))
    return (slight_early, centered, slight_late, too_early, very_early, very_late + too_late, accuracy, checkpoints_used)


def apply_judgment(screen, run, grade):
    """
    将本地判定写入进度，记录跨越的中旋砖和检查点分数。
    """
    stats = screen['run_stats']
    counts = stats['counts']
    if counts and BeatGrade.TOO_EARLY <= grade <= BeatGrade.TOO_LATE:
        index = int(grade) - 1
        counts = counts[:index] + (counts[index] + 1,) + counts[index + 1:]
        stats['counts'] = counts
    if is_hit(grade):
        previous = screen['step']
        screen['step'] = run.step
        screen['x_score'] += x_score(grade)
        for floor in range(previous + 1, run.step + 1):
            stats['by_step'][floor] = (screen['x_score'], counts)
            if floor in run.chart.checkpoint_targets:
                target = run.chart.checkpoint_targets[floor]
                if target > max(run.chart.first_step, screen['checkpoint']):
                    screen['checkpoint'] = target
                    score, checkpoint_counts = stats['by_step'][min(target, floor)]
                    screen['checkpoint_score'] = score
                    stats['checkpoint_counts'] = checkpoint_counts

    screen['grade'] = run.feedback_grade
    screen['wrong_input'] = run.wrong_input
    if run.finished:
        screen['mode'] = ScreenMode.FAIL if grade in FAILED_GRADES else ScreenMode.CLEAR
        screen['elapsed'] = run.last_feedback_at
        if screen['mode'] == ScreenMode.CLEAR:
            screen['result'] = _clear_result(counts, stats['checkpoints_used'])
