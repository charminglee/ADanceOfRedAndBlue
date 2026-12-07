use gpui::{
    App, Bounds, PathBuilder, Pixels, SharedString, TextRun, Window, font, point, px, rgb, size,
};

use crate::{
    audio::Track,
    theme::{self, path, rect, tone},
};

pub const RULER_HEIGHT: f32 = 20.0;
pub const TRACK_COLORS: [u32; 6] = [0xff6981, 0x5a81ff, 0xb780ff, 0x00c772, 0xe5b869, 0x38bdf8];

pub fn paint(
    window: &mut Window,
    cx: &mut App,
    bounds: Bounds<Pixels>,
    tracks: &[Track],
    duration: f64,
    time: f64,
    hover: Option<f32>,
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
    if duration <= 0.0 || width <= 1.0 || height <= RULER_HEIGHT {
        return;
    }
    let readout_x = |seconds: f64| ((seconds / duration) as f32 * width).round();
    let area_height = bounds.size.height - ruler;
    let mut tick_step = if duration > 40.0 { 10.0_f64 } else { 2.0 };
    while tick_step / duration * f64::from(width) < 44.0 && tick_step <= duration {
        tick_step *= 2.0;
    }
    for tick in 0..=(duration / tick_step) as usize {
        let seconds = tick as f64 * tick_step;
        let x = px(readout_x(seconds));
        let grid_line = Bounds::new(origin + point(x, ruler), size(px(1.0), area_height));
        rect(window, grid_line, 0.0, tone(theme::WHITE, 0.045));
        let ruler_line = Bounds::new(origin + point(x, ruler - px(5.0)), size(px(1.0), px(5.0)));
        rect(window, ruler_line, 0.0, rgb(theme::DIVIDER).into());
        if x + px(27.0) <= bounds.size.width {
            let text: SharedString = format!("{seconds:.0}s").into();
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
                .shape_line(text, px(10.0), &[run], None);
            let _ = line.paint(origin + point(x + px(4.0), px(0.0)), ruler, window, cx);
        }
    }

    let cursor = readout_x(time);
    let row_height = f32::from(area_height) / tracks.len().max(1) as f32;
    let sample_stride = 3.0_f32.max(width / 1400.0);
    let span = f64::from(sample_stride / width) * duration;
    for (index, track) in tracks.iter().enumerate() {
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
            let time = f64::from(x / width) * duration;
            if let Some(peak) = track.peak(time, span) {
                let amplitude = (peak * row_height * 0.4).max(1.0);
                let bar = Bounds::new(
                    origin + point(px(x), px(middle - amplitude)),
                    size(px(2.0), px(amplitude * 2.0)),
                );
                let color = tone(
                    TRACK_COLORS[index % TRACK_COLORS.len()],
                    if x <= cursor { 0.9 } else { 0.3 },
                );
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

    let x = px(cursor.min(width - 1.0));
    let color = rgb(theme::BLUE_TRACK).into();
    let line = Bounds::new(
        origin + point(x - px(0.5), ruler - px(6.0)),
        size(px(1.5), area_height + px(6.0)),
    );
    rect(window, line, 0.0, color);
    let cap = Bounds::new(
        origin + point(x - px(4.5), px(4.0)),
        size(px(9.0), px(10.0)),
    );
    rect(window, cap, 2.5, color);
    let mut tip = PathBuilder::fill();
    tip.add_polygon(
        &[
            origin + point(x - px(4.5), px(13.0)),
            origin + point(x + px(4.5), px(13.0)),
            origin + point(x, px(18.5)),
        ],
        true,
    );
    path(window, tip, color);
}
