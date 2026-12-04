# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
管理街机会话的初始化、重置和同步字段，以及对局的开局、续玩、判定和结算。
"""


from ...common.constant import BeatGrade, ScreenMode
from ...common.worlds import WORLD_IDS
from ...lib.chart import START_LEAD
from .menu import MENU_SPAWN
from .rhythm import is_hit, x_score


# region Shared Session State ==================================================


RUN_SYNC_FIELDS = (
    'mode', 'world', 'chart', 'menu', 'menu_intro', 'song_page', 'song_error', 'run',
    'step', 'first_step', 'combo', 'grade', 'wrong_input', 'checkpoint', 'checkpoint_score', 'x_score', 'elapsed',
    'result', 'interrupted',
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
        'combo': 0,
        'grade': BeatGrade.NONE,
        'wrong_input': (),
        'checkpoint': -1,
        'checkpoint_score': 0,
        'x_score': 0,
        'elapsed': 0.0,
        'result': (),
        'result_combo': (),
        'interrupted': False,
    }


def reset_run(screen):
    """
    重置会话，保留单调递增的对局编号。
    """
    run = screen['run']
    screen.update(initial_run())
    screen['run'] = run


# endregion


# region Local Run ==================================================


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
    screen['combo'] = 0
    screen['x_score'] = screen['checkpoint_score']
    if first_step > chart.first_step:
        if not checkpoint_statistics:
            stats = screen['run_stats']
            checkpoint_statistics = (stats['checkpoints_used'], stats['checkpoint_counts'])
        checkpoints_used, counts = checkpoint_statistics
        counts = tuple(counts)
        if len(counts) == int(BeatGrade.TOO_LATE):
            counts += (0,)  # 旧检查点没有漏拍统计。
        if checkpoints_used >= 0:
            checkpoints_used += 1
    else:
        checkpoints_used, counts = 0, (0,) * int(BeatGrade.MISS)
    screen['run_stats'] = {
        'counts': counts, 'checkpoints_used': checkpoints_used, 'checkpoint_counts': counts, 'max_combo': 0,
        'by_step': {first_step: (screen['x_score'], counts)},
    }
    screen['result'] = ()
    screen['result_combo'] = ()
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


def _clear_result(counts, checkpoints_used, no_fail=False):
    """
    汇总判定与精准度，不死模式额外提供失误数。
    """
    # 旧存档只保存 X-Score，无法从分数还原检查点前的判定分布。
    if not counts:
        result = (0, 0, 0, 0, 0, 0, -1, -1)
        return result + (-1,) if no_fail else result
    too_early, very_early, slight_early, minus, perfect, plus, slight_late, very_late, too_late, missed = counts
    centered = minus + perfect + plus
    weight = (
        100 * centered + 75 * (slight_early + slight_late)
        + 40 * (very_early + very_late) + 20 * (too_early + too_late)
    )
    accuracy = int(round(weight * 100.0 / sum(counts) * 0.9875 ** checkpoints_used))
    late = very_late + too_late + (0 if no_fail else missed)
    result = (slight_early, centered, slight_late, too_early, very_early, late, accuracy, checkpoints_used)
    return result + (missed,) if no_fail else result


def apply_judgment(screen, run, grade):
    """
    将本地判定写入进度与连击，记录跨越的中旋砖和检查点分数。
    """
    stats = screen['run_stats']
    counts = stats['counts']
    if counts and BeatGrade.TOO_EARLY <= grade <= BeatGrade.MISS:
        index = int(grade) - 1
        counts = counts[:index] + (counts[index] + 1,) + counts[index + 1:]
        stats['counts'] = counts
    # 有效命中累加连击，空敲与漏拍等失误重置连击。
    if is_hit(grade):
        screen['combo'] += 1
        stats['max_combo'] = max(stats['max_combo'], screen['combo'])
    else:
        screen['combo'] = 0
    previous = screen['step']
    if run.step > previous:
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
        screen['mode'] = ScreenMode.CLEAR if run.step == run.chart.length else ScreenMode.FAIL
        screen['elapsed'] = run.last_feedback_at
        if screen['mode'] == ScreenMode.CLEAR:
            screen['result'] = _clear_result(counts, stats['checkpoints_used'], run.no_fail)
            note_count = sum(not arc.auto for arc in run.chart.arcs)
            screen['result_combo'] = (stats['max_combo'], note_count)


# endregion
