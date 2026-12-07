use std::f32::consts::{PI, TAU};

use gpui::{
    BorderStyle, Bounds, BoxShadow, Hsla, PathBuilder, Pixels, Point, Rgba, Window, point, px,
    quad, rgb, size,
};

use crate::chart::{Badge, Step};
use crate::theme::{self, path, rect, tone};

pub const DIRECTIONS: [(char, u16); 8] = [
    ('D', 0),
    ('E', 45),
    ('W', 90),
    ('Q', 135),
    ('A', 180),
    ('Z', 225),
    ('S', 270),
    ('C', 315),
];

const TILE: u32 = 0xd6b372;
const CURRENT: u32 = 0xf0d7a0;
const SELECTED: u32 = 0x28c866;
const SELECTED_EDGE: u32 = 0xd6ffe6;
const REVERSE: u32 = 0xe13244;

#[derive(Clone, Copy)]
pub struct Camera {
    pub center: [f32; 2],
    pub scale: f32,
}

impl Camera {
    pub fn offset(self, world: [f32; 2]) -> Point<Pixels> {
        point(
            px((world[0] - self.center[0]) * self.scale),
            px((world[1] - self.center[1]) * self.scale),
        )
    }

    pub fn pick(
        self,
        steps: &[Step],
        bounds: Bounds<Pixels>,
        position: Point<Pixels>,
    ) -> Option<usize> {
        let position = position - bounds.center();
        let mut nearest = None;
        let mut distance = self.scale * 0.72;
        for (floor, step) in steps.iter().enumerate() {
            let delta = self.offset(step.center) - position;
            let candidate = f32::from(delta.x).hypot(f32::from(delta.y));
            if candidate < distance {
                distance = candidate;
                nearest = Some(floor);
            }
        }
        nearest
    }
}

pub fn paint(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    camera: Camera,
    steps: &[Step],
    current: usize,
    time: f64,
    selected: Option<usize>,
) {
    let center = bounds.center();
    let scale = camera.scale;
    if scale >= 26.0 {
        let anchor = center + camera.offset([0.0, 0.0]) - bounds.origin;
        let mut x = f32::from(anchor.x).rem_euclid(scale);
        while px(x) < bounds.size.width {
            let mut y = f32::from(anchor.y).rem_euclid(scale);
            while px(y) < bounds.size.height {
                let dot = Bounds::new(
                    bounds.origin + point(px(x.round()), px(y.round())),
                    size(px(1.0), px(1.0)),
                );
                rect(window, dot, 0.0, tone(theme::WHITE, 0.08));
                y += scale;
            }
            x += scale;
        }
    }

    for (floor, step) in steps.iter().enumerate().rev() {
        let at = center + camera.offset(step.center);
        if !bounds.dilate(px(scale)).contains(&at) {
            continue;
        }
        let selected = selected == Some(floor);
        draw_tile(window, at, scale, step, floor == current, selected);
        if let Some(event) = step.icon {
            draw_event(window, at, (scale * 0.2).max(9.5), event);
        }
    }

    let step = &steps[current];
    let swept = step.swept_angle(time);
    let pivot = center + camera.offset(step.center);
    let angle = (swept * step.clockwise - step.heading).to_radians() as f32;
    let moving = circular_point(pivot, scale, angle);
    let (pivot_color, moving_color) = if current.is_multiple_of(2) {
        (theme::ORB_RED, theme::ORB_BLUE)
    } else {
        (theme::ORB_BLUE, theme::ORB_RED)
    };
    let orbit = PathBuilder::stroke(px(1.3)).dash_array(&[px(4.0), px(5.0)]);
    draw_arc(
        window,
        orbit,
        pivot,
        scale,
        0.0..TAU,
        tone(theme::BRIGHT, 0.22),
    );
    let trail = swept.to_radians().min(0.6) as f32;
    if trail > 0.02 {
        let tail = angle - step.clockwise as f32 * trail;
        draw_arc(
            window,
            PathBuilder::stroke(px((scale * 0.12).max(3.5))),
            pivot,
            scale,
            tail..angle,
            tone(moving_color, 0.38),
        );
    }
    let radius = (scale * 0.21).max(8.5);
    draw_planet(window, pivot, radius, pivot_color);
    draw_planet(window, moving, radius, moving_color);
}

fn draw_tile(
    window: &mut Window,
    center: Point<Pixels>,
    scale: f32,
    step: &Step,
    current: bool,
    selected: bool,
) {
    let angle = if step.midspin {
        step.incoming
    } else {
        step.direction
    };
    let (sin, cos) = (-(angle as f32)).to_radians().sin_cos();
    let local = |x: f32, y: f32| center + point(px(x * cos - y * sin), px(x * sin + y * cos));
    let width = scale * 0.52;
    let (fill, stroke, stroke_width) = if selected {
        (SELECTED, tone(SELECTED_EDGE, 1.0), 2.0)
    } else if step.midspin {
        (theme::BLUE_TRACK, tone(theme::CANVAS, 1.0), 1.5)
    } else {
        (
            if current { CURRENT } else { TILE },
            tone(0x140f08, 0.78),
            1.25,
        )
    };
    let shape = |mut builder: PathBuilder| {
        if step.midspin {
            builder.move_to(local(scale * 0.36, 0.0));
            builder.line_to(local(-scale * 0.22, -width * 0.56));
            builder.line_to(local(-scale * 0.22, width * 0.56));
        } else {
            let left = -width * 0.46;
            let right = left + scale * 0.94;
            let edge = width * 0.5;
            let r = 5.0_f32.min(edge);
            builder.move_to(local(left + r, -edge));
            builder.line_to(local(right - r, -edge));
            builder.curve_to(local(right, -edge + r), local(right, -edge));
            builder.line_to(local(right, edge - r));
            builder.curve_to(local(right - r, edge), local(right, edge));
            builder.line_to(local(left + r, edge));
            builder.curve_to(local(left, edge - r), local(left, edge));
            builder.line_to(local(left, -edge + r));
            builder.curve_to(local(left + r, -edge), local(left, -edge));
        }
        builder.close();
        builder
    };
    path(window, shape(PathBuilder::fill()), rgb(fill).into());
    path(window, shape(PathBuilder::stroke(px(stroke_width))), stroke);
}

fn draw_event(window: &mut Window, center: Point<Pixels>, radius: f32, event: Badge) {
    window.paint_quad(quad(
        circle(center, radius),
        px(radius),
        rgb(theme::WINDOW),
        px(1.0),
        tone(theme::WHITE, 0.18),
        BorderStyle::default(),
    ));
    let s = radius * 0.52;
    let at = |x, y| center + point(px(s * x), px(s * y));
    match event {
        Badge::Checkpoint => {
            let color = rgb(theme::GREEN).into();
            let mut pole = PathBuilder::stroke(px(1.6));
            pole.move_to(at(-0.55, 0.85));
            pole.line_to(at(-0.55, -0.85));
            path(window, pole, color);
            let mut flag = PathBuilder::fill();
            flag.add_polygon(&[at(-0.55, -0.85), at(0.85, -0.35), at(-0.55, 0.18)], true);
            path(window, flag, color);
        }
        Badge::Speed(faster) => {
            let (dir, color) = if faster {
                (1.0, 0xff3865)
            } else {
                (-1.0, theme::BLUE_TRACK)
            };
            let mut chevrons = PathBuilder::stroke(px(1.8));
            for x in [-0.32, 0.32] {
                chevrons.move_to(at(x - dir * 0.28, -0.52));
                chevrons.line_to(at(x + dir * 0.28, 0.0));
                chevrons.line_to(at(x - dir * 0.28, 0.52));
            }
            path(window, chevrons, rgb(color).into());
        }
        Badge::Twirl => {
            for start in [-0.8, 0.2] {
                let sweep = start * PI..(start + 0.95) * PI;
                draw_arc(
                    window,
                    PathBuilder::stroke(px(1.75)),
                    center,
                    s * 0.72,
                    sweep,
                    rgb(0xb780ff).into(),
                );
            }
        }
        Badge::Pause => {
            for x in [-0.55, 0.17] {
                let bounds = Bounds::new(at(x, -0.575), size(px(s * 0.38), px(s * 1.15)));
                rect(window, bounds, 1.0, rgb(0xfcff4d).into());
            }
        }
    }
}

fn draw_arc(
    window: &mut Window,
    mut builder: PathBuilder,
    center: Point<Pixels>,
    radius: f32,
    sweep: std::ops::Range<f32>,
    color: Hsla,
) {
    let span = sweep.end - sweep.start;
    let segments = (span.abs() * radius / 5.0).ceil().max(4.0) as u32;
    builder.move_to(circular_point(center, radius, sweep.start));
    for i in 1..=segments {
        builder.line_to(circular_point(
            center,
            radius,
            sweep.start + span * i as f32 / segments as f32,
        ));
    }
    path(window, builder, color);
}

fn circular_point(center: Point<Pixels>, radius: f32, angle: f32) -> Point<Pixels> {
    let (sin, cos) = angle.sin_cos();
    center + point(px(cos * radius), px(sin * radius))
}

fn circle(center: Point<Pixels>, radius: f32) -> Bounds<Pixels> {
    let r = px(radius);
    Bounds::new(center - point(r, r), size(2.0 * r, 2.0 * r))
}

fn draw_planet(window: &mut Window, center: Point<Pixels>, radius: f32, color: u32) {
    window.paint_shadows(
        circle(center, radius),
        px(radius).into(),
        &[BoxShadow {
            color: tone(color, 0.84),
            offset: point(px(0.0), px(0.0)),
            blur_radius: px(14.0),
            spread_radius: px(0.0),
        }],
    );
    let edge = if color == theme::ORB_RED {
        0xb31224
    } else {
        0x1264b5
    };
    for band in (0..=24).rev() {
        let t = band as f32 / 24.0;
        let inner = radius * (0.13 + 0.87 * t);
        let shift = -radius * (1.0 - t) * 0.3;
        let fill = if t > 0.28 {
            mix(color, edge, (t - 0.28) / 0.72)
        } else {
            mix(theme::WHITE, color, t / 0.28)
        };
        rect(
            window,
            circle(center + point(px(shift), px(shift)), inner),
            inner,
            fill.into(),
        );
    }
}

fn mix(from: u32, to: u32, ratio: f32) -> Rgba {
    let (from, to) = (rgb(from), rgb(to));
    Rgba {
        r: from.r + (to.r - from.r) * ratio,
        g: from.g + (to.g - from.g) * ratio,
        b: from.b + (to.b - from.b) * ratio,
        a: 1.0,
    }
}

pub fn paint_direction(window: &mut Window, bounds: Bounds<Pixels>, angle: u16, reverse: bool) {
    let center = bounds.center();
    let (sin, cos) = (90.0 - f32::from(angle)).to_radians().sin_cos();
    let at = |x, y| center + point(px(x * cos - y * sin), px(x * sin + y * cos));
    let points = [
        at(-15.2, -22.0),
        at(15.2, -22.0),
        at(19.0, -17.6),
        at(19.0, 4.4),
        at(0.0, 22.0),
        at(-19.0, 4.4),
        at(-19.0, -17.6),
    ];
    let hover = bounds.contains(&window.mouse_position());
    let color = match (reverse, hover) {
        (true, true) => 0xf24355,
        (true, false) => REVERSE,
        (false, true) => 0xc7dcff,
        (false, false) => 0xfafafa,
    };
    let mut shadow = PathBuilder::stroke(px(3.0));
    shadow.add_polygon(&points, true);
    path(window, shadow, tone(theme::CANVAS, 0.78));
    let mut polygon = PathBuilder::fill();
    polygon.add_polygon(&points, true);
    path(window, polygon, rgb(color).into());
    if reverse {
        let badge = center - point(px(9.0), px(2.0));
        rect(window, circle(badge, 6.0), 6.0, rgb(theme::WHITE).into());
        let mut cross = PathBuilder::stroke(px(1.6));
        cross.move_to(badge + point(px(-2.4), px(-2.4)));
        cross.line_to(badge + point(px(2.4), px(2.4)));
        cross.move_to(badge + point(px(-2.4), px(2.4)));
        cross.line_to(badge + point(px(2.4), px(-2.4)));
        path(window, cross, rgb(REVERSE).into());
    }
}
