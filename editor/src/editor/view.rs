use gpui::{
    AnyView, App, Bounds, ClickEvent, Context, CursorStyle, Div, FontWeight, MouseButton,
    MouseDownEvent, SharedString, Stateful, Transformation, Window, WindowControlArea, canvas, div,
    point, prelude::*, px, radians, relative, rgb, size,
};

use super::{
    ChartDataStatus, Drag, Editor, FileAction, InspectorTab, Job, SLIDER_THUMB,
    ShaderCompileStatus, Split, Surface, TOP_HEIGHT, ViewportMode,
    board_preview::{fit_screen, paint_countdown},
    metadata_modal::format_bytes, state,
};
use crate::{
    board::{self, DIRECTIONS},
    chart::timecode,
    mcp::McpState,
    theme::{self, icon, rect, scaled, tone, ui},
    timeline,
};

const BOARD_PADDING: f32 = scaled(6.0);

impl Render for Editor {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.sync_ime(window, cx);
        self.advance(window, cx);
        self.update_preview(window, cx);
        let viewport = window.viewport_size();
        let side_width = self.panels.current(Split::Inspector, viewport);
        let time_height = self.panels.current(Split::Timeline, viewport);
        let legend_width = self.panels.current(Split::Legend, viewport);
        let resize_cursor = match self.drag {
            Some(Drag::Resize {
                split: Split::Timeline,
                ..
            }) => Some(CursorStyle::ResizeUpDown),
            Some(Drag::Resize { .. } | Drag::ParamScrub { moved: true, .. }) => {
                Some(CursorStyle::ResizeLeftRight)
            }
            Some(Drag::Bookmark(drag)) if drag.preview_ms.is_some() => Some(CursorStyle::ClosedHand),
            _ => None,
        };
        div()
            .id("chart-studio")
            .relative()
            .track_focus(&self.focus)
            .size_full()
            .flex()
            .flex_col()
            .overflow_hidden()
            .when_some(resize_cursor, |body, cursor| body.cursor(cursor))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .bg(rgb(theme::WINDOW))
            .text_color(rgb(theme::TEXT))
            .text_size(ui(12.5))
            .line_height(ui(18.0))
            .font_family(theme::FONT)
            .on_key_down(cx.listener(Self::key_down))
            .on_key_up(cx.listener(Self::key_up))
            .capture_key_up(|event, window, _| {
                if event.keystroke.key == "space" && !event.keystroke.modifiers.modified() {
                    window.prevent_default();
                }
            })
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(|editor, _, _, cx| {
                    editor.close_tile_inspector_popups(cx);
                    editor.close_track_menu(cx);
                }),
            )
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(|editor, _, _, cx| {
                    editor.close_tile_inspector_popups(cx);
                    editor.close_track_menu(cx);
                }),
            )
            .on_mouse_move(cx.listener(Self::pointer_move))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::pointer_up))
            .on_mouse_up_out(MouseButton::Left, cx.listener(Self::pointer_up))
            .on_mouse_up(MouseButton::Right, cx.listener(Self::pointer_up))
            .on_mouse_up_out(MouseButton::Right, cx.listener(Self::pointer_up))
            .child(self.topbar(window, cx))
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .overflow_hidden()
                    .child(self.viewport(cx))
                    .child(self.v_splitter("split-inspector", Split::Inspector, theme::DIVIDER, cx))
                    .child(self.inspector(window, cx, side_width)),
            )
            .child(self.h_splitter("split-timeline", Split::Timeline, theme::DIVIDER, cx))
            .child(self.time_panel(cx, time_height, legend_width))
            .when_some(self.recent_menu_overlay(window, cx), |body, menu| {
                body.child(menu)
            })
            .when_some(self.track_context_menu_overlay(viewport, cx), |body, menu| {
                body.child(menu)
            })
            .when_some(self.bookmark_menu_overlay(viewport, cx), |body, menu| {
                body.child(menu)
            })
            .when_some(self.metadata_modal_overlay(cx), |body, modal| {
                body.child(modal)
            })
            .when_some(self.build_modal_overlay(viewport, cx), |body, modal| {
                body.child(modal)
            })
            .when_some(self.reload_overlay(cx), |body, overlay| body.child(overlay))
    }
}

impl Editor {
    fn topbar(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let title = self.window_title();
        let ready = self.chart.is_some() && self.job.is_none() && !self.is_reloading();
        let can_rebuild = self.job.is_none() && !self.is_reloading();
        let t = self.logo_hover_t;
        let eased = t * t * (3.0 - 2.0 * t);
        let orb_opacity = 1.0 - 0.50 * eased;
        let reload_size = 15.0 * (0.76 + 0.24 * eased);
        let reload_angle = -std::f32::consts::FRAC_PI_2 * (1.0 - eased);
        let logo = div()
            .id("app-logo-rebuild")
            .relative()
            .flex()
            .flex_shrink_0()
            .ml(ui(8.0))
            .size(ui(26.0))
            .items_center()
            .justify_center()
            .when(can_rebuild, |logo| {
                logo.cursor_pointer()
                    .on_click(cx.listener(|editor, _, window, cx| {
                        editor.file_action(FileAction::Rebuild, window, cx)
                    }))
            })
            .on_hover(cx.listener(|editor, hovered: &bool, _, cx| {
                if editor.logo_hovered != *hovered {
                    editor.logo_hovered = *hovered;
                    editor.logo_hover_at = Some(std::time::Instant::now());
                    cx.notify();
                }
            }))
            .child(
                div()
                    .absolute()
                    .inset_0()
                    .flex()
                    .items_center()
                    .justify_center()
                    .opacity(orb_opacity)
                    .child(div().size(ui(6.6)).rounded_full().bg(rgb(theme::ORB_RED)))
                    .child(div().size(ui(6.6)).rounded_full().bg(rgb(theme::ORB_BLUE))),
            )
            .when(eased > 0.001, |logo| {
                logo.child(
                    div()
                        .absolute()
                        .inset_0()
                        .flex()
                        .items_center()
                        .justify_center()
                        .opacity(eased)
                        .child(
                            icon("refresh", reload_size, theme::WHITE)
                                .with_transformation(Transformation::rotate(radians(reload_angle))),
                        ),
                )
            });

        let recent_anchor = self.recent_anchor.clone();
        let chevron = icon(
            "chevron-down",
            11.5,
            if self.recent_menu_open {
                theme::BRIGHT
            } else {
                theme::MUTED
            },
        )
        .when(self.recent_menu_open, |chevron| {
            chevron.with_transformation(Transformation::rotate(radians(std::f32::consts::PI)))
        });
        let title_menu = div()
            .id("title-recent-menu")
            .relative()
            .flex()
            .h(ui(26.0))
            .min_w_0()
            .flex_shrink()
            .items_center()
            .gap(ui(6.0))
            .px(ui(7.0))
            .rounded(px(theme::RADIUS))
            .when(self.recent_menu_open, |menu| menu.bg(rgb(theme::BORDER)))
            .when(can_rebuild, |menu| {
                menu.cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::HOVER)))
                    .active(|style| style.bg(rgb(theme::PRESSED)))
                    .on_click(cx.listener(|editor, _, _, cx| editor.toggle_recent_menu(cx)))
            })
            .when(!self.recent_menu_open && can_rebuild, |menu| {
                menu.tooltip(tooltip("工程菜单", None))
            })
            .child(
                div()
                    .truncate()
                    .text_color(rgb(theme::BRIGHT))
                    .text_size(ui(13.0))
                    .font_weight(FontWeight::MEDIUM)
                    .child(title),
            )
            .when(self.dirty, |menu| {
                menu.child(
                    div()
                        .size(ui(5.0))
                        .flex_shrink_0()
                        .rounded_full()
                        .bg(rgb(theme::MUTED)),
                )
            })
            .child(chevron)
            .child(
                canvas(
                    move |bounds, _, _| {
                        recent_anchor.set(bounds);
                    },
                    |_, (), _, _| {},
                )
                .absolute()
                .inset_0(),
            );

        let drag_area = self.titlebar.area(
            div().id("titlebar").flex_1().h_full().min_w(ui(24.0)),
            WindowControlArea::Drag,
        );

        let saved = matches!(self.saved, Some((false, _)));
        let saved_as = matches!(self.saved, Some((true, _)));
        let bar = div()
            .flex()
            .flex_shrink_0()
            .h(px(TOP_HEIGHT))
            .items_center()
            .gap(ui(6.0))
            .border_b_1()
            .border_color(rgb(theme::DIVIDER))
            .child(logo)
            .child(title_menu)
            .child(drag_area)
            .child(self.mcp_status_badge(cx))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(ui(4.0))
                    .child(
                        button(
                            "undo",
                            None,
                            Some("undo"),
                            ButtonStyle::Outline,
                            ready && !self.playtest && self.history.can_undo(),
                            cx.listener(|editor, _, _, cx| editor.undo(cx)),
                        )
                        .tooltip(tooltip("撤销", Some("Ctrl+Z"))),
                    )
                    .child(
                        button(
                            "redo",
                            None,
                            Some("redo"),
                            ButtonStyle::Outline,
                            ready && !self.playtest && self.history.can_redo(),
                            cx.listener(|editor, _, _, cx| editor.redo(cx)),
                        )
                        .tooltip(tooltip("重做", Some("Ctrl+Y"))),
                    )
                    .child(
                        button(
                            "save",
                            None,
                            Some(if saved { "check" } else { "save" }),
                            if saved {
                                ButtonStyle::Saved
                            } else {
                                ButtonStyle::Outline
                            },
                            ready && self.can_save(),
                            cx.listener(|editor, _, window, cx| editor.save(window, cx)),
                        )
                        .tooltip(tooltip(
                            if saved { "已保存" } else { "保存" },
                            Some("Ctrl+S"),
                        )),
                    )
                    .child(
                        button(
                            "save-as",
                            None,
                            Some(if saved_as { "check" } else { "save-as" }),
                            if saved_as {
                                ButtonStyle::Saved
                            } else {
                                ButtonStyle::Outline
                            },
                            ready,
                            cx.listener(|editor, _, window, cx| editor.save_as(window, cx)),
                        )
                        .tooltip(tooltip(
                            if saved_as { "已另存为" } else { "另存为" },
                            Some("Ctrl+Shift+S"),
                        )),
                    )
                    .child(
                        button(
                            "build-game",
                            Some("构建"),
                            Some("build"),
                            ButtonStyle::Primary,
                            ready && !self.is_build_running(),
                            cx.listener(|editor, _, window, cx| {
                                editor.open_build_modal(window, cx)
                            }),
                        )
                        .tooltip(tooltip("构建并实装到游戏", Some("Ctrl+B"))),
                    ),
            );

        let maximize = if window.is_maximized() {
            "restore"
        } else {
            "maximize"
        };
        bar.child(
            div()
                .flex()
                .h_full()
                .ml(ui(4.0))
                .flex_shrink_0()
                .child(
                    self.titlebar
                        .area(caption("minimize", theme::HOVER), WindowControlArea::Min),
                )
                .child(
                    self.titlebar
                        .area(caption(maximize, theme::HOVER), WindowControlArea::Max),
                )
                .child(
                    self.titlebar
                        .area(caption("close", theme::CLOSE), WindowControlArea::Close),
                ),
        )
    }

    fn mcp_status_badge(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let copied = self.mcp_copied_at.is_some();
        let (dot_color, bg_color, border_color, text_color, label, tip_title, tip_detail, clickable) =
            match &self.mcp_state {
                McpState::Starting => (
                    theme::MUTED,
                    tone(theme::CARD, 1.0),
                    tone(theme::BORDER, 1.0),
                    theme::MUTED,
                    SharedString::from("MCP 启动中"),
                    SharedString::from("内置 MCP 服务正在启动"),
                    None,
                    false,
                ),
                McpState::Error(error) => (
                    theme::ERROR,
                    tone(theme::ERROR, 0.12),
                    tone(theme::ERROR, 0.38),
                    theme::ERROR,
                    SharedString::from("MCP 异常"),
                    SharedString::from("内置 MCP 服务启动失败"),
                    Some(SharedString::from(error.clone())),
                    false,
                ),
                McpState::Listening {
                    port,
                    endpoint,
                    ..
                } => {
                    let unique_names = self.mcp_state.distinct_agent_names();
                    if let Some(first_name) = unique_names.first() {
                        let short_label = if copied {
                            "已复制 MCP 地址".to_owned()
                        } else if unique_names.len() == 1 {
                            format!("MCP · {first_name}")
                        } else {
                            format!("MCP · {first_name} +{}", unique_names.len() - 1)
                        };
                        let names = unique_names.join("、");
                        let detail = match self.mcp_state.latest_tool() {
                            Some(tool) => format!("{endpoint} · 最近调用 {tool}（点击复制）"),
                            None => format!("{endpoint}（点击复制地址）"),
                        };
                        (
                            theme::GREEN,
                            tone(theme::GREEN, 0.12),
                            tone(theme::GREEN, 0.36),
                            theme::BRIGHT,
                            SharedString::from(short_label),
                            SharedString::from(format!("已连接 Agent：{names}")),
                            Some(SharedString::from(detail)),
                            true,
                        )
                    } else {
                        let short_label = if copied {
                            "已复制 MCP 地址".to_owned()
                        } else {
                            format!("MCP: {port}")
                        };
                        (
                            theme::ORB_BLUE,
                            tone(theme::CARD, 1.0),
                            tone(theme::BORDER, 1.0),
                            theme::MUTED,
                            SharedString::from(short_label),
                            SharedString::from("MCP 已就绪，等待 Agent 连接"),
                            Some(SharedString::from(format!("{endpoint}（点击复制地址）"))),
                            true,
                        )
                    }
                }
            };

        div()
            .id("mcp-status-badge")
            .flex()
            .flex_shrink_0()
            .h(ui(24.0))
            .max_w(ui(210.0))
            .items_center()
            .gap(ui(6.0))
            .px(ui(8.0))
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(border_color)
            .bg(bg_color)
            .when(clickable, |badge| {
                badge
                    .cursor_pointer()
                    .hover(|style| style.bg(rgb(theme::HOVER)))
                    .active(|style| style.bg(rgb(theme::PRESSED)))
                    .on_click(cx.listener(|editor, _, _, cx| editor.copy_mcp_endpoint(cx)))
            })
            .tooltip(dynamic_tooltip(tip_title, tip_detail))
            .child(
                div()
                    .size(ui(6.0))
                    .flex_shrink_0()
                    .rounded_full()
                    .bg(rgb(dot_color)),
            )
            .child(
                div()
                    .truncate()
                    .min_w_0()
                    .font_family(theme::MONO)
                    .text_size(ui(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(text_color))
                    .child(label),
            )
    }

    fn recent_menu_overlay(&self, window: &Window, cx: &mut Context<Self>) -> Option<Stateful<Div>> {
        if !self.recent_menu_open || self.is_reloading() {
            return None;
        }
        let anchor = self.recent_anchor.get();
        let viewport = window.viewport_size();
        let viewport_width = f32::from(viewport.width);
        let menu_width = scaled(320.0).min((viewport_width - scaled(16.0)).max(scaled(200.0)));
        let left = f32::from(anchor.origin.x).clamp(
            scaled(8.0),
            (viewport_width - menu_width - scaled(8.0)).max(scaled(8.0)),
        );
        let current_path = self.chart.as_ref().and_then(|chart| chart.path.as_deref());

        let can_open = self.job.is_none();
        let actions = div()
            .flex()
            .flex_col()
            .p(ui(4.0))
            .gap(ui(2.0))
            .border_b_1()
            .border_color(rgb(theme::BORDER))
            .child(menu_action_item(
                "menu-new-chart",
                "file-plus",
                "新建工程",
                "Ctrl+N",
                can_open,
                cx.listener(|editor, _, window, cx| {
                    editor.file_action(FileAction::New, window, cx)
                }),
            ))
            .child(menu_action_item(
                "menu-open-chart",
                "folder-open",
                "打开 / 导入…",
                "Ctrl+O",
                can_open,
                cx.listener(|editor, _, window, cx| {
                    editor.file_action(FileAction::Open(None), window, cx)
                }),
            ));

        let header = div()
            .flex()
            .items_center()
            .justify_between()
            .px(ui(12.0))
            .pt(ui(8.0))
            .pb(ui(2.0))
            .text_size(ui(11.0))
            .child(
                div()
                    .text_color(rgb(theme::MUTED))
                    .font_weight(FontWeight::MEDIUM)
                    .child("最近打开"),
            )
            .when(!self.recent_charts.is_empty(), |header| {
                header.child(
                    div()
                        .text_color(rgb(theme::MUTED))
                        .child(format!("{} 项", self.recent_charts.len())),
                )
            });

        let mut list = div()
            .id("recent-menu-list")
            .flex()
            .flex_col()
            .max_h(ui(360.0))
            .overflow_y_scroll()
            .p(ui(4.0))
            .gap(ui(2.0));

        if self.recent_charts.is_empty() {
            list = list.child(
                div()
                    .px(ui(8.0))
                    .py(ui(12.0))
                    .text_size(ui(12.0))
                    .text_color(rgb(theme::MUTED))
                    .child("暂无打开历史"),
            );
        } else {
            for (index, path) in self.recent_charts.iter().enumerate() {
                let is_current = current_path.is_some_and(|current| state::same_path(current, path));
                let file_name = path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| path.to_string_lossy().into_owned());
                let primary_label = self
                    .recent_titles
                    .get(index)
                    .and_then(|title| title.as_deref())
                    .map(str::to_owned)
                    .unwrap_or_else(|| file_name.clone());
                let parent_dir = path
                    .parent()
                    .map(|dir| dir.to_string_lossy().into_owned())
                    .unwrap_or_default();
                let secondary_label = if primary_label != file_name {
                    if parent_dir.is_empty() {
                        file_name
                    } else {
                        format!("{file_name} · {parent_dir}")
                    }
                } else {
                    parent_dir
                };
                let target = path.clone();
                let remove_target = path.clone();
                let item = div()
                    .id(("recent-chart-item", index))
                    .group("recent-chart-item")
                    .flex()
                    .items_center()
                    .rounded(ui(4.0))
                    .when(is_current, |item| item.bg(tone(theme::BLUE, 0.16)))
                    .hover(move |style| {
                        style.bg(if is_current {
                            tone(theme::BLUE, 0.24)
                        } else {
                            rgb(theme::HOVER).into()
                        })
                    })
                    .child(
                        div()
                            .id(("recent-chart-open", index))
                            .flex()
                            .flex_1()
                            .min_w_0()
                            .flex_col()
                            .gap(ui(1.0))
                            .pl(ui(8.0))
                            .pr(ui(6.0))
                            .py(ui(6.0))
                            .rounded_l(ui(4.0))
                            .cursor_pointer()
                            .active(|style| style.bg(rgb(theme::PRESSED)))
                            .on_click(cx.listener(move |editor, _, window, cx| {
                                editor.select_recent_chart(target.clone(), window, cx);
                            }))
                            .child(
                                div()
                                    .truncate()
                                    .text_size(ui(12.0))
                                    .font_weight(FontWeight::MEDIUM)
                                    .text_color(rgb(if is_current {
                                        theme::BRIGHT
                                    } else {
                                        theme::TEXT
                                    }))
                                    .child(primary_label),
                            )
                            .when(!secondary_label.is_empty(), |col| {
                                col.child(
                                    div()
                                        .truncate()
                                        .text_size(ui(10.5))
                                        .line_height(ui(14.0))
                                        .text_color(rgb(theme::MUTED))
                                        .child(secondary_label),
                                )
                            }),
                    )
                    .child(
                        div()
                            .relative()
                            .flex()
                            .flex_shrink_0()
                            .mr(ui(6.0))
                            .size(ui(22.0))
                            .items_center()
                            .justify_center()
                            .when(is_current, |slot| {
                                slot.child(
                                    div()
                                        .flex()
                                        .items_center()
                                        .justify_center()
                                        .group_hover("recent-chart-item", |style| style.invisible())
                                        .child(icon("check", 12.0, theme::BLUE_TEXT)),
                                )
                            })
                            .child(
                                div()
                                    .id(("recent-chart-remove", index))
                                    .absolute()
                                    .inset_0()
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .rounded(ui(4.0))
                                    .cursor_pointer()
                                    .invisible()
                                    .group_hover("recent-chart-item", |style| style.visible())
                                    .hover(|style| style.bg(tone(theme::WHITE, 0.10)))
                                    .active(|style| style.bg(tone(theme::WHITE, 0.18)))
                                    .on_click(cx.listener(move |editor, _, _, cx| {
                                        editor.remove_recent_chart(&remove_target, cx);
                                    }))
                                    .tooltip(tooltip("从最近打开中移除", None))
                                    .child(icon("close", 9.5, theme::TEXT)),
                            ),
                    );
                list = list.child(item);
            }
        }

        let panel = div()
            .id("recent-menu-panel")
            .absolute()
            .top(px(TOP_HEIGHT + scaled(2.0)))
            .left(px(left))
            .w(px(menu_width))
            .flex()
            .flex_col()
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(rgb(theme::DIVIDER))
            .bg(rgb(theme::CARD))
            .shadow_lg()
            .overflow_hidden()
            .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Right, |_, _, cx| cx.stop_propagation())
            .on_mouse_down(MouseButton::Middle, |_, _, cx| cx.stop_propagation())
            .child(actions)
            .child(header)
            .child(list);

        Some(
            div()
                .id("recent-menu-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|editor, _, _, cx| {
                        editor.close_recent_menu(cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|editor, _, _, cx| {
                        editor.close_recent_menu(cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|editor, _, _, cx| {
                        editor.close_recent_menu(cx);
                        cx.stop_propagation();
                    }),
                )
                .on_scroll_wheel(|_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(panel),
        )
    }

    fn track_context_menu_overlay(
        &self,
        viewport: gpui::Size<gpui::Pixels>,
        cx: &mut Context<Self>,
    ) -> Option<Stateful<Div>> {
        let menu = self.track_menu?;
        let chart = self.chart.as_ref()?;
        if self.playtest || self.has_blocking_overlay() {
            return None;
        }
        let can_edit = self.job.is_none();
        let selected_count = self.selected_floors.len().max(1);
        let header_text: SharedString = if selected_count > 1 {
            format!("已选 {selected_count} 块地砖").into()
        } else {
            format!("第 {} 砖", menu.target_floor).into()
        };
        let can_copy_events = can_edit && self.can_copy_tile_events();
        let can_copy = can_edit
            && self
                .context_targets()
                .iter()
                .any(|&floor| floor < chart.steps.len());
        let can_paste = can_edit && self.has_tile_clipboard();
        let can_paste_events = can_edit && self.has_tile_events_clipboard();
        let can_delete = self.can_delete_selected_tiles();

        let menu_width = scaled(204.0);
        let menu_height = scaled(224.0);
        let margin = scaled(8.0);
        let max_left = (f32::from(viewport.width) - menu_width - margin).max(margin);
        let max_top = (f32::from(viewport.height) - menu_height - margin).max(margin);
        let left = f32::from(menu.position.x).clamp(margin, max_left);
        let top = f32::from(menu.position.y).clamp(margin, max_top);

        let menu_item = |id: &'static str,
                         icon_name: &'static str,
                         label: &'static str,
                         hint: Option<&'static str>,
                         enabled: bool,
                         danger: bool,
                         on_click: Box<dyn Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static>| {
            let fg = if !enabled {
                theme::MUTED
            } else if danger {
                theme::ERROR
            } else {
                theme::TEXT
            };
            let icon_color = if !enabled {
                theme::MUTED
            } else if danger {
                theme::ERROR
            } else {
                theme::BLUE_TEXT
            };
            let mut row = div()
                .id(id)
                .flex()
                .items_center()
                .justify_between()
                .gap(ui(8.0))
                .h(ui(26.0))
                .px(ui(8.0))
                .rounded(ui(4.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(ui(7.0))
                        .min_w_0()
                        .child(icon(icon_name, 12.5, icon_color))
                        .child(
                            div()
                                .text_size(ui(12.0))
                                .text_color(rgb(fg))
                                .child(label),
                        ),
                );
            if let Some(hint) = hint {
                row = row.child(
                    div()
                        .font_family(theme::MONO)
                        .text_size(ui(10.5))
                        .text_color(rgb(theme::MUTED))
                        .child(hint),
                );
            }
            if enabled {
                row.cursor_pointer()
                    .hover(move |s| {
                        s.bg(if danger {
                            tone(theme::ERROR, 0.16)
                        } else {
                            rgb(theme::HOVER).into()
                        })
                    })
                    .active(|s| s.bg(rgb(theme::PRESSED)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |event, window, app| {
                        on_click(event, window, app);
                    })
            } else {
                row.opacity(0.48)
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
            }
        };

        let separator = || {
            div()
                .h(px(1.0))
                .my(ui(3.0))
                .mx(ui(4.0))
                .bg(rgb(theme::DIVIDER))
        };

        let panel = div()
            .id("track-context-menu")
            .absolute()
            .left(px(left))
            .top(px(top))
            .w(px(menu_width))
            .flex()
            .flex_col()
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
                    .px(ui(8.0))
                    .py(ui(4.0))
                    .text_size(ui(11.0))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(rgb(theme::MUTED))
                    .child(header_text),
            )
            .child(separator())
            .child(menu_item(
                "track-ctx-copy",
                "copy",
                "复制",
                Some("Ctrl+C"),
                can_copy,
                false,
                Box::new(cx.listener(|editor, _, _, cx| editor.copy_selected_tiles(cx))),
            ))
            .child(menu_item(
                "track-ctx-copy-events",
                "edit",
                "复制事件",
                Some("Ctrl+Shift+C"),
                can_copy_events,
                false,
                Box::new(cx.listener(|editor, _, _, cx| editor.copy_selected_tile_events(cx))),
            ))
            .child(separator())
            .child(menu_item(
                "track-ctx-paste",
                "clipboard",
                "粘贴",
                Some("Ctrl+V"),
                can_paste,
                false,
                Box::new(cx.listener(|editor, _, _, cx| editor.paste_tiles_after(cx))),
            ))
            .child(menu_item(
                "track-ctx-paste-events",
                "chart-tiles",
                "粘贴事件",
                Some("Ctrl+Shift+V"),
                can_paste_events,
                false,
                Box::new(cx.listener(|editor, _, _, cx| editor.paste_tile_events(cx))),
            ))
            .child(separator())
            .child(menu_item(
                "track-ctx-insert",
                "plus",
                "插入",
                Some("Ctrl+I"),
                can_edit,
                false,
                Box::new(cx.listener(|editor, _, _, cx| editor.insert_tile_after(cx))),
            ))
            .child(menu_item(
                "track-ctx-delete",
                "trash",
                "删除",
                Some("Del"),
                can_delete,
                true,
                Box::new(cx.listener(|editor, _, _, cx| editor.delete_selected_tiles(cx))),
            ));

        Some(
            div()
                .id("track-context-menu-backdrop")
                .absolute()
                .inset_0()
                .occlude()
                .on_mouse_down(
                    MouseButton::Left,
                    cx.listener(|editor, _, _, cx| {
                        editor.close_track_menu(cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Right,
                    cx.listener(|editor, _, _, cx| {
                        editor.close_track_menu(cx);
                        cx.stop_propagation();
                    }),
                )
                .on_mouse_down(
                    MouseButton::Middle,
                    cx.listener(|editor, _, _, cx| {
                        editor.close_track_menu(cx);
                        cx.stop_propagation();
                    }),
                )
                .on_scroll_wheel(|_, window, cx| {
                    window.prevent_default();
                    cx.stop_propagation();
                })
                .child(panel),
        )
    }

    fn viewport(&self, cx: &mut Context<Self>) -> Div {
        let mut stage = div()
            .id("viewport")
            .relative()
            .size_full()
            .bg(rgb(theme::CANVAS))
            .rounded(px(theme::RADIUS))
            .border_1()
            .border_color(rgb(theme::BORDER))
            .overflow_hidden();
        match self.viewport_mode {
            ViewportMode::Chart => {
                if let Some(chart) = &self.chart {
                    let image = self.preview.image.clone();
                    let tiles = self.preview.tiles.clone();
                    let preview_view = self.preview.camera.filter(|view| view.zoom > 0.0);
                    let selected = self.selected;
                    let selected_floors = (!self.playtest)
                        .then(|| self.selected_floors.clone())
                        .unwrap_or_default();
                    let selection_box = (!self.playtest)
                        .then(|| self.selection_box_bounds())
                        .flatten();
                    let ant_phase = self.started_at.elapsed().as_secs_f32() * 24.0;
                    let show_tile_numbers = !self.playtest && self.show_tile_numbers;
                    let countdown = if self.playtest {
                        self.preview.countdown_stage
                    } else {
                        0
                    };
                    let selection = self.direction_wheel_floor().and_then(|floor| {
                        let tile = *tiles.get(floor).filter(|tile| tile.is_visible())?;
                        Some((floor, tile, preview_view?))
                    });
                    let region = self.areas[Surface::Board as usize].clone();
                    let mut interaction = div()
                        .id("board")
                        .track_focus(&self.board_focus)
                        .tab_index(0)
                        .relative()
                        .size_full()
                        .cursor(
                            if matches!(self.drag, Some(Drag::Pan { moved: true, .. })) {
                                CursorStyle::ClosedHand
                            } else {
                                CursorStyle::Arrow
                            },
                        )
                        .on_mouse_down(
                            MouseButton::Left,
                            cx.listener(|editor, event: &MouseDownEvent, window, cx| {
                                window.focus(&editor.board_focus);
                                editor.close_track_menu(cx);
                                editor.drag = Some(Drag::BoxSelect {
                                    origin: event.position,
                                    current: event.position,
                                    moved: false,
                                    additive: event.modifiers.control,
                                    range: event.modifiers.shift,
                                });
                            }),
                        )
                        .on_mouse_down(
                            MouseButton::Right,
                            cx.listener(|editor, event: &MouseDownEvent, window, cx| {
                                window.focus(&editor.board_focus);
                                editor.close_track_menu(cx);
                                editor.drag = Some(Drag::Pan {
                                    origin: event.position,
                                    last: event.position,
                                    moved: false,
                                });
                            }),
                        )
                        .on_scroll_wheel(cx.listener(
                            |editor, event: &gpui::ScrollWheelEvent, window, cx| {
                                let delta = event.delta.pixel_delta(px(18.0)).y;
                                if delta != px(0.0) && !editor.playtest {
                                    editor.sync_free_camera();
                                    editor.zoom(delta > px(0.0), cx);
                                }
                                window.prevent_default();
                                cx.stop_propagation();
                            },
                        ))
                        .child(
                            canvas(
                                move |bounds, window, _| {
                                    let fitted = fit_screen(bounds);
                                    if region.replace(fitted) != fitted {
                                        window.request_animation_frame();
                                    }
                                    fitted
                                },
                                move |_, fitted, window, cx| {
                                    if let Some(image) = image {
                                        let _ = window.paint_image(
                                            fitted,
                                            Default::default(),
                                            image,
                                            0,
                                            false,
                                        );
                                        paint_countdown(countdown, fitted, window, cx);
                                        if let Some(view) = preview_view
                                            && !selected_floors.is_empty()
                                        {
                                            board::paint_selection_outline(
                                                window,
                                                fitted,
                                                &tiles,
                                                view,
                                                &selected_floors,
                                                ant_phase,
                                            );
                                            window.request_animation_frame();
                                        }
                                        if let Some(view) = preview_view
                                            && show_tile_numbers
                                        {
                                            board::paint_tile_numbers(
                                                window, cx, fitted, &tiles, view, selected,
                                            );
                                        }
                                        if let Some(sel_rect) = selection_box {
                                            board::paint_selection_box(window, sel_rect);
                                        }
                                    }
                                },
                            )
                            .size_full(),
                        );

                    if let Some((floor, tile, view)) = selection {
                        let step = &chart.steps[floor];
                        let bounds = self.areas[Surface::Board as usize].get();
                        let wheel_radius = scaled(62.0);
                        let half_button = scaled(27.0);
                        let extent = px(wheel_radius + half_button);
                        if bounds.size.width >= extent * 2.0 && bounds.size.height >= extent * 2.0 {
                            let offset =
                                board::project_view(view, tile.center, bounds) - bounds.center();
                            let limit_x = bounds.size.width / 2.0 - extent;
                            let limit_y = bounds.size.height / 2.0 - extent;
                            let offset = point(
                                offset.x.clamp(-limit_x, limit_x),
                                offset.y.clamp(-limit_y, limit_y),
                            );
                            for (letter, angle) in DIRECTIONS {
                                let screen_angle = f32::from(angle) - view.rotation;
                                let (sin, cos) = screen_angle.to_radians().sin_cos();
                                let reverse =
                                    floor > 0 && (step.heading - f64::from(angle)).abs() < 1e-6;
                                let left =
                                    offset.x + px((cos * wheel_radius).round() - half_button);
                                let top =
                                    offset.y + px((-sin * wheel_radius).round() - half_button);
                                let direction = div()
                                    .id(("direction", usize::from(angle)))
                                    .tab_index(0)
                                    .absolute()
                                    .left(relative(0.5))
                                    .top(relative(0.5))
                                    .ml(left)
                                    .mt(top)
                                    .size(ui(54.0))
                                    .flex()
                                    .items_center()
                                    .justify_center()
                                    .cursor_pointer()
                                    .on_mouse_down(MouseButton::Left, |_, _, cx| {
                                        cx.stop_propagation()
                                    })
                                    .on_click(cx.listener(move |editor, _, window, cx| {
                                        window.focus(&editor.board_focus);
                                        editor.insert_tile_in_direction(floor, angle, cx);
                                        cx.stop_propagation();
                                    }))
                                    .child(
                                        canvas(
                                            |_, _, _| (),
                                            move |bounds, (), window, _| {
                                                board::paint_direction(
                                                    window, bounds, screen_angle, reverse,
                                                );
                                            },
                                        )
                                        .absolute()
                                        .inset_0(),
                                    )
                                    .child(
                                        div()
                                            .relative()
                                            .mb(ui(4.0))
                                            .ml(ui(if reverse { 11.0 } else { 0.0 }))
                                            .text_size(ui(16.0))
                                            .font_weight(FontWeight::EXTRA_BOLD)
                                            .text_color(rgb(if reverse {
                                                theme::WHITE
                                            } else {
                                                theme::WINDOW
                                            }))
                                            .child(letter.to_string()),
                                    );
                                interaction = interaction.child(direction);
                            }
                        }
                    }
                    stage = stage.child(interaction);
                }
                let status = match &self.preview.startup {
                    None => Some("正在编译模组着色器"),
                    Some(Ok(())) if self.chart.is_none() => {
                        Some("打开工程、新建或拖入谱面（.adrb / .adofai / .py）")
                    }
                    Some(Ok(())) if self.preview.image.is_none() && self.preview.error.is_none() => {
                        Some("正在生成谱面预览")
                    }
                    _ => None,
                };
                if let Some(status) = status {
                    stage = stage.child(
                        div()
                            .absolute()
                            .inset_0()
                            .size_full()
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(ui(14.0))
                            .text_color(rgb(theme::MUTED))
                            .child(status),
                    );
                }

                if self.playtest && (!self.playing || self.speed == 0) {
                    stage = stage.child(
                        div()
                            .absolute()
                            .w_full()
                            .top(ui(14.0))
                            .flex()
                            .justify_center()
                            .child(
                                div()
                                    .px(ui(20.0))
                                    .py(ui(6.0))
                                    .rounded(px(theme::RADIUS))
                                    .bg(tone(theme::CARD, 0.9))
                                    .border_1()
                                    .border_color(rgb(theme::DIVIDER))
                                    .shadow_md()
                                    .text_size(ui(18.0))
                                    .line_height(ui(26.0))
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .text_color(rgb(theme::BRIGHT))
                                    .child("按空格继续试玩"),
                            ),
                    );
                }
                let startup_error = self
                    .preview
                    .startup
                    .as_ref()
                    .and_then(|status| status.as_ref().err());
                if let Some(message) = self
                    .message
                    .as_ref()
                    .or(self.preview.error.as_ref())
                    .or(startup_error)
                    .or(self.resource_sync_error.as_ref())
                {
                    stage = stage.child(
                        div()
                            .absolute()
                            .left(ui(12.0))
                            .right(ui(12.0))
                            .bottom(ui(12.0))
                            .flex()
                            .child(
                                div()
                                    .px(ui(12.0))
                                    .py(ui(6.0))
                                    .rounded(px(theme::RADIUS))
                                    .border_1()
                                    .border_color(rgb(theme::DIVIDER))
                                    .bg(rgb(theme::CARD))
                                    .text_color(rgb(theme::ERROR))
                                    .child(message.clone()),
                            ),
                    );
                }
                if self.show_perf {
                    let snapshot = self.preview.perf.snapshot();
                    let text = match (snapshot.fps, snapshot.frame_ms) {
                        (Some(fps), Some(frame_ms)) => format!("{fps:.0} FPS / {frame_ms:.1} ms"),
                        (None, Some(frame_ms)) => format!("-- FPS / {frame_ms:.1} ms"),
                        _ => "-- FPS / -- ms".to_owned(),
                    };
                    stage = stage.child(
                        div()
                            .id("perf-overlay")
                            .absolute()
                            .left(ui(8.0))
                            .top(ui(8.0))
                            .px(ui(6.0))
                            .py(ui(2.0))
                            .rounded(px(scaled(4.0)))
                            .bg(tone(theme::WINDOW, 0.72))
                            .border_1()
                            .border_color(tone(theme::DIVIDER, 0.5))
                            .font_family(theme::MONO)
                            .text_size(ui(10.5))
                            .line_height(ui(14.0))
                            .text_color(rgb(theme::TEXT))
                            .child(text),
                    );
                }
                let ready = self.chart.is_some() && self.job.is_none();
                stage = stage.child(
                    div()
                        .id("viewport-controls")
                        .absolute()
                        .right_0()
                        .bottom_0()
                        .flex()
                        .items_center()
                        .gap(ui(4.0))
                        .p(ui(4.0))
                        .rounded_tl(px(theme::RADIUS))
                        .bg(tone(theme::CARD, 0.88))
                        .border_t_1()
                        .border_l_1()
                        .border_color(rgb(theme::DIVIDER))
                        .occlude()
                        .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                        .child(
                            button(
                                "perf-toggle",
                                None,
                                Some("gauge"),
                                if self.show_perf {
                                    ButtonStyle::Selected
                                } else {
                                    ButtonStyle::Outline
                                },
                                true,
                                cx.listener(|editor, _, _, cx| editor.toggle_perf(cx)),
                            )
                            .tooltip(tooltip(
                                if self.show_perf {
                                    "隐藏性能数据"
                                } else {
                                    "显示性能数据"
                                },
                                None,
                            )),
                        )
                        .child(
                            button(
                                "tile-numbers",
                                None,
                                Some("hash"),
                                if self.show_tile_numbers {
                                    ButtonStyle::Selected
                                } else {
                                    ButtonStyle::Outline
                                },
                                self.chart.is_some() && !self.playtest,
                                cx.listener(|editor, _, _, cx| editor.toggle_tile_numbers(cx)),
                            )
                            .tooltip(tooltip(
                                if self.show_tile_numbers {
                                    "隐藏砖号"
                                } else {
                                    "显示砖号"
                                },
                                Some("N"),
                            )),
                        )
                        .child(
                            button(
                                "preview-camera",
                                None,
                                Some("camera"),
                                if self.preview_camera {
                                    ButtonStyle::Selected
                                } else {
                                    ButtonStyle::Outline
                                },
                                self.chart.is_some() && !self.playtest,
                                cx.listener(|editor, _, _, cx| editor.toggle_preview_camera(cx)),
                            )
                            .tooltip(tooltip(
                                if self.preview_camera {
                                    "退出镜头预览"
                                } else {
                                    "镜头预览"
                                },
                                Some("V"),
                            )),
                        )
                        .child(
                            button(
                                "playtest",
                                None,
                                Some("gamepad"),
                                if self.playtest {
                                    ButtonStyle::Selected
                                } else {
                                    ButtonStyle::Outline
                                },
                                ready,
                                cx.listener(|editor, _, window, cx| {
                                    editor.toggle_playtest(window, cx)
                                }),
                            )
                            .tooltip(tooltip(
                                if self.playtest { "退出试玩" } else { "试玩" },
                                Some(if self.playtest { "P / Esc" } else { "P" }),
                            )),
                        ),
                );
            }
            ViewportMode::ChartData => {
                stage = stage.child(self.chart_data_panel(cx));
            }
            ViewportMode::Shader => {
                stage = stage.child(self.shader_panel(cx));
            }
        }

        let floating_mode_controls = self.viewport_mode == ViewportMode::Chart;
        stage = stage.child(
            div()
                .id("viewport-mode-controls")
                .absolute()
                .right_0()
                .top_0()
                .flex()
                .items_center()
                .gap(ui(4.0))
                .p(ui(4.0))
                .when(floating_mode_controls, |bar| {
                    bar.rounded_bl(px(theme::RADIUS))
                        .bg(tone(theme::CARD, 0.88))
                })
                .when(!floating_mode_controls, |bar| bar.bg(rgb(theme::CARD)))
                .border_b_1()
                .border_l_1()
                .border_color(rgb(theme::DIVIDER))
                .occlude()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                .child(
                    button(
                        "viewport-mode-chart",
                        None,
                        Some("chart-tiles"),
                        if self.viewport_mode == ViewportMode::Chart {
                            ButtonStyle::Selected
                        } else {
                            ButtonStyle::Outline
                        },
                        true,
                        cx.listener(|editor, _, window, cx| {
                            editor.set_viewport_mode(ViewportMode::Chart, window, cx)
                        }),
                    )
                    .tooltip(tooltip("谱面预览", None)),
                )
                .child(
                    button(
                        "viewport-mode-chart-data",
                        None,
                        Some("chart-json"),
                        if self.viewport_mode == ViewportMode::ChartData {
                            ButtonStyle::Selected
                        } else {
                            ButtonStyle::Outline
                        },
                        true,
                        cx.listener(|editor, _, window, cx| {
                            editor.set_viewport_mode(ViewportMode::ChartData, window, cx)
                        }),
                    )
                    .tooltip(tooltip("谱面数据", None)),
                )
                .child(
                    button(
                        "viewport-mode-shader",
                        None,
                        Some("shader-code"),
                        if self.viewport_mode == ViewportMode::Shader {
                            ButtonStyle::Selected
                        } else {
                            ButtonStyle::Outline
                        },
                        true,
                        cx.listener(|editor, _, window, cx| {
                            editor.set_viewport_mode(ViewportMode::Shader, window, cx)
                        }),
                    )
                    .tooltip(tooltip("着色器代码", None)),
                ),
        );

        div()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .p(px(BOARD_PADDING))
            .child(stage)
    }

    fn chart_data_panel(&self, cx: &mut Context<Self>) -> Div {
        let can_action = self.chart.is_some() && self.job.is_none() && !self.is_reloading();
        let tile_count = self.chart.as_ref().map_or(0, |chart| chart.steps.len());
        let (dot_color, status_text, status_color, error_detail): (
            u32,
            SharedString,
            u32,
            Option<SharedString>,
        ) = if self.chart.is_none() {
            (theme::MUTED, "未载入谱面".into(), theme::MUTED, None)
        } else {
            match &self.chart_data_status {
                ChartDataStatus::Synced => (
                    theme::GREEN,
                    format!("已同步 · {tile_count} 砖").into(),
                    theme::MUTED,
                    None,
                ),
                ChartDataStatus::Compiling => {
                    (theme::BLUE_TRACK, "正在编译谱面…".into(), theme::BLUE_TEXT, None)
                }
                ChartDataStatus::Applied => (
                    theme::GREEN,
                    format!("已应用 · {tile_count} 砖").into(),
                    theme::GREEN,
                    None,
                ),
                ChartDataStatus::Error(error) => (
                    theme::ERROR,
                    "JSON 或谱面数据错误".into(),
                    theme::ERROR,
                    Some(error.clone()),
                ),
            }
        };

        let toolbar = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(ui(8.0))
            .py(ui(4.0))
            .pl(ui(10.0))
            .pr(ui(114.0))
            .bg(rgb(theme::CARD))
            .border_b_1()
            .border_color(rgb(theme::DIVIDER))
            .child(
                div()
                    .flex()
                    .h(ui(26.0))
                    .min_w_0()
                    .flex_1()
                    .items_center()
                    .gap(ui(7.0))
                    .child(
                        div()
                            .size(ui(6.5))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(dot_color)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(ui(11.5))
                            .font_family(theme::MONO)
                            .text_color(rgb(status_color))
                            .child(status_text),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(ui(4.0))
                    .child(
                        button(
                            "chart-json-format",
                            Some("格式化"),
                            Some("chart-json"),
                            ButtonStyle::Outline,
                            can_action,
                            cx.listener(|editor, _, window, cx| {
                                editor.format_chart_data(window, cx)
                            }),
                        )
                        .px(ui(8.0))
                        .tooltip(tooltip("格式化 JSON", None)),
                    ),
            );

        let body = if self.chart.is_some() {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .child(self.chart_data_editor.clone())
        } else {
            div()
                .flex()
                .flex_1()
                .min_w_0()
                .min_h_0()
                .items_center()
                .justify_center()
                .text_size(ui(14.0))
                .text_color(rgb(theme::MUTED))
                .child("打开工程、新建或拖入谱面以编辑谱面 JSON 数据")
        };

        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(toolbar)
            .child(body)
            .when_some(error_detail, |panel, error| {
                panel.child(
                    div()
                        .id("chart-data-error-panel")
                        .flex_shrink_0()
                        .max_h(ui(112.0))
                        .overflow_y_scroll()
                        .px(ui(10.0))
                        .py(ui(6.0))
                        .bg(rgb(theme::CARD))
                        .border_t_1()
                        .border_color(tone(theme::ERROR, 0.35))
                        .font_family(theme::MONO)
                        .text_size(ui(11.0))
                        .line_height(ui(16.0))
                        .text_color(rgb(theme::ERROR))
                        .child(error),
                )
            })
    }

    fn shader_panel(&self, cx: &mut Context<Self>) -> Div {
        let can_action = self.job.is_none() && !self.is_reloading();
        let (dot_color, status_text, status_color, error_detail): (
            u32,
            SharedString,
            u32,
            Option<SharedString>,
        ) = match &self.shader_status {
            ShaderCompileStatus::Default => (theme::MUTED, "默认背景".into(), theme::MUTED, None),
            ShaderCompileStatus::Compiling => {
                (theme::BLUE_TRACK, "正在编译着色器…".into(), theme::BLUE_TEXT, None)
            }
            ShaderCompileStatus::Applied(entry) => (
                theme::GREEN,
                format!("已应用 · {entry}").into(),
                theme::GREEN,
                None,
            ),
            ShaderCompileStatus::Error(error) => {
                (theme::ERROR, "编译失败".into(), theme::ERROR, Some(error.clone()))
            }
        };

        let toolbar = div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .justify_between()
            .gap(ui(8.0))
            .py(ui(4.0))
            .pl(ui(10.0))
            .pr(ui(114.0))
            .bg(rgb(theme::CARD))
            .border_b_1()
            .border_color(rgb(theme::DIVIDER))
            .child(
                div()
                    .flex()
                    .h(ui(26.0))
                    .min_w_0()
                    .flex_1()
                    .items_center()
                    .gap(ui(7.0))
                    .child(
                        div()
                            .size(ui(6.5))
                            .flex_shrink_0()
                            .rounded_full()
                            .bg(rgb(dot_color)),
                    )
                    .child(
                        div()
                            .truncate()
                            .text_size(ui(11.5))
                            .font_family(theme::MONO)
                            .text_color(rgb(status_color))
                            .child(status_text),
                    ),
            )
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(ui(4.0))
                    .child(
                        button(
                            "shader-import",
                            Some("导入"),
                            Some("folder-open"),
                            ButtonStyle::Outline,
                            can_action,
                            cx.listener(|editor, _, window, cx| {
                                editor.import_shader_dialog(window, cx)
                            }),
                        )
                        .px(ui(8.0))
                        .tooltip(tooltip("导入着色器文件", None)),
                    )
                    .child(
                        button(
                            "shader-template",
                            Some("模板"),
                            Some("file-plus"),
                            ButtonStyle::Outline,
                            can_action,
                            cx.listener(|editor, _, window, cx| {
                                editor.insert_shader_template(window, cx)
                            }),
                        )
                        .px(ui(8.0))
                        .tooltip(tooltip("填入背景着色器模板", None)),
                    ),
            );

        div()
            .flex()
            .flex_col()
            .size_full()
            .min_w_0()
            .min_h_0()
            .child(toolbar)
            .child(self.shader_editor.clone())
            .when_some(error_detail, |panel, error| {
                panel.child(
                    div()
                        .id("shader-error-panel")
                        .flex_shrink_0()
                        .max_h(ui(112.0))
                        .overflow_y_scroll()
                        .px(ui(10.0))
                        .py(ui(6.0))
                        .bg(rgb(theme::CARD))
                        .border_t_1()
                        .border_color(tone(theme::ERROR, 0.35))
                        .font_family(theme::MONO)
                        .text_size(ui(11.0))
                        .line_height(ui(16.0))
                        .text_color(rgb(theme::ERROR))
                        .child(error),
                )
            })
    }

    fn inspector(&mut self, window: &mut Window, cx: &mut Context<Self>, width: f32) -> Div {
        let can_edit = self.chart.is_some() && self.job.is_none() && !self.is_reloading();

        let tabs = div()
            .flex()
            .items_center()
            .gap(ui(14.0))
            .border_b_1()
            .border_color(rgb(theme::BORDER))
            .child(inspector_tab_button(
                "tab-tile",
                "地砖信息",
                self.inspector_tab == InspectorTab::Tile,
                cx.listener(|editor, _, _, cx| editor.set_inspector_tab(InspectorTab::Tile, cx)),
            ))
            .child(inspector_tab_button(
                "tab-project",
                "工程信息",
                self.inspector_tab == InspectorTab::Project,
                cx.listener(|editor, _, _, cx| editor.set_inspector_tab(InspectorTab::Project, cx)),
            ));

        let active_panel = match self.inspector_tab {
            InspectorTab::Tile => self.tile_inspector_card(window, cx),
            InspectorTab::Project => {
                let mut project_card = div()
                    .flex()
                    .flex_col()
                    .gap(ui(6.0))
                    .px(ui(11.0))
                    .py(ui(8.0))
                    .rounded(px(theme::RADIUS))
                    .border_1()
                    .border_color(rgb(theme::BORDER))
                    .bg(rgb(theme::CARD));
                if let Some(chart) = &self.chart {
                    let song_title = self.project_meta.display_title(&chart.title).to_owned();
                    let artist = non_empty_or_dash(&self.project_meta.artist);
                    let charter = non_empty_or_dash(&self.project_meta.charter);
                    let difficulty = non_empty_or_dash(&self.project_meta.difficulty);
                    let world_label = crate::builder::resolve_world_display_name(
                        &self.project_meta.world,
                        &self.available_worlds,
                    );
                    let (audio_name, audio_size, has_audio) = match &self.project_meta.audio {
                        Some(audio) => {
                            let fmt = if audio.format.is_empty() {
                                String::new()
                            } else {
                                format!(" · {}", audio.format.to_ascii_uppercase())
                            };
                            (
                                audio.filename.clone(),
                                format!("{}{fmt}", format_bytes(audio.size)),
                                true,
                            )
                        }
                        None => ("未嵌入".to_owned(), "—".to_owned(), false),
                    };
                    let (cover_name, has_cover) = match &self.project_meta.cover {
                        Some(cover) => (cover.filename.clone(), true),
                        None => ("未嵌入".to_owned(), false),
                    };
                    let settings = chart.source.get("settings").and_then(serde_json::Value::as_object);
                    let fmt_f64 = |key: &str, default: f64| -> String {
                        let v = settings
                            .and_then(|s| s.get(key))
                            .and_then(serde_json::Value::as_f64)
                            .filter(|v| v.is_finite())
                            .unwrap_or(default);
                        if (v - v.round()).abs() < 1e-6 {
                            format!("{}", v.round() as i64)
                        } else {
                            let s = format!("{v:.3}");
                            s.trim_end_matches('0').trim_end_matches('.').to_owned()
                        }
                    };
                    let fmt_bool = |key: &str, default: bool| -> &'static str {
                        let v = settings
                            .and_then(|s| s.get(key))
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(default);
                        if v { "开启" } else { "关闭" }
                    };
                    let pos_text = settings
                        .and_then(|s| s.get("position"))
                        .and_then(serde_json::Value::as_array)
                        .filter(|arr| arr.len() >= 2)
                        .and_then(|arr| Some((arr[0].as_f64()?, arr[1].as_f64()?)))
                        .map(|(x, y)| {
                            let fx = if (x - x.round()).abs() < 1e-6 {
                                format!("{}", x.round() as i64)
                            } else {
                                format!("{x:.2}").trim_end_matches('0').trim_end_matches('.').to_owned()
                            };
                            let fy = if (y - y.round()).abs() < 1e-6 {
                                format!("{}", y.round() as i64)
                            } else {
                                format!("{y:.2}").trim_end_matches('0').trim_end_matches('.').to_owned()
                            };
                            format!("{fx}, {fy}")
                        })
                        .unwrap_or_else(|| "0, 0".to_owned());
                    let bpm_text = fmt_f64("bpm", 120.0);
                    let offset_text = format!("{} ms", fmt_f64("offset", 0.0));
                    let countdown_text = fmt_f64("countdown_ticks", 4.0);
                    let separate_countdown_text = fmt_bool("separate_countdown_time", true);
                    let pulse_text = fmt_bool("pulse_on_floor", true);
                    let rotation_text = format!("{}°", fmt_f64("rotation", 0.0));
                    let zoom_text = format!("{}%", fmt_f64("zoom", 100.0));

                    let info_list = div()
                        .id("project-info-scroll")
                        .flex()
                        .flex_col()
                        .gap(ui(6.0))
                        .max_h(ui(320.0))
                        .overflow_y_scroll()
                        .child(meta("曲名", song_title, false))
                        .child(meta("曲师", artist.to_owned(), false))
                        .child(meta("谱师", charter.to_owned(), false))
                        .child(meta("难度", difficulty.to_owned(), false))
                        .child(meta("世界", world_label, false))
                        .child(meta("原曲", audio_name, has_audio))
                        .child(meta("音频大小", audio_size, has_audio))
                        .child(meta("封面", cover_name, has_cover))
                        .child(div().h(px(1.0)).my(ui(2.0)).bg(rgb(theme::BORDER)))
                        .child(meta("BPM", bpm_text, true))
                        .child(meta("偏移", offset_text, true))
                        .child(meta("倒计时拍数", countdown_text, true))
                        .child(meta("独立倒计时", separate_countdown_text, false))
                        .child(meta(
                            "打拍声",
                            self.project_meta.beat_sound.label().to_owned(),
                            false,
                        ))
                        .child(meta("镜头位置", pos_text, true))
                        .child(meta("落砖脉冲", pulse_text, false))
                        .child(meta("镜头旋转", rotation_text, true))
                        .child(meta("镜头缩放", zoom_text, true));

                    project_card = project_card
                        .child(info_list)
                        .child(
                            div()
                                .mt(ui(2.0))
                                .pt(ui(7.0))
                                .border_t_1()
                                .border_color(rgb(theme::BORDER))
                                .flex()
                                .items_center()
                                .justify_end()
                                .child(
                                    button(
                                        "inspector-edit-meta",
                                        Some("编辑"),
                                        Some("edit"),
                                        ButtonStyle::Outline,
                                        can_edit,
                                        cx.listener(|editor, _, window, cx| {
                                            editor.open_metadata_modal(window, cx)
                                        }),
                                    )
                                    .h(ui(24.0))
                                    .px(ui(8.0)),
                                ),
                        );
                } else {
                    project_card = project_card
                        .child(meta("曲名", "—", false))
                        .child(meta("曲师", "—", false))
                        .child(meta("谱师", "—", false))
                        .child(meta("难度", "—", false))
                        .child(meta("世界", "—", false))
                        .child(meta("原曲", "—", false))
                        .child(meta("封面", "—", false));
                }
                project_card
            }
        };

        let mut sections = div()
            .id("sections")
            .flex()
            .flex_1()
            .min_h_0()
            .flex_col()
            .gap(ui(2.0))
            .overflow_y_scroll();
        if let Some(chart) = &self.chart {
            let current = chart.floor_at(self.time);
            let active = chart
                .sections
                .partition_point(|&(floor, _)| floor <= current)
                .saturating_sub(1);
            for (index, (floor, title)) in chart.sections.iter().enumerate() {
                let floor = *floor;
                let terminal = floor == chart.steps.len();
                let active = index == active;
                sections = sections.child(
                    div()
                        .id(("section", floor))
                        .tab_index(0)
                        .flex()
                        .flex_shrink_0()
                        .items_center()
                        .h(ui(30.0))
                        .px(ui(10.0))
                        .rounded(px(theme::RADIUS))
                        .cursor_pointer()
                        .when(active, |row| {
                            row.bg(tone(theme::BLUE, 0.82))
                                .text_color(rgb(theme::WHITE))
                                .font_weight(FontWeight::MEDIUM)
                        })
                        .hover(move |row| {
                            row.bg(rgb(if active { theme::BLUE } else { theme::HOVER }))
                        })
                        .active(|row| row.bg(rgb(theme::PRESSED)))
                        .on_click(cx.listener(move |editor, _, _, cx| {
                            if terminal {
                                editor.select_floor(floor, cx);
                            } else {
                                editor.jump(floor, cx);
                            }
                        }))
                        .child(div().truncate().child(title.clone())),
                );
            }
        } else {
            sections = sections.child(
                div()
                    .px(ui(4.0))
                    .text_color(rgb(theme::MUTED))
                    .child("尚无乐段"),
            );
        }

        div()
            .flex()
            .flex_col()
            .flex_shrink_0()
            .min_h_0()
            .w(px(width))
            .gap(ui(14.0))
            .px(ui(12.0))
            .pt(ui(12.0))
            .pb(ui(10.0))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(ui(8.0))
                    .child(tabs)
                    .child(active_panel),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .flex_col()
                    .gap(ui(8.0))
                    .child(eyebrow("乐段"))
                    .child(sections),
            )
    }

    fn time_panel(&self, cx: &mut Context<Self>, height: f32, legend_width: f32) -> Div {
        let enabled = self.chart.is_some();
        let duration = self.duration();
        let ratio = if enabled {
            (self.time / duration) as f32
        } else {
            0.0
        };
        let speed = f32::from(self.speed) / 100.0;
        let controls = div()
            .flex()
            .h(ui(38.0))
            .flex_shrink_0()
            .items_center()
            .gap(ui(10.0))
            .px(ui(12.0))
            .border_b_1()
            .border_color(rgb(theme::BORDER))
            .child(
                div()
                    .flex()
                    .flex_shrink_0()
                    .items_center()
                    .gap(ui(6.0))
                    .child(
                        button(
                            "rewind",
                            None,
                            Some("restart"),
                            ButtonStyle::Outline,
                            enabled,
                            cx.listener(|editor, _, _, cx| editor.rewind(cx)),
                        )
                        .tooltip(tooltip("跳到开头", Some("Home"))),
                    )
                    .child(
                        button(
                            "transport",
                            None,
                            Some(if self.playing { "pause" } else { "play" }),
                            ButtonStyle::Primary,
                            enabled,
                            cx.listener(|editor, _, _, cx| editor.toggle_play(cx)),
                        )
                        .tooltip(tooltip(
                            if self.playing { "暂停" } else { "播放" },
                            Some("Space"),
                        )),
                    )
                    .child(
                        button(
                            "seek-end",
                            None,
                            Some("end"),
                            ButtonStyle::Outline,
                            enabled,
                            cx.listener(|editor, _, _, cx| editor.seek_end(cx)),
                        )
                        .tooltip(tooltip("跳到末尾", Some("End"))),
                    ),
            )
            .child(
                div()
                    .flex()
                    .h(ui(26.0))
                    .flex_shrink_0()
                    .items_center()
                    .gap(ui(7.0))
                    .px(ui(8.0))
                    .rounded(px(theme::RADIUS))
                    .border_1()
                    .border_color(rgb(theme::BORDER))
                    .bg(rgb(theme::CARD))
                    .text_size(ui(12.0))
                    .text_color(rgb(theme::MUTED))
                    .child("倍速")
                    .child(
                        self.slider(cx, "playback-speed", Surface::Speed, speed, enabled)
                            .w(ui(92.0)),
                    )
                    .child(
                        div()
                            .w(ui(34.0))
                            .text_right()
                            .font_family(theme::MONO)
                            .text_color(rgb(theme::VALUE))
                            .child(format!("{}%", self.speed)),
                    ),
            )
            .child(
                div()
                    .w(px(1.0))
                    .h(ui(16.0))
                    .flex_shrink_0()
                    .bg(rgb(theme::DIVIDER)),
            )
            .child(
                self.slider(cx, "position", Surface::Position, ratio, enabled)
                    .flex_1()
                    .min_w_0(),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(ui(6.0))
                    .flex_shrink_0()
                    .font_family(theme::MONO)
                    .text_size(ui(12.0))
                    .text_color(rgb(theme::MUTED))
                    .child(
                        div()
                            .text_color(rgb(theme::BRIGHT))
                            .font_weight(FontWeight::MEDIUM)
                            .child(timecode(self.time)),
                    )
                    .child("/")
                    .child(timecode(duration)),
            );

        let progress = self.audio_progress.clone().or_else(|| {
            (self.job == Some(Job::Open)).then(|| super::AudioProgress {
                ratio: None,
                stage: "正在载入音轨".into(),
            })
        });
        let header_label: SharedString = match &progress {
            Some(state) => match state.ratio {
                Some(ratio) => format!("音轨 · {}%", (ratio * 100.0).round() as u8).into(),
                None => "载入音轨中".into(),
            },
            None => "音轨".into(),
        };
        let all_muted = self.all_tracks_muted();
        let has_tracks = !self.tracks.is_empty();
        let legend = div()
            .flex()
            .flex_col()
            .w(px(legend_width))
            .flex_shrink_0()
            .child(
                div()
                    .h(px(timeline::RULER_HEIGHT))
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(ui(6.0))
                    .pl(ui(10.0))
                    .pr(ui(6.0))
                    .text_size(ui(11.0))
                    .text_color(rgb(theme::MUTED))
                    .child(div().flex_1().min_w_0().truncate().child(header_label))
                    .child(mute_button(
                        "mute-all-tracks",
                        all_muted,
                        has_tracks,
                        cx.listener(|editor, _, _, cx| editor.toggle_all_tracks_mute(cx)),
                    )),
            )
            .children(self.tracks.iter().enumerate().map(|(index, track)| {
                let muted = self.is_track_muted(index);
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .items_center()
                    .gap(ui(6.0))
                    .pl(ui(10.0))
                    .pr(ui(6.0))
                    .text_size(ui(12.0))
                    .border_t_1()
                    .border_color(tone(theme::WHITE, 0.04))
                    .child(div().size(ui(6.0)).flex_shrink_0().rounded_full().bg(tone(
                        timeline::TRACK_COLORS[index % timeline::TRACK_COLORS.len()],
                        if muted { 0.25 } else { 1.0 },
                    )))
                    .child(
                        div()
                            .flex_1()
                            .min_w_0()
                            .truncate()
                            .when(muted, |name| name.text_color(rgb(theme::MUTED)))
                            .child(track.name.clone()),
                    )
                    .child(mute_button(
                        ("mute-track", index),
                        muted,
                        true,
                        cx.listener(move |editor, _, _, cx| editor.toggle_track_mute(index, cx)),
                    ))
            }));
        let area = self.areas[Surface::Waves as usize].clone();
        let track_generation = self.track_generation;
        let tracks = self.tracks.clone();
        let muted_tracks = self.muted_tracks.clone();
        let at = self.time;
        let hover = self.wave_hover;
        let wave_view = self.wave_view;
        let timeline_cache = self.timeline_cache.clone();
        let waveforms = div()
            .id("waveforms")
            .flex_1()
            .min_w_0()
            .min_h_0()
            .relative()
            .overflow_hidden()
            .bg(rgb(theme::CANVAS))
            .when(enabled, |waveforms| {
                waveforms
                    .cursor(CursorStyle::ResizeLeftRight)
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|editor, event: &MouseDownEvent, window, cx| {
                            window.focus(&editor.focus);
                            editor.begin_scrub(Surface::Waves, event.position, cx)
                        }),
                    )
                    .on_scroll_wheel(cx.listener(
                        |editor, event: &gpui::ScrollWheelEvent, window, cx| {
                            let delta = event.delta.pixel_delta(px(18.0));
                            let axis = if delta.y != px(0.0) { delta.y } else { delta.x };
                            if axis == px(0.0) {
                                return;
                            }
                            if event.modifiers.alt {
                                editor.zoom_wave(axis > px(0.0), event.position, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            } else if editor.wave_view.zoom > 1.0 {
                                let step = if delta.x != px(0.0) {
                                    -f64::from(delta.x) / 360.0
                                } else {
                                    -f64::from(delta.y) / 360.0
                                };
                                editor.pan_wave(step, cx);
                                window.prevent_default();
                                cx.stop_propagation();
                            }
                        },
                    ))
            })
            .child(
                canvas(
                    move |bounds, _, _| area.set(bounds),
                    move |bounds, (), window, cx| {
                        timeline::paint(
                            window,
                            cx,
                            bounds,
                            track_generation,
                            &tracks,
                            &muted_tracks,
                            duration,
                            at,
                            hover,
                            wave_view,
                            &mut timeline_cache.borrow_mut(),
                        );
                    },
                )
                .size_full(),
            )
            .when(
                enabled && self.tracks.is_empty() && progress.is_none(),
                |waveforms| {
                    waveforms.child(
                        div()
                            .absolute()
                            .inset_0()
                            .pt(px(timeline::RULER_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_size(ui(12.0))
                            .text_color(rgb(theme::MUTED))
                            .child("未载入音轨"),
                    )
                },
            )
            .when_some(progress, |waveforms, progress| {
                let ratio = progress.ratio.map(|value| value.clamp(0.0, 1.0));
                let percent = ratio.map(|value| format!("{}%", (value * 100.0).round() as u8));
                let bar_ratio = ratio.unwrap_or(0.28);
                waveforms
                    .child(
                        div()
                            .absolute()
                            .left_0()
                            .right_0()
                            .top(px(timeline::RULER_HEIGHT))
                            .h(ui(2.0))
                            .bg(tone(theme::WHITE, 0.06))
                            .child(div().h_full().w(relative(bar_ratio)).bg(tone(
                                theme::BLUE_TRACK,
                                if ratio.is_some() { 1.0 } else { 0.55 },
                            ))),
                    )
                    .child(
                        div()
                            .absolute()
                            .inset_0()
                            .pt(px(timeline::RULER_HEIGHT))
                            .flex()
                            .items_center()
                            .justify_center()
                            .child(
                                div()
                                    .flex()
                                    .flex_col()
                                    .gap(ui(7.0))
                                    .w(ui(248.0))
                                    .px(ui(14.0))
                                    .py(ui(10.0))
                                    .rounded(px(theme::RADIUS))
                                    .border_1()
                                    .border_color(rgb(theme::DIVIDER))
                                    .bg(tone(theme::CARD, 0.92))
                                    .shadow_md()
                                    .child(
                                        div()
                                            .flex()
                                            .items_center()
                                            .justify_between()
                                            .gap(ui(8.0))
                                            .text_size(ui(12.0))
                                            .child(
                                                div()
                                                    .min_w_0()
                                                    .truncate()
                                                    .text_color(rgb(theme::BRIGHT))
                                                    .font_weight(FontWeight::MEDIUM)
                                                    .child(progress.stage),
                                            )
                                            .when_some(percent, |row, percent| {
                                                row.child(
                                                    div()
                                                        .flex_shrink_0()
                                                        .font_family(theme::MONO)
                                                        .font_weight(FontWeight::MEDIUM)
                                                        .text_color(rgb(theme::BLUE_TEXT))
                                                        .child(percent),
                                                )
                                            }),
                                    )
                                    .child(
                                        div()
                                            .h(ui(5.0))
                                            .w_full()
                                            .rounded(ui(2.5))
                                            .overflow_hidden()
                                            .bg(rgb(0x2c2b2b))
                                            .child(
                                                div()
                                                    .h_full()
                                                    .w(relative(bar_ratio))
                                                    .rounded(ui(2.5))
                                                    .bg(tone(
                                                        theme::BLUE,
                                                        if ratio.is_some() { 1.0 } else { 0.55 },
                                                    )),
                                            ),
                                    ),
                            ),
                    )
            })
            .children(self.timeline_bookmarks(duration, cx));

        div()
            .flex()
            .flex_col()
            .h(px(height))
            .flex_shrink_0()
            .child(controls)
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(legend)
                    .child(self.v_splitter("split-legend", Split::Legend, theme::BORDER, cx))
                    .child(waveforms),
            )
    }

    fn v_splitter(
        &self,
        id: &'static str,
        split: Split,
        color: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active =
            matches!(self.drag, Some(Drag::Resize { split: current, .. }) if current == split);
        div()
            .id(id)
            .flex()
            .w(px(5.0))
            .h_full()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeLeftRight)
            .hover(|bar| bar.bg(tone(theme::BLUE_TRACK, 0.22)))
            .when(active, |bar| bar.bg(tone(theme::BLUE_TRACK, 0.3)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |editor, event: &MouseDownEvent, window, cx| {
                    editor.begin_resize(split, event.position, window, cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .w(px(if active { 2.0 } else { 1.0 }))
                    .h_full()
                    .bg(rgb(if active { theme::BLUE_TRACK } else { color })),
            )
    }

    fn h_splitter(
        &self,
        id: &'static str,
        split: Split,
        color: u32,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let active =
            matches!(self.drag, Some(Drag::Resize { split: current, .. }) if current == split);
        div()
            .id(id)
            .flex()
            .h(px(5.0))
            .w_full()
            .flex_shrink_0()
            .items_center()
            .justify_center()
            .cursor(CursorStyle::ResizeUpDown)
            .hover(|bar| bar.bg(tone(theme::BLUE_TRACK, 0.22)))
            .when(active, |bar| bar.bg(tone(theme::BLUE_TRACK, 0.3)))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |editor, event: &MouseDownEvent, window, cx| {
                    editor.begin_resize(split, event.position, window, cx);
                    cx.stop_propagation();
                }),
            )
            .child(
                div()
                    .h(px(if active { 2.0 } else { 1.0 }))
                    .w_full()
                    .bg(rgb(if active { theme::BLUE_TRACK } else { color })),
            )
    }

    fn slider(
        &self,
        cx: &mut Context<Self>,
        id: &'static str,
        surface: Surface,
        ratio: f32,
        enabled: bool,
    ) -> Stateful<Div> {
        let area = self.areas[surface as usize].clone();
        div()
            .id(id)
            .h(ui(20.0))
            .rounded(px(theme::RADIUS))
            .when(enabled, |slider| {
                slider
                    .tab_index(0)
                    .cursor_pointer()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(move |editor, event: &MouseDownEvent, _, cx| {
                            editor.begin_scrub(surface, event.position, cx);
                        }),
                    )
                    .on_key_down(cx.listener(
                        move |editor, event: &gpui::KeyDownEvent, window, cx| {
                            let action = match event.keystroke.key.as_str() {
                                "left" | "down" => -1,
                                "right" | "up" => 1,
                                "home" => -2,
                                "end" => 2,
                                _ => return,
                            };
                            match surface {
                                Surface::Speed => {
                                    editor.speed = match action {
                                        -2 => 0,
                                        2 => 100,
                                        direction => (i32::from(editor.speed) + direction * 5)
                                            .clamp(0, 100)
                                            as u8,
                                    };
                                }
                                Surface::Position => {
                                    let duration = editor.duration();
                                    let target = match action {
                                        -2 => 0.0,
                                        2 => duration,
                                        step => editor.time + f64::from(step),
                                    };
                                    editor.seek(target);
                                    editor.wave_view.ensure_visible(editor.time, duration, 0.5);
                                }
                                _ => (),
                            }
                            editor.show_wheel = false;
                            editor.sync_audio();
                            window.prevent_default();
                            cx.stop_propagation();
                            cx.notify();
                        },
                    ))
            })
            .child(
                canvas(
                    move |bounds, _, _| area.set(bounds),
                    move |bounds, (), window, _| {
                        let width = bounds.size.width;
                        if width <= px(SLIDER_THUMB) {
                            return;
                        }
                        let center_y = bounds.center().y;
                        let left = bounds.origin.x + px(SLIDER_THUMB / 2.0);
                        let span = width - px(SLIDER_THUMB);
                        let progress = span * ratio.clamp(0.0, 1.0);
                        let track_height = ui(3.0);
                        let track_radius = scaled(1.5);
                        let track = Bounds::new(
                            point(left, center_y - track_height / 2.0),
                            size(span, track_height),
                        );
                        rect(window, track, track_radius, rgb(0x2c2b2b).into());
                        if progress > px(0.0) {
                            let fill = Bounds::new(track.origin, size(progress, track_height));
                            rect(
                                window,
                                fill,
                                track_radius,
                                tone(theme::BLUE, if enabled { 1.0 } else { 0.4 }),
                            );
                        }
                        let axis = left + progress;
                        let outer = Bounds::new(
                            point(
                                axis - px(SLIDER_THUMB / 2.0),
                                center_y - px(SLIDER_THUMB / 2.0),
                            ),
                            size(px(SLIDER_THUMB), px(SLIDER_THUMB)),
                        );
                        let inner_radius = scaled(3.5);
                        let inner_size = ui(7.0);
                        let inner = Bounds::new(
                            point(axis - px(inner_radius), center_y - px(inner_radius)),
                            size(inner_size, inner_size),
                        );
                        rect(
                            window,
                            outer,
                            SLIDER_THUMB / 2.0,
                            tone(theme::BLUE, if enabled { 1.0 } else { 0.35 }),
                        );
                        rect(
                            window,
                            inner,
                            inner_radius,
                            tone(theme::BRIGHT, if enabled { 1.0 } else { 0.35 }),
                        );
                    },
                )
                .size_full(),
            )
    }
}

fn menu_action_item(
    id: &'static str,
    symbol: &'static str,
    label: &'static str,
    shortcut: &'static str,
    enabled: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_between()
        .gap(ui(8.0))
        .h(ui(28.0))
        .px(ui(8.0))
        .rounded(ui(4.0))
        .when(enabled, |item| {
            item.cursor_pointer()
                .hover(|style| style.bg(rgb(theme::HOVER)))
                .active(|style| style.bg(rgb(theme::PRESSED)))
                .on_click(click)
        })
        .when(!enabled, |item| item.opacity(0.45))
        .child(
            div()
                .flex()
                .items_center()
                .gap(ui(8.0))
                .child(icon(symbol, 13.5, theme::MUTED))
                .child(
                    div()
                        .text_size(ui(12.0))
                        .text_color(rgb(theme::BRIGHT))
                        .child(label),
                ),
        )
        .child(
            div()
                .font_family(theme::MONO)
                .text_size(ui(10.5))
                .text_color(rgb(theme::MUTED))
                .child(shortcut),
        )
}

fn inspector_tab_button(
    id: &'static str,
    label: &'static str,
    active: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .relative()
        .flex()
        .items_center()
        .justify_center()
        .px(ui(4.0))
        .pb(ui(7.0))
        .pt(ui(2.0))
        .mb(px(-1.0))
        .border_b_2()
        .border_color(if active {
            rgb(theme::BLUE_TRACK).into()
        } else {
            tone(theme::WHITE, 0.0)
        })
        .cursor_pointer()
        .text_size(ui(12.0))
        .when(active, |tab| {
            tab.text_color(rgb(theme::BRIGHT))
                .font_weight(FontWeight::MEDIUM)
        })
        .when(!active, |tab| {
            tab.text_color(rgb(theme::MUTED))
                .hover(|style| style.text_color(rgb(theme::TEXT)))
        })
        .on_click(click)
        .child(label)
}

fn non_empty_or_dash(text: &str) -> &str {
    let trimmed = text.trim();
    if trimmed.is_empty() { "—" } else { trimmed }
}

fn eyebrow(label: &'static str) -> Div {
    div()
        .px(ui(4.0))
        .text_size(ui(11.0))
        .line_height(ui(16.0))
        .font_weight(FontWeight::MEDIUM)
        .text_color(rgb(theme::MUTED))
        .child(label)
}

fn meta(label: &'static str, value: impl Into<SharedString>, numeric: bool) -> Div {
    div()
        .flex()
        .gap(ui(8.0))
        .child(
            div()
                .w(ui(60.0))
                .flex_shrink_0()
                .text_size(ui(12.0))
                .text_color(rgb(theme::MUTED))
                .child(label),
        )
        .child(
            div()
                .min_w_0()
                .flex_1()
                .truncate()
                .text_color(rgb(if numeric {
                    theme::BLUE_TEXT
                } else {
                    theme::VALUE
                }))
                .when(numeric, |value| {
                    value
                        .font_family(theme::MONO)
                        .font_weight(FontWeight::MEDIUM)
                })
                .child(value.into()),
        )
}

pub(super) enum ButtonStyle {
    Outline,
    Primary,
    Selected,
    Saved,
    Flat,
}

pub(super) fn button(
    id: &'static str,
    label: Option<&'static str>,
    symbol: Option<&'static str>,
    style: ButtonStyle,
    enabled: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let unset = tone(theme::WHITE, 0.0);
    let (background, border, text, symbol_color, hover) = match style {
        ButtonStyle::Outline => (
            unset,
            tone(theme::DIVIDER, 1.0),
            theme::TEXT,
            if label.is_some() {
                theme::MUTED
            } else {
                theme::TEXT
            },
            tone(theme::BORDER, 1.0),
        ),
        ButtonStyle::Primary => (
            tone(theme::BLUE, 1.0),
            unset,
            theme::WHITE,
            theme::WHITE,
            tone(theme::BLUE_HOVER, 1.0),
        ),
        ButtonStyle::Selected => (
            tone(theme::BLUE, 0.39),
            tone(theme::BLUE, 0.65),
            theme::BRIGHT,
            theme::BLUE_TEXT,
            tone(theme::BLUE, 0.56),
        ),
        ButtonStyle::Saved => (
            tone(theme::GREEN, 0.10),
            tone(theme::GREEN, 0.4),
            theme::GREEN,
            theme::GREEN,
            tone(theme::GREEN, 0.20),
        ),
        ButtonStyle::Flat => (
            unset,
            unset,
            theme::MUTED,
            theme::MUTED,
            tone(theme::HOVER, 1.0),
        ),
    };
    div()
        .id(id)
        .flex()
        .h(ui(26.0))
        .flex_shrink_0()
        .items_center()
        .justify_center()
        .when(label.is_some(), |button| button.gap(ui(6.0)).px(ui(10.0)))
        .when(label.is_none(), |button| button.w(ui(30.0)))
        .rounded(px(theme::RADIUS))
        .border_1()
        .bg(background)
        .border_color(border)
        .text_color(rgb(text))
        .font_weight(FontWeight::MEDIUM)
        .when_some(symbol, |button, symbol| {
            button.child(icon(symbol, 13.0, symbol_color))
        })
        .when_some(label, |button, label| button.child(label))
        .when(enabled, |button| {
            button
                .tab_index(0)
                .cursor_pointer()
                .hover(move |style| style.bg(hover).text_color(rgb(theme::WHITE)))
                .active(|style| style.bg(rgb(theme::PRESSED)))
                .on_click(click)
        })
        .when(!enabled && !matches!(style, ButtonStyle::Saved), |button| {
            button.opacity(0.42)
        })
}

fn mute_button(
    id: impl Into<gpui::ElementId>,
    muted: bool,
    enabled: bool,
    click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    div()
        .id(id)
        .flex()
        .flex_shrink_0()
        .w(ui(20.0))
        .h(ui(18.0))
        .items_center()
        .justify_center()
        .rounded(ui(4.0))
        .when(muted, |button| button.bg(tone(theme::ERROR, 0.16)))
        .when(enabled, |button| {
            button
                .cursor_pointer()
                .hover(move |style| {
                    style.bg(if muted {
                        tone(theme::ERROR, 0.26)
                    } else {
                        rgb(theme::HOVER).into()
                    })
                })
                .active(|style| style.bg(rgb(theme::PRESSED)))
                .on_click(click)
        })
        .when(!enabled, |button| button.opacity(0.35))
        .child(icon(
            if muted { "volume-mute" } else { "volume" },
            12.0,
            if muted { theme::ERROR } else { theme::MUTED },
        ))
}

fn caption(symbol: &'static str, hover: u32) -> Stateful<Div> {
    div()
        .id(symbol)
        .flex()
        .w(ui(42.0))
        .h_full()
        .items_center()
        .justify_center()
        .hover(move |style| style.bg(rgb(hover)))
        .child(icon(symbol, 10.0, theme::MUTED))
}

struct Tooltip {
    label: SharedString,
    shortcut: Option<SharedString>,
}

impl Render for Tooltip {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div().pl(ui(8.0)).pt(ui(18.0)).child(
            div()
                .flex()
                .items_center()
                .gap(ui(6.0))
                .px(ui(8.0))
                .py(ui(4.0))
                .rounded(px(theme::RADIUS))
                .border_1()
                .border_color(rgb(theme::DIVIDER))
                .bg(rgb(theme::CARD))
                .shadow_md()
                .font_family(theme::FONT)
                .text_size(ui(11.5))
                .whitespace_nowrap()
                .child(div().text_color(rgb(theme::BRIGHT)).child(self.label.clone()))
                .when_some(self.shortcut.clone(), |tip, shortcut| {
                    tip.child(div().text_color(rgb(theme::MUTED)).child(shortcut))
                }),
        )
    }
}

pub(super) fn tooltip(
    label: &'static str,
    shortcut: Option<&'static str>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| {
        cx.new(|_| Tooltip {
            label: label.into(),
            shortcut: shortcut.map(Into::into),
        })
        .into()
    }
}

pub(super) fn dynamic_tooltip(
    label: SharedString,
    detail: Option<SharedString>,
) -> impl Fn(&mut Window, &mut App) -> AnyView + 'static {
    move |_, cx| {
        let label = label.clone();
        let detail = detail.clone();
        cx.new(|_| Tooltip {
            label,
            shortcut: detail,
        })
        .into()
    }
}
