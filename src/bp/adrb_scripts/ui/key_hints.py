# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-04
#  ⠀
# =================================================


"""
按当前街机页面和控件状态生成 PC 操作提示，在全屏 JSON UI 中按优先级排列。
"""


import mod.client.extraClientApi as client_api

from ..common.constant import ScreenMode
from ..modules.arcade.calibration import CalibrationPhase


CONTENT = (
    "/variables_button_mappings_and_controls/safezone_screen_matrix"
    "/inner_matrix/safezone_screen_panel/root_screen_panel"
)
BACK = ("Esc", "返回")
CONFIRM = ("空格", "确认")


def page_hints(view, frame):
    """
    主操作排在最上方，返回操作排在末尾。切页期间返回 None，沿用当前提示。
    """
    state, menu, songs = view.state, view.menu, view.songs
    mode = state['mode']
    if menu.pending or songs and songs.busy:
        return None
    if menu.page:
        selected = menu.selected(state)
        button_rows = menu.rows(state)
        buttons = button_rows[menu.row]
        confirm = menu.can_press(buttons.index(selected), buttons, frame.now)
        if menu.page == "details":
            return (("空格", "返回"), BACK) if confirm else (BACK,)
        rows = (CONFIRM,) if confirm else ()
        rows += ((("A", "D"), "切换"),)
        if len(button_rows) > 1:
            rows += ((("W", "S"), "切换行"),)
        return rows if state['interrupted'] else rows + (("Esc", "关闭"),)
    if mode == ScreenMode.SONGS:
        if not songs:
            return None
        if songs.selected() in songs.switches:
            rows = [("空格", "切换模式"), (("A", "D"), "切换按钮")]
            if songs.rows:
                rows.append((("W", "S"), "切换行"))
        else:
            rows = [("空格", "开始"), (("W", "S"), "切换行")]
            previous, following = songs.pager
            if previous.enabled and following.enabled:
                rows.append((("Q", "E"), "翻页"))
            elif previous.enabled:
                rows.append(("Q", "上一页"))
            elif following.enabled:
                rows.append(("E", "下一页"))
        rows.extend((("Z", "自动模式"), ("X", "不死模式")))
        return tuple(rows) + (BACK,)
    if mode == ScreenMode.CALIBRATION:
        phase = frame.calibration[0]
        if phase == CalibrationPhase.READY:
            return (("空格", "开始校准"), (("A", "D"), "±1 ms"),
                    (("Q", "E"), "±10 ms"), BACK)
        if frame.page_input_ready:
            if phase == CalibrationPhase.COMPLETE:
                return (("空格", "返回地图"), BACK)
            if phase == CalibrationPhase.OVERLOAD:
                return (("空格", "重试"), BACK)
        return (BACK,)
    if mode in (ScreenMode.READY, ScreenMode.PLAY):
        return (("Esc", "暂停"),)
    if mode == ScreenMode.SELECT:
        return (("Esc", "菜单"),)
    if mode == ScreenMode.IDLE:
        return (("空格", "进入游戏"), ("Esc", "退出"))
    if mode == ScreenMode.FAIL and frame.page_input_ready:
        return (("空格", "重试"), BACK)
    if mode == ScreenMode.CLEAR:
        return (("空格", "继续"),)
    return (BACK,)


class KeyHints(client_api.GetScreenNodeCls()):
    """
    复用六行提示控件，仅在提示变化时更新文字与可见性。
    """
    def __init__(self, namespace, name, params):
        super(KeyHints, self).__init__(namespace, name, params)
        self.rows = ()
        self.controls = []

    def Create(self):
        for index in range(6):
            path = CONTENT + "/row%d" % index
            caps = []
            for name in ("cap", "second_cap"):
                cap = self.GetBaseUIControl(path + "/" + name)
                caps.append((cap, cap.GetChildByPath("/key").asLabel()))
            self.controls.append((
                self.GetBaseUIControl(path), caps,
                self.GetBaseUIControl(path + "/action").asLabel(),
            ))
        self._draw()

    def set_rows(self, rows):
        if rows != self.rows:
            self.rows = rows
            self._draw()

    def _draw(self):
        max_caps_width = 0.0
        visible_rows = []
        for index, (row, caps, action) in enumerate(self.controls):
            visible = index < len(self.rows)
            row.SetVisible(visible)
            if not visible:
                continue
            keys, action_text = self.rows[-1 - index]
            if isinstance(keys, basestring):
                keys = (keys,)
            action.SetText(action_text, True)
            caps_x = action.GetSize()[0] + 3
            caps_width = 0
            for slot, (cap, key) in enumerate(caps):
                cap.SetVisible(slot < len(keys))
                if slot < len(keys):
                    if slot:
                        caps_width += 8  # 两个键帽间留出斜杠的位置。
                    key.SetText(keys[slot], True)
                    cap_width = key.GetSize()[0] + 4
                    cap.SetFullSize('x', {'absoluteValue': cap_width})
                    cap.SetFullPosition('x', {'absoluteValue': caps_x + caps_width})
                    caps_width += cap_width
            max_caps_width = max(max_caps_width, caps_width)
            visible_rows.append((row, caps_x))
        # 从右侧预留相同的键帽列宽，对齐文字右缘和首个键帽左缘。
        for row, caps_x in visible_rows:
            row.SetFullSize('x', {'absoluteValue': caps_x + max_caps_width})
