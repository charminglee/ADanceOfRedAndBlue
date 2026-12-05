# -*- coding: utf-8 -*-
# =================================================
#  ⠀
#   Author: Nuoyan <https://github.com/charminglee>
#   Email : 1279735247@qq.com
#   Date  : 2026-12-05
#  ⠀
# =================================================


"""
按设计稿绘制选曲页，管理图集、文案、徽标及封面、列表、翻页和开关的街机交互。
"""


from functools import partial
import mod.client.extraClientApi as client_api

from .....common.worlds import SONG_COVER_EFFECT_PREFIX, WORLD_CHARTS, WORLDS
from ....arcade.config import SONG_PAGE_SIZE
from .. import animations
from ..atlas import Atlas, Region, SOLID
from ..widgets.badge import Badge
from ..widgets.card_button import CardButton
from ..widgets.glow_frame import GLOW_FRAME_PHASE_STEP, GOLD_FRAME, PRISM_FRAME, draw_glow_frame
from ..widgets.image import draw_clipped_image
from ..widgets.label import Label, label
from ..widgets.number import draw_number_row, number_row_advance
from ..widgets.theme import BODY_SIZE, SUBTITLE_SIZE, TITLE_SIZE, WHITE
from .pause import ICONS


LOAD_ERROR, NO_SONGS, FIRST_PAGE, LAST_PAGE = range(4)


ROW_LEFT = 296
ROW_RIGHT = 732
ROW_HEIGHT = 76.5
ROW_GAP = 10
BUTTON_HEIGHT = 40
MODE_BUTTON_WIDTH = 52
MODE_BUTTON_GAP = 12
MODE_ICON_SIZE = 25
NO_FAIL_RECT = (ROW_RIGHT - MODE_BUTTON_WIDTH, 38, MODE_BUTTON_WIDTH, BUTTON_HEIGHT)
MODE_ICON_RECT = (
    (MODE_BUTTON_WIDTH - MODE_ICON_SIZE) * 0.5,
    (BUTTON_HEIGHT - MODE_ICON_SIZE) * 0.5,
    MODE_ICON_SIZE,
    MODE_ICON_SIZE,
)


INK = (242 / 255.0, 242 / 255.0, 235 / 255.0)
MUTED = (158 / 255.0, 176 / 255.0, 191 / 255.0)
DIM = (94 / 255.0, 107 / 255.0, 125 / 255.0)
NEW_INK = (1.0, 0.44, 0.49)
CLEARED_INK = (0.40, 0.86, 0.69)
MINI_FRAME = (38 / 255.0, 46 / 255.0, 64 / 255.0)
EMPTY_COVER = (11 / 255.0, 14 / 255.0, 22 / 255.0)


ART = Atlas("nuoyan:adrb_ui_song_select", 2048, 1024)
SKY = Region(ART, 0, 0, 728, 472)
SKY_PULSE = Region(ART, 0, 480, 728, 472)
FEATURE = tuple(Region(ART, 736 + variant * 268, 0, 264, 410) for variant in range(3))
ROW = tuple(
    tuple(Region(ART, 736 + color * 464, 416 + variant * 100, 460, 96) for variant in range(3))
    for color in range(2)
)
PAGER = tuple(Region(ART, 736 + variant * 120, 716, 116, 64) for variant in range(4))
# 模式按钮使用整块卡面，避免按压缩放时出现切片接缝。
MODE_BUTTON = tuple(Region(ART, 1720 + variant * 80, 716, 76, 64) for variant in range(3))
MODE_ACTIVE = Region(ART, 1960, 716, 76, 64)
PAGER_ARROWS = (Region(ART, 1544, 0, 184, 80), Region(ART, 1732, 0, 184, 80))
PAGER_LABELS = tuple(label(key, 92, 40, BODY_SIZE) for key in ("previous_page", "next_page"))
MENU_ICON = Region(ART, 1888, 144, 64, 64)
ROW_NEW = Badge(Region(ART, 1692, 92, 60, 32), label("new_song", 36, 22, BODY_SIZE), NEW_INK)
ROW_CLEARED = Badge(Region(ART, 1756, 92, 76, 32), label("cleared_song", 52, 22, BODY_SIZE), CLEARED_INK)
LAST_PLAYED = Badge(Region(ART, 1784, 268, 88, 32), label("last_played", 68, 22, BODY_SIZE), MUTED)
EMPTY = Region(ART, 1664, 324, 368, 202)
EMPTY_LABEL = label("empty_songs", 208, 28, SUBTITLE_SIZE)
EMPTY_HINT = label("empty_songs_hint", 208, 22, BODY_SIZE)
EMPTY_DETAILS = (Label(u"—", 84, 28, SUBTITLE_SIZE), label("empty_song", 84, 24, BODY_SIZE))
BEST_LABELS = tuple(label(key, 64, 24, BODY_SIZE) for key in ("best_accuracy", "max_combo"))
TOASTS = tuple(
    Badge(Region(ART, 1372, 788 + index * 59, 448, 58), label(key, 264, 29, BODY_SIZE), NEW_INK)
    for index, key in enumerate(("song_error", "empty_songs", "first_page", "last_page"))
)
MODE_TOASTS = {
    'auto_play': tuple(
        Badge(TOASTS[-1].region, label(key, 264, 29, BODY_SIZE), NEW_INK) for key in ("auto_off", "auto_on")
    ),
    'no_fail': tuple(
        Badge(TOASTS[-1].region, label(key, 264, 29, BODY_SIZE), NEW_INK) for key in ("no_fail_off", "no_fail_on")
    ),
}
COVER_FRAME = Region(ART, 1832, 788, 214, 214)
WORLD_TITLES = {world['id']: Label(world['name'], 512, 44, TITLE_SIZE, align=0.0, shadow=True) for world in WORLDS}


def _song_details(name, path):
    """
    直接从谱面配置读取作者、BPM 与物量，并排版列表与封面下方的详情文字。
    """
    settings = client_api.ImportModule(path).CHART['settings']
    artist = settings['artist'] if 'artist' in settings else ""
    bpm = "BPM {0:.6g}".format(settings['bpm'])
    row = (Label(name, 258, 28, SUBTITLE_SIZE, align=0.0), Label(artist, 258, 22, BODY_SIZE, align=0.0))
    feature = (Label(name, 220, 28, SUBTITLE_SIZE), Label(artist, 220, 22, BODY_SIZE), Label(bpm, 220, 22, BODY_SIZE))
    return row, feature, settings['note_count']


def _cover(chart_id):
    """
    用谱面 ID 定位独立封面粒子，大封面和缩略图采样整张贴图。
    """
    atlas = Atlas(SONG_COVER_EFFECT_PREFIX + chart_id, 208, 208)
    return Region(atlas, 0, 0, atlas.width, atlas.height)


def _format_accuracy(value):
    """
    精准度为 100% 时省略小数，其余值保留两位小数。
    """
    if value == 100.0:
        return "100"
    return "{0:.2f}".format(value)


def _achievements(record, note_count):
    """
    返回单曲本地记录是否达成满准度与满连击。
    """
    full_accuracy = 'x_accuracy' in record and record['x_accuracy'] >= 10000
    full_combo = 'max_combo' in record and note_count > 0 and record['max_combo'] >= note_count
    return full_accuracy, full_combo


class SongSelect(object):
    """
    保存一块屏幕的选曲预览、控件动画和本机成绩。
    """
    def __init__(self, state, now, progress, last_chart, song_mode=""):
        self.world = state['world']
        charts = WORLD_CHARTS[self.world]
        chart_ids = tuple(path.rsplit(".", 1)[-1] for _, path in charts)
        self.covers = tuple(_cover(chart_id) for chart_id in chart_ids)
        metadata = tuple(_song_details(name, path) for name, path in charts)
        self.details = tuple((row, feature) for row, feature, _ in metadata)
        self.note_counts = tuple(note_count for _, _, note_count in metadata)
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
        self.song_mode = song_mode
        self.pressed = (None, 0.0)
        self.rejected = (None, 0.0)
        self.error = state['song_error']
        self.toast = ((TOASTS[LOAD_ERROR],), now + 0.7, 2.6) if self.error else ((), now, 1.6)
        self.feature_button = CardButton("feature", (36, 96, 240, 386), FEATURE, "song", enabled=bool(charts))
        no_fail_x, top, width, height = NO_FAIL_RECT
        auto_x = no_fail_x - width - MODE_BUTTON_GAP
        self.switches = (
            CardButton("auto", (auto_x, top, width, height), MODE_BUTTON, "auto_play"),
            CardButton("no_fail", NO_FAIL_RECT, MODE_BUTTON, "no_fail"),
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
            CardButton(("row", slot), (ROW_LEFT, 96 + slot * (ROW_HEIGHT + ROW_GAP), ROW_RIGHT - ROW_LEFT, ROW_HEIGHT),
                       ROW[slot % 2], "song", index)
            for slot, index in enumerate(range(first, min(first + SONG_PAGE_SIZE, self.count)))
        )
        self.pager = (
            CardButton("previous", (370, 442, 92, BUTTON_HEIGHT), PAGER, "song_page", page - 1, page > 0),
            CardButton("next", (566, 442, 92, BUTTON_HEIGHT), PAGER, "song_page", page + 1, page + 1 < self.pages),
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

    def selected(self, step=0):
        """
        选中当前页的曲目，空列表保留自动模式开关。
        """
        if not self.rows:
            return self.switches[0]
        self.index = (self.index + step) % len(self.rows)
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
                self.pending = (button.action, index, now + animations.SONG_EXIT)
            elif button.action == "song_page":
                self.flipping_at = now
                self.pending = (button.action, button.value, now + animations.PAGE_EXIT)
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
        leaving = self.feature != self.target and age < animations.FEATURE_EXIT
        if not leaving:
            self.feature = self.target
        shift, alpha = animations.feature_swap(age, leaving)
        return self.feature, shift, alpha

    def _card(self, canvas, button, point, now, alpha, offset=0.0, scale=1.0):
        """
        为同一张卡叠加悬停、回弹、闪色和拒绝反馈。
        """
        if self.rejected[0] == button.key:
            offset += animations.REJECTION_SHAKE(now - self.rejected[1])
        return button.pose(canvas, point, now, alpha, self.focus, self.pressed, offset, scale)

    def _draw_feature(self, canvas, point, now, alpha, scale):
        """
        绘制可开局的封面、上下场动效和本机最佳成绩。
        """
        entrance, offset = animations.COVER_ENTRANCE(now - self.opened_at)
        card = self._card(canvas, self.feature_button, point, now, alpha * entrance, offset, scale)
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
            for line, (text, y, tint) in enumerate(zip(self.details[index][1], (231, 257, 277), (INK, MUTED, DIM))):
                card.image(("details", line), text, (10 + shift, y, 220, text.height * 0.5), opacity, depth=6, tint=tint)
            self._draw_best(card, self.records[index], self.note_counts[index], shift, opacity, now)

    def _draw_best(self, card, record, note_count, shift, alpha, now):
        """
        在封面下方逐行居中绘制最佳准度和最高连击，满成绩标签展示流光边框。
        """
        accuracy = _format_accuracy(record['x_accuracy'] / 100.0) + "%" if 'x_accuracy' in record else u"—"
        combo = str(record['max_combo']) if 'max_combo' in record else u"—"
        full_accuracy, full_combo = _achievements(record, note_count)
        rows = (
            (BEST_LABELS[0], accuracy, PRISM_FRAME if full_accuracy else None),
            (BEST_LABELS[1], combo, GOLD_FRAME if full_combo else None),
        )

        def place(key, region, rect, tint, opacity=1.0, depth=6.0):
            card.image(key, region, rect, alpha * opacity, depth=depth, tint=tint)

        for index, (caption, text, style) in enumerate(rows):
            top = 310 + index * 36
            width = 73.0 + sum(number_row_advance(glyph) for glyph in text)
            left = 120.0 - width * 0.5 + shift
            if style:
                draw_glow_frame(
                    place, ("best_glow", index), (left, top, width, 24), now, style,
                    index * GLOW_FRAME_PHASE_STEP,
                )
                label_tint, value_tint = style.label_tint, style.value_tint
            else:
                edges = (
                    (left, top, width, 1),
                    (left, top + 23, width, 1),
                    (left, top + 1, 1, 22),
                    (left + width - 1, top + 1, 1, 22),
                )
                for edge, rect in enumerate(edges):
                    place(("best_edge", index, edge), SOLID, rect, MUTED)
                label_tint = value_tint = MUTED
            place(("best_label", index), caption, (left, top, 64, 24), label_tint)
            draw_number_row(place, ("best_number", index), text, left + 67, top + 1, value_tint)

    def _draw_rows(self, canvas, point, now, alpha):
        """
        把每行的封面、曲名、序号与徽标放在同一张移动卡片上。
        """
        if not self.rows:
            fade = animations.EMPTY_LIST_FADE(now - self.opened_at)
            draw_clipped_image(canvas, "songs_empty", EMPTY, (422, 201, 184, 101), alpha * fade)
            draw_clipped_image(canvas, "songs_empty_label", EMPTY_LABEL, (410, 258, 208, 28), alpha * fade, tint=MUTED)
            draw_clipped_image(canvas, "songs_empty_hint", EMPTY_HINT, (410, 287, 208, 22), alpha * fade, tint=DIM)
        for slot, button in enumerate(self.rows):
            index = button.value
            amount, shift = animations.staggered_row_pose(now, self.rows_at, self.flipping_at, slot)
            card = self._card(canvas, button, point, now, alpha * amount, shift)
            mini = 56.0 * card.icon_scale
            center_y = button.rect[3] * 0.5
            mini_left, mini_top = 36.0 - mini * 0.5, center_y - mini * 0.5
            card.image("mini_frame", SOLID, (mini_left - 2, mini_top - 2, mini + 4, mini + 4), depth=5, tint=MINI_FRAME)
            card.image("mini", self.covers[index], (mini_left, mini_top, mini, mini), depth=6)
            for line, (text, y, tint) in enumerate(zip(self.details[index][0], (center_y - 23, center_y + 3), (INK, MUTED))):
                card.image(("words", line), text, (74, y, 258, text.height * 0.5), depth=6, tint=tint)
            number = "{0:02d}".format(index + 1)
            width = sum(number_row_advance(glyph) for glyph in number)
            draw_number_row(card.image, "index", number, 424 - width, center_y + 3, MUTED)
            record = self.records[index]
            cleared = 'cleared' in record and record['cleared']
            status = ROW_CLEARED if cleared else ROW_NEW
            width = status.label.width * 0.5
            badge_rect = (424 - width, center_y - 23, width, 22)
            full_accuracy, full_combo = _achievements(record, self.note_counts[index]) if cleared else (False, False)
            style = PRISM_FRAME if full_accuracy else (GOLD_FRAME if full_combo else None)
            if style:
                def place(key, region, rect, tint, opacity=1.0, depth=6.0):
                    card.image(key, region, rect, opacity, depth=depth, tint=tint)

                draw_glow_frame(
                    place, "status_glow", badge_rect, now, style,
                    (slot + 2) * GLOW_FRAME_PHASE_STEP,
                )
                place("status_text", status.label, badge_rect, style.value_tint)
            else:
                card.badge("status", status, badge_rect, 1.0, 6)

    def _draw_footer(self, canvas, point, now, alpha):
        """
        绘制页码和翻页按钮。
        """
        age = now - self.opened_at
        footer = alpha * animations.PAGER_FOOTER(age)
        for button, arrow, label, shift in zip(self.pager, PAGER_ARROWS, PAGER_LABELS, (7.5, -7.5)):
            card = self._card(canvas, button, point, now, footer)
            opacity = 1.0 if button.enabled else 0.38
            card.image("arrow", arrow, (-shift, 0, 92, 40), opacity)
            card.image("label", label, (shift, 0, 92, 40), opacity, tint=INK)
        text = "{0}/{1}".format(self.page + 1, self.pages) if self.pages else "0 / 0"
        width = sum(number_row_advance(glyph) for glyph in text)

        def place(key, region, rect, tint):
            draw_clipped_image(canvas, key, region, rect, footer, tint=tint)

        draw_number_row(place, "song_page", text, 514.0 - width * 0.5, 451, WHITE)

    def _draw_switches(self, canvas, point, now, alpha):
        """
        在标题右侧绘制模式图标，给启用的模式加亮底板。
        """
        icons = (ICONS['start_auto'][0], ICONS['start_no_fail'][0])
        for button, icon in zip(self.switches, icons):
            card = self._card(canvas, button, point, now, alpha)
            enabled = button.action == self.song_mode
            card.frame("active", MODE_ACTIVE, float(enabled), depth=2.5)
            card.image("icon", icon, MODE_ICON_RECT, 1.0 if enabled else 0.62, depth=6)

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
        draw_clipped_image(canvas, "songs_sky", SKY, (20, 20, 728, 472), depth=0)
        draw_clipped_image(
            canvas, "songs_stars", SKY_PULSE, (20, 20, 728, 472), animations.oscillate(now, animations.STARS_SPEED),
            depth=1,
        )
        fade, cover_fade, cover_scale = animations.launch_pose(now, self.launching_at)
        title, title_offset = animations.TITLE_ENTRANCE(now - self.opened_at)
        draw_clipped_image(
            canvas, "songs_title", WORLD_TITLES[self.world], (36, 34 + title_offset, 512, 44),
            fade * title, depth=6, tint=INK,
        )
        self._draw_feature(canvas, point, now, cover_fade, cover_scale)
        self._draw_rows(canvas, point, now, fade)
        self._draw_switches(canvas, point, now, fade * title)
        self._draw_footer(canvas, point, now, fade)
        notices, started, duration = self.toast
        if notices:
            opacity, offset = animations.toast_pose(now - started, duration)
            place = partial(draw_clipped_image, canvas)
            for index, notice in enumerate(reversed(notices)):
                rect = (252, 404 - 32 * index + offset, 264, 29)
                notice.draw(
                    place, ("song_toast", index), rect, opacity * fade, 9,
                    text_key=("song_toast_text", index), text_depth=1,
                )
