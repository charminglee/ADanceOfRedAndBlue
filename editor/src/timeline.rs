use gpui::{
    App, Bounds, PathBuilder, Pixels, SharedString, TextRun, Window, font, point, px, rgb, size,
};

use crate::{
    audio::Track,
    theme::{self, path, rect, tone},
};

pub const RULER_HEIGHT: f32 = theme::scaled(20.0);
pub const TRACK_COLORS: [u32; 6] = [0xff6981, 0x5a81ff, 0xb780ff, 0x00c772, 0xe5b869, 0x38bdf8];

const MIN_VISIBLE_SECONDS: f64 = 1.0;
const DEFAULT_VISIBLE_SECONDS: f64 = 15.0;
const TICK_STEPS: [f64; 10] = [0.1, 0.2, 0.5, 1.0, 2.0, 5.0, 10.0, 20.0, 30.0, 60.0];

#[derive(Clone, Copy)]
pub struct TimelineView {
    pub zoom: f64,
    pub start: f64,
}

impl Default for TimelineView {
    fn default() -> Self {
        Self {
            zoom: 1.0,
            start: 0.0,
        }
    }
}

impl TimelineView {
    pub fn reset(&mut self, duration: f64) {
        self.start = 0.0;
        self.zoom = if duration > DEFAULT_VISIBLE_SECONDS {
            duration / DEFAULT_VISIBLE_SECONDS
        } else {
            1.0
        };
    }

    pub fn visible(&self, duration: f64) -> f64 {
        if duration <= 0.0 {
            return 0.0;
        }
        let max_zoom = (duration / MIN_VISIBLE_SECONDS).max(1.0);
        let zoom = self.zoom.clamp(1.0, max_zoom);
        (duration / zoom).min(duration)
    }

    pub fn clamp(&mut self, duration: f64) {
        if duration <= 0.0 {
            self.reset(0.0);
            return;
        }
        let max_zoom = (duration / MIN_VISIBLE_SECONDS).max(1.0);
        self.zoom = self.zoom.clamp(1.0, max_zoom);
        let max_start = (duration - self.visible(duration)).max(0.0);
        self.start = self.start.clamp(0.0, max_start);
    }

    pub fn time_at(&self, ratio: f64, duration: f64) -> f64 {
        if duration <= 0.0 {
            return 0.0;
        }
        let visible = self.visible(duration);
        (self.start + ratio.clamp(0.0, 1.0) * visible).clamp(0.0, duration)
    }

    pub fn zoom_at(&mut self, factor: f64, anchor_ratio: f64, duration: f64) {
        if duration <= 0.0 || factor <= 0.0 {
            return;
        }
        let anchor_ratio = anchor_ratio.clamp(0.0, 1.0);
        let anchor_time = self.time_at(anchor_ratio, duration);
        let max_zoom = (duration / MIN_VISIBLE_SECONDS).max(1.0);
        self.zoom = (self.zoom * factor).clamp(1.0, max_zoom);
        let visible = self.visible(duration);
        let max_start = (duration - visible).max(0.0);
        self.start = (anchor_time - anchor_ratio * visible).clamp(0.0, max_start);
    }

    pub fn pan(&mut self, delta_ratio: f64, duration: f64) {
        if duration <= 0.0 || self.zoom <= 1.0 {
            return;
        }
        let visible = self.visible(duration);
        let max_start = (duration - visible).max(0.0);
        self.start = (self.start + delta_ratio * visible).clamp(0.0, max_start);
    }

    pub fn ensure_visible(&mut self, time: f64, duration: f64, lead_ratio: f64) {
        if duration <= 0.0 || self.zoom <= 1.0 {
            return;
        }
        let visible = self.visible(duration);
        let end = self.start + visible;
        if time < self.start || time > end {
            let max_start = (duration - visible).max(0.0);
            self.start = (time - visible * lead_ratio).clamp(0.0, max_start);
        }
    }
}

pub fn paint(
    window: &mut Window,
    cx: &mut App,
    bounds: Bounds<Pixels>,
    tracks: &[Track],
    muted: &[bool],
    duration: f64,
    time: f64,
    hover: Option<f32>,
    view: TimelineView,
) {
    let origin = bounds.origin;
    let width = f32::from(bounds.size.width);
    let height = f32::from(bounds.size.height);
    let ruler = px(RULER_HEIGHT);
    rect(
        window,
        Bounds::new(origin, size(bounds.size.width, ruler)),
        0.0,
        rgb(theme::WINDOW).into(),
    );
    rect(
        window,
        Bounds::new(
            origin + point(px(0.0), ruler - px(1.0)),
            size(bounds.size.width, px(1.0)),
        ),
        0.0,
        rgb(theme::BORDER).into(),
    );
    let visible = view.visible(duration);
    if duration <= 0.0 || visible <= 0.0 || width <= 1.0 || height <= RULER_HEIGHT {
        return;
    }
    let start = view.start.clamp(0.0, (duration - visible).max(0.0));
    let end = (start + visible).min(duration);
    let readout_x = |seconds: f64| (((seconds - start) / visible) as f32 * width).round();
    let area_height = bounds.size.height - ruler;

    let min_tick_gap = f64::from(theme::scaled(48.0));
    let mut tick_step = TICK_STEPS
        .iter()
        .copied()
        .find(|&step| step / visible * f64::from(width) >= min_tick_gap)
        .unwrap_or(60.0);
    while tick_step / visible * f64::from(width) < min_tick_gap && tick_step <= visible {
        tick_step *= 2.0;
    }
    let first_tick = (start / tick_step).floor().max(0.0) as usize;
    let last_tick = (end / tick_step).ceil().max(0.0) as usize;
    for tick in first_tick..=last_tick {
        let seconds = tick as f64 * tick_step;
        if seconds > duration + 1e-6 {
            break;
        }
        let x_val = readout_x(seconds);
        if x_val < -1.0 || x_val > width + 1.0 {
            continue;
        }
        let x = px(x_val);
        let grid_line = Bounds::new(origin + point(x, ruler), size(px(1.0), area_height));
        rect(window, grid_line, 0.0, tone(theme::WHITE, 0.045));
        let ruler_tick = theme::ui(5.0);
        let ruler_line = Bounds::new(
            origin + point(x, ruler - ruler_tick),
            size(px(1.0), ruler_tick),
        );
        rect(window, ruler_line, 0.0, rgb(theme::DIVIDER).into());
        if x_val >= 0.0 && x + theme::ui(30.0) <= bounds.size.width {
            let text: SharedString = if tick_step < 1.0 {
                format!("{seconds:.1}s")
            } else {
                format!("{seconds:.0}s")
            }
            .into();
            let run = TextRun {
                len: text.len(),
                font: font(theme::MONO),
                color: rgb(theme::MUTED).into(),
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let line = window
                .text_system()
                .shape_line(text, theme::ui(10.0), &[run], None);
            let _ = line.paint(
                origin + point(x + theme::ui(4.0), px(0.0)),
                ruler,
                window,
                cx,
            );
        }
    }

    let cursor = readout_x(time);
    let row_height = f32::from(area_height) / tracks.len().max(1) as f32;
    let sample_stride = 3.0_f32.max(width / 1400.0);
    let span = f64::from(sample_stride / width) * visible;
    for (index, track) in tracks.iter().enumerate() {
        let is_muted = muted.get(index).copied().unwrap_or(false);
        let top = RULER_HEIGHT + row_height * index as f32;
        let middle = top + row_height * 0.5;
        for y in [top, middle] {
            let line = Bounds::new(
                origin + point(px(0.0), px(y.round())),
                size(bounds.size.width, px(1.0)),
            );
            rect(window, line, 0.0, tone(theme::WHITE, 0.04));
        }
        let mut x = 0.0;
        while x < width {
            let sample_time = start + f64::from(x / width) * visible;
            if let Some(peak) = track.peak(sample_time, span) {
                let amplitude = (peak * row_height * 0.4).max(1.0);
                let bar = Bounds::new(
                    origin + point(px(x), px(middle - amplitude)),
                    size(px(2.0), px(amplitude * 2.0)),
                );
                let alpha = match (is_muted, sample_time <= time) {
                    (true, true) => 0.18,
                    (true, false) => 0.09,
                    (false, true) => 0.9,
                    (false, false) => 0.3,
                };
                let color = tone(TRACK_COLORS[index % TRACK_COLORS.len()], alpha);
                rect(window, bar, 1.0, color);
            }
            x += sample_stride;
        }
    }

    if let Some(ratio) = hover {
        let x = px((ratio * width).round().min(width - 1.0));
        let mut dash = PathBuilder::stroke(px(1.0)).dash_array(&[px(2.0), px(3.0)]);
        dash.move_to(origin + point(x, ruler));
        dash.line_to(origin + point(x, bounds.size.height));
        path(window, dash, tone(theme::VALUE, 0.25));
    }

    let cursor_margin = theme::scaled(6.0);
    if cursor >= -cursor_margin && cursor <= width + cursor_margin {
        let x = px(cursor.clamp(0.0, width - 1.0));
        let color = rgb(theme::BLUE_TRACK).into();
        let line = Bounds::new(
            origin + point(x - theme::ui(0.5), ruler - theme::ui(6.0)),
            size(theme::ui(1.5), area_height + theme::ui(6.0)),
        );
        rect(window, line, 0.0, color);
        let cap = Bounds::new(
            origin + point(x - theme::ui(4.5), theme::ui(4.0)),
            size(theme::ui(9.0), theme::ui(10.0)),
        );
        rect(window, cap, theme::scaled(2.5), color);
        let mut tip = PathBuilder::fill();
        tip.add_polygon(
            &[
                origin + point(x - theme::ui(4.5), theme::ui(13.0)),
                origin + point(x + theme::ui(4.5), theme::ui(13.0)),
                origin + point(x, theme::ui(18.5)),
            ],
            true,
        );
        path(window, tip, color);
    }
}

#[cfg(test)]
mod tests {
    use super::TimelineView;

    #[test]
    fn default_reset_shows_first_fifteen_seconds() {
        let mut view = TimelineView::default();
        view.reset(120.0);
        assert_eq!(view.start, 0.0);
        assert!((view.visible(120.0) - 15.0).abs() < 1e-9);

        view.reset(8.0);
        assert_eq!(view.start, 0.0);
        assert_eq!(view.zoom, 1.0);
        assert!((view.visible(8.0) - 8.0).abs() < 1e-9);
    }

    #[test]
    fn zoom_keeps_anchor_time_fixed_and_clamps_bounds() {
        let duration = 120.0;
        let mut view = TimelineView::default();
        assert_eq!(view.visible(duration), 120.0);

        view.zoom_at(2.0, 0.25, duration);
        assert!((view.visible(duration) - 60.0).abs() < 1e-9);
        assert!((view.time_at(0.25, duration) - 30.0).abs() < 1e-9);
        assert!((view.start - 15.0).abs() < 1e-9);

        view.zoom_at(1000.0, 0.5, duration);
        assert!((view.visible(duration) - 1.0).abs() < 1e-9);

        view.zoom_at(0.0001, 0.5, duration);
        assert_eq!(view.zoom, 1.0);
        assert_eq!(view.start, 0.0);
    }

    #[test]
    fn pan_and_ensure_visible_stay_in_range() {
        let duration = 100.0;
        let mut view = TimelineView {
            zoom: 4.0,
            start: 10.0,
        };
        view.pan(0.5, duration);
        assert!((view.start - 22.5).abs() < 1e-9);

        view.ensure_visible(95.0, duration, 0.2);
        assert!((view.start - 75.0).abs() < 1e-9);

        view.ensure_visible(0.0, duration, 0.5);
        assert_eq!(view.start, 0.0);
    }
}
