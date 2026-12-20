//! Orthographic mouse, rolled about its long axis. The shell and the clickable switches
//! share one projection, in units of the keyboard's key pitch.

use super::KeyLight;
use crate::widgets::{GROUND, INK, MUTED, accent_fill, calm, glide, mark_colour, paint_mark};
use eframe::egui::{self, Align2, Color32, FontId, Id, Mesh, Painter, Pos2, Rect, Shape, Stroke, StrokeKind, Ui, vec2};

// Distance from the nose, half-width and crown height. The narrower waist exposes the thumb buttons.
const PROFILE: &[(f32, f32, f32)] = &[
    (0.00, 0.66, 0.20),
    (0.05, 1.00, 0.26),
    (0.15, 1.27, 0.36),
    (0.32, 1.42, 0.44),
    (0.60, 1.50, 0.51),
    (1.05, 1.48, 0.61),
    (1.60, 1.38, 0.71),
    (2.06, 1.30, 0.81),
    (2.45, 1.28, 0.92),
    (3.10, 1.43, 1.03),
    (3.60, 1.56, 1.05),
    (3.95, 1.55, 1.00),
    (4.35, 1.45, 0.88),
    (4.68, 1.25, 0.67),
    (4.94, 0.92, 0.37),
    (5.08, 0.48, 0.17),
    (5.12, 0.00, 0.00),
];
const SPLIT: usize = 7;
const LENGTH: f32 = 5.12;

pub(super) struct Mouse {
    nose: Pos2,
    unit: f32,
    sin: f32,
    cos: f32,
    turn: f32,
}

impl Mouse {
    fn pose(center: Pos2, unit: f32, turn: f32) -> Self {
        let (sin, cos) = (turn * 52.0_f32.to_radians()).sin_cos();
        Self { nose: center - vec2(0.0, LENGTH * unit / 2.0), unit, sin, cos, turn }
    }

    pub(super) fn new(ui: &Ui, center: Pos2, unit: f32, shown: &str) -> Self {
        let id = Id::new("mouse roll");
        let previous = ui.data(|d| d.get_temp::<f32>(id)).unwrap_or_default();
        let pose = Self::pose(center, unit, previous);
        // The thumb switches widen into the shell, never away from the original pointer position.
        let thumb = pose.side(true).union(pose.side(false)).expand(2.0);
        let preview = ["Mouse4", "Mouse5"].iter().any(|name| {
            let key = Id::new(("board", name));
            shown.eq_ignore_ascii_case(name) || ui.memory(|m| m.is_popup_open(key.with("list")) || m.has_focus(key))
        });
        // Keep the side view while moving from a thumb switch to the wheel. Otherwise the
        // wheel would roll away just as the pointer reached it.
        let body = Rect::from_center_size(center, vec2(3.26, LENGTH) * unit);
        let hold = previous > 0.5 && (ui.rect_contains_pointer(body) || ui.memory(|m| m.is_popup_open(Id::new(("board", "Mouse3")).with("list"))));
        let target = preview || ui.rect_contains_pointer(thumb) || hold;
        let turn = if calm() { 0.0 } else { glide(ui.ctx(), id, 0.0, f32::from(target)) };
        Self::pose(center, unit, turn)
    }

    fn project(&self, x: f32, y: f32, z: f32) -> Pos2 {
        self.nose + vec2(x * self.cos + z * self.sin, y) * self.unit
    }

    pub(super) fn side(&self, forward: bool) -> Rect {
        let origin = self.nose + vec2(-1.57, if forward { 2.23 } else { 3.16 }) * self.unit;
        Rect::from_min_size(origin, vec2(0.58 + 0.47 * self.turn, 0.84) * self.unit)
    }

    pub(super) fn wheel(&self) -> Rect {
        // Leave a little room around the visible tread for clicking and dropping.
        let width = 0.46 * self.cos + 0.48 * self.sin;
        Rect::from_center_size(self.project(0.0, 0.99, 0.55), vec2(width, 1.09) * self.unit)
    }

    pub(super) fn button(&self, left: bool) -> Rect {
        let mid = self.wheel().center().x;
        // Use the widest point of the flared shoulder at wheel height, not the narrower waist.
        let (_, width, height) = PROFILE[5];
        let edge = self.project(if left { -width } else { width }, 0.0, height * 0.54).x;
        Rect::from_x_y_ranges(edge.min(mid)..=edge.max(mid), self.nose.y..=self.nose.y + PROFILE[SPLIT].0 * self.unit)
    }

    // Each strip runs from nose to tail. The far half folds behind the crown as the mouse turns.
    fn surface(&self, painter: &Painter, rows: &[(f32, f32, f32)], bands: &[(f32, f32, Color32)], sink: f32) {
        let mut mesh = Mesh::default();
        let stride = bands.len() as u32;
        for &(y, width, height) in rows {
            let mut last = f32::NEG_INFINITY;
            for (column, &(x, z, tint)) in bands.iter().enumerate() {
                let mut p = self.project(x * width, y, z * height - sink);
                p.x = p.x.max(last);
                last = p.x;
                let i = mesh.vertices.len() as u32;
                mesh.colored_vertex(p, tint);
                if i >= stride && column > 0 {
                    mesh.add_triangle(i - stride - 1, i - stride, i);
                    mesh.add_triangle(i - stride - 1, i, i - 1);
                }
            }
        }
        painter.add(egui::Shape::mesh(mesh));
    }

    pub(super) fn paint(&self, painter: &Painter, t: f32, [left, right, wheel, front, back]: [KeyLight; 5]) {
        // Zoom only the drawing. Pin the area of interest, keeping the armature used for
        // clicks and drops independent of the changing magnification.
        let nose = left.zoom.max(right.zoom).max(wheel.zoom);
        let thumb = front.zoom.max(back.zoom);
        let zoom = nose.max(thumb);
        let scale = 1.0 + 0.18 * zoom;
        let anchor = vec2((right.zoom - left.zoom) * 0.75 - 0.82 * thumb + 0.55 * self.sin * wheel.zoom, 2.56 * zoom - 1.40 * nose + 0.38 * thumb);
        let view = Self { nose: self.nose - anchor * (0.18 * self.unit), unit: self.unit * scale, ..*self };
        view.shell(painter, t);
        view.paint_button(painter, true, left);
        view.paint_button(painter, false, right);
        view.paint_wheel(painter, wheel, t);
        view.paint_thumb(painter, true, front);
        view.paint_thumb(painter, false, back);
    }

    fn shell(&self, painter: &Painter, t: f32) {
        let shadow = egui::epaint::Shadow { offset: [0, 5], blur: 12, spread: 0, color: Color32::from_black_alpha(175) };
        let footprint = Rect::from_center_size(self.nose + vec2(0.0, 2.6) * self.unit, vec2(2.74, 4.85) * self.unit);
        painter.add(shadow.as_shape(footprint, 1.3 * self.unit));
        let accent = mark_colour(0.4, 0.5, t);
        let graphite = |v| Color32::from_rgb(v, v, v + 8);
        // Matte lower chassis, a thin illuminated seam, then the arched palm.
        self.surface(
            painter,
            PROFILE,
            &[
                (-0.92, -1.14, graphite(8)),
                (-0.99, -0.92, graphite(35)),
                (-1.0, -0.83, graphite(15)),
                (-1.0, -0.64, graphite(31)),
                (-1.0, 0.02, graphite(43)),
                (-0.95, 0.35, graphite(18)),
                (-0.94, 0.39, graphite(12).lerp_to_gamma(accent, 0.68)),
                (-0.92, 0.43, graphite(12)),
                (0.0, 0.95, graphite(9)),
                (0.95, 0.35, graphite(11)),
                (1.0, 0.0, graphite(24)),
                (0.94, -0.6, graphite(9)),
            ],
            0.0,
        );
        self.surface(
            painter,
            &PROFILE[SPLIT..],
            &[
                (-0.92, 0.46, graphite(15)),
                (-0.88, 0.60, graphite(42)),
                (-0.78, 0.73, graphite(24)),
                (-0.74, 0.77, graphite(11)),
                (-0.71, 0.79, graphite(66)),
                (-0.54, 0.88, graphite(53)),
                (-0.12, 1.00, graphite(37)),
                (0.47, 0.93, graphite(29)),
                (0.71, 0.79, graphite(25)),
                (0.74, 0.77, graphite(9)),
                (0.85, 0.64, graphite(33)),
                (0.92, 0.46, graphite(14)),
            ],
            0.0,
        );
        // Recessed light pipes follow the two outer edges of the palm shell.
        for side in [-1.0, 1.0] {
            let visibility = if side < 0.0 { 1.0 } else { 1.0 - self.turn };
            let rail: Vec<_> = PROFILE[SPLIT + 1..PROFILE.len() - 1].iter().map(|&(y, w, h)| self.project(side * 0.88 * w, y, 0.60 * h)).collect();
            let color = mark_colour(0.5 + 0.38 * side, 0.55, t).gamma_multiply(visibility);
            painter.add(Shape::line(rail.clone(), Stroke::new(0.16 * self.unit, color.gamma_multiply(0.13))));
            painter.add(Shape::line(rail, Stroke::new((0.043 * self.unit).max(1.0), color.gamma_multiply(0.85))));
        }
        // Grip ribs become visible above the thumb switches as the side faces the viewer.
        if self.turn > 0.0 {
            for row in 0..6 {
                let y = 1.2 + row as f32 * 0.14;
                let rib = [self.project(-1.36, y, -0.41), self.project(-1.36, y - 0.08, 0.08)];
                painter.line_segment(rib, Stroke::new(1.0_f32, Color32::BLACK.gamma_multiply(self.turn * 0.65)));
            }
        }
        let logo = Rect::from_center_size(self.project(0.0, 3.70, 1.02), vec2(self.cos, 1.0) * (1.12 * self.unit));
        paint_mark(painter, logo, t, 1.0, None);
    }

    fn paint_button(&self, painter: &Painter, left: bool, light: KeyLight) {
        let color = |v| {
            Color32::from_rgb(v, v, v + 7).lerp_to_gamma(light.glow, 0.32 * light.hover).lerp_to_gamma(light.glow.lerp_to_gamma(INK, 0.44), light.lit)
        };
        let mut bands = [(0.055, 1.0, color(37)), (0.42, 0.94, color(51)), (0.76, 0.76, color(72)), (0.81, 0.72, color(46)), (0.96, 0.41, color(20))];
        if left {
            bands.reverse();
            for band in &mut bands {
                band.0 = -band.0;
            }
        }
        let side = if left { -1.0 } else { 1.0 };
        let sink = light.down * 0.09;
        let mut rows: [_; SPLIT + 1] = std::array::from_fn(|i| PROFILE[i]);
        for (y, w, _) in &mut rows {
            *w *= 1.0 + light.zoom * 0.13;
            *y += 0.06 * light.down - 0.10 * light.zoom;
        }
        self.surface(painter, &rows, &bands, sink);
        let (y, w, h) = rows[SPLIT];
        let seam = [self.project(side * w * 0.96, y - 0.20, 0.43 * h), self.project(side * 0.61, y, 0.94 * h), self.project(0.0, y, h)];
        painter.add(Shape::line(seam.to_vec(), Stroke::new(2.0_f32, GROUND)));
        let ink = if light.lit > 0.5 { GROUND } else { MUTED.lerp_to_gamma(INK, light.hover) };
        let label = self.project(side * (0.76 + self.turn * 0.10), 1.02 + light.down * 0.06, 0.54);
        let visible = if left { 1.0 } else { 1.0 - self.turn };
        painter.text(
            label,
            Align2::CENTER_CENTER,
            if left { "L" } else { "R" },
            FontId::proportional(self.unit * (0.34 + 0.08 * light.zoom)),
            ink.gamma_multiply(visible),
        );
        let outline = light.ring.max(light.has * (1.0 - light.lit) * 0.65);
        if outline > 0.0 {
            let edge = rows.iter().map(|&(y, w, h)| self.project(side * w * 0.89, y, h * 0.58)).collect();
            painter.add(Shape::line(edge, Stroke::new(1.5_f32, INK.gamma_multiply(outline))));
        }
    }

    fn paint_thumb(&self, painter: &Painter, forward: bool, light: KeyLight) {
        let mut painter = painter.clone();
        if !light.available {
            painter.multiply_opacity(0.4);
        }
        let u = self.unit;
        let rect = self.side(forward).expand2(vec2(0.15, 0.05) * (u * light.zoom));
        let r = 0.17 * u;
        let shine = light.lit.max(light.hover);
        let edge = light.glow.gamma_multiply(shine);
        let glow = egui::epaint::Shadow { offset: [0, 0], blur: (u * 0.38) as u8, spread: 0, color: edge.gamma_multiply(0.48) };
        painter.add(glow.as_shape(rect, r));
        painter.rect_filled(rect.expand(1.5), r + 1.0, GROUND);
        painter.rect_filled(rect, r, Color32::from_gray(40).lerp_to_gamma(light.glow, shine));
        let face = rect.with_max_y(rect.bottom() - 0.09 * u * (1.0 - light.down));
        let fill = Color32::from_rgb(47, 46, 55).lerp_to_gamma(light.glow, light.hover * 0.48);
        painter.rect_filled(face, r, fill);
        accent_fill(&painter, face, r, light.lit);
        let outline = light.ring.max(light.has * (1.0 - light.lit) * 0.6);
        painter.rect_stroke(rect.expand(1.5), r + 1.5, Stroke::new(1.2_f32, INK.gamma_multiply(outline)), StrokeKind::Outside);
        let font = FontId::proportional(u * (0.36 + light.zoom * 0.13));
        painter.text(face.center(), Align2::CENTER_CENTER, if forward { "5" } else { "4" }, font, if light.lit > 0.5 { GROUND } else { INK });
    }

    fn paint_wheel(&self, painter: &Painter, light: KeyLight, t: f32) {
        // The axle is below the shell. Only the crown and a narrow bevel emerge from the well.
        let u = self.unit * (1.0 + 0.16 * light.zoom - 0.08 * light.down);
        let center = self.project(0.0, 0.99, 0.55 - light.down * 0.06);
        let radius = u * 0.46;
        let half = u * (0.19 * self.cos + 0.055 * self.sin);
        let depth = u * 0.16 * self.sin;
        let slot = Rect::from_center_size(center, vec2(half * 2.0 + depth, radius * 2.0)).expand(0.068 * u);
        let rim = slot.width() * 0.38;
        let accent = mark_colour(0.25, 0.34, t).lerp_to_gamma(INK, 0.22 + 0.32 * light.lit);
        let outline = light.ring.max(light.has * (1.0 - light.lit) * 0.6);
        let glow = egui::epaint::Shadow { offset: [0, 0], blur: (0.26 * u) as u8, spread: 0, color: accent.gamma_multiply(0.46 * light.hover) };
        painter.add(glow.as_shape(slot, rim));
        painter.rect_filled(slot, rim, Color32::from_rgb(8, 8, 12));
        let edge = Color32::from_rgb(62, 60, 73).lerp_to_gamma(accent, outline.max(light.hover * 0.6));
        painter.rect_stroke(slot, rim, Stroke::new(1.0_f32, edge), StrokeKind::Outside);

        // One curved strip per tread ridge. The nearer shoulder broadens as the tread turns away.
        let mut mesh = Mesh::default();
        for n in 0..=28 {
            let angle = std::f32::consts::PI * (n as f32 / 28.0 - 0.5);
            let (sin, cos) = angle.sin_cos();
            let mid = center + vec2(depth * (cos - 0.55), radius * sin);
            let width = half * (0.68 + 0.32 * cos);
            let ridge = if n % 2 == 0 { 0.16 } else { 0.46 + 0.54 * cos };
            let rubber = GROUND.lerp_to_gamma(Color32::from_rgb(106, 104, 121), ridge).lerp_to_gamma(accent, 0.32 * light.lit);
            let led = GROUND.lerp_to_gamma(accent, (0.3 + cos * 0.7) * (0.72 + 0.28 * light.hover));
            let bands = [
                (-width - depth * cos, GROUND),
                (-width - depth * cos * 0.55, Color32::from_rgb(50, 47, 64)),
                (-width, led),
                (-width * 0.76, GROUND),
                (-width * 0.46, rubber),
                (width * 0.54, rubber),
                (width * 0.82, GROUND),
                (width, led),
            ];
            let stride = bands.len() as u32;
            let i = mesh.vertices.len() as u32;
            for (x, color) in bands {
                mesh.colored_vertex(mid + vec2(x, 0.0), color);
            }
            if n > 0 {
                for j in i..i + stride - 1 {
                    mesh.add_triangle(j - stride, j - stride + 1, j);
                    mesh.add_triangle(j - stride + 1, j + 1, j);
                }
            }
        }
        painter.add(Shape::mesh(mesh));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheel_stays_in_side_view_until_the_pointer_leaves() {
        let ctx = egui::Context::default();
        let center = egui::pos2(160.0, 160.0);
        let mut mouse = Mouse::pose(center, 30.0, 0.0);
        let mut hover = |position: Pos2| {
            for _ in 0..30 {
                let input = egui::RawInput { events: vec![egui::Event::PointerMoved(position)], ..Default::default() };
                let _ = ctx.run(input, |ctx| {
                    egui::CentralPanel::default().show(ctx, |ui| mouse = Mouse::new(ui, center, 30.0, ""));
                });
            }
            (mouse.turn, mouse.wheel())
        };
        let rest = Mouse::pose(center, 30.0, 0.0);
        let (tilt, wheel) = hover(rest.side(true).center());
        assert_eq!(tilt, 1.0);
        assert!(wheel.width() > rest.wheel().width());
        assert!(wheel.center().x > rest.wheel().right());
        assert_eq!(hover(wheel.center()), (tilt, wheel));
        assert_eq!(hover(Pos2::ZERO), (0.0, rest.wheel()));
    }

    #[test]
    fn thumb_targets_stay_under_the_pointer_throughout_the_roll() {
        for unit in [18.0, 24.0, 30.0] {
            let rest = Mouse::pose(Pos2::ZERO, unit, 0.0);
            for step in 0..=20 {
                let mouse = Mouse::pose(Pos2::ZERO, unit, step as f32 / 20.0);
                for forward in [true, false] {
                    assert!(mouse.side(forward).contains_rect(rest.side(forward)));
                    assert!(!mouse.side(forward).intersects(mouse.button(true)));
                }
                assert!(!mouse.side(true).intersects(mouse.side(false)));
                assert!(mouse.button(true).center().x < mouse.wheel().left());
                assert!(mouse.button(false).center().x > mouse.wheel().right());
            }
        }
    }
}
