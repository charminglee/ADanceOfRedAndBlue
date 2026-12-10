use std::collections::{BTreeSet, HashMap};

use gpui::{
    App, Bounds, FontWeight, PathBuilder, Pixels, Point, SharedString, TextRun, Window, font,
    point, px, rgb, size,
};

use crate::chart::Step;
use crate::preview::ViewCamera;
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

pub fn project_view(view: ViewCamera, world: [f32; 2], bounds: Bounds<Pixels>) -> Point<Pixels> {
    let dx = world[0] - view.focus[0];
    let dy = -world[1] - view.focus[1];
    let (sin, cos) = view.rotation.to_radians().sin_cos();
    let local_x = cos * dx + sin * dy;
    let local_y = -sin * dx + cos * dy;
    let u = view.origin[0] + (local_x / view.zoom) * view.grid_scale[0];
    let v = view.origin[1] + (local_y / view.zoom) * view.grid_scale[1];
    point(
        bounds.left() + bounds.size.width * u,
        bounds.top() + bounds.size.height * v,
    )
}

pub fn pick_view(
    view: ViewCamera,
    steps: &[Step],
    bounds: Bounds<Pixels>,
    position: Point<Pixels>,
) -> Option<usize> {
    if view.zoom <= 0.0 {
        return None;
    }
    let scale = f32::from(bounds.size.height) * view.grid_scale[1].abs() / view.zoom;
    let mut nearest = None;
    let mut distance = scale * 0.72;
    for (floor, step) in steps.iter().enumerate() {
        let delta = project_view(view, step.center, bounds) - position;
        let candidate = f32::from(delta.x).hypot(f32::from(delta.y));
        if candidate < distance {
            distance = candidate;
            nearest = Some(floor);
        }
    }
    nearest
}

pub fn free_camera_from_view(view: ViewCamera, bounds: Bounds<Pixels>) -> Option<Camera> {
    if view.zoom <= 0.0 || bounds.size.height <= px(0.0) {
        return None;
    }
    let local_x = (0.5 - view.origin[0]) / view.grid_scale[0] * view.zoom;
    let local_y = (0.5 - view.origin[1]) / view.grid_scale[1] * view.zoom;
    let (sin, cos) = view.rotation.to_radians().sin_cos();
    let grid_x = cos * local_x - sin * local_y + view.focus[0];
    let grid_y = sin * local_x + cos * local_y + view.focus[1];
    let scale = (f32::from(bounds.size.height) * view.grid_scale[1].abs() / view.zoom).clamp(24.0, 130.0);
    Some(Camera {
        center: [grid_x, -grid_y],
        scale,
    })
}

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
    view: Option<ViewCamera>,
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
    let active_view = view.filter(|view| view.zoom > 0.0);
    let tile_scale = active_view
        .map(|view| f32::from(bounds.size.height) * view.grid_scale[1].abs() / view.zoom)
        .unwrap_or(camera.scale);
    let mut groups: Vec<(Point<Pixels>, Vec<usize>)> = Vec::new();
    let mut cells: HashMap<(i32, i32), Vec<usize>> = HashMap::new();
    for (floor, step) in steps.iter().enumerate() {
        let pos = match active_view {
            Some(view) => project_view(view, step.center, bounds),
            None => center + camera.offset(step.center),
        };
        if pos.x < left || pos.x > right || pos.y < top || pos.y > bottom {
            continue;
        }
        let px_x = f32::from(pos.x);
        let px_y = f32::from(pos.y);
        let cell_x = (px_x / 10.0).floor() as i32;
        let cell_y = (px_y / 10.0).floor() as i32;
        let mut matched_group = None;
        'search: for dy in -1..=1 {
            for dx in -1..=1 {
                if let Some(indices) = cells.get(&(cell_x + dx, cell_y + dy)) {
                    for &group_idx in indices {
                        let anchor = groups[group_idx].0;
                        let dx = f32::from(anchor.x) - px_x;
                        let dy = f32::from(anchor.y) - px_y;
                        if dx * dx + dy * dy < 100.0 {
                            matched_group = Some(group_idx);
                            break 'search;
                        }
                    }
                }
            }
        }
        if let Some(group_idx) = matched_group {
            groups[group_idx].1.push(floor);
        } else {
            let group_idx = groups.len();
            groups.push((pos, vec![floor]));
            cells.entry((cell_x, cell_y)).or_default().push(group_idx);
        }
    }

    let font_size = theme::scaled((tile_scale * 0.2).clamp(9.0, 13.0));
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

pub fn pick_in_rect(
    steps: &[Step],
    bounds: Bounds<Pixels>,
    camera: Camera,
    view: Option<ViewCamera>,
    selection_rect: Bounds<Pixels>,
) -> Vec<usize> {
    let active_view = view.filter(|view| view.zoom > 0.0);
    let center = bounds.center();
    let mut result = Vec::new();
    for (floor, step) in steps.iter().enumerate() {
        let pos = match active_view {
            Some(view) => project_view(view, step.center, bounds),
            None => center + camera.offset(step.center),
        };
        if selection_rect.contains(&pos) {
            result.push(floor);
        }
    }
    result
}

fn track_round_factor(short_angle: f32) -> f32 {
    let t = if short_angle < 0.087_266_46 {
        1.0
    } else if short_angle < 0.523_598_8 {
        let k = ((short_angle - 0.087_266_46) / 0.436_332_3).sqrt();
        1.0 + (0.83 - 1.0) * k
    } else if short_angle < 0.785_398_2 {
        let k = (short_angle - 0.523_598_8) / 0.261_799_4;
        0.83 + (0.77 - 0.83) * k
    } else if short_angle < 1.570_796_4 {
        let k = ((short_angle - 0.785_398_2) / 0.785_398_2).max(1e-6).powf(0.7);
        0.77 + (0.15 - 0.77) * k
    } else if short_angle < 2.094_395_2 {
        let k = ((short_angle - 1.570_796_4) / 0.523_598_8).sqrt();
        0.15 * (1.0 - k)
    } else {
        0.0
    };
    if t < 0.001 { 0.0 } else { t }
}

fn dir_vec(deg: f64) -> [f32; 2] {
    let rad = (deg as f32).to_radians();
    [rad.cos(), rad.sin()]
}

fn tile_outline_local(steps: &[Step], floor: usize) -> Vec<[f32; 2]> {
    const BASE_HALF_LENGTH: f32 = 0.5;
    const HALF_LENGTH: f32 = 0.525;
    const HALF_WIDTH: f32 = 0.285;

    let step = &steps[floor];
    let midspin = step.midspin;
    let d1 = dir_vec(step.direction);
    let d0 = if floor > 0 {
        let entry = dir_vec(steps[floor - 1].direction);
        [-entry[0], -entry[1]]
    } else if midspin {
        d1
    } else {
        [-d1[0], -d1[1]]
    };

    let cos_theta = (d0[0] * d1[0] + d0[1] * d1[1]).clamp(-1.0, 1.0);
    if cos_theta < -0.99999 {
        let n = [-d0[1], d0[0]];
        return vec![
            [d0[0] * HALF_LENGTH + n[0] * HALF_WIDTH, d0[1] * HALF_LENGTH + n[1] * HALF_WIDTH],
            [-d0[0] * HALF_LENGTH + n[0] * HALF_WIDTH, -d0[1] * HALF_LENGTH + n[1] * HALF_WIDTH],
            [-d0[0] * HALF_LENGTH - n[0] * HALF_WIDTH, -d0[1] * HALF_LENGTH - n[1] * HALF_WIDTH],
            [d0[0] * HALF_LENGTH - n[0] * HALF_WIDTH, d0[1] * HALF_LENGTH - n[1] * HALF_WIDTH],
        ];
    }

    if cos_theta > 0.99999 {
        let n = [-d0[1], d0[0]];
        let shift = BASE_HALF_LENGTH / 12.0;
        let short_len = BASE_HALF_LENGTH * (2.0 / 3.0) + 0.015;
        let to_local = |x: f32, y: f32| -> [f32; 2] {
            let sx = x - shift;
            [d0[0] * sx + n[0] * y, d0[1] * sx + n[1] * y]
        };
        if midspin {
            return vec![
                to_local(-HALF_WIDTH, 0.0),
                to_local(0.0, HALF_WIDTH),
                to_local(short_len, HALF_WIDTH),
                to_local(short_len, -HALF_WIDTH),
                to_local(0.0, -HALF_WIDTH),
            ];
        }
        let mut pts = Vec::with_capacity(12);
        const ARC_SEGS: usize = 8;
        for i in 0..=ARC_SEGS {
            let a = std::f32::consts::FRAC_PI_2
                + std::f32::consts::PI * (i as f32 / ARC_SEGS as f32);
            pts.push(to_local(a.cos() * HALF_WIDTH, a.sin() * HALF_WIDTH));
        }
        pts.push(to_local(short_len, -HALF_WIDTH));
        pts.push(to_local(short_len, HALF_WIDTH));
        return pts;
    }

    let bx = d0[0] + d1[0];
    let by = d0[1] + d1[1];
    let blen = bx.hypot(by).max(1e-6);
    let bisector = [bx / blen, by / blen];
    let perp = [-bisector[1], bisector[0]];

    let c = (d0[0] * bisector[0] + d0[1] * bisector[1]).clamp(0.0, 1.0);
    let s = (1.0 - c * c).max(0.0).sqrt().max(1e-6);
    let t = track_round_factor(2.0 * s.atan2(c));
    let dc = (1.0 - t) * HALF_WIDTH / s;
    let radius = t * HALF_WIDTH;

    let u1 = [c, s];
    let n1 = [-s, c];
    let u0 = [c, -s];
    let m0 = [s, c];

    let mut upper: Vec<[f32; 2]> = Vec::with_capacity(12);
    if radius > 1e-4 {
        let end_angle = c.atan2(-s);
        const ARC_SEGS: usize = 6;
        for i in 0..=ARC_SEGS {
            let frac = i as f32 / ARC_SEGS as f32;
            let a = std::f32::consts::PI + (end_angle - std::f32::consts::PI) * frac;
            upper.push([-dc + radius * a.cos(), radius * a.sin()]);
        }
    } else {
        upper.push([-dc, 0.0]);
    }
    upper.push([
        u1[0] * HALF_LENGTH + n1[0] * HALF_WIDTH,
        u1[1] * HALF_LENGTH + n1[1] * HALF_WIDTH,
    ]);
    if s * HALF_LENGTH >= c * HALF_WIDTH {
        upper.push([
            u1[0] * HALF_LENGTH - n1[0] * HALF_WIDTH,
            u1[1] * HALF_LENGTH - n1[1] * HALF_WIDTH,
        ]);
        upper.push([HALF_WIDTH / s, 0.0]);
    } else {
        let denom = (c * c - s * s).max(1e-6);
        let h = (HALF_WIDTH - 2.0 * s * c * HALF_LENGTH) / denom;
        upper.push([
            u1[0] * HALF_LENGTH + n1[0] * h,
            u1[1] * HALF_LENGTH + n1[1] * h,
        ]);
        upper.push([
            u0[0] * HALF_LENGTH + m0[0] * HALF_WIDTH,
            u0[1] * HALF_LENGTH + m0[1] * HALF_WIDTH,
        ]);
        upper.push([HALF_LENGTH / c.max(1e-6), 0.0]);
    }

    let mut poly = Vec::with_capacity(upper.len() * 2);
    for &[qx, qy] in &upper {
        poly.push([
            bisector[0] * qx + perp[0] * qy,
            bisector[1] * qx + perp[1] * qy,
        ]);
    }
    for &[qx, qy] in upper.iter().rev() {
        if qy.abs() > 1e-4 {
            poly.push([
                bisector[0] * qx - perp[0] * qy,
                bisector[1] * qx - perp[1] * qy,
            ]);
        }
    }
    poly
}

fn ensure_ccw(poly: &mut [[f32; 2]]) {
    let mut area2 = 0.0_f32;
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        area2 += a[0] * b[1] - b[0] * a[1];
    }
    if area2 < 0.0 {
        poly.reverse();
    }
}

fn poly_aabb(poly: &[[f32; 2]]) -> [f32; 4] {
    let mut min_x = f32::INFINITY;
    let mut min_y = f32::INFINITY;
    let mut max_x = f32::NEG_INFINITY;
    let mut max_y = f32::NEG_INFINITY;
    for &[x, y] in poly {
        min_x = min_x.min(x);
        min_y = min_y.min(y);
        max_x = max_x.max(x);
        max_y = max_y.max(y);
    }
    [min_x, min_y, max_x, max_y]
}

fn aabb_overlap(a: [f32; 4], b: [f32; 4], eps: f32) -> bool {
    a[0] <= b[2] + eps && a[2] >= b[0] - eps && a[1] <= b[3] + eps && a[3] >= b[1] - eps
}

fn point_in_polygon(p: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let mut inside = false;
    let n = poly.len();
    let (px, py) = (p[0], p[1]);
    let mut j = n - 1;
    for i in 0..n {
        let (xi, yi) = (poly[i][0], poly[i][1]);
        let (xj, yj) = (poly[j][0], poly[j][1]);
        let intersects = ((yi > py) != (yj > py))
            && (px < (xj - xi) * (py - yi) / (yj - yi) + xi);
        if intersects {
            inside = !inside;
        }
        j = i;
    }
    inside
}

fn segment_intersection_t(a: [f32; 2], b: [f32; 2], c: [f32; 2], d: [f32; 2]) -> Option<f32> {
    let r = [b[0] - a[0], b[1] - a[1]];
    let s = [d[0] - c[0], d[1] - c[1]];
    let denom = r[0] * s[1] - r[1] * s[0];
    if denom.abs() < 1e-7 {
        return None;
    }
    let qp = [c[0] - a[0], c[1] - a[1]];
    let t = (qp[0] * s[1] - qp[1] * s[0]) / denom;
    let u = (qp[0] * r[1] - qp[1] * r[0]) / denom;
    if (-1e-5..=1.0 + 1e-5).contains(&t) && (-1e-5..=1.0 + 1e-5).contains(&u) {
        Some(t.clamp(0.0, 1.0))
    } else {
        None
    }
}

fn on_same_oriented_edge(mid: [f32; 2], normal: [f32; 2], poly: &[[f32; 2]]) -> bool {
    let n = poly.len();
    for i in 0..n {
        let a = poly[i];
        let b = poly[(i + 1) % n];
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let len = dx.hypot(dy);
        if len < 1e-6 {
            continue;
        }
        let onx = dy / len;
        let ony = -dx / len;
        if onx * normal[0] + ony * normal[1] < 0.99 {
            continue;
        }
        let px = mid[0] - a[0];
        let py = mid[1] - a[1];
        let proj = (px * dx + py * dy) / (len * len);
        if !(-1e-3..=1.0 + 1e-3).contains(&proj) {
            continue;
        }
        let dist = (px * onx + py * ony).abs();
        if dist < 2e-3 {
            return true;
        }
    }
    false
}

fn extract_union_boundary_polylines(polys: &[Vec<[f32; 2]>]) -> Vec<Vec<[f32; 2]>> {
    let aabbs: Vec<[f32; 4]> = polys.iter().map(|p| poly_aabb(p)).collect();
    let mut segments: Vec<([f32; 2], [f32; 2])> = Vec::new();
    let mut splits: Vec<f32> = Vec::with_capacity(16);

    for (i, poly) in polys.iter().enumerate() {
        let n = poly.len();
        if n < 3 {
            continue;
        }
        let neighbors: Vec<usize> = (0..polys.len())
            .filter(|&j| j != i && aabb_overlap(aabbs[i], aabbs[j], 1e-3))
            .collect();

        for e in 0..n {
            let a = poly[e];
            let b = poly[(e + 1) % n];
            let dx = b[0] - a[0];
            let dy = b[1] - a[1];
            let len = dx.hypot(dy);
            if len < 1e-5 {
                continue;
            }
            if neighbors.is_empty() {
                segments.push((a, b));
                continue;
            }
            let seg_box = [a[0].min(b[0]), a[1].min(b[1]), a[0].max(b[0]), a[1].max(b[1])];
            let out_normal = [dy / len, -dx / len];
            splits.clear();
            splits.push(0.0);
            splits.push(1.0);
            for &j in &neighbors {
                if !aabb_overlap(seg_box, aabbs[j], 1e-3) {
                    continue;
                }
                let other = &polys[j];
                let m = other.len();
                for k in 0..m {
                    if let Some(t) =
                        segment_intersection_t(a, b, other[k], other[(k + 1) % m])
                    {
                        splits.push(t);
                    }
                }
            }
            splits.sort_by(f32::total_cmp);
            let mut deduped: Vec<f32> = Vec::with_capacity(splits.len());
            for &t in &splits {
                if deduped.last().is_none_or(|&prev| (t - prev) > 1e-4) {
                    deduped.push(t);
                }
            }
            for win in deduped.windows(2) {
                let (t0, t1) = (win[0], win[1]);
                if (t1 - t0) * len < 1e-4 {
                    continue;
                }
                let tm = 0.5 * (t0 + t1);
                let mid = [a[0] + dx * tm, a[1] + dy * tm];
                let probe = [mid[0] + out_normal[0] * 3e-4, mid[1] + out_normal[1] * 3e-4];
                let mut hidden = false;
                for &j in &neighbors {
                    if !aabb_overlap(
                        [mid[0], mid[1], mid[0], mid[1]],
                        aabbs[j],
                        3e-3,
                    ) {
                        continue;
                    }
                    let other = &polys[j];
                    if point_in_polygon(probe, other)
                        || (j < i && on_same_oriented_edge(mid, out_normal, other))
                    {
                        hidden = true;
                        break;
                    }
                }
                if !hidden {
                    let p0 = [a[0] + dx * t0, a[1] + dy * t0];
                    let p1 = [a[0] + dx * t1, a[1] + dy * t1];
                    segments.push((p0, p1));
                }
            }
        }
    }

    // 将首尾相接的外轮廓线段拼接成连续折线/闭合环，使蚂蚁线流动连贯。
    const SNAP_SQ: f32 = 4e-4;
    let mut used = vec![false; segments.len()];
    let mut polylines: Vec<Vec<[f32; 2]>> = Vec::new();
    for start_idx in 0..segments.len() {
        if used[start_idx] {
            continue;
        }
        used[start_idx] = true;
        let (a, b) = segments[start_idx];
        let mut chain = vec![a, b];

        loop {
            let tail = *chain.last().unwrap();
            let mut best = None;
            let mut best_d2 = SNAP_SQ;
            for (idx, &(sa, _)) in segments.iter().enumerate() {
                if used[idx] {
                    continue;
                }
                let d2 = (sa[0] - tail[0]).powi(2) + (sa[1] - tail[1]).powi(2);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best = Some(idx);
                }
            }
            if let Some(idx) = best {
                used[idx] = true;
                chain.push(segments[idx].1);
            } else {
                break;
            }
        }

        loop {
            let head = chain[0];
            let mut best = None;
            let mut best_d2 = SNAP_SQ;
            for (idx, &(_, sb)) in segments.iter().enumerate() {
                if used[idx] {
                    continue;
                }
                let d2 = (sb[0] - head[0]).powi(2) + (sb[1] - head[1]).powi(2);
                if d2 < best_d2 {
                    best_d2 = d2;
                    best = Some(idx);
                }
            }
            if let Some(idx) = best {
                used[idx] = true;
                chain.insert(0, segments[idx].0);
            } else {
                break;
            }
        }

        polylines.push(chain);
    }
    polylines
}

pub fn paint_selection_outline(
    window: &mut Window,
    bounds: Bounds<Pixels>,
    steps: &[Step],
    camera: Camera,
    view: Option<ViewCamera>,
    selected_floors: &BTreeSet<usize>,
    _primary: usize,
    phase: f32,
) {
    if selected_floors.is_empty() {
        return;
    }
    let center = bounds.center();
    let active_view = view.filter(|view| view.zoom > 0.0);
    let tile_scale = active_view
        .map(|view| f32::from(bounds.size.height) * view.grid_scale[1].abs() / view.zoom)
        .unwrap_or(camera.scale);

    let pad = px(tile_scale * 2.5);
    let min_x = bounds.left() - pad;
    let max_x = bounds.right() + pad;
    let min_y = bounds.top() - pad;
    let max_y = bounds.bottom() + pad;

    let mut world_polys: Vec<Vec<[f32; 2]>> = Vec::new();
    for &floor in selected_floors {
        let Some(step) = steps.get(floor) else {
            continue;
        };
        let pos = match active_view {
            Some(view) => project_view(view, step.center, bounds),
            None => center + camera.offset(step.center),
        };
        if pos.x < min_x || pos.x > max_x || pos.y < min_y || pos.y > max_y {
            continue;
        }
        let mut poly: Vec<[f32; 2]> = tile_outline_local(steps, floor)
            .into_iter()
            .map(|[lx, ly]| [step.center[0] + lx, -step.center[1] + ly])
            .collect();
        ensure_ccw(&mut poly);
        world_polys.push(poly);
    }
    if world_polys.is_empty() {
        return;
    }

    let polylines = extract_union_boundary_polylines(&world_polys);
    let dash = theme::scaled(5.0).max(3.5);
    let gap = theme::scaled(4.5).max(3.0);

    for chain in polylines {
        if chain.len() < 2 {
            continue;
        }
        let screen_pts: Vec<Point<Pixels>> = chain
            .into_iter()
            .map(|[wx, wy]| {
                let world = [wx, -wy];
                match active_view {
                    Some(view) => project_view(view, world, bounds),
                    None => center + camera.offset(world),
                }
            })
            .collect();

        let mut backdrop = PathBuilder::stroke(px(2.6));
        backdrop.move_to(screen_pts[0]);
        for &pt in &screen_pts[1..] {
            backdrop.line_to(pt);
        }
        path(window, backdrop, tone(theme::CANVAS, 0.72));

        paint_marching_ants_polyline(
            window,
            &screen_pts,
            phase,
            dash,
            gap,
            px(1.6),
            rgb(theme::WHITE).into(),
        );
    }
}

fn paint_marching_ants_polyline(
    window: &mut Window,
    pts: &[Point<Pixels>],
    phase: f32,
    dash: f32,
    gap: f32,
    stroke_width: Pixels,
    color: gpui::Hsla,
) {
    if pts.len() < 2 {
        return;
    }
    let period = (dash + gap).max(1.0);
    let mut builder = PathBuilder::stroke(stroke_width);
    let mut dist_so_far = 0.0_f32;
    for win in pts.windows(2) {
        let a = win[0];
        let b = win[1];
        let ax = f32::from(a.x);
        let ay = f32::from(a.y);
        let bx = f32::from(b.x);
        let by = f32::from(b.y);
        let seg_len = (bx - ax).hypot(by - ay);
        if seg_len <= 1e-3 {
            continue;
        }
        let inv_len = 1.0 / seg_len;
        let seg_start = dist_so_far;
        let seg_end = dist_so_far + seg_len;
        let first_k = ((seg_start - phase) / period).floor() as i32 - 1;
        let last_k = ((seg_end - phase) / period).ceil() as i32 + 1;
        for k in first_k..=last_k {
            let d0 = (k as f32 * period + phase).max(seg_start);
            let d1 = (k as f32 * period + phase + dash).min(seg_end);
            if d1 > d0 + 0.1 {
                let t0 = (d0 - seg_start) * inv_len;
                let t1 = (d1 - seg_start) * inv_len;
                builder.move_to(point(
                    px(ax + (bx - ax) * t0),
                    px(ay + (by - ay) * t0),
                ));
                builder.line_to(point(
                    px(ax + (bx - ax) * t1),
                    px(ay + (by - ay) * t1),
                ));
            }
        }
        dist_so_far = seg_end;
    }
    path(window, builder, color);
}

pub fn paint_selection_box(window: &mut Window, selection_rect: Bounds<Pixels>) {
    if selection_rect.size.width <= px(1.0) || selection_rect.size.height <= px(1.0) {
        return;
    }
    rect(
        window,
        selection_rect,
        0.0,
        tone(theme::BLUE, 0.14),
    );
    let l = selection_rect.left();
    let r = selection_rect.right();
    let t = selection_rect.top();
    let b = selection_rect.bottom();
    let corners = [point(l, t), point(r, t), point(r, b), point(l, b)];
    let mut border = PathBuilder::stroke(px(1.2));
    border.add_polygon(&corners, true);
    path(window, border, tone(theme::BLUE_TEXT, 0.85));
}
