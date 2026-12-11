use std::{
    env, fs,
    path::{Path, PathBuf},
    time::Duration,
};

use gpui::{App, Context, Window, WindowBounds};
use serde::{Deserialize, Serialize};
use tempfile::NamedTempFile;

const MAX_RECENT_CHARTS: usize = 20;

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(super) struct LayoutState {
    pub panels: super::PanelSizes,
    pub show_tile_numbers: bool,
    pub show_perf: bool,
}

impl super::Editor {
    pub(super) fn save_layout_state_now(&mut self) {
        self.layout_state_seq = self.layout_state_seq.wrapping_add(1);
        let layout = LayoutState {
            panels: self.panels,
            show_tile_numbers: self.show_tile_numbers,
            show_perf: self.show_perf,
        };
        let state_file = state_file_path();
        let mut state = read_raw_state(&state_file);
        if state.layout == layout {
            return;
        }
        state.layout = layout;
        let _ = write_raw_state(&state_file, &state);
    }

    pub(super) fn schedule_layout_state_save(&mut self, cx: &mut Context<Self>) {
        self.layout_state_seq = self.layout_state_seq.wrapping_add(1);
        let seq = self.layout_state_seq;
        let timer = cx.background_executor().timer(Duration::from_millis(350));
        cx.spawn(async move |editor, cx| {
            timer.await;
            let _ = editor.update(cx, |editor, _| {
                if editor.layout_state_seq == seq {
                    editor.save_layout_state_now();
                }
            });
        })
        .detach();
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct WindowState {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub x: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub y: Option<f32>,
    pub width: f32,
    pub height: f32,
    #[serde(default)]
    pub maximized: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub display_uuid: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub placement_rect: Option<[i32; 4]>,
}

impl WindowState {
    pub(crate) fn is_valid(&self) -> bool {
        self.width.is_finite()
            && self.height.is_finite()
            && self.width > 0.0
            && self.height > 0.0
            && self.x.is_none_or(f32::is_finite)
            && self.y.is_none_or(f32::is_finite)
            && self
                .placement_rect
                .is_none_or(|[l, t, r, b]| r > l && b > t)
    }
}

#[derive(Default, Serialize, Deserialize)]
struct EditorState {
    last_chart: Option<PathBuf>,
    #[serde(default)]
    recent_charts: Vec<PathBuf>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    window: Option<WindowState>,
    #[serde(default)]
    layout: LayoutState,
}

pub(super) fn layout_state() -> LayoutState {
    read_layout_state(&state_file_path())
}

fn read_layout_state(state_file: &Path) -> LayoutState {
    let mut layout = read_raw_state(state_file).layout;
    let defaults = super::PanelSizes::default();
    for (value, default) in [
        (&mut layout.panels.inspector, defaults.inspector),
        (&mut layout.panels.timeline, defaults.timeline),
        (&mut layout.panels.legend, defaults.legend),
    ] {
        if !value.is_finite() || *value <= 0.0 {
            *value = default;
        }
    }
    layout
}

pub(crate) fn last_chart() -> Option<PathBuf> {
    read_recent_charts(&state_file_path())
        .into_iter()
        .next()
}

pub(super) fn recent_charts() -> Vec<PathBuf> {
    read_recent_charts(&state_file_path())
}

pub(super) fn save_last_chart(path: &Path) -> Vec<PathBuf> {
    let state_file = state_file_path();
    let mut state = read_raw_state(&state_file);
    let mut recent = filter_existing_recent(&state);
    push_recent(&mut recent, path);
    state.last_chart = recent.first().cloned();
    state.recent_charts = recent.clone();
    let _ = write_raw_state(&state_file, &state);
    recent
}

pub(super) fn remove_recent_chart(path: &Path) -> Vec<PathBuf> {
    let state_file = state_file_path();
    let mut state = read_raw_state(&state_file);
    let mut recent = filter_existing_recent(&state);
    remove_recent(&mut recent, path);
    state.last_chart = recent.first().cloned();
    state.recent_charts = recent.clone();
    let _ = write_raw_state(&state_file, &state);
    recent
}

pub(crate) fn window_state() -> Option<WindowState> {
    read_window_state(&state_file_path())
}

pub(super) fn save_window_state(window: &WindowState) {
    if !window.is_valid() {
        return;
    }
    let state_file = state_file_path();
    let mut state = read_raw_state(&state_file);
    if state.window.as_ref() == Some(window) {
        return;
    }
    state.window = Some(window.clone());
    let _ = write_raw_state(&state_file, &state);
}

pub(super) fn window_state_from_window(window: &Window, cx: &App) -> Option<WindowState> {
    let (rect, mut maximized) = match window.window_bounds() {
        WindowBounds::Windowed(rect) => (rect, false),
        WindowBounds::Maximized(rect) | WindowBounds::Fullscreen(rect) => (rect, true),
    };
    let display_uuid = window
        .display(cx)
        .and_then(|display| display.uuid().ok())
        .map(|uuid| uuid.to_string());
    let placement_rect = if let Some((rc, win_maximized)) = read_windows_placement(window) {
        maximized = win_maximized;
        Some(rc)
    } else {
        None
    };

    let state = WindowState {
        x: Some(f32::from(rect.origin.x).round()),
        y: Some(f32::from(rect.origin.y).round()),
        width: f32::from(rect.size.width).round(),
        height: f32::from(rect.size.height).round(),
        maximized,
        display_uuid,
        placement_rect,
    };
    state.is_valid().then_some(state)
}

fn window_hwnd(window: &Window) -> Option<windows::Win32::Foundation::HWND> {
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    let handle = HasWindowHandle::window_handle(window).ok()?;
    let RawWindowHandle::Win32(win32) = handle.as_raw() else {
        return None;
    };
    Some(windows::Win32::Foundation::HWND(win32.hwnd.get() as _))
}

fn read_windows_placement(window: &Window) -> Option<([i32; 4], bool)> {
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowPlacement, SW_SHOWMAXIMIZED, SW_SHOWMINIMIZED, WINDOWPLACEMENT,
        WPF_RESTORETOMAXIMIZED,
    };
    let hwnd = window_hwnd(window)?;
    let mut placement = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    unsafe { GetWindowPlacement(hwnd, &mut placement).ok()? };
    let rc = placement.rcNormalPosition;
    if rc.right <= rc.left || rc.bottom <= rc.top {
        return None;
    }
    let maximized = placement.showCmd == SW_SHOWMAXIMIZED.0 as u32
        || (placement.showCmd == SW_SHOWMINIMIZED.0 as u32
            && (placement.flags.0 & WPF_RESTORETOMAXIMIZED.0) != 0);
    Some(([rc.left, rc.top, rc.right, rc.bottom], maximized))
}

pub(crate) fn window_hwnd_raw(window: &Window) -> Option<isize> {
    window_hwnd(window).map(|hwnd| hwnd.0 as isize)
}

pub(crate) fn apply_windows_placement_hwnd(raw_hwnd: isize, saved: &WindowState) -> bool {
    use windows::Win32::{
        Foundation::{HWND, POINT, RECT},
        Graphics::Gdi::{
            GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITOR_DEFAULTTONULL, MONITORINFO,
            MonitorFromPoint, MonitorFromRect,
        },
        UI::WindowsAndMessaging::{
            GetWindowPlacement, SW_MAXIMIZE, SW_SHOWNORMAL, SWP_FRAMECHANGED, SWP_NOMOVE,
            SWP_NOSIZE, SWP_NOZORDER, SetWindowPlacement, SetWindowPos, ShowWindow,
            WINDOWPLACEMENT,
        },
    };
    let Some([left, top, right, bottom]) = saved.placement_rect else {
        return false;
    };
    if right <= left || bottom <= top || raw_hwnd == 0 {
        return false;
    }
    let hwnd = HWND(raw_hwnd as _);

    // Convert workspace coordinates (rcNormalPosition) to screen coordinates to check
    // whether the saved monitor is still connected.
    let (work_dx, work_dy) = unsafe {
        let primary = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: std::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !primary.is_invalid() && GetMonitorInfoW(primary, &mut info).as_bool() {
            (
                info.rcWork.left - info.rcMonitor.left,
                info.rcWork.top - info.rcMonitor.top,
            )
        } else {
            (0, 0)
        }
    };
    let screen_rect = RECT {
        left: left + work_dx,
        top: top + work_dy,
        right: right + work_dx,
        bottom: bottom + work_dy,
    };
    let monitor = unsafe { MonitorFromRect(&screen_rect, MONITOR_DEFAULTTONULL) };
    if monitor.is_invalid() {
        return false;
    }

    let mut placement = WINDOWPLACEMENT {
        length: std::mem::size_of::<WINDOWPLACEMENT>() as u32,
        ..Default::default()
    };
    if unsafe { GetWindowPlacement(hwnd, &mut placement) }.is_err() {
        return false;
    }
    placement.rcNormalPosition = RECT {
        left,
        top,
        right,
        bottom,
    };
    placement.showCmd = SW_SHOWNORMAL.0 as u32;
    if unsafe { SetWindowPlacement(hwnd, &placement) }.is_err() {
        return false;
    }
    if saved.maximized {
        unsafe {
            let _ = ShowWindow(hwnd, SW_MAXIMIZE);
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED,
            );
        }
    }
    true
}

fn state_file_path() -> PathBuf {
    if let Ok(executable) = env::current_exe()
        && let Some(directory) = executable.parent()
    {
        return directory.join("cache/state.json");
    }
    env::temp_dir().join("adrb-editor-state.json")
}

pub(super) fn same_path(left: &Path, right: &Path) -> bool {
    let normalize = |path: &Path| {
        path.to_string_lossy()
            .replace('/', "\\")
            .to_ascii_lowercase()
    };
    normalize(left) == normalize(right)
}

fn push_recent(recent: &mut Vec<PathBuf>, path: &Path) {
    recent.retain(|item| !same_path(item, path));
    recent.insert(0, path.to_path_buf());
    recent.truncate(MAX_RECENT_CHARTS);
}

fn remove_recent(recent: &mut Vec<PathBuf>, path: &Path) {
    recent.retain(|item| !same_path(item, path));
}

fn read_raw_state(state_file: &Path) -> EditorState {
    let Ok(bytes) = fs::read(state_file) else {
        return EditorState::default();
    };
    serde_json::from_slice::<EditorState>(&bytes).unwrap_or_default()
}

fn filter_existing_recent(state: &EditorState) -> Vec<PathBuf> {
    let mut result = Vec::new();
    for path in state
        .recent_charts
        .iter()
        .chain(state.last_chart.iter())
    {
        if path.is_file() && !result.iter().any(|existing: &PathBuf| same_path(existing, path)) {
            result.push(path.clone());
            if result.len() >= MAX_RECENT_CHARTS {
                break;
            }
        }
    }
    result
}

fn read_recent_charts(state_file: &Path) -> Vec<PathBuf> {
    filter_existing_recent(&read_raw_state(state_file))
}

fn read_window_state(state_file: &Path) -> Option<WindowState> {
    read_raw_state(state_file)
        .window
        .filter(|window| window.is_valid())
}

fn write_raw_state(state_file: &Path, state: &EditorState) -> Result<(), std::io::Error> {
    let directory = state_file
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or_else(|| Path::new("."));
    fs::create_dir_all(directory)?;
    let mut file = NamedTempFile::new_in(directory)?;
    serde_json::to_writer_pretty(file.as_file_mut(), state).map_err(std::io::Error::other)?;
    file.persist(state_file).map_err(|error| error.error)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::fs;

    use tempfile::tempdir;

    use super::{
        EditorState, LayoutState, WindowState, filter_existing_recent, push_recent,
        read_layout_state, read_raw_state, read_recent_charts, read_window_state, remove_recent,
        write_raw_state,
    };
    use crate::editor::PanelSizes;

    #[test]
    fn restores_layout_and_preserves_it_when_updating_window_and_recent_charts() {
        let dir = tempdir().unwrap();
        let state_file = dir.path().join("cache/state.json");
        let chart = dir.path().join("demo.adrb");
        fs::write(&chart, b"{}").unwrap();
        let layout = LayoutState {
            panels: PanelSizes {
                inspector: 410.0,
                timeline: 330.0,
                legend: 190.0,
            },
            show_tile_numbers: true,
            show_perf: true,
        };
        let mut state = EditorState {
            layout,
            ..Default::default()
        };
        write_raw_state(&state_file, &state).unwrap();
        assert_eq!(read_layout_state(&state_file), layout);

        state = read_raw_state(&state_file);
        push_recent(&mut state.recent_charts, &chart);
        state.last_chart = Some(chart.clone());
        state.window = Some(WindowState {
            x: None,
            y: None,
            width: 1440.0,
            height: 900.0,
            maximized: false,
            display_uuid: None,
            placement_rect: None,
        });
        write_raw_state(&state_file, &state).unwrap();
        assert_eq!(read_layout_state(&state_file), layout);
        assert_eq!(read_recent_charts(&state_file), vec![chart.clone()]);

        state = read_raw_state(&state_file);
        state.layout.show_perf = false;
        write_raw_state(&state_file, &state).unwrap();
        assert_eq!(read_window_state(&state_file), state.window);
        assert_eq!(read_recent_charts(&state_file), vec![chart]);
        assert!(!read_layout_state(&state_file).show_perf);

        let panels = read_layout_state(&state_file).panels;
        assert!(panels.inspector_width(888.0) <= 888.0 - crate::theme::scaled(320.0));
        assert!(
            panels.timeline_height(648.0)
                <= 648.0 - super::super::TOP_HEIGHT - crate::theme::scaled(200.0)
        );
        assert_eq!(panels.inspector_width(1440.0), layout.panels.inspector);
        assert_eq!(panels.timeline_height(900.0), layout.panels.timeline);
    }

    #[test]
    fn restores_defaults_from_legacy_partial_and_invalid_layouts() {
        let dir = tempdir().unwrap();
        let state_file = dir.path().join("state.json");
        fs::write(&state_file, br#"{"last_chart":null,"recent_charts":[]}"#).unwrap();
        assert_eq!(read_layout_state(&state_file), LayoutState::default());

        fs::write(
            &state_file,
            br#"{"layout":{"panels":{"inspector":400},"viewport_mode":"shader","inspector_tab":"project"}}"#,
        )
        .unwrap();
        let layout = read_layout_state(&state_file);
        assert_eq!(layout.panels.inspector, 400.0);
        assert_eq!(layout.panels.timeline, PanelSizes::default().timeline);
        let saved = serde_json::to_value(layout).unwrap();
        assert!(saved.get("viewport_mode").is_none());
        assert!(saved.get("inspector_tab").is_none());

        fs::write(
            &state_file,
            br#"{"layout":{"panels":{"inspector":-100,"timeline":0,"legend":200},"viewport_mode":"future","inspector_tab":"future","show_perf":true}}"#,
        )
        .unwrap();
        let layout = read_layout_state(&state_file);
        assert_eq!(layout.panels.inspector, PanelSizes::default().inspector);
        assert_eq!(layout.panels.timeline, PanelSizes::default().timeline);
        assert_eq!(layout.panels.legend, 200.0);
        assert!(layout.show_perf);
    }

    #[test]
    fn persists_recent_charts_deduplicates_and_ignores_missing_files() {
        let dir = tempdir().unwrap();
        let state_file = dir.path().join("cache/state.json");
        let first = dir.path().join("first.adofai");
        let second = dir.path().join("second.py");
        fs::write(&first, b"{}").unwrap();
        fs::write(&second, b"CHART = {}").unwrap();

        let mut recent = Vec::new();
        push_recent(&mut recent, &first);
        push_recent(&mut recent, &second);
        push_recent(&mut recent, &first);
        let state = EditorState {
            last_chart: recent.first().cloned(),
            recent_charts: recent,
            window: None,
            ..Default::default()
        };
        write_raw_state(&state_file, &state).unwrap();
        assert_eq!(
            read_recent_charts(&state_file),
            vec![first.clone(), second.clone()]
        );

        fs::remove_file(&first).unwrap();
        assert_eq!(read_recent_charts(&state_file), vec![second]);
    }

    #[test]
    fn removes_recent_chart_and_updates_last_chart() {
        let dir = tempdir().unwrap();
        let state_file = dir.path().join("cache/state.json");
        let first = dir.path().join("first.adofai");
        let second = dir.path().join("second.py");
        let third = dir.path().join("third.adrb");
        fs::write(&first, b"{}").unwrap();
        fs::write(&second, b"CHART = {}").unwrap();
        fs::write(&third, b"{}").unwrap();

        let mut recent = Vec::new();
        push_recent(&mut recent, &third);
        push_recent(&mut recent, &second);
        push_recent(&mut recent, &first);
        write_raw_state(
            &state_file,
            &EditorState {
                last_chart: recent.first().cloned(),
                recent_charts: recent,
                window: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            read_recent_charts(&state_file),
            vec![first.clone(), second.clone(), third.clone()]
        );

        let mut loaded = read_recent_charts(&state_file);
        remove_recent(&mut loaded, &second);
        write_raw_state(
            &state_file,
            &EditorState {
                last_chart: loaded.first().cloned(),
                recent_charts: loaded,
                window: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(
            read_recent_charts(&state_file),
            vec![first.clone(), third.clone()]
        );

        let mut loaded = read_recent_charts(&state_file);
        remove_recent(&mut loaded, &first);
        write_raw_state(
            &state_file,
            &EditorState {
                last_chart: loaded.first().cloned(),
                recent_charts: loaded,
                window: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert_eq!(read_recent_charts(&state_file), vec![third.clone()]);

        let mut loaded = read_recent_charts(&state_file);
        remove_recent(&mut loaded, &third);
        write_raw_state(
            &state_file,
            &EditorState {
                last_chart: loaded.first().cloned(),
                recent_charts: loaded,
                window: None,
                ..Default::default()
            },
        )
        .unwrap();
        assert!(read_recent_charts(&state_file).is_empty());
    }

    #[test]
    fn persists_window_state_alongside_recent_charts() {
        let dir = tempdir().unwrap();
        let state_file = dir.path().join("cache/state.json");
        let chart = dir.path().join("demo.adrb");
        fs::write(&chart, b"{}").unwrap();

        let window = WindowState {
            x: Some(1920.0),
            y: Some(80.0),
            width: 1600.0,
            height: 960.0,
            maximized: true,
            display_uuid: Some("00000000-0000-0000-0000-000000000002".to_owned()),
            placement_rect: Some([2560, -376, 3712, 647]),
        };
        let mut state = read_raw_state(&state_file);
        state.window = Some(window.clone());
        write_raw_state(&state_file, &state).unwrap();
        assert_eq!(read_window_state(&state_file), Some(window.clone()));

        let mut state = read_raw_state(&state_file);
        let mut recent = filter_existing_recent(&state);
        push_recent(&mut recent, &chart);
        state.last_chart = recent.first().cloned();
        state.recent_charts = recent;
        write_raw_state(&state_file, &state).unwrap();

        assert_eq!(read_recent_charts(&state_file), vec![chart]);
        assert_eq!(read_window_state(&state_file), Some(window));
    }
}
