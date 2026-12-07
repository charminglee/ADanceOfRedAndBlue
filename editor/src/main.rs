#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

mod audio;
mod board;
mod chart;
mod editor;
mod theme;
mod timeline;

use gpui::{
    App, AppContext, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px, size,
};

fn main() {
    Application::new()
        .with_assets(theme::Icons)
        .run(|cx: &mut App| {
            let preferred = size(px(1440.0), px(900.0));
            let minimum = size(px(740.0), px(540.0));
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
                    title: Some("红与蓝之舞 · 谱面编辑器".into()),
                    appears_transparent: cfg!(target_os = "windows"),
                    traffic_light_position: None,
                }),
                ..Default::default()
            };
            cx.open_window(options, |window, cx| {
                let editor = cx.new(|cx| editor::Editor::new(window, cx));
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
