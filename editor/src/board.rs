use gpui::{Bounds, PathBuilder, Pixels, Point, Window, point, px, rgb, size};

use crate::chart::Step;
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

fn circle(center: Point<Pixels>, radius: f32) -> Bounds<Pixels> {
    let radius = px(radius);
    Bounds::new(
        center - point(radius, radius),
        size(2.0 * radius, 2.0 * radius),
    )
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
