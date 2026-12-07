use gpui::{
    App, Bounds, FontWeight, PathBuilder, Pixels, Point, SharedString, TextRun, Window, font,
    point, px, rgb, size,
};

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
    let at = |x, y| {
        let x = theme::scaled(x);
        let y = theme::scaled(y);
        center + point(px(x * cos - y * sin), px(x * sin + y * cos))
    };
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
    let mut shadow = PathBuilder::stroke(theme::ui(3.0));
    shadow.add_polygon(&points, true);
    path(window, shadow, tone(theme::CANVAS, 0.78));
    let mut polygon = PathBuilder::fill();
    polygon.add_polygon(&points, true);
    path(window, polygon, rgb(color).into());
    if reverse {
        let badge = center - point(theme::ui(9.0), theme::ui(2.0));
        let radius = theme::scaled(6.0);
        rect(
            window,
            circle(badge, radius),
            radius,
            rgb(theme::WHITE).into(),
        );
        let mut cross = PathBuilder::stroke(theme::ui(1.6));
        let arm = theme::ui(2.4);
        cross.move_to(badge + point(-arm, -arm));
        cross.line_to(badge + point(arm, arm));
        cross.move_to(badge + point(-arm, arm));
        cross.line_to(badge + point(arm, -arm));
        path(window, cross, rgb(REVERSE).into());
    }
}

pub fn paint_tile_numbers(
    window: &mut Window,
    cx: &mut App,
    bounds: Bounds<Pixels>,
    steps: &[Step],
    camera: Camera,
    selected: usize,
) {
    let margin = px(10.0);
    let left = bounds.left() + margin;
    let right = bounds.right() - margin;
    let top = bounds.top() + margin;
    let bottom = bounds.bottom() - margin;
    if left >= right || top >= bottom {
        return;
    }

    let center = bounds.center();
    let mut groups: Vec<(Point<Pixels>, Vec<usize>)> = Vec::new();
    for (floor, step) in steps.iter().enumerate() {
        let pos = center + camera.offset(step.center);
        if pos.x < left || pos.x > right || pos.y < top || pos.y > bottom {
            continue;
        }
        if let Some((_, floors)) = groups.iter_mut().find(|(anchor, _)| {
            let dx = f32::from(anchor.x - pos.x);
            let dy = f32::from(anchor.y - pos.y);
            dx * dx + dy * dy < 100.0
        }) {
            floors.push(floor);
        } else {
            groups.push((pos, vec![floor]));
        }
    }

    let font_size = theme::scaled((camera.scale * 0.2).clamp(9.0, 13.0));
    let pill_height = px(font_size + theme::scaled(4.0));
    let pad_x = theme::ui(4.0);
    let mut draw_group = |pos: Point<Pixels>, floors: &[usize], active: bool| {
        let label: SharedString = match floors {
            [only] => only.to_string(),
            [a, b] => format!("{a}/{b}"),
            [a, b, c] => format!("{a}/{b}/{c}"),
            [first, .., last] => format!("{first}..{last}"),
            [] => return,
        }
        .into();
        let mut text_font = font(theme::MONO);
        text_font.weight = if active {
            FontWeight::SEMIBOLD
        } else {
            FontWeight::MEDIUM
        };
        let run = TextRun {
            len: label.len(),
            font: text_font,
            color: rgb(if active { theme::WHITE } else { theme::BRIGHT }).into(),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let line = window
            .text_system()
            .shape_line(label, px(font_size), &[run], None);
        let pill_width = line.width + pad_x * 2.0;
        let pill = Bounds::new(
            point(pos.x - pill_width / 2.0, pos.y - pill_height / 2.0),
            size(pill_width, pill_height),
        );
        rect(
            window,
            pill,
            theme::scaled(3.5),
            if active {
                tone(theme::BLUE, 0.92)
            } else {
                tone(theme::CANVAS, 0.78)
            },
        );
        let text_origin = point(pos.x - line.width / 2.0, pos.y - pill_height / 2.0);
        let _ = line.paint(text_origin, pill_height, window, cx);
    };

    let mut active_group = None;
    for (pos, floors) in &groups {
        if floors.contains(&selected) {
            active_group = Some((*pos, floors.as_slice()));
        } else {
            draw_group(*pos, floors, false);
        }
    }
    if let Some((pos, floors)) = active_group {
        draw_group(pos, floors, true);
    }
}
