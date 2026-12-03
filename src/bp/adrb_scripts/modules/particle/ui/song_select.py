# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-01
#  ⠀
# =================================================


"""
按设计稿绘制选曲页，并将封面、列表、翻页和开关接到街机操作。
"""


from math import cos

from ....common.worlds import WORLD_CHARTS
from ...arcade.config import SONG_PAGE_SIZE
from .atlas import SOLID
from .pause import ICONS, shake_offset
from .song_select_art import (
    AUTO_NOTE, BEST_LABEL, CLEARED, COVER_FRAME, DIM, EMPTY, EMPTY_COVER, EMPTY_DETAILS, EMPTY_HINT, EMPTY_LABEL,
    FEATURE, INK, LAST_PLAYED, MINI_FRAME, MODE_ACTIVE, MODE_BUTTON, MODE_TOASTS, MUTED, NEW, PAGER, PAGER_ARROWS,
    PAGER_LABELS, ROW, ROW_AUTO, ROW_CLEARED, ROW_NEW, SKY, SKY_PULSE, TOASTS, WHITE, WORLD_TITLES,
    CardPose, SongButton, cover, digits, glyph_advance, image, song_details,
)
from .timeline import Transition, press_scale, smooth, unit


LOAD_ERROR, NO_SONGS, FIRST_PAGE, LAST_PAGE = range(4)
PAGE_EXIT = 0.24
SONG_EXIT = 0.46
ROW_LEFT, ROW_RIGHT = 296, 732
ROW_HEIGHT = 76.5
ROW_GAP = 10
BUTTON_HEIGHT = 40
MODE_BUTTON_WIDTH = 52
MODE_BUTTON_GAP = 12


def _format_accuracy(value):
    """
    精准度为 100% 时省略小数，其余值保留两位小数。
    """
    if value == 100.0:
        return "100"
    return "{0:.2f}".format(value)


class SongSelect(object):
    """
    保存一块屏幕的选曲预览、控件动画和本机成绩。
    """
    def __init__(self, state, now, progress, last_chart, song_mode=""):
        self.world = state['world']
        charts = WORLD_CHARTS[self.world]
        chart_ids = tuple(path.rsplit(".", 1)[-1] for _, path in charts)
        self.covers = tuple(cover(chart_id) for chart_id in chart_ids)
        self.details = tuple(song_details(name, path) for name, path in charts)
        self.records = tuple(progress.get(chart_id, {}) for chart_id in chart_ids)
        self.count = len(charts)
        self.pages = (self.count + SONG_PAGE_SIZE - 1) // SONG_PAGE_SIZE
        self.last_played = chart_ids.index(last_chart) if last_chart in chart_ids else -1
        self.feature = max(self.last_played, 0) if charts else -1
        self.target = self.feature
        self.swapped_at = now - 1.0
        self.opened_at = now
        self.rows_at = now + 0.12
        self.flipping_at = None
        self.launching_at = None
        self.pending = ()
        self.focus = {}
        self.auto = Transition(0.16)
        self.song_mode = song_mode
        self.pressed = (None, 0.0)
        self.rejected = (None, 0.0)
        self.error = state['song_error']
        self.toast = ((TOASTS[LOAD_ERROR],), now + 0.7, 2.6) if self.error else ((), now, 1.6)
        self.feature_button = SongButton("feature", (36, 96, 240, 386), FEATURE, "song", enabled=bool(charts))
        self.switch_index = 0
        no_fail_x = ROW_RIGHT - MODE_BUTTON_WIDTH
        auto_x = no_fail_x - MODE_BUTTON_WIDTH - MODE_BUTTON_GAP
        self.switches = (
            SongButton(
                "auto", (auto_x, 38, MODE_BUTTON_WIDTH, BUTTON_HEIGHT), MODE_BUTTON, "auto_play", frame_cap=24,
            ),
            SongButton(
                "no_fail", (no_fail_x, 38, MODE_BUTTON_WIDTH, BUTTON_HEIGHT), MODE_BUTTON, "no_fail", frame_cap=24,
            ),
        )
        self._layout(state['song_page'])

    @property
    def busy(self):
        """
        等待一次翻页或进曲动画完成。
        """
        return self.flipping_at is not None or self.launching_at is not None

    def _layout(self, page):
        """
        使用同一组卡片矩形绘制与命中，保留两端的置灰翻页键。
        """
        self.index = 0
        self.page = page
        first = page * SONG_PAGE_SIZE
        self.rows = tuple(
            SongButton(("row", slot), (ROW_LEFT, 96 + slot * (ROW_HEIGHT + ROW_GAP), ROW_RIGHT - ROW_LEFT, ROW_HEIGHT),
                       ROW[slot % 2], "song", index)
            for slot, index in enumerate(range(first, min(first + SONG_PAGE_SIZE, self.count)))
        )
        self.pager = (
            SongButton("previous", (370, 442, 92, BUTTON_HEIGHT), PAGER, "song_page", page - 1, page > 0),
            SongButton("next", (566, 442, 92, BUTTON_HEIGHT), PAGER, "song_page", page + 1, page + 1 < self.pages),
        )
        self.buttons = (self.feature_button,) + self.rows + self.pager + self.switches

    def sync(self, state, now):
        """
        页码跟随服务端，加载失败后恢复控件并显示提示。
        """
        if state['song_page'] != self.page:
            self._layout(state['song_page'])
            self.rows_at = now
            self.flipping_at = None
            self.focus.clear()
        failed_launch = self.launching_at is not None and not self.pending
        if state['song_error'] and (not self.error or failed_launch):
            self.launching_at = None
            self.toast = ((TOASTS[LOAD_ERROR],), now, 2.6)
        self.error = state['song_error']

    def selected(self, row_step=0, switch_step=0):
        """
        上下循环选中曲目或模式按钮行，到模式按钮行后才处理左右切换。
        """
        self.index = (self.index + row_step) % (len(self.rows) + 1)
        if self.index == len(self.rows):
            self.switch_index = (self.switch_index + switch_step) % len(self.switches)
            return self.switches[self.switch_index]
        return self.rows[self.index]

    def press(self, point, now):
        """
        消费一次点按，翻页和开局在各自的退场完成后交给街机。
        """
        for button in self.buttons:
            if not button.hit(point):
                continue
            if not button.enabled:
                notice = {"feature": NO_SONGS, "previous": FIRST_PAGE, "next": LAST_PAGE}
                self.rejected = (button.key, now)
                self.toast = ((TOASTS[notice[button.key]],), now, 1.6)
                return True, ()
            self.pressed = (button.key, now)
            if button.action == "song":
                index = self._feature_pose(now)[0] if button is self.feature_button else button.value
                self._preview(index, now)
                self.launching_at = now
                self.pending = (button.action, index, now + SONG_EXIT)
            elif button.action == "song_page":
                self.flipping_at = now
                self.pending = (button.action, button.value, now + PAGE_EXIT)
            else:
                return True, (button.action, button.value)
            return True, ()
        return False, ()

    def advance(self, now):
        """
        同一次动画只发出一次操作。
        """
        if not self.pending or now < self.pending[2]:
            return ()
        action, value, _ = self.pending
        self.pending = ()
        return action, value

    def _preview(self, index, now):
        """
        选中新列表行时开始切换封面。
        """
        if index != self.target:
            self._feature_pose(now)
            self.target = index
            self.swapped_at = now

    def _feature_pose(self, now):
        """
        先移出旧封面，再让新封面与文字从右侧滑入。
        """
        age = now - self.swapped_at
        if self.feature != self.target and age < 0.09:
            progress = unit(age / 0.09) ** 2
            return self.feature, -14.0 * progress, 1.0 - progress
        self.feature = self.target
        remaining = (1.0 - unit((age - 0.09) / 0.14)) ** 3
        return self.feature, 14.0 * remaining, 1.0 - remaining

    def _card(self, canvas, button, point, now, alpha, offset=0.0, scale=1.0):
        """
        为同一张卡叠加悬停、回弹、闪色和拒绝反馈。
        """
        if button.key not in self.focus:
            self.focus[button.key] = Transition(0.12)
        focus = self.focus[button.key]
        focus.set(float(button.enabled and button.hit(point)), now)
        flash = 0.0
        if self.pressed[0] == button.key:
            at = self.pressed[1]
            scale *= press_scale(now, at)
            flash = min(smooth((now - at) / 0.06), 1.0 - smooth((now - at - 0.06) / 0.14))
        if self.rejected[0] == button.key:
            offset += shake_offset(now - self.rejected[1])
        return CardPose(canvas, button, alpha, offset, scale, focus.value(now), flash)

    def _draw_feature(self, canvas, point, now, auto, alpha, scale):
        """
        绘制可开局的封面、上下场动效以及真实通关信息。
        """
        entrance = 1.0 - (1.0 - unit((now - self.opened_at - 0.05) / 0.32)) ** 3
        card = self._card(canvas, self.feature_button, point, now, alpha * entrance, -24.0 * (1 - entrance), scale)
        index, shift, opacity = self._feature_pose(now)
        rect = (16 + shift, 14, 208, 208)
        card.image("cover_frame", COVER_FRAME, (13, 11, 214, 214), depth=7)
        if index < 0:
            card.image("cover", SOLID, rect, opacity, tint=EMPTY_COVER)
            for line, (text, y, tint) in enumerate(zip(EMPTY_DETAILS, (237, 265), (INK, MUTED))):
                card.image(("empty_details", line), text, (78, y, 84, text.height * 0.5), depth=6, tint=tint)
        else:
            card.image("cover", self.covers[index], rect, opacity)
            if index == self.last_played:
                card.badge("last_played", LAST_PLAYED, (16 + shift, 14, 68, 22), opacity, 8)
            for line, (text, y, tint) in enumerate(zip(self.details[index][1], (237, 265, 287), (INK, MUTED, DIM))):
                card.image(("details", line), text, (10 + shift, y, 220, text.height * 0.5), opacity, depth=6, tint=tint)
            self._draw_best(card, self.records[index], shift, opacity)
        card.badge("automatic", AUTO_NOTE, (14, 344 + 6 * auto, 212, 26), auto, 6)

    def _draw_best(self, card, record, shift, alpha):
        """
        将通关徽标和最佳准度作为一组居中，旧成绩显示缺少准度。
        """
        top = 318
        if not record.get('cleared'):
            card.badge("badge", NEW, (99 + shift, top, 42, 24), alpha, 6)
            return
        text = _format_accuracy(record['x_accuracy'] / 100.0) + "%" if 'x_accuracy' in record else u"—"
        width = 73.0 + sum(glyph_advance(glyph) for glyph in text)
        left = 120.0 - (60.0 + width) * 0.5 + shift
        card.badge("badge", CLEARED, (left, top, 56, 24), alpha, 6)
        left += 60.0
        for edge, rect in enumerate(((left, top, width, 1), (left, top + 23, width, 1),
                                     (left, top + 1, 1, 22), (left + width - 1, top + 1, 1, 22))):
            card.image(("best_edge", edge), SOLID, rect, alpha, depth=6, tint=MUTED)
        card.image("best_label", BEST_LABEL, (left, top, 64, 24), alpha, depth=6, tint=MUTED)

        def place(key, region, rect, tint):
            card.image(key, region, rect, alpha, depth=6, tint=tint)

        digits(place, "best_number", text, left + 67, top + 1, MUTED)

    def _draw_rows(self, canvas, point, now, auto, alpha):
        """
        把每行的封面、曲名、序号与徽标放在同一张移动卡片上。
        """
        if not self.rows:
            fade = smooth((now - self.opened_at - 0.15) / 0.26)
            image(canvas, "songs_empty", EMPTY, (422, 201, 184, 101), alpha * fade)
            image(canvas, "songs_empty_label", EMPTY_LABEL, (410, 258, 208, 28), alpha * fade, tint=MUTED)
            image(canvas, "songs_empty_hint", EMPTY_HINT, (410, 287, 208, 22), alpha * fade, tint=DIM)
        for slot, button in enumerate(self.rows):
            index = button.value
            if self.flipping_at is None:
                progress = unit((now - self.rows_at - slot * 0.06) / 0.26)
                amount = 1.0 - (1.0 - progress) ** 3
                shift = 24.0 * (1.0 - amount)
            else:
                progress = smooth((now - self.flipping_at - slot * 0.03) / 0.16)
                amount = 1.0 - progress
                shift = -24.0 * progress
            card = self._card(canvas, button, point, now, alpha * amount, shift)
            mini = 56.0 * (1.0 + 0.08 * self.focus[button.key].value(now))
            center_y = button.rect[3] * 0.5
            mini_left, mini_top = 36.0 - mini * 0.5, center_y - mini * 0.5
            card.image("mini_frame", SOLID, (mini_left - 2, mini_top - 2, mini + 4, mini + 4), depth=5, tint=MINI_FRAME)
            card.image("mini", self.covers[index], (mini_left, mini_top, mini, mini), depth=6)
            for line, (text, y, tint) in enumerate(zip(self.details[index][0], (center_y - 23, center_y + 3), (INK, MUTED))):
                card.image(("words", line), text, (74, y, 258, text.height * 0.5), depth=6, tint=tint)
            number = "{0:02d}".format(index + 1)
            width = sum(glyph_advance(glyph) for glyph in number)
            digits(card.image, "index", number, 424 - width, center_y + 3, MUTED)
            status = ROW_CLEARED if self.records[index].get('cleared') else ROW_NEW
            width = status.label.width * 0.5
            card.badge("status", status, (424 - width, center_y - 23, width, 22), 1.0 - auto, 6)
            card.badge("auto", ROW_AUTO, (380, center_y - 27 + 4 * auto, 44, 22), auto, 7)

    def _draw_footer(self, canvas, point, now, alpha):
        """
        绘制页码和翻页按钮。
        """
        age = now - self.opened_at
        footer = alpha * smooth((age - 0.35) / 0.26)
        for button, arrow, label, shift in zip(self.pager, PAGER_ARROWS, PAGER_LABELS, (7.5, -7.5)):
            card = self._card(canvas, button, point, now, footer)
            opacity = 1.0 if button.enabled else 0.38
            card.image("arrow", arrow, (-shift, 0, 92, 40), opacity)
            card.image("label", label, (shift, 0, 92, 40), opacity, tint=INK)
        text = "{0}/{1}".format(self.page + 1, self.pages) if self.pages else "0 / 0"
        width = sum(glyph_advance(glyph) for glyph in text)

        def place(key, region, rect, tint):
            image(canvas, key, region, rect, footer, tint=tint)

        digits(place, "song_page", text, 514.0 - width * 0.5, 451, WHITE)

    def _draw_switches(self, canvas, point, now, alpha):
        """
        在标题右侧绘制模式图标，给启用的模式加亮底板。
        """
        icons = (ICONS['start_auto'][0], ICONS['start_no_fail'][0])
        for button, icon in zip(self.switches, icons):
            card = self._card(canvas, button, point, now, alpha)
            enabled = button.action == self.song_mode
            card.frame("active", MODE_ACTIVE, float(enabled), depth=2.5)
            size = 25
            _, _, width, height = button.rect
            rect = ((width - size) * 0.5, (height - size) * 0.5, size, size)
            card.image("icon", icon, rect, 1.0 if enabled else 0.62, depth=6)

    def draw(self, canvas, point, now, song_mode):
        """
        只在屏幕内侧合成星空与选曲控件，退场期间保持背景。
        """
        if not self.busy:
            for button in self.rows:
                if button.hit(point):
                    self._preview(button.value, now)
                    break
        else:
            point = None
        if song_mode != self.song_mode:
            notices = ()
            if self.song_mode:
                notices += (MODE_TOASTS[self.song_mode][0],)
            if song_mode:
                notices += (MODE_TOASTS[song_mode][1],)
            self.toast = (notices, now, 1.6)
            self.song_mode = song_mode
        self.auto.set(float(song_mode == "auto_play"), now)
        auto = self.auto.value(now)
        image(canvas, "songs_sky", SKY, (20, 20, 728, 472), depth=0)
        image(canvas, "songs_stars", SKY_PULSE, (20, 20, 728, 472), (1.0 - cos(now * 1.8)) / 2.0, depth=1)
        fade = cover_fade = 1.0
        if self.launching_at is not None:
            age = now - self.launching_at - 0.16
            fade = 1.0 - unit(age / 0.22)
            cover_fade = 1.0 - smooth(age / 0.30)
        title = 1.0 - (1.0 - unit((now - self.opened_at) / 0.30)) ** 3
        image(canvas, "songs_title", WORLD_TITLES[self.world],
              (36, 34 - 12.0 * (1 - title), 512, 44), fade * title, depth=6, tint=INK)
        self._draw_feature(canvas, point, now, auto, cover_fade, 1.0 + 0.06 * (1.0 - cover_fade))
        self._draw_rows(canvas, point, now, auto, fade)
        self._draw_switches(canvas, point, now, fade * title)
        self._draw_footer(canvas, point, now, fade)
        notices, started, duration = self.toast
        if notices:
            age = now - started
            opacity = min(smooth(age / 0.18), 1.0 - smooth((age - duration) / 0.18))
            for index, notice in enumerate(reversed(notices)):
                rect = (252, 404 - 32 * index + 8.0 * (1 - opacity), 264, 29)
                image(canvas, ("song_toast", index), notice.region, rect, opacity * fade, depth=9)
                image(canvas, ("song_toast_text", index), notice.label, rect, opacity * fade, depth=10, tint=notice.tint)
