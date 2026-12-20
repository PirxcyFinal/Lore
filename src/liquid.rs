//! Liquid: shapes that run together where they come close, as drops of one liquid do.
//!
//! The motion and the look are "Liquid motion", Motion Prompt #013 (MIT, Shohei Ohtaki), in proportion to
//! whatever is selected here in place of its 44-point lead circle. A lead shape travels along
//! cubic-bezier(.7, 0, .2, 1), rising on a sine arc as it goes. Seven more follow the same path, each a little
//! later and smaller, wobbling across it. Three small drops move in and out of the lead, twice in 4.7 s, also
//! while it rests. The merged look is the sample's own: the shapes are drawn, blurred, and cut off again where
//! the blur is about half, soft only between 112 and 144 of 255.
//!
//! `selection` works out the shapes for a selection that moves between tabs and `paint` draws them. The picture
//! is made on the processor at the size of its room, which is small: a dock or a sidebar.

use crate::widgets::{DOCK_ACTIVE, bezier, calm, mark_colour};
use eframe::egui::{self, Color32, Id, Rect, Vec2, vec2};
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};

const CURVE: [f32; 4] = [0.7, 0.0, 0.2, 1.0];
/// The sample's lead circle, its blur, and the alpha between which its edge is soft.
const LEAD: f32 = 44.0;
const BLUR: f32 = 9.0;
const SOFT: (f32, f32) = (112.0 / 255.0, 144.0 / 255.0);
/// How many shapes follow the lead, how small the last is beside it, and how far they wobble.
const TAIL: usize = 7;
const TAPER: f32 = 15.0 / LEAD;
const WOBBLE: f32 = 6.0;
/// The drops that come and go: their radii, and how far their middles are from the lead's edge, inside it to
/// outside it. The sample goes 20 out; 14 keeps them inside the dock.
const DROPLETS: [f32; 3] = [15.0, 13.0, 11.0];
const REACH: (f32, f32) = (-10.0, 14.0);
const CYCLE: f32 = 4.7;
/// The sample travels for 1.1 s with 0.065 s between its shapes. A selection answers a click, so here both are
/// 2.6 times shorter.
const TRAVEL: f32 = 0.42;
const LAG: f32 = 0.065 * TRAVEL / 1.1;

/// One shape of the liquid: a rounded rectangle, which is a circle when `radius` is half its side.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Drop {
    pub rect: Rect,
    pub radius: f32,
}

/// A selection on its way from one tab to another, in tabs, and where its lead has been of late: when, how far
/// along, and how far risen (0 to 1).
#[derive(Clone)]
struct Flow {
    from: f32,
    lift: f32,
    to: f32,
    since: f64,
    trail: VecDeque<(f64, f32, f32)>,
}

impl Flow {
    fn lead(&self, now: f64) -> (f32, f32) {
        let u = ((now - self.since) as f32 / TRAVEL).clamp(0.0, 1.0);
        // A hop to the next tab rises the whole way; a move that is cut short rises less.
        let arc = (PI * u).sin().max(0.0) * (self.to - self.from).abs().min(1.0);
        let lift = (arc + self.lift * (1.0 - u)).min(1.0);
        (egui::lerp(self.from..=self.to, bezier(CURVE, u)), lift)
    }

    /// Where the lead was at `time`: what follows it is there now.
    fn at(&self, time: f64) -> (f32, f32) {
        let mut after = None;
        for &(then, along, lift) in self.trail.iter().rev() {
            if then <= time {
                if let Some((next, x, y)) = after {
                    let t = ((time - then) / (next - then)) as f32;
                    return (egui::lerp(along..=x, t), egui::lerp(lift..=y, t));
                }
                return (along, lift);
            }
            after = Some((then, along, lift));
        }
        after.map_or((self.to, 0.0), |(_, along, lift)| (along, lift))
    }

    /// Takes the lead to `tab` from wherever it is, so no move has to finish before the next.
    fn step(&mut self, tab: f32, now: f64) {
        if self.to != tab {
            (self.from, self.lift) = self.lead(now);
            (self.to, self.since) = (tab, now);
        }
        let (along, lift) = self.lead(now);
        while self.trail.get(1).is_some_and(|(then, ..)| now - then > f64::from(LAG) * TAIL as f64) {
            self.trail.pop_front();
        }
        if self.trail.back().is_some_and(|(then, ..)| *then == now) {
            self.trail.pop_back();
        }
        self.trail.push_back((now, along, lift));
    }
}

/// The liquid for the selection among tabs laid out by `slot`, which gives the selection's place at a tab or
/// between two. It gives back where the lead is now, and every shape, the lead first. `rise` is how far the lead
/// lifts off its line at the middle of a move. With less motion asked for, the selection is at its tab, alone.
pub fn selection(ctx: &egui::Context, id: Id, tab: usize, slot: impl Fn(f32) -> Rect, corner: f32, rise: Vec2) -> (Rect, Vec<Drop>) {
    let still = slot(tab as f32);
    if calm() {
        return (still, vec![Drop { rect: still, radius: corner }]);
    }
    let now = ctx.input(|i| i.time);
    let flow = ctx.data_mut(|d| {
        let flow =
            d.get_temp_mut_or_insert_with(id, || Flow { from: tab as f32, lift: 0.0, to: tab as f32, since: now - 1.0, trail: VecDeque::new() });
        flow.step(tab as f32, now);
        flow.clone()
    });
    // At rest the drops move at the pace the window is drawn at anyway.
    if now - flow.since < f64::from(TRAVEL + LAG * (TAIL + 2) as f32) {
        ctx.request_repaint();
    }
    let size = still.size().min_elem() / 2.0;
    let k = size / LEAD;
    let place = |(along, lift): (f32, f32)| slot(along).translate(rise * lift);
    let ago = |shapes: f32| now - f64::from(shapes * LAG);
    let lead = place(flow.lead(now));
    let mut drops = vec![Drop { rect: lead, radius: corner }];
    for i in 1..=TAIL {
        let taper = egui::lerp(1.0..=TAPER, i as f32 / TAIL as f32);
        let wobble = rise.normalized() * (WOBBLE * k * (now as f32 * 2.67 + i as f32).sin());
        drops.push(Drop { rect: place(flow.at(ago(i as f32))).translate(wobble).shrink(size * (1.0 - taper)), radius: corner * taper });
    }
    let base = place(flow.at(ago(1.5)));
    for (j, radius) in DROPLETS.into_iter().enumerate() {
        let j = j as f32;
        let (sin, cos) = (j * 2.2 + 0.6).sin_cos();
        // Out of the edge of the selection, whatever shape it is, on a line from its middle.
        let edge = (base.width() / 2.0 / cos.abs()).min(base.height() / 2.0 / sin.abs());
        let out = egui::lerp(REACH.0..=REACH.1, 0.5 - 0.5 * (now as f32 / CYCLE * 2.0 * TAU + j * 2.1).cos()) * k;
        let middle = base.center() + vec2(cos, sin) * edge + vec2(cos, sin * 0.8) * out;
        drops.push(Drop { rect: Rect::from_center_size(middle, Vec2::splat(2.0 * radius * k)), radius: radius * k });
    }
    (lead, drops)
}

/// The mean of each value and the `r` on either side of it, along every line of a picture. Three goes of it one
/// after another are close to the bell-shaped blur the sample asks for.
fn box_blur(from: &[f32], to: &mut [f32], lines: usize, len: usize, at: impl Fn(usize, usize) -> usize, r: usize) {
    let width = (2 * r + 1) as f32;
    for line in 0..lines {
        let mut sum: f32 = (0..=r.min(len - 1)).map(|i| from[at(line, i)]).sum();
        for i in 0..len {
            to[at(line, i)] = sum / width;
            if i + r + 1 < len {
                sum += from[at(line, i + r + 1)];
            }
            if i >= r {
                sum -= from[at(line, i - r)];
            }
        }
    }
}

/// The shapes drawn and blurred, a value for each pixel of a picture `size` across at `scale` pixels a point,
/// whose corner is `origin`. What is over about a half is liquid: see `body`.
fn mask(size: [usize; 2], scale: f32, origin: egui::Pos2, drops: &[Drop], blur: f32) -> Vec<f32> {
    let [w, h] = size;
    let mut drawn = vec![0.0_f32; w * h];
    for drop in drops {
        let half = drop.rect.size() / 2.0;
        let radius = drop.radius.min(half.min_elem()).max(0.0);
        let middle = drop.rect.center() - origin;
        let span = |from: f32, to: f32, most: usize| ((from * scale).floor().max(0.0) as usize)..((to * scale).ceil().max(0.0) as usize).min(most);
        for y in span(middle.y - half.y, middle.y + half.y, h) {
            for x in span(middle.x - half.x, middle.x + half.x, w) {
                let p = vec2(x as f32 + 0.5, y as f32 + 0.5) / scale - middle;
                let q = vec2(p.x.abs(), p.y.abs()) - half + Vec2::splat(radius);
                let outside = q.max(Vec2::ZERO).length() + q.x.max(q.y).min(0.0) - radius;
                drawn[y * w + x] = drawn[y * w + x].max((0.5 - outside * scale).clamp(0.0, 1.0));
            }
        }
    }
    let r = (blur * scale).round().max(1.0) as usize;
    let mut other = vec![0.0; w * h];
    for _ in 0..3 {
        box_blur(&drawn, &mut other, h, w, |y, x| y * w + x, r);
        box_blur(&other, &mut drawn, w, h, |x, y| y * w + x, r);
    }
    drawn
}

fn smooth(x: f32) -> f32 {
    let x = x.clamp(0.0, 1.0);
    x * x * (3.0 - 2.0 * x)
}

/// How much of a pixel is liquid, 0 to 1, from its value in the mask.
fn body(value: f32) -> f32 {
    smooth((value - SOFT.0) / (SOFT.1 - SOFT.0))
}

/// The liquid's colour at a point of its room, `t` seconds in: the mark's gradient, sunk toward the dock's violet
/// so that white icons read on it.
pub fn tint(u: f32, v: f32, t: f32) -> Color32 {
    mark_colour(u, v, t).lerp_to_gamma(DOCK_ACTIVE, 0.62)
}

/// Draws `drops`, the lead first, run together inside `room`, in the colour `fill` gives for each point of the
/// room (0 to 1 across and down). The edge of the liquid is a little lighter than the rest of it.
pub fn paint(painter: &egui::Painter, id: Id, room: Rect, drops: &[Drop], fill: impl Fn(f32, f32) -> Color32) {
    let Some(lead) = drops.first() else { return };
    if drops.len() == 1 {
        painter.rect_filled(lead.rect, lead.radius, fill(0.5, 0.5));
        return;
    }
    let ctx = painter.ctx();
    let blur = BLUR * lead.rect.size().min_elem() / 2.0 / LEAD;
    // At rest only the active tab and its droplets need the blur.
    let room = drops.iter().fold(lead.rect, |bounds, drop| bounds.union(drop.rect)).expand(3.0 * blur + 2.0).intersect(room);
    // shortcut: two texels a point at most, a sharper screen magnifies them; raise the cap if the edge looks soft there.
    let scale = ctx.pixels_per_point().clamp(1.0, 2.0);
    let size = [(room.width() * scale).ceil() as usize, (room.height() * scale).ceil() as usize];
    if size[0] == 0 || size[1] == 0 || !painter.is_visible() {
        return;
    }
    let pixels = mask(size, scale, room.min, drops, blur).into_iter().map(|value| {
        let alpha = body(value);
        let rim = 1.0 - smooth((value - SOFT.1) / 0.16);
        let light = (alpha * (0.8 + 0.2 * rim) * 255.0) as u8;
        Color32::from_rgba_premultiplied(light, light, light, (alpha * 255.0) as u8)
    });
    let image = egui::ColorImage { size, pixels: pixels.collect() };
    let texture = match ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)) {
        Some(mut texture) => {
            texture.set(image, egui::TextureOptions::LINEAR);
            texture
        }
        None => {
            let made = ctx.load_texture("lore liquid", image, egui::TextureOptions::LINEAR);
            ctx.data_mut(|d| d.insert_temp(id, made.clone()));
            made
        }
    };
    // The colour is in the corners of a few columns, so a gradient costs nothing more.
    const COLUMNS: u32 = 8;
    let mut mesh = egui::Mesh::with_texture(texture.id());
    for n in 0..=COLUMNS {
        for v in [0.0, 1.0] {
            let u = n as f32 / COLUMNS as f32;
            mesh.vertices.push(egui::epaint::Vertex { pos: room.lerp_inside(vec2(u, v)), uv: egui::pos2(u, v), color: fill(u, v) });
        }
    }
    for n in (0..COLUMNS).map(|n| n * 2) {
        mesh.indices.extend([n, n + 1, n + 2, n + 1, n + 3, n + 2]);
    }
    painter.add(mesh);
}

/// The light on the lead: the sample's white ellipse, up and to the left of its middle.
pub fn shine(painter: &egui::Painter, lead: Rect) {
    let k = lead.size().min_elem() / 2.0 / LEAD;
    let turned = egui::emath::Rot2::from_angle(-0.6);
    let around = (0..20).map(|n| {
        let (sin, cos) = (n as f32 / 20.0 * TAU).sin_cos();
        lead.center() + (vec2(-14.0, -17.0) + turned * vec2(cos * 10.0, sin * 6.0)) * k
    });
    painter.add(egui::Shape::convex_polygon(around.collect(), Color32::from_white_alpha(96), egui::Stroke::NONE));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::INK;
    use eframe::egui::pos2;

    fn circle(x: f32, y: f32, radius: f32) -> Drop {
        Drop { rect: Rect::from_center_size(pos2(x, y), Vec2::splat(2.0 * radius)), radius }
    }

    /// Whether the point is liquid in a picture 140 by 80 of these drops.
    fn wet(drops: &[Drop], x: usize, y: usize) -> bool {
        body(mask([140, 80], 1.0, pos2(0.0, 0.0), drops, BLUR * 20.0 / LEAD)[y * 140 + x]) > 0.5
    }

    #[test]
    fn drops_run_together_when_close_and_stay_apart_when_far() {
        let alone = [circle(40.0, 40.0, 20.0)];
        // A drop keeps its size: wet inside its edge and dry outside it.
        assert!(wet(&alone, 40, 40) && wet(&alone, 57, 40) && !wet(&alone, 64, 40) && !wet(&alone, 40, 16));
        // Three points apart, the gap between two fills in; sixteen apart it does not.
        assert!(wet(&[alone[0], circle(83.0, 40.0, 20.0)], 61, 40));
        assert!(!wet(&[alone[0], circle(96.0, 40.0, 20.0)], 68, 40));
        // Drops in the same place are one drop, not a bigger one.
        let size = |drops: &[Drop]| (0..140).filter(|&x| wet(drops, x, 40)).count();
        assert_eq!(size(&alone), size(&[alone[0]; 8]));
        // One too small for the blur is gone: that is how the little drops come and go.
        assert!(!wet(&[circle(40.0, 40.0, 3.0)], 40, 40));
    }

    #[test]
    fn a_selection_flows_to_its_tab_with_its_tail_behind_and_can_turn_back() {
        let mut flow = Flow { from: 0.0, lift: 0.0, to: 0.0, since: -1.0, trail: VecDeque::new() };
        let mut now = 0.0;
        let mut tick = |flow: &mut Flow, tab: f32, frames: usize| {
            for _ in 0..frames {
                now += 1.0 / 60.0;
                flow.step(tab, now);
            }
            now
        };
        // Part of the way to the third tab: risen off its line, the tail behind the lead.
        let now = tick(&mut flow, 2.0, 12);
        let (lead, lift) = flow.lead(now);
        let tail = flow.at(now - f64::from(LAG * TAIL as f32)).0;
        assert!(lead > 0.0 && lead < 2.0 && lift > 0.0 && tail < lead, "{lead} {lift} {tail}");
        // Sent back before it arrives, it sets off from where it is.
        let before_turn = flow.lead(now + 1.0 / 60.0);
        let now = tick(&mut flow, 0.0, 1);
        assert_eq!(flow.lead(now), before_turn);
        // Then it comes to rest, tail and all, without having gone past.
        let now = tick(&mut flow, 0.0, 60);
        assert_eq!((flow.lead(now), flow.at(now - f64::from(LAG * TAIL as f32))), ((0.0, 0.0), (0.0, 0.0)));
        assert!(flow.trail.iter().all(|&(_, along, _)| (0.0..=2.0).contains(&along)));
    }

    #[test]
    fn white_reads_on_the_liquid_wherever_and_whenever() {
        let light = |c: Color32| {
            let part = |v: u8| if v <= 10 { v as f32 / 255.0 / 12.92 } else { ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4) };
            0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
        };
        for n in 0..400 {
            let ground = tint((n % 20) as f32 / 19.0, (n / 20 % 2) as f32, n as f32 * 0.02);
            assert!((light(INK) + 0.05) / (light(ground) + 0.05) >= 4.5, "{ground:?}");
        }
    }
}
