use gpui::{
    Bounds, Context, CursorStyle, Div, MouseButton, MouseDownEvent, Pixels, Point, Size, Stateful,
    div, prelude::*, px, relative, rgb,
};

use super::{Drag, Editor, Surface, view::dynamic_tooltip};
use crate::{
    chart::timecode,
    theme::{self, icon, ui},
    timeline::{RULER_HEIGHT, TimelineView},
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
        Some((view.time_at(ratio, duration) * 1000.0).round() as u64)
    }
}

pub(super) struct BookmarkMenu {
    index: usize,
    position: Point<Pixels>,
}

impl Editor {
    pub(super) fn add_timeline_bookmark(&mut self, cx: &mut Context<Self>) {
        if self.chart.is_none() || self.job.is_some() || self.drag.is_some() {
            return;
        }
        let duration = self.duration();
        if duration <= 0.0 {
            return;
        }

        let time = self.time.clamp(0.0, duration);
        let time_ms = (time * 1000.0).round() as u64;
        if !self.project_meta.timeline_bookmarks_ms.contains(&time_ms) {
            self.project_meta.timeline_bookmarks_ms.push(time_ms);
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

    pub(super) fn finish_timeline_bookmark(&mut self, drag: BookmarkDrag, x: Pixels) {
        if self.chart.is_none() || self.job.is_some() {
            return;
        }
        let Some(&original_ms) = self.project_meta.timeline_bookmarks_ms.get(drag.index) else {
            return;
        };
        let duration = self.duration();
        let bounds = self.areas[Surface::Waves as usize].get();
        if let Some(time_ms) = drag
            .time_at(x, bounds, self.wave_view, duration)
            .or(drag.preview_ms)
        {
            if time_ms != original_ms && !self.project_meta.timeline_bookmarks_ms.contains(&time_ms)
            {
                self.project_meta.timeline_bookmarks_ms[drag.index] = time_ms;
                self.bookmarks_changed();
            }
        } else {
            self.show_wheel = false;
            self.seek(original_ms as f64 / 1000.0);
            self.wave_view.ensure_visible(self.time, duration, 0.5);
            self.sync_audio();
        }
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
        if self.job.is_none() && menu.index < self.project_meta.timeline_bookmarks_ms.len() {
            self.project_meta.timeline_bookmarks_ms.remove(menu.index);
            self.bookmarks_changed();
        }
        cx.notify();
    }

    pub(super) fn timeline_bookmarks(
        &self,
        duration: f64,
        cx: &mut Context<Self>,
    ) -> Vec<Stateful<Div>> {
        let visible = self.wave_view.visible(duration);
        if visible <= 0.0 {
            return Vec::new();
        }

        let start = self
            .wave_view
            .start
            .clamp(0.0, (duration - visible).max(0.0));
        let duration_ms = (duration * 1000.0).round() as u64;
        let drag = match self.drag {
            Some(Drag::Bookmark(drag)) => Some(drag),
            _ => None,
        };
        self.project_meta
            .timeline_bookmarks_ms
            .iter()
            .enumerate()
            .filter_map(|(index, &time_ms)| {
                let active = drag.is_some_and(|drag| drag.index == index);
                let time_ms = drag
                    .filter(|drag| drag.index == index)
                    .and_then(|drag| drag.preview_ms)
                    .unwrap_or(time_ms);
                if time_ms > duration_ms {
                    return None;
                }
                let time = (time_ms as f64 / 1000.0).min(duration);
                // 四舍五入后的拖动时间在可见窗口边缘可能相差不到半毫秒。
                if time < start - 0.0005 || time > start + visible + 0.0005 {
                    return None;
                }

                let ratio = ((time - start) / visible).clamp(0.0, 1.0) as f32;
                let width = ui(16.0);
                let offset = match ratio {
                    0.0 => px(0.0),
                    1.0 => -width,
                    _ => -width / 2.0,
                };
                let enabled = self.job.is_none();
                Some(
                    div()
                        .id(("timeline-bookmark", index))
                        .absolute()
                        .left(relative(ratio))
                        .ml(offset)
                        .top(px(RULER_HEIGHT))
                        .size(width)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(ui(3.0))
                        .bg(rgb(if active { theme::BLUE } else { theme::CARD }))
                        .child(icon(
                            "bookmark",
                            12.0,
                            if active {
                                theme::WHITE
                            } else {
                                theme::BLUE_TEXT
                            },
                        ))
                        .tooltip(dynamic_tooltip(
                            format!("书签 · {}", timecode(time)).into(),
                            Some("点击跳转 · 拖动调整 · 右键删除".into()),
                        ))
                        .when(enabled, |marker| {
                            marker
                                .cursor(if active {
                                    CursorStyle::ClosedHand
                                } else {
                                    CursorStyle::OpenHand
                                })
                                .hover(|style| style.bg(rgb(theme::BLUE)))
                                .on_mouse_down(
                                    MouseButton::Left,
                                    cx.listener(
                                        move |editor, event: &MouseDownEvent, window, cx| {
                                            cx.stop_propagation();
                                            if editor.drag.is_some() {
                                                return;
                                            }
                                            window.focus(&editor.focus);
                                            editor.close_tile_inspector_popups(cx);
                                            let bounds =
                                                editor.areas[Surface::Waves as usize].get();
                                            let x = bounds.origin.x + bounds.size.width * ratio;
                                            editor.drag = Some(Drag::Bookmark(BookmarkDrag {
                                                index,
                                                origin: event.position.x,
                                                grab_offset: event.position.x - x,
                                                preview_ms: None,
                                            }));
                                            cx.notify();
                                        },
                                    ),
                                )
                                .on_mouse_down(
                                    MouseButton::Right,
                                    cx.listener(
                                        move |editor, event: &MouseDownEvent, window, cx| {
                                            cx.stop_propagation();
                                            if editor.drag.is_some() {
                                                return;
                                            }
                                            window.focus(&editor.focus);
                                            editor.close_tile_inspector_popups(cx);
                                            editor.bookmark_menu = Some(BookmarkMenu {
                                                index,
                                                position: event.position,
                                            });
                                            cx.notify();
                                        },
                                    ),
                                )
                        }),
                )
            })
            .collect()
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
        let width = ui(128.0);
        let height = ui(38.0);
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
            cx.listener(|editor, _: &MouseDownEvent, _, cx| {
                editor.close_bookmark_menu(cx);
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
                        .h(height)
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
                        .child(
                            div()
                                .id("delete-bookmark")
                                .size_full()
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
                        ),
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
