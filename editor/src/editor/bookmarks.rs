use gpui::{
    Bounds, Context, CursorStyle, Div, Entity, MouseButton, MouseDownEvent, Pixels, Point, Size,
    Stateful, Subscription, Window, div, prelude::*, px, relative, rgb,
};

use super::{
    Drag, Editor, SLIDER_THUMB, Surface,
    text_field::{TextField, TextFieldEvent},
    view::dynamic_tooltip,
};
use crate::{
    chart::{Chart, timecode},
    project::TimelineBookmark,
    theme::{self, icon, ui},
    timeline::{BOOKMARK_LANE_HEIGHT, RULER_HEIGHT, TimelineView},
};

#[derive(Clone, Copy)]
pub(super) struct BookmarkDrag {
    index: usize,
    origin: Pixels,
    grab_offset: Pixels,
    pub(super) preview_ms: Option<u64>,
}

impl BookmarkDrag {
    fn time_at(
        self,
        x: Pixels,
        bounds: Bounds<Pixels>,
        view: TimelineView,
        duration: f64,
    ) -> Option<u64> {
        if bounds.size.width <= px(0.0)
            || (self.preview_ms.is_none() && (x - self.origin).abs() <= ui(3.0))
        {
            return None;
        }
        let ratio = f64::from((x - self.grab_offset - bounds.origin.x) / bounds.size.width);
        Some(bookmark_time_ms(view.time_at(ratio, duration)))
    }
}

pub(super) struct BookmarkMenu {
    index: usize,
    position: Point<Pixels>,
    rename: Option<BookmarkNameEditor>,
}

struct BookmarkNameEditor {
    field: Entity<TextField>,
    _subscription: Subscription,
}

fn bookmark_time_ms(time: f64) -> u64 {
    (time.max(0.0) * 1000.0).round() as u64
}

impl Editor {
    pub(super) fn initialize_bookmarks(&mut self, chart: &Chart) {
        self.project_meta
            .initialize_bookmarks(chart.sections.iter().map(|(floor, name)| TimelineBookmark {
                time_ms: bookmark_time_ms(chart.tile_location(*floor).1),
                name: name.clone(),
            }));
    }

    fn bookmarks(&self) -> &[TimelineBookmark] {
        self.project_meta
            .timeline_bookmarks
            .as_deref()
            .unwrap_or_default()
    }

    fn bookmark_display_ms(&self, index: usize, time_ms: u64) -> u64 {
        match self.drag {
            Some(Drag::Bookmark(drag)) if drag.index == index => drag.preview_ms.unwrap_or(time_ms),
            _ => time_ms,
        }
    }

    pub(super) fn add_timeline_bookmark(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() || self.drag.is_some() {
            return;
        }
        let duration = self.duration();
        if duration <= 0.0 {
            return;
        }

        let time = self.time.clamp(0.0, duration);
        let time_ms = bookmark_time_ms(time);
        let bookmarks = self
            .project_meta
            .timeline_bookmarks
            .get_or_insert_with(Vec::new);
        if !bookmarks.iter().any(|bookmark| bookmark.time_ms == time_ms) {
            bookmarks.push(TimelineBookmark {
                time_ms,
                name: "书签".into(),
            });
            self.bookmarks_changed();
        }
        self.wave_view
            .ensure_visible((time_ms as f64 / 1000.0).min(duration), duration, 0.5);
        cx.notify();
    }

    fn bookmarks_changed(&mut self) {
        self.project_dirty = true;
        self.sync_dirty();
        self.saved = None;
    }

    pub(super) fn move_timeline_bookmark(
        &mut self,
        mut drag: BookmarkDrag,
        x: Pixels,
        cx: &mut Context<Self>,
    ) {
        let bounds = self.areas[Surface::Waves as usize].get();
        let preview_ms = drag.time_at(x, bounds, self.wave_view, self.duration());
        if let Some(preview_ms) = preview_ms
            && drag.preview_ms != Some(preview_ms)
        {
            drag.preview_ms = Some(preview_ms);
            self.drag = Some(Drag::Bookmark(drag));
            cx.notify();
        }
    }

    pub(super) fn finish_timeline_bookmark(
        &mut self,
        drag: BookmarkDrag,
        x: Pixels,
        cx: &mut Context<Self>,
    ) {
        if self.chart.is_none() || self.job.is_some() {
            return;
        }
        let Some(original_ms) = self
            .bookmarks()
            .get(drag.index)
            .map(|bookmark| bookmark.time_ms)
        else {
            return;
        };
        let duration = self.duration();
        let bounds = self.areas[Surface::Waves as usize].get();
        if let Some(time_ms) = drag
            .time_at(x, bounds, self.wave_view, duration)
            .or(drag.preview_ms)
        {
            if time_ms != original_ms
                && !self
                    .bookmarks()
                    .iter()
                    .any(|bookmark| bookmark.time_ms == time_ms)
                && let Some(bookmarks) = &mut self.project_meta.timeline_bookmarks
            {
                bookmarks[drag.index].time_ms = time_ms;
                self.bookmarks_changed();
            }
        } else {
            self.jump_to_bookmark(drag.index, cx);
        }
    }

    fn jump_to_bookmark(&mut self, index: usize, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() {
            return;
        }
        let Some(bookmark) = self.bookmarks().get(index) else {
            return;
        };
        let time_ms = bookmark.time_ms;
        let time = time_ms as f64 / 1000.0;
        let matching_floor = self.chart.as_ref().and_then(|chart| {
            let floor = chart.floor_at(time + 0.0005);
            (bookmark_time_ms(chart.tile_location(floor).1) == time_ms).then_some(floor)
        });
        self.pause();
        if let Some(floor) = matching_floor {
            self.select_floor(floor, cx);
        } else {
            self.seek(time);
        }
        self.show_wheel = false;
        self.wave_view
            .ensure_visible(self.time, self.duration(), 0.5);
        cx.notify();
    }

    fn open_bookmark_menu(
        &mut self,
        index: usize,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        cx.stop_propagation();
        if self.job.is_some() || self.drag.is_some() || self.has_blocking_overlay() {
            return;
        }
        window.focus(&self.focus);
        self.close_tile_inspector_popups(cx);
        self.close_track_menu(cx);
        self.bookmark_menu = Some(BookmarkMenu {
            index,
            position: event.position,
            rename: None,
        });
        cx.notify();
    }

    fn rename_timeline_bookmark(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(index) = self.bookmark_menu.as_ref().map(|menu| menu.index) else {
            return;
        };
        let Some(bookmark) = self.bookmarks().get(index) else {
            return;
        };
        let name = bookmark.name.clone();
        let field = cx.new(|cx| {
            TextField::new(name, "书签名称", cx)
                .compact(true)
                .emit_events(true)
        });
        let subscription = cx.subscribe_in(&field, window, |editor, _, event, window, cx| {
            editor.finish_bookmark_rename(*event == TextFieldEvent::Submit, window, cx);
        });
        window.focus(field.read(cx).focus_handle());
        self.bookmark_menu.as_mut().unwrap().rename = Some(BookmarkNameEditor {
            field,
            _subscription: subscription,
        });
        cx.notify();
    }

    fn finish_bookmark_rename(&mut self, apply: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.bookmark_menu.take() else {
            return;
        };
        if apply
            && self.job.is_none()
            && let Some(rename) = menu.rename
            && let Some(bookmarks) = &mut self.project_meta.timeline_bookmarks
            && let Some(bookmark) = bookmarks.get_mut(menu.index)
        {
            let input = rename.field.read(cx).text().trim();
            let name = if input.is_empty() { "书签" } else { input };
            if bookmark.name != name {
                bookmark.name = name.to_owned();
                self.bookmarks_changed();
            }
        }
        window.focus(&self.focus);
        cx.notify();
    }

    pub(super) fn is_bookmark_name_focused(&self, window: &Window, cx: &Context<Self>) -> bool {
        self.bookmark_menu
            .as_ref()
            .and_then(|menu| menu.rename.as_ref())
            .is_some_and(|rename| rename.field.read(cx).focus_handle().is_focused(window))
    }

    pub(super) fn close_bookmark_menu(&mut self, cx: &mut Context<Self>) {
        if self.bookmark_menu.take().is_some() {
            cx.notify();
        }
    }

    fn delete_timeline_bookmark(&mut self, cx: &mut Context<Self>) {
        let Some(menu) = self.bookmark_menu.take() else {
            return;
        };
        if self.job.is_none()
            && let Some(bookmarks) = &mut self.project_meta.timeline_bookmarks
            && menu.index < bookmarks.len()
        {
            bookmarks.remove(menu.index);
            self.bookmarks_changed();
        }
        cx.notify();
    }

    pub(super) fn timeline_bookmarks(&self, duration: f64, cx: &mut Context<Self>) -> Vec<Div> {
        let visible = self.wave_view.visible(duration);
        if visible <= 0.0 {
            return Vec::new();
        }

        let start = self
            .wave_view
            .start
            .clamp(0.0, (duration - visible).max(0.0));
        self.bookmarks()
            .iter()
            .enumerate()
            .filter_map(|(index, bookmark)| {
                let time_ms = self.bookmark_display_ms(index, bookmark.time_ms);
                if time_ms > bookmark_time_ms(duration) {
                    return None;
                }
                let time = (time_ms as f64 / 1000.0).min(duration);
                // 四舍五入后的拖动时间在可见窗口边缘可能相差不到半毫秒。
                if time < start - 0.0005 || time > start + visible + 0.0005 {
                    return None;
                }

                let ratio = ((time - start) / visible).clamp(0.0, 1.0) as f32;
                Some(
                    div()
                        .absolute()
                        .inset_0()
                        .child(
                            div()
                                .absolute()
                                .left(relative(ratio))
                                .top(px(RULER_HEIGHT))
                                .bottom_0()
                                .w(px(1.0))
                                .bg(theme::tone(theme::BLUE_TEXT, 0.30)),
                        )
                        .child(self.bookmark_marker(index, bookmark, ratio, Surface::Waves, cx)),
                )
            })
            .collect()
    }

    pub(super) fn progress_bookmarks(&self, cx: &mut Context<Self>) -> Div {
        let duration = self.duration();
        let mut markers = div().absolute().inset_0().mx(px(SLIDER_THUMB / 2.0));
        if duration > 0.0 {
            for (index, bookmark) in self.bookmarks().iter().enumerate() {
                let time_ms = self.bookmark_display_ms(index, bookmark.time_ms);
                if time_ms <= bookmark_time_ms(duration) {
                    let ratio = (time_ms as f64 / 1000.0 / duration).clamp(0.0, 1.0) as f32;
                    markers = markers.child(self.bookmark_marker(
                        index,
                        bookmark,
                        ratio,
                        Surface::Position,
                        cx,
                    ));
                }
            }
        }
        markers
    }

    fn bookmark_marker(
        &self,
        index: usize,
        bookmark: &TimelineBookmark,
        ratio: f32,
        surface: Surface,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let waves = matches!(surface, Surface::Waves);
        let active = matches!(self.drag, Some(Drag::Bookmark(drag)) if drag.index == index);
        let width = if waves {
            px(BOOKMARK_LANE_HEIGHT)
        } else {
            ui(10.0)
        };
        let offset = match (waves, ratio) {
            (true, 0.0) => px(0.0),
            (true, 1.0) => -width,
            _ => -width / 2.0,
        };
        let time = self.bookmark_display_ms(index, bookmark.time_ms) as f64 / 1000.0;
        div()
            .id((
                if waves {
                    "timeline-bookmark"
                } else {
                    "progress-bookmark"
                },
                index,
            ))
            .absolute()
            .left(relative(ratio))
            .ml(offset)
            .top_0()
            .size(width)
            .flex()
            .items_center()
            .justify_center()
            .rounded(ui(3.0))
            .bg(rgb(if active { theme::BLUE } else { theme::CARD }))
            .child(icon(
                "bookmark",
                if waves { 12.0 } else { 8.0 },
                if active {
                    theme::WHITE
                } else {
                    theme::BLUE_TEXT
                },
            ))
            .tooltip(dynamic_tooltip(
                bookmark.name.clone().into(),
                Some(timecode(time).into()),
            ))
            .when(self.job.is_none(), |marker| {
                marker
                    .cursor(if active {
                        CursorStyle::ClosedHand
                    } else if waves {
                        CursorStyle::OpenHand
                    } else {
                        CursorStyle::PointingHand
                    })
                    .hover(|style| style.bg(rgb(theme::BLUE)))
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |editor, event: &MouseDownEvent, window, cx| {
                            cx.stop_propagation();
                            if editor.drag.is_some() {
                                return;
                            }
                            window.focus(&editor.focus);
                            editor.close_tile_inspector_popups(cx);
                            if waves {
                                let bounds = editor.areas[Surface::Waves as usize].get();
                                let anchor = bounds.origin.x + bounds.size.width * ratio;
                                editor.drag = Some(Drag::Bookmark(BookmarkDrag {
                                    index,
                                    origin: event.position.x,
                                    grab_offset: event.position.x - anchor,
                                    preview_ms: None,
                                }));
                                cx.notify();
                            }
                        }),
                    )
                    .when(!waves, |marker| {
                        marker.on_click(
                            cx.listener(move |editor, _, _, cx| editor.jump_to_bookmark(index, cx)),
                        )
                    })
                    .on_mouse_down(
                        MouseButton::Right,
                        cx.listener(move |editor, event, window, cx| {
                            editor.open_bookmark_menu(index, event, window, cx);
                        }),
                    )
            })
    }

    pub(super) fn bookmark_list(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let list = div()
            .id("bookmarks")
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .gap(ui(2.0))
            .overflow_y_scroll();
        if self.bookmarks().is_empty() {
            return list.child(
                div()
                    .px(ui(4.0))
                    .text_color(rgb(theme::MUTED))
                    .child("尚无书签"),
            );
        }

        let mut entries: Vec<_> = self.bookmarks().iter().enumerate().collect();
        entries.sort_by_key(|(index, bookmark)| self.bookmark_display_ms(*index, bookmark.time_ms));
        let at = bookmark_time_ms(self.time);
        let active = entries.iter().rposition(|(index, bookmark)| {
            self.bookmark_display_ms(*index, bookmark.time_ms) <= at
        });
        list.children(
            entries
                .into_iter()
                .enumerate()
                .map(|(item, (index, bookmark))| {
                    let is_active = active == Some(item);
                    let time = self.bookmark_display_ms(index, bookmark.time_ms) as f64 / 1000.0;
                    div()
                        .id(("bookmark-row", index))
                        .tab_index(0)
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .gap(ui(8.0))
                        .h(ui(30.0))
                        .px(ui(10.0))
                        .rounded(px(theme::RADIUS))
                        .when(is_active, |row| {
                            row.bg(theme::tone(theme::BLUE, 0.82))
                                .text_color(rgb(theme::WHITE))
                        })
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .truncate()
                                .child(bookmark.name.clone()),
                        )
                        .child(
                            div()
                                .flex_shrink_0()
                                .font_family(theme::MONO)
                                .text_size(ui(11.0))
                                .text_color(rgb(if is_active {
                                    theme::WHITE
                                } else {
                                    theme::MUTED
                                }))
                                .child(timecode(time)),
                        )
                        .when(self.job.is_none(), |row| {
                            row.cursor_pointer()
                                .hover(move |style| {
                                    style.bg(rgb(if is_active {
                                        theme::BLUE
                                    } else {
                                        theme::HOVER
                                    }))
                                })
                                .active(|style| style.bg(rgb(theme::PRESSED)))
                                .on_click(cx.listener(move |editor, _, _, cx| {
                                    editor.jump_to_bookmark(index, cx)
                                }))
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(move |editor, event, window, cx| {
                                        editor.open_bookmark_menu(index, event, window, cx);
                                    }),
                                )
                        })
                }),
        )
    }

    pub(super) fn bookmark_menu_overlay(
        &self,
        viewport: Size<Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let menu = self.bookmark_menu.as_ref()?;
        if self.has_blocking_overlay() {
            return None;
        }
        let width = ui(if menu.rename.is_some() { 228.0 } else { 142.0 });
        let height = ui(if menu.rename.is_some() { 32.0 } else { 66.0 });
        let margin = ui(8.0);
        let left = menu
            .position
            .x
            .clamp(margin, (viewport.width - width - margin).max(margin));
        let top = menu
            .position
            .y
            .clamp(margin, (viewport.height - height - margin).max(margin));
        let dismiss = || {
            cx.listener(|editor, event: &MouseDownEvent, window, cx| {
                if editor
                    .bookmark_menu
                    .as_ref()
                    .is_some_and(|menu| menu.rename.is_some())
                {
                    editor.finish_bookmark_rename(event.button == MouseButton::Left, window, cx);
                } else {
                    editor.close_bookmark_menu(cx);
                }
                cx.stop_propagation();
            })
        };

        Some(
            div()
                .id("bookmark-menu-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(MouseButton::Left, dismiss())
                .on_mouse_down(MouseButton::Right, dismiss())
                .on_mouse_down(MouseButton::Middle, dismiss())
                .on_scroll_wheel(|_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(
                    div()
                        .id("bookmark-menu")
                        .absolute()
                        .left(left)
                        .top(top)
                        .w(width)
                        .flex()
                        .flex_col()
                        .gap(ui(2.0))
                        .p(ui(4.0))
                        .rounded(px(theme::RADIUS))
                        .border_1()
                        .border_color(rgb(theme::DIVIDER))
                        .bg(rgb(theme::CARD))
                        .shadow_lg()
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
                        .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
                        .when_some(menu.rename.as_ref(), |panel, rename| {
                            panel.child(rename.field.clone())
                        })
                        .when(menu.rename.is_none(), |panel| {
                            panel
                                .child(
                                    div()
                                        .id("rename-bookmark")
                                        .h(ui(28.0))
                                        .flex()
                                        .items_center()
                                        .gap(ui(7.0))
                                        .px(ui(8.0))
                                        .rounded(ui(4.0))
                                        .cursor_pointer()
                                        .hover(|style| style.bg(rgb(theme::HOVER)))
                                        .child(icon("edit", 13.0, theme::BLUE_TEXT))
                                        .child("编辑名称")
                                        .on_click(cx.listener(|editor, _, window, cx| {
                                            editor.rename_timeline_bookmark(window, cx);
                                        })),
                                )
                                .child(
                                    div()
                                        .id("delete-bookmark")
                                        .h(ui(28.0))
                                        .flex()
                                        .items_center()
                                        .gap(ui(7.0))
                                        .px(ui(8.0))
                                        .rounded(ui(4.0))
                                        .cursor_pointer()
                                        .text_color(rgb(theme::ERROR))
                                        .hover(|style| style.bg(theme::tone(theme::ERROR, 0.16)))
                                        .child(icon("trash", 13.0, theme::ERROR))
                                        .child("删除书签")
                                        .on_click(cx.listener(|editor, _, _, cx| {
                                            editor.delete_timeline_bookmark(cx);
                                        })),
                                )
                        }),
                ),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, size};

    #[test]
    fn bookmark_drag_keeps_the_grab_offset_and_uses_the_zoomed_timeline() {
        let bounds = Bounds::new(point(px(120.0), px(0.0)), size(px(400.0), px(150.0)));
        let view = TimelineView {
            zoom: 5.0,
            start: 30.0,
        };
        let mut drag = BookmarkDrag {
            index: 0,
            origin: px(225.0),
            grab_offset: px(5.0),
            preview_ms: None,
        };

        assert_eq!(drag.time_at(px(227.0), bounds, view, 100.0), None);
        assert_eq!(drag.time_at(px(325.0), bounds, view, 100.0), Some(40_000));
        drag.preview_ms = Some(40_000);
        assert_eq!(drag.time_at(px(225.0), bounds, view, 100.0), Some(35_000));
        assert_eq!(drag.time_at(px(100.0), bounds, view, 100.0), Some(30_000));
        assert_eq!(drag.time_at(px(540.0), bounds, view, 100.0), Some(50_000));
    }
}
