# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
提供街机界面与字体图集构建共用的文字。
"""


TITLE = u"红与蓝之舞"
MAP_LABELS = ("world", "resume", "no_progress", "calibration", "unavailable", "exit")
DYNAMIC_GLYPHS = u"0123456789.+-%/…"
JUDGMENTS = (
    u"太快!!", u"太快!", u"稍快!", u"完美!", u"完美!", u"完美!",
    u"稍慢!", u"太慢!", u"太慢!!", u"失误……", u"按太快……", u"多次按键!!",
)
TEXTS = {
    'start': u"开始！",
    'prepare': u"预备",
    'ready': u"按任意键开始",
    'combo': u"COMBO",
    'completion': u"完成度",
    'reload_ok': u"着色器热更成功",
    'reload_unchanged': u"着色器未更新",
    'resume': u"继续",
    'no_progress': u"暂无进度",
    'world': u"世界",
    'calibration': u"校准",
    'unavailable': u"暂未开放",
    'exit': u"退出",
    'back': u"返回",
    'back_with_arrow': u"‹ 返回",
    'automatic': u"自动模式",
    'stop_auto': u"退出自动模式",
    'no_fail': u"不死模式",
    'stop_no_fail': u"退出不死模式",
    'restart': u"从头开始",
    'restart_checkpoint': u"从检查点开始",
    'settings': u"设置",
    'pause': u"暂停",
    'menu': u"菜单",
    'pause_map': u"开始地图",
    'pause_songs': u"选曲",
    'pause_progress': u" · 进度 ",
    'pause_interrupted': u" · 本局已中止",
    'pause_blocked': u"由于引擎限制，暂停后无法继续游玩歌曲。",
    'pause_restart_checkpoint': "从上一个检查点重试。",
    'pause_start_auto': "开启自动模式并从头开始，歌曲自动播放。",
    'pause_stop_auto': "退出自动模式并从头开始。",
    'pause_start_no_fail': "开启不死模式并从头开始，失误后将不会结束游戏。",
    'pause_stop_no_fail': "退出不死模式并从头开始。",
    'pause_details': "打开设置界面。",
    'menu_return_map': "回到开始地图。",
    'menu_exit': "退出游戏。",
    'pause_input_offset': "调整输入偏移。",
    'esc': u"Esc",
    'close_menu': "关闭菜单。",
    'close_menu_mobile': u"点右上角入口关闭菜单",
    'previous_menu': u"回到上一页",
    'previous_menu_mobile': u"点「返回」回到上一页",
    'press_key': u"按下",
    'space_key': u"空格",
    'calibration_start': u"开始校准",
    'calibration_start_mobile': u"点击开始校准",
    'calibration_sampling': u"跟随节拍按键",
    'calibration_complete': u"校准完成",
    'calibration_overload': u"按得太快了",
    'calibration_observing': u"玩家正在校准",
    'calibration_overload_tip': u"连续按键过多，本轮采样已作废",
    'calibration_single_press': u"每个节拍只按一次",
    'calibration_return': u"点按或按 F 返回",
    'calibration_retry': u"点按或按 F 重试",
    'input_offset': u"输入偏移",
    'average_offset': u"平均偏移",
    'stability': u"稳定度",
    'samples': u"采样",
    'sample_limit': u"/ 15",
    'milliseconds': u"ms",
    'cleared': u"通关！",
    'accuracy': u"精准度",
    'accuracy_caption': u"ACCURACY",
    'result_combo': u"连击",
    'result_early': u"稍快",
    'result_perfect': u"完美",
    'result_late': u"稍慢",
    'result_too_early': u"提前",
    'result_very_early': u"太快",
    'result_very_late': u"太慢",
    'result_miss': u"失误",
    'result_checkpoints': u"已用检查点",
    'previous_page': u"上一页",
    'next_page': u"下一页",
    'new_song': u"新曲",
    'cleared_song': u"已通关",
    'auto_badge': u"AUTO",
    'auto_off': u"自动模式已关闭",
    'auto_on': u"自动模式已开启",
    'no_fail_off': u"不死模式已关闭",
    'no_fail_on': u"不死模式已开启",
    'auto_note': u"自动演示 · 不保存成绩",
    'last_played': u"上次游玩",
    'empty_songs': u"本世界暂无谱面",
    'empty_songs_hint': u"曲包上架后会显示在这里",
    'empty_song': u"暂无曲目",
    'best_accuracy': u"最佳准度",
    'max_combo': u"最高连击",
    'song_error': u"谱面加载失败，请重试或换一首",
    'first_page': u"已经是第一页",
    'last_page': u"已经是最后一页",
}
CALIBRATION_RANKS = u"EDCBAS—"
