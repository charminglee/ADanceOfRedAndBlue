#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod audio;
mod board;
mod builder;
mod chart;
mod convert;
mod editor;
mod mcp;
mod preview;
mod project;
mod resources;
mod stems;
mod theme;
mod timeline;
#[cfg(target_os = "windows")]
mod windows_integration;

use std::path::PathBuf;

use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, point, px,
    size,
};

fn main() {
    let input = std::env::args_os().nth(1);
    #[cfg(target_os = "windows")]
    if input
        .as_deref()
        .is_some_and(|arg| arg == "--register-adofai")
    {
        if let Err(error) = windows_integration::register_adofai() {
            eprintln!("注册 .adofai 文件关联失败 · {error}");
            std::process::exit(1);
        }
        return;
    }
    let input = input.map(PathBuf::from);
    let resource_sync_error = match resources::sync_bundled_resources_on_startup() {
        Ok(resources::SyncOutcome::Synced {
            added,
            updated,
            removed,
        }) => {
            eprintln!("启动同步模组资源完成：新增 {added}，更新 {updated}，移除 {removed}");
            None
        }
        Ok(resources::SyncOutcome::UpToDate | resources::SyncOutcome::Skipped) => None,
        Err(error) => {
            eprintln!("启动同步模组资源失败 · {error}");
            Some(format!("同步模组资源失败 · {error}"))
        }
    };
    Application::new()
        .with_assets(theme::Icons)
        .run(move |cx: &mut App| {
            let preferred = size(px(1440.0), px(900.0));
            let minimum = size(theme::ui(740.0), theme::ui(540.0));
            let displays = cx.displays();
            let primary_display = cx.primary_display();
            let saved_window = editor::state::window_state();
            let (display_id, window_bounds) = if let Some(saved) = saved_window.as_ref() {
                let matched_display = saved
                    .display_uuid
                    .as_deref()
                    .and_then(|uuid| {
                        displays
                            .iter()
                            .find(|display| {
                                display
                                    .uuid()
                                    .ok()
                                    .is_some_and(|id| id.to_string() == uuid)
                            })
                            .cloned()
                    })
                    .or_else(|| {
                        let (x, y) = (saved.x?, saved.y?);
                        let center =
                            point(px(x + saved.width * 0.5), px(y + saved.height * 0.5));
                        displays
                            .iter()
                            .find(|display| display.bounds().contains(&center))
                            .cloned()
                    });

                let (target_display, keep_origin) = match matched_display {
                    Some(display) => (Some(display), true),
                    None => (primary_display, false),
                };

                let (display_id, bounds) = if let Some(display) = target_display {
                    let display_bounds = display.bounds();
                    let restored = size(
                        px(saved.width)
                            .clamp(minimum.width, display_bounds.size.width.max(minimum.width)),
                        px(saved.height)
                            .clamp(minimum.height, display_bounds.size.height.max(minimum.height)),
                    );
                    let bounds = if keep_origin
                        && let (Some(x), Some(y)) = (saved.x, saved.y)
                    {
                        let max_x = (display_bounds.right() - restored.width)
                            .max(display_bounds.left());
                        let max_y = (display_bounds.bottom() - restored.height)
                            .max(display_bounds.top());
                        Bounds::new(
                            point(
                                px(x).clamp(display_bounds.left(), max_x),
                                px(y).clamp(display_bounds.top(), max_y),
                            ),
                            restored,
                        )
                    } else {
                        Bounds::centered(Some(display.id()), restored, cx)
                    };
                    (Some(display.id()), bounds)
                } else {
                    let restored = size(
                        px(saved.width).max(minimum.width),
                        px(saved.height).max(minimum.height),
                    );
                    (None, Bounds::centered(None, restored, cx))
                };

                #[cfg(target_os = "windows")]
                let defer_maximize = saved.placement_rect.is_some();
                #[cfg(not(target_os = "windows"))]
                let defer_maximize = false;
                let window_bounds = if saved.maximized && !defer_maximize {
                    WindowBounds::Maximized(bounds)
                } else {
                    WindowBounds::Windowed(bounds)
                };
                (display_id, window_bounds)
            } else {
                let initial = primary_display.map_or(preferred, |display| {
                    let available = display.bounds().size;
                    size(
                        (available.width - px(48.0)).clamp(minimum.width, preferred.width),
                        (available.height - px(80.0)).clamp(minimum.height, preferred.height),
                    )
                });
                (
                    None,
                    WindowBounds::Windowed(Bounds::centered(None, initial, cx)),
                )
            };
            let options = WindowOptions {
                window_bounds: Some(window_bounds),
                display_id,
                window_min_size: Some(minimum),
                titlebar: Some(TitlebarOptions {
                    title: Some("ADRB Editor".into()),
                    appears_transparent: cfg!(target_os = "windows"),
                    traffic_light_position: None,
                }),
                ..Default::default()
            };
            #[cfg(target_os = "windows")]
            let pending_windows_placement = saved_window
                .as_ref()
                .filter(|saved| saved.placement_rect.is_some())
                .cloned();
            let window_handle = cx
                .open_window(options, |window, cx| {
                    let editor =
                        cx.new(|cx| editor::Editor::new(resource_sync_error.clone(), window, cx));
                    #[cfg(target_os = "windows")]
                    if pending_windows_placement.is_some() {
                        editor.update(cx, |editor, _| editor.set_window_restore_pending(true));
                    }
                    if let Err(error) = mcp::start(editor.clone(), window, cx) {
                        eprintln!("启动内置 MCP 服务失败 · {error}");
                    }
                    if let Some(path) = input.or_else(editor::state::last_chart) {
                        editor.update(cx, |editor, cx| editor.open_path(path, window, cx));
                    }
                    let weak = editor.downgrade();
                    window.on_window_should_close(cx, move |window, cx| {
                        weak.update(cx, |editor, cx| editor.confirm_close(window, cx))
                            .unwrap_or(true)
                    });
                    editor
                })
                .expect("打开谱面编辑器窗口失败");
            #[cfg(target_os = "windows")]
            if let Some(saved) = pending_windows_placement {
                cx.spawn(async move |cx| {
                    let raw_hwnd = window_handle
                        .update(cx, |_, window, _| editor::state::window_hwnd_raw(window))
                        .ok()
                        .flatten();
                    if let Some(raw_hwnd) = raw_hwnd {
                        editor::state::apply_windows_placement_hwnd(raw_hwnd, &saved);
                    }
                    let _ = window_handle.update(cx, |editor, window, cx| {
                        editor.finish_window_restore(window, cx);
                        window.refresh();
                    });
                })
                .detach();
            }
            #[cfg(not(target_os = "windows"))]
            let _ = window_handle;
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}
