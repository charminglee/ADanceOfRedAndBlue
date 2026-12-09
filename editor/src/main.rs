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
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size,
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
            let initial = cx.primary_display().map_or(preferred, |display| {
                let available = display.bounds().size;
                size(
                    (available.width - px(48.0)).clamp(minimum.width, preferred.width),
                    (available.height - px(80.0)).clamp(minimum.height, preferred.height),
                )
            });
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, initial, cx))),
                window_min_size: Some(minimum),
                titlebar: Some(TitlebarOptions {
                    title: Some("ADRB Editor".into()),
                    appears_transparent: cfg!(target_os = "windows"),
                    traffic_light_position: None,
                }),
                ..Default::default()
            };
            cx.open_window(options, |window, cx| {
                let editor =
                    cx.new(|cx| editor::Editor::new(resource_sync_error.clone(), window, cx));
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
            cx.on_window_closed(|cx| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();
            cx.activate(true);
        });
}
