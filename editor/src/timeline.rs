use std::sync::Arc;

use gpui::{
    App, Bounds, ContentMask, PathBuilder, Pixels, RenderImage, ShapedLine, SharedString, TextRun,
    Window, font, point, px, rgb, size,
};
use image::{Frame, RgbaImage};

use crate::{
    audio::Track,
    theme::{self, path, rect, tone},
};

pub const BOOKMARK_LANE_HEIGHT: f32 = theme::scaled(16.0);
pub const RULER_HEIGHT: f32 = BOOKMARK_LANE_HEIGHT + theme::scaled(20.0);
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

#[derive(Clone, PartialEq, Eq)]
struct WaveCacheKey {
    track_generation: u64,
    muted: Vec<bool>,
    width_px: u32,
    wave_height_px: u32,
    duration_bits: u64,
    start_bits: u64,
    zoom_bits: u64,
    scale_bits: u32,
}

struct RulerTick {
    x: f32,
    label: Option<ShapedLine>,
}

#[derive(Default)]
pub struct TimelineCache {
    key: Option<WaveCacheKey>,
    played_image: Option<Arc<RenderImage>>,
    unplayed_image: Option<Arc<RenderImage>>,
    ruler_ticks: Vec<RulerTick>,
}

fn color_to_bgra(hex: u32, alpha: f32) -> [u8; 4] {
    let r = ((hex >> 16) & 0xff) as u8;
    let g = ((hex >> 8) & 0xff) as u8;
    let b = (hex & 0xff) as u8;
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
    [b, g, r, a]
}

fn blend_pixel_straight_bgra(dst: &mut [u8], src: [u8; 4]) {
    let sa = src[3] as u32;
    if sa == 0 {
        return;
    }
    let da = dst[3] as u32;
    if sa == 255 || da == 0 {
        dst.copy_from_slice(&src);
        return;
    }
    let inv_sa = 255 - sa;
    let out_a = sa + (da * inv_sa + 127) / 255;
    if out_a == 0 {
        dst.copy_from_slice(&[0, 0, 0, 0]);
        return;
    }
    for c in 0..3 {
        let num = src[c] as u32 * sa + ((dst[c] as u32 * da * inv_sa + 127) / 255);
        dst[c] = (num / out_a).min(255) as u8;
    }
    dst[3] = out_a.min(255) as u8;
}

#[allow(clippy::too_many_arguments)]
fn fill_rect_bgra(
    buf: &mut [u8],
    stride_w: u32,
    stride_h: u32,
    x0: i32,
    y0: i32,
    x1: i32,
    y1: i32,
    color: [u8; 4],
) {
    let x0 = x0.max(0).min(stride_w as i32);
    let x1 = x1.max(0).min(stride_w as i32);
    let y0 = y0.max(0).min(stride_h as i32);
    let y1 = y1.max(0).min(stride_h as i32);
    if x0 >= x1 || y0 >= y1 || color[3] == 0 {
        return;
    }
    let row_bytes = stride_w as usize * 4;
    for y in y0..y1 {
        let row_offset = y as usize * row_bytes;
        for x in x0..x1 {
            let offset = row_offset + x as usize * 4;
            blend_pixel_straight_bgra(&mut buf[offset..offset + 4], color);
        }
    }
}

pub(crate) fn rasterize_wave_layers(
    tracks: &[Track],
    muted: &[bool],
    width: f32,
    area_height: f32,
    scale: f32,
    start: f64,
    visible: f64,
) -> (Vec<u8>, Vec<u8>, u32, u32) {
    let width_px = (width * scale).round().max(1.0) as u32;
    let height_px = (area_height * scale).round().max(1.0) as u32;
    let byte_len = width_px as usize * height_px as usize * 4;
    let mut played = vec![0u8; byte_len];
    let mut unplayed = vec![0u8; byte_len];
    if tracks.is_empty() {
        return (played, unplayed, width_px, height_px);
    }

    let row_height = area_height / tracks.len().max(1) as f32;
    let sample_stride = 3.0_f32.max(width / 1400.0);
    let span = f64::from(sample_stride / width) * visible;
    let line_color = color_to_bgra(theme::WHITE, 0.04);
    let line_h_px = scale.round().max(1.0) as i32;

    for (index, track) in tracks.iter().enumerate() {
        let is_muted = muted.get(index).copied().unwrap_or(false);
        let top = row_height * index as f32;
        let middle = top + row_height * 0.5;
        for y in [top, middle] {
            let y0 = (y.round() * scale).round() as i32;
            fill_rect_bgra(
                &mut played,
                width_px,
                height_px,
                0,
                y0,
                width_px as i32,
                y0 + line_h_px,
                line_color,
            );
            fill_rect_bgra(
                &mut unplayed,
                width_px,
                height_px,
                0,
                y0,
                width_px as i32,
                y0 + line_h_px,
                line_color,
            );
        }

        let hex = TRACK_COLORS[index % TRACK_COLORS.len()];
        let played_color = color_to_bgra(hex, if is_muted { 0.18 } else { 0.9 });
        let unplayed_color = color_to_bgra(hex, if is_muted { 0.09 } else { 0.3 });

        let mut x = 0.0;
        while x < width {
            let sample_time = start + f64::from(x / width) * visible;
            if let Some(peak) = track.peak(sample_time, span) {
                let amplitude = (peak * row_height * 0.4).max(1.0);
                let x0 = (x * scale).round() as i32;
                let x1 = ((x + 2.0) * scale).round().max(x0 as f32 + 1.0) as i32;
                let y0 = ((middle - amplitude) * scale).round() as i32;
                let y1 = ((middle + amplitude) * scale)
                    .round()
                    .max(y0 as f32 + 1.0) as i32;
                fill_rect_bgra(
                    &mut played,
                    width_px,
                    height_px,
                    x0,
                    y0,
                    x1,
                    y1,
                    played_color,
                );
                fill_rect_bgra(
                    &mut unplayed,
                    width_px,
                    height_px,
                    x0,
                    y0,
                    x1,
                    y1,
                    unplayed_color,
                );
            }
            x += sample_stride;
        }
    }

    (played, unplayed, width_px, height_px)
}

impl TimelineCache {
    #[allow(clippy::too_many_arguments)]
    fn ensure_updated(
        &mut self,
        window: &mut Window,
        track_generation: u64,
        tracks: &[Track],
        muted: &[bool],
        duration: f64,
        view: TimelineView,
        width: f32,
        area_height: f32,
        start: f64,
        visible: f64,
    ) {
        let scale = window.scale_factor();
        let width_px = (width * scale).round().max(1.0) as u32;
        let wave_height_px = (area_height * scale).round().max(1.0) as u32;
        let key = WaveCacheKey {
            track_generation,
            muted: muted.to_vec(),
            width_px,
            wave_height_px,
            duration_bits: duration.to_bits(),
            start_bits: start.to_bits(),
            zoom_bits: view.zoom.to_bits(),
            scale_bits: scale.to_bits(),
        };
        if self.key.as_ref() == Some(&key) {
            return;
        }
        if let Some(old) = self.played_image.take() {
            let _ = window.drop_image(old);
        }
        if let Some(old) = self.unplayed_image.take() {
            let _ = window.drop_image(old);
        }

        let end = (start + visible).min(duration);
        let readout_x = |seconds: f64| (((seconds - start) / visible) as f32 * width).round();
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
        let mut ticks = Vec::with_capacity(last_tick.saturating_sub(first_tick) + 1);
        for tick in first_tick..=last_tick {
            let seconds = tick as f64 * tick_step;
            if seconds > duration + 1e-6 {
                break;
            }
            let x_val = readout_x(seconds);
            if x_val < -1.0 || x_val > width + 1.0 {
                continue;
            }
            let label = if x_val >= 0.0 && px(x_val) + theme::ui(30.0) <= px(width) {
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
                Some(
                    window
                        .text_system()
                        .shape_line(text, theme::ui(10.0), &[run], None),
                )
            } else {
                None
            };
            ticks.push(RulerTick { x: x_val, label });
        }
        self.ruler_ticks = ticks;

        if !tracks.is_empty() {
            let (played_bytes, unplayed_bytes, img_w, img_h) =
                rasterize_wave_layers(tracks, muted, width, area_height, scale, start, visible);
            let played_frame =
                Frame::new(RgbaImage::from_raw(img_w, img_h, played_bytes).unwrap());
            let unplayed_frame =
                Frame::new(RgbaImage::from_raw(img_w, img_h, unplayed_bytes).unwrap());
            self.played_image = Some(Arc::new(RenderImage::new([played_frame])));
            self.unplayed_image = Some(Arc::new(RenderImage::new([unplayed_frame])));
        }
        self.key = Some(key);
    }
}

#[allow(clippy::too_many_arguments)]
pub fn paint(
    window: &mut Window,
    cx: &mut App,
    bounds: Bounds<Pixels>,
    track_generation: u64,
    tracks: &[Track],
    muted: &[bool],
    duration: f64,
    time: f64,
    hover: Option<f32>,
    view: TimelineView,
    cache: &mut TimelineCache,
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
    let area_height = bounds.size.height - ruler;
    cache.ensure_updated(
        window,
        track_generation,
        tracks,
        muted,
        duration,
        view,
        width,
        f32::from(area_height),
        start,
        visible,
    );

    let bookmark_lane = px(BOOKMARK_LANE_HEIGHT);
    let tick_origin = origin + point(px(0.0), bookmark_lane);
    let tick_height = ruler - bookmark_lane;
    let ruler_tick = theme::ui(5.0);
    for tick in &cache.ruler_ticks {
        let x = px(tick.x);
        let grid_line = Bounds::new(origin + point(x, ruler), size(px(1.0), area_height));
        rect(window, grid_line, 0.0, tone(theme::WHITE, 0.045));
        let ruler_line = Bounds::new(
            origin + point(x, ruler - ruler_tick),
            size(px(1.0), ruler_tick),
        );
        rect(window, ruler_line, 0.0, rgb(theme::DIVIDER).into());
        if let Some(line) = &tick.label {
            let _ = line.paint(
                tick_origin + point(x + theme::ui(4.0), px(0.0)),
                tick_height,
                window,
                cx,
            );
        }
    }

    let cursor = (((time - start) / visible) as f32 * width).round();
    if cache.played_image.is_some() || cache.unplayed_image.is_some() {
        let wave_bounds = Bounds::new(
            origin + point(px(0.0), ruler),
            size(bounds.size.width, area_height),
        );
        let split_x = cursor.clamp(0.0, width);
        if split_x > 0.0
            && let Some(played) = cache.played_image.clone()
        {
            let mask = ContentMask {
                bounds: Bounds::new(
                    origin + point(px(0.0), ruler),
                    size(px(split_x), area_height),
                ),
            };
            window.with_content_mask(Some(mask), |window| {
                let _ = window.paint_image(wave_bounds, Default::default(), played, 0, false);
            });
        }
        if split_x < width
            && let Some(unplayed) = cache.unplayed_image.clone()
        {
            let mask = ContentMask {
                bounds: Bounds::new(
                    origin + point(px(split_x), ruler),
                    size(px(width - split_x), area_height),
                ),
            };
            window.with_content_mask(Some(mask), |window| {
                let _ = window.paint_image(wave_bounds, Default::default(), unplayed, 0, false);
            });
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
            tick_origin + point(x - theme::ui(4.5), theme::ui(4.0)),
            size(theme::ui(9.0), theme::ui(10.0)),
        );
        rect(window, cap, theme::scaled(2.5), color);
        let mut tip = PathBuilder::fill();
        tip.add_polygon(
            &[
                tick_origin + point(x - theme::ui(4.5), theme::ui(13.0)),
                tick_origin + point(x + theme::ui(4.5), theme::ui(13.0)),
                tick_origin + point(x, theme::ui(18.5)),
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

    #[test]
    fn rasterize_wave_layers_produces_expected_dimensions_and_alpha() {
        let track = crate::audio::Track::from_peaks(
            "test.ogg".into(),
            "test".to_owned(),
            2.0,
            vec![0.8; 200],
        );
        let (played, unplayed, w, h) =
            super::rasterize_wave_layers(&[track], &[false], 120.0, 40.0, 1.5, 0.0, 2.0);
        assert_eq!((w, h), (180, 60));
        assert_eq!(played.len(), 180 * 60 * 4);
        assert_eq!(unplayed.len(), 180 * 60 * 4);

        // 中线处应同时存在高不透明度已播放波形与较低不透明度未播放波形（BGRA 布局）
        let mid_offset = (30 * 180 + 0) * 4;
        assert!(played[mid_offset + 3] > unplayed[mid_offset + 3]);
        assert!(played[mid_offset + 3] >= 200);
        assert!(unplayed[mid_offset + 3] >= 60);
    }
}
