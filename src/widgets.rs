//! What every page is built from: the colours, the one easing behind every transition, buttons, key caps, the
//! switch, the icons, the strip that draws a macro's steps, and the mark with its intro.
//!
//! Widgets that end in `_at` are drawn into a rectangle the caller has worked out; the rows and tiles place
//! their own parts, which is what lets them slide to a new place when a list changes.

use crate::logo;
use crate::macros::Step;
use eframe::egui::{
    self, Align2, Color32, CursorIcon, FontFamily, FontId, Id, Pos2, Rect, Response, Sense, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

// The app is black and white. The only colour in it is the mark's, and the blue of a verified author's tick.
pub const GROUND: Color32 = Color32::from_gray(0x08);
pub const SIDE: Color32 = Color32::from_gray(0x0d);
pub const CARD: Color32 = Color32::from_gray(0x13);
/// Sunk into a card: where a macro's steps are drawn.
pub const WELL: Color32 = Color32::from_gray(0x0a);
/// Buttons, key caps, and anything else that stands up from its ground.
pub const RAISED: Color32 = Color32::from_gray(0x1f);
const RAISED_LIT: Color32 = Color32::from_gray(0x2e);
pub const LINE: Color32 = Color32::from_gray(0x29);
pub const INK: Color32 = Color32::from_gray(0xf2);
pub const MUTED: Color32 = Color32::from_gray(0xa3);
/// White fills, which carry black text: the main button, a switch that is on, the chosen filter.
const PAPER: Color32 = Color32::from_gray(0xe6);
const PAPER_LIT: Color32 = Color32::WHITE;
const BLUE: Color32 = Color32::from_rgb(0x1d, 0x9b, 0xf0);
/// The double behind the name while it glitches, which is the mark's own colour.
const VIOLET: Color32 = Color32::from_rgb(0x7c, 0x3a, 0xed);

/// The intro's motion is "Easing", Motion Prompt #009 (MIT, Shohei Ohtaki), with its values kept: the pieces
/// travel 316 points along cubic-bezier(.86, 0, .14, 1) from 0.2 s to 1.75 s. Where the sample then goes back,
/// the intro holds and fades into the app.
const EASE: [f32; 4] = [0.86, 0.0, 0.14, 1.0];
const TRAVEL: f32 = 316.0;
pub const MOVE: (f32, f32) = (0.2, 1.75);
/// The side each piece comes in from: -1 is the left, 1 the right.
const FROM: [f32; 4] = [-1.0, 1.0, -1.0, 1.0];
/// How long the shutter is open for the pieces' motion blur.
const SHUTTER: f32 = 1.0 / 30.0;

static CALM: AtomicBool = AtomicBool::new(false);

/// Whether the system asks for less motion. Then nothing travels or flickers; colours and fades still change.
pub fn calm() -> bool {
    CALM.load(Relaxed)
}

/// Fonts, colours and spacing for egui's own widgets, and the answer `calm` gives.
pub fn style(ctx: &egui::Context) {
    CALM.store(reduced_motion(), Relaxed);
    let mut fonts = egui::FontDefinitions::default();
    // All the text is Coolvetica; egui's own fonts stay behind it, for the characters it lacks.
    fonts.font_data.insert("coolvetica".into(), Arc::new(egui::FontData::from_static(include_bytes!("../assets/Coolvetica-Regular.otf"))));
    fonts.families.get_mut(&FontFamily::Proportional).expect("egui has a proportional family").insert(0, "coolvetica".into());
    // Consolas is Microsoft's and cannot be shipped, so it is read from the system. Where it is not installed
    // the name flickers into egui's own monospace instead.
    let mut flicker = fonts.families[&FontFamily::Monospace].clone();
    let installed = [format!("{}\\Fonts\\consola.ttf", std::env::var("WINDIR").unwrap_or_default()), "/Library/Fonts/Microsoft/Consolas.ttf".into()];
    if let Some(consolas) = installed.iter().find_map(|path| std::fs::read(path).ok()) {
        fonts.font_data.insert("consolas".into(), Arc::new(egui::FontData::from_owned(consolas)));
        flicker.insert(0, "consolas".into());
    }
    fonts.families.insert(FontFamily::Name("glitch".into()), flicker);
    ctx.set_fonts(fonts);

    ctx.all_styles_mut(|style| {
        use egui::TextStyle::*;
        style.text_styles = [
            (Body, FontId::proportional(15.0)),
            (Button, FontId::proportional(15.0)),
            (Small, FontId::proportional(13.0)),
            (Heading, FontId::proportional(28.0)),
            (Monospace, FontId::monospace(13.0)),
        ]
        .into();
        style.spacing.item_spacing = vec2(8.0, 8.0);

        let v = &mut style.visuals;
        *v = egui::Visuals::dark();
        v.panel_fill = GROUND;
        v.window_fill = RAISED;
        v.window_stroke = Stroke::new(1.0_f32, LINE);
        v.extreme_bg_color = WELL;
        v.hyperlink_color = INK;
        v.selection.bg_fill = Color32::from_gray(0x4d);
        v.selection.stroke = Stroke::new(1.0_f32, INK);
        v.widgets.noninteractive.fg_stroke.color = INK;
        v.widgets.noninteractive.bg_stroke.color = LINE;
        let states = [
            (&mut v.widgets.inactive, RAISED, LINE),
            (&mut v.widgets.hovered, RAISED_LIT, MUTED),
            (&mut v.widgets.active, RAISED_LIT, INK),
            (&mut v.widgets.open, RAISED_LIT, MUTED),
        ];
        for (state, fill, outline) in states {
            state.weak_bg_fill = fill;
            state.bg_fill = fill;
            // A widget with keyboard focus is drawn as active, so its outline is also the focus ring.
            state.bg_stroke = Stroke::new(1.0_f32, outline);
            state.fg_stroke.color = INK;
            state.corner_radius = 9.into();
            state.expansion = 0.0;
        }
    });
}

/// Moves a remembered number toward `to` a little each frame, quickly at first and slowing as it arrives, and
/// asks for another frame until it is there. The first time `id` is seen the number starts at `from`. Every
/// transition in the app is this, which is why they all feel alike and none has to finish before the next.
pub fn glide(ctx: &egui::Context, id: Id, from: f32, to: f32) -> f32 {
    // After a pause between frames the step is capped, or the number would jump the whole way at once.
    let step = 1.0 - (-ctx.input(|i| i.stable_dt).min(0.05) * 16.0).exp();
    let now = ctx.data_mut(|d| {
        let value = d.get_temp_mut_or(id, from);
        *value += (to - *value) * step;
        if (to - *value).abs() < 0.004 {
            *value = to;
        }
        *value
    });
    if now != to {
        ctx.request_repaint();
    }
    now
}

/// `glide` for something that travels across the window, which stays where it belongs when less motion is asked for.
pub fn slide(ctx: &egui::Context, id: Id, from: f32, to: f32) -> f32 {
    if calm() { to } else { glide(ctx, id, from, to) }
}

/// 0 to 1, fast at first and slowing to a stop.
pub fn ease_out(x: f32) -> f32 {
    1.0 - (1.0 - x.clamp(0.0, 1.0)).powi(3)
}

/// How far a widget is into being pointed at and into being pressed, each 0 to 1.
fn feel(ui: &Ui, response: &Response) -> (f32, f32) {
    if response.clicked() {
        // A click too quick to be seen still shows: the release starts from fully pressed.
        ui.data_mut(|d| d.insert_temp(response.id.with("press"), 1.0_f32));
    }
    let hover = glide(ui.ctx(), response.id.with("hover"), 0.0, f32::from(response.hovered() || response.has_focus()));
    let press = glide(ui.ctx(), response.id.with("press"), 0.0, f32::from(response.is_pointer_button_down_on()));
    (hover, if calm() { 0.0 } else { press })
}

/// The colour of Lore's mark at a point of the unit square, `t` seconds into its drift.
pub fn mark_colour(x: f32, y: f32, t: f32) -> Color32 {
    let [r, g, b] = logo::color(x, y, t).map(|c| (c * 255.0) as u8);
    Color32::from_rgb(r, g, b)
}

/// The outline a widget wears while the keyboard is on it.
fn ring(ui: &Ui, rect: Rect, radius: f32, response: &Response) {
    if response.has_focus() {
        ui.painter().rect_stroke(rect.expand(2.0), radius + 2.0, Stroke::new(1.5_f32, INK), StrokeKind::Outside);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Plain,
    /// The one thing the page most wants pressed.
    Primary,
    /// No fill until it is pointed at.
    Quiet,
}

/// How much room an icon takes in front of a button's or chip's words.
const LEAD: f32 = 20.0;

pub fn button(ui: &mut Ui, icon: Option<Icon>, text: &str, kind: Kind) -> Response {
    let words = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(15.0), INK).size().x;
    let (id, rect) = ui.allocate_space(vec2(words + 28.0 + if icon.is_some() { LEAD } else { 0.0 }, 34.0));
    button_at(ui, rect, id, icon, text, kind)
}

/// A button that lightens as the pointer arrives and shrinks a touch while it is held.
pub fn button_at(ui: &Ui, rect: Rect, id: Id, icon: Option<Icon>, text: &str, kind: Kind) -> Response {
    let response = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    let (hover, press) = feel(ui, &response);
    let (fill, ink) = match kind {
        Kind::Plain => (RAISED.lerp_to_gamma(RAISED_LIT, hover), INK),
        Kind::Primary => (PAPER.lerp_to_gamma(PAPER_LIT, hover), GROUND),
        Kind::Quiet => (RAISED.gamma_multiply(hover), MUTED.lerp_to_gamma(INK, hover)),
    };
    let rect = rect.shrink(1.5 * press);
    ui.painter().rect_filled(rect, 9.0, fill);
    ring(ui, rect, 9.0, &response);
    labelled(ui, rect, icon, text, 15.0, ink);
    response
}

/// Paints an icon, if there is one, and then the words, the two centred together in `rect`.
fn labelled(ui: &Ui, rect: Rect, icon: Option<Icon>, text: &str, size: f32, ink: Color32) {
    let words = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(size), ink);
    let lead = if icon.is_some() { LEAD } else { 0.0 };
    let left = rect.center().x - (words.size().x + lead) / 2.0;
    if let Some(icon) = icon {
        paint_icon(ui, pos2(left + 6.5, rect.center().y), icon, ink, 1.0);
    }
    ui.painter().galley(pos2(left + lead, rect.center().y - words.size().y / 2.0), words, ink);
}

/// One of a row of choices, filled while it is the one chosen.
pub fn chip(ui: &mut Ui, icon: Option<Icon>, text: &str, chosen: bool) -> Response {
    let words = ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(14.0), INK).size().x;
    let (id, rect) = ui.allocate_space(vec2(words + 26.0 + if icon.is_some() { LEAD } else { 0.0 }, 30.0));
    let response = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, true, chosen, text));
    let (hover, press) = feel(ui, &response);
    let on = glide(ui.ctx(), id.with("chosen"), f32::from(chosen), f32::from(chosen));
    let rect = rect.shrink(1.5 * press);
    let fill = RAISED.gamma_multiply(hover).lerp_to_gamma(PAPER, on);
    ui.painter().rect(rect, 15.0, fill, Stroke::new(1.0_f32, LINE.lerp_to_gamma(PAPER, on)), StrokeKind::Inside);
    ring(ui, rect, 15.0, &response);
    labelled(ui, rect, icon, text, 14.0, MUTED.lerp_to_gamma(INK, hover).lerp_to_gamma(GROUND, on));
    response
}

#[derive(Clone, Copy)]
pub enum Icon {
    Rows,
    Grid,
    Sliders,
    Close,
    Check,
    Search,
    Plus,
    /// A clipboard.
    Paste,
    Warning,
    /// The three ways a macro runs: once per press, again and again while held, started and stopped.
    Once,
    Repeat,
    Switch,
    Lock,
    /// An arrow up out of a tray: save it to send to someone.
    Share,
    /// A chevron: move it back one place.
    Left,
    /// A dot: record.
    Record,
    /// A window with a strip down its left side: show or hide the sidebar.
    Panel,
    /// A pencil: change it.
    Edit,
    /// An arrow down into a tray: how often it has been added.
    Download,
    /// Two arrows that point away from each other: snap tap, between two keys that oppose each other.
    Snap,
    /// A keyboard: show or hide the one under the library.
    Keys,
    /// A drawing pin: keep it at the top of the list. Filled in once it is pinned.
    Pin,
    Pinned,
}

/// Draws an icon about 13 points across, centred on `at`, all in one stroke weight. `drawn` 0 to 1 is how much
/// of a check mark is there yet: it is drawn in when something is added.
pub fn paint_icon(ui: &Ui, at: Pos2, icon: Icon, ink: Color32, drawn: f32) {
    let painter = ui.painter();
    let stroke = Stroke::new(1.6_f32, ink);
    let line = |from: (f32, f32), to: (f32, f32)| {
        painter.line_segment([at + vec2(from.0, from.1), at + vec2(to.0, to.1)], stroke);
    };
    match icon {
        Icon::Rows => [-4.5, 0.0, 4.5].into_iter().for_each(|y| line((-6.0, y), (6.0, y))),
        Icon::Grid => {
            for (x, y) in [(-3.75, -3.75), (3.75, -3.75), (-3.75, 3.75), (3.75, 3.75)] {
                painter.rect_stroke(Rect::from_center_size(at + vec2(x, y), Vec2::splat(5.0)), 1.5, stroke, StrokeKind::Middle);
            }
        }
        Icon::Sliders => {
            for (y, knob) in [(-3.5, 2.5), (3.5, -2.5)] {
                line((-6.0, y), (6.0, y));
                painter.circle_filled(at + vec2(knob, y), 2.6, ink);
            }
        }
        Icon::Close => {
            line((-4.0, -4.0), (4.0, 4.0));
            line((-4.0, 4.0), (4.0, -4.0));
        }
        Icon::Search => {
            painter.circle_stroke(at + vec2(-1.5, -1.5), 4.5, stroke);
            line((2.0, 2.0), (6.0, 6.0));
        }
        Icon::Plus => {
            line((-5.0, 0.0), (5.0, 0.0));
            line((0.0, -5.0), (0.0, 5.0));
        }
        Icon::Paste => {
            painter.rect_stroke(Rect::from_center_size(at + vec2(0.0, 0.8), vec2(10.0, 11.5)), 2.0, stroke, StrokeKind::Middle);
            painter.rect_filled(Rect::from_center_size(at + vec2(0.0, -5.2), vec2(5.5, 3.0)), 1.0, ink);
        }
        Icon::Warning => {
            painter.add(egui::Shape::closed_line(vec![at + vec2(0.0, -5.8), at + vec2(6.3, 5.0), at + vec2(-6.3, 5.0)], stroke));
            line((0.0, -1.8), (0.0, 1.4));
            painter.circle_filled(at + vec2(0.0, 3.2), 0.9, ink);
        }
        Icon::Once => {
            // An arrow that runs into a stop.
            line((-6.0, 0.0), (2.5, 0.0));
            line((-0.5, -3.2), (2.7, 0.0));
            line((-0.5, 3.2), (2.7, 0.0));
            line((5.8, -4.2), (5.8, 4.2));
        }
        Icon::Repeat => {
            // Most of a circle, with an arrowhead where it ends.
            let around = (2..=16).map(|n| at + egui::Vec2::angled((n as f32 * 20.0).to_radians()) * 5.0).collect();
            painter.add(egui::Shape::line(around, stroke));
            line((3.83, -3.21), (3.83, -6.8));
            line((3.83, -3.21), (0.3, -3.8));
        }
        Icon::Switch => {
            painter.rect_stroke(Rect::from_center_size(at, vec2(13.0, 8.0)), 4.0, stroke, StrokeKind::Middle);
            painter.circle_filled(at + vec2(2.5, 0.0), 1.9, ink);
        }
        Icon::Snap => {
            for (y, way) in [(-3.0, 1.0), (3.0, -1.0)] {
                line((-5.5, y), (5.5, y));
                line((5.5 * way, y), (2.5 * way, y - 2.6));
                line((5.5 * way, y), (2.5 * way, y + 2.6));
            }
        }
        Icon::Pin | Icon::Pinned => {
            // Its head, the collar under that, and the point.
            let head = Rect::from_min_max(at + vec2(-2.6, -6.0), at + vec2(2.6, -2.0));
            let collar = [(-2.6, -2.0), (2.6, -2.0), (4.8, 0.8), (-4.8, 0.8)].map(|(x, y)| at + vec2(x, y));
            if matches!(icon, Icon::Pinned) {
                painter.rect_filled(head, 1.0, ink);
                painter.add(egui::Shape::convex_polygon(collar.to_vec(), ink, egui::Stroke::NONE));
            }
            painter.rect_stroke(head, 1.0, stroke, StrokeKind::Middle);
            painter.add(egui::Shape::closed_line(collar.to_vec(), stroke));
            line((0.0, 0.8), (0.0, 6.2));
        }
        Icon::Keys => {
            painter.rect_stroke(Rect::from_center_size(at, vec2(14.0, 10.0)), 2.5, stroke, StrokeKind::Middle);
            for x in [-3.6, 0.0, 3.6] {
                painter.circle_filled(at + vec2(x, -1.6), 0.9, ink);
            }
            line((-3.0, 2.0), (3.0, 2.0));
        }
        Icon::Download => {
            line((0.0, -6.0), (0.0, 2.0));
            line((-3.2, -1.2), (0.0, 2.0));
            line((3.2, -1.2), (0.0, 2.0));
            painter.add(egui::Shape::line(vec![at + vec2(-5.5, 1.0), at + vec2(-5.5, 5.5), at + vec2(5.5, 5.5), at + vec2(5.5, 1.0)], stroke));
        }
        Icon::Share => {
            line((0.0, -6.0), (0.0, 2.0));
            line((-3.2, -2.8), (0.0, -6.0));
            line((3.2, -2.8), (0.0, -6.0));
            painter.add(egui::Shape::line(vec![at + vec2(-5.5, 1.0), at + vec2(-5.5, 5.5), at + vec2(5.5, 5.5), at + vec2(5.5, 1.0)], stroke));
        }
        Icon::Record => {
            painter.circle_stroke(at, 5.8, stroke);
            painter.circle_filled(at, 3.2, ink);
        }
        Icon::Left => {
            line((2.2, -4.5), (-2.3, 0.0));
            line((-2.3, 0.0), (2.2, 4.5));
        }
        Icon::Edit => {
            // A pencil leaning right, point down at the bottom left.
            line((-5.0, 5.0), (-4.2, 1.8));
            line((-5.0, 5.0), (-1.8, 4.2));
            line((-4.2, 1.8), (2.8, -5.2));
            line((-1.8, 4.2), (5.2, -2.8));
            line((2.8, -5.2), (5.2, -2.8));
            line((1.0, -3.4), (3.4, -1.0));
        }
        Icon::Panel => {
            painter.rect_stroke(Rect::from_center_size(at, vec2(13.0, 11.0)), 2.0, stroke, StrokeKind::Middle);
            line((-2.0, -5.5), (-2.0, 5.5));
        }
        Icon::Lock => {
            painter.rect_stroke(Rect::from_center_size(at + vec2(0.0, 2.3), vec2(10.0, 7.5)), 1.5, stroke, StrokeKind::Middle);
            let shackle = (0..=6).map(|n| at + vec2(0.0, -1.5) - egui::Vec2::angled((n as f32 * 30.0).to_radians()) * 3.2).collect();
            painter.add(egui::Shape::line(shackle, stroke));
        }
        Icon::Check => {
            // The short stroke, then the long one.
            let (start, turn, end) = ((-5.0, 0.5), (-1.5, 4.0), (5.5, -4.0));
            let part = |from: (f32, f32), to: (f32, f32), done: f32| (from.0 + (to.0 - from.0) * done, from.1 + (to.1 - from.1) * done);
            line(start, part(start, turn, (drawn / 0.35).min(1.0)));
            if drawn > 0.35 {
                line(turn, part(turn, end, ((drawn - 0.35) / 0.65).min(1.0)));
            }
        }
    }
}

/// The blue tick that follows the name of an author Discovery vouches for.
pub fn paint_tick(ui: &Ui, at: Pos2) {
    ui.painter().circle_filled(at, 6.5, BLUE);
    let stroke = Stroke::new(1.5_f32, Color32::WHITE);
    ui.painter().add(egui::Shape::line(vec![at + vec2(-2.9, 0.2), at + vec2(-0.9, 2.3), at + vec2(3.0, -2.2)], stroke));
}

/// A round button that is only an icon. `label` is what a screen reader calls it.
pub fn icon_button_at(ui: &Ui, rect: Rect, id: Id, icon: Icon, label: &str) -> Response {
    let response = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, label));
    let (hover, press) = feel(ui, &response);
    let rect = rect.shrink(1.5 * press);
    ui.painter().rect_filled(rect, rect.height() / 2.0, RAISED_LIT.gamma_multiply(hover));
    ring(ui, rect, rect.height() / 2.0, &response);
    paint_icon(ui, rect.center(), icon, MUTED.lerp_to_gamma(INK, hover), 1.0);
    response
}

/// A switch. It reports a change the way a checkbox does.
pub fn toggle_at(ui: &Ui, rect: Rect, id: Id, on: &mut bool, label: &str) -> Response {
    switch(ui, rect, id, on, label, false)
}

/// A switch whose track, while it is on, is in the drifting colours of Lore's mark.
pub fn mark_toggle_at(ui: &Ui, rect: Rect, id: Id, on: &mut bool, label: &str) -> Response {
    switch(ui, rect, id, on, label, true)
}

fn switch(ui: &Ui, rect: Rect, id: Id, on: &mut bool, label: &str, coloured: bool) -> Response {
    let mut response = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    if response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::Checkbox, true, *on, label));
    let (hover, press) = feel(ui, &response);
    let how_on = glide(ui.ctx(), id.with("on"), f32::from(*on), f32::from(*on));
    let radius = rect.height() / 2.0;
    let off = LINE.lerp_to_gamma(RAISED_LIT, hover);
    if coloured && how_on > 0.0 {
        // A shape is filled with one colour, so the track is drawn in thin upright strips, each in its own.
        const STRIP: f32 = 2.0;
        let t = if calm() { 0.0 } else { ui.input(|i| i.time) as f32 };
        // A point more all round, so the soft edge of the track is not cut off.
        let (room, mut x) = (rect.expand(1.0), rect.left() - 1.0);
        while x < room.right() {
            let strip = Rect::from_min_max(pos2(x, room.top()), pos2((x + STRIP).min(room.right()), room.bottom()));
            let colour = mark_colour((x - rect.left()) / rect.width(), 0.5, t);
            ui.painter().with_clip_rect(strip.intersect(ui.clip_rect())).rect_filled(rect, radius, off.lerp_to_gamma(colour, how_on));
            x += STRIP;
        }
    } else {
        ui.painter().rect_filled(rect, radius, off.lerp_to_gamma(PAPER, how_on));
    }
    ring(ui, rect, radius, &response);
    // The knob spreads toward the middle while it is held, as if under a thumb.
    let (x, half, spread) = (egui::lerp((rect.left() + radius)..=(rect.right() - radius), how_on), radius - 3.5, 5.0 * press);
    let knob = Rect::from_min_max(
        pos2(x - half - spread * how_on, rect.center().y - half),
        pos2(x + half + spread * (1.0 - how_on), rect.center().y + half),
    );
    // White on the dark track while it is off, black on the white or coloured one while it is on.
    ui.painter().rect_filled(knob, half, INK.lerp_to_gamma(GROUND, how_on));
    response
}

const KEY_TEXT: f32 = 13.0;

/// How wide the cap for a key with this name is.
pub fn key_width(ui: &Ui, text: &str) -> f32 {
    (ui.painter().layout_no_wrap(text.to_owned(), FontId::proportional(KEY_TEXT), INK).size().x + 18.0).max(30.0)
}

/// A key drawn as a key: a cap sitting on a darker lip. `down` 0 to 1 sinks the cap onto the lip, and `lit`
/// 0 to 1 lights it.
fn paint_key(painter: &egui::Painter, rect: Rect, text: &str, down: f32, lit: f32) {
    painter.rect_filled(rect, 6.0, Color32::BLACK);
    let cap = Rect::from_min_max(rect.min + vec2(0.0, 2.0 * down), rect.max - vec2(0.0, 2.0 * (1.0 - down)));
    painter.rect_filled(cap, 6.0, RAISED_LIT.lerp_to_gamma(PAPER, lit));
    // The letters turn black once the cap is more white than grey.
    painter.text(cap.center(), Align2::CENTER_CENTER, text, FontId::proportional(KEY_TEXT), if lit > 0.5 { GROUND } else { INK });
}

/// A key on the picture of the keyboard, standing `tall` points off the board: its sides show under the cap, and
/// a soft shadow under those. `down` 0 to 1 sinks it, `lit` whitens it and `hover` lifts its grey a little. A lit
/// cap with a `glow` under it takes the light on its sides. Returns the cap's top, and the ink for what is
/// written on it.
#[allow(clippy::too_many_arguments)]
pub fn paint_cap(
    painter: &egui::Painter,
    rect: Rect,
    round: egui::CornerRadius,
    tall: f32,
    down: f32,
    lit: f32,
    hover: f32,
    glow: Option<Color32>,
) -> (Rect, Color32) {
    let face = RAISED.lerp_to_gamma(RAISED_LIT, hover).lerp_to_gamma(PAPER, lit);
    let shadow = egui::epaint::Shadow { offset: [0, 3], blur: 6, spread: 0, color: Color32::from_black_alpha(110) };
    painter.add(shadow.as_shape(rect, round));
    // The sides are the cap's own colour in shade, or the colour of the light coming up from under it.
    let shade = face.lerp_to_gamma(Color32::BLACK, 0.5);
    painter.rect_filled(rect, round, glow.map_or(shade, |glow| shade.lerp_to_gamma(glow, 0.6 * lit)));
    let cap = Rect::from_min_max(rect.min + vec2(0.0, tall * down), rect.max - vec2(0.0, tall * (1.0 - down)));
    painter.rect_filled(cap, round, face);
    // Light catches its top edge.
    let inset = f32::from(round.nw.max(round.ne)) * 0.8;
    painter.hline(cap.x_range().shrink(inset), cap.top() + 0.5, Stroke::new(1.0_f32, Color32::from_white_alpha(22)));
    (cap, if lit > 0.5 { GROUND } else { MUTED.lerp_to_gamma(INK, hover) })
}

/// A key cap that can be pressed, for the key that fires a macro. While `waiting` for the new key its outline
/// breathes.
pub fn key_button_at(ui: &Ui, rect: Rect, id: Id, text: &str, waiting: bool) -> Response {
    let response = ui.interact(rect, id, Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, text));
    let (hover, press) = feel(ui, &response);
    paint_key(ui.painter(), rect, text, press, 0.14 * hover);
    if waiting {
        let breath = if calm() { 1.0 } else { 0.6 + 0.4 * (ui.input(|i| i.time) * 5.0).sin() as f32 };
        ui.painter().rect_stroke(rect.expand(2.0), 8.0, Stroke::new(1.5_f32, INK.gamma_multiply(breath)), StrokeKind::Outside);
        ui.ctx().request_repaint();
    }
    ring(ui, rect, 6.0, &response);
    response
}

/// A key cap that is only a picture.
pub fn key_at(ui: &Ui, rect: Rect, text: &str) {
    paint_key(ui.painter(), rect, text, 0.0, 0.0);
}

/// How many seconds the pointer has been over the thing called `id`, for a preview that starts when it arrives.
pub fn hover_time(ui: &Ui, id: Id, hovered: bool) -> Option<f32> {
    let now = ui.input(|i| i.time);
    if hovered && !calm() {
        ui.ctx().request_repaint();
        Some((now - ui.data_mut(|d| *d.get_temp_mut_or(id, now))) as f32)
    } else {
        ui.data_mut(|d| d.remove::<f64>(id));
        None
    }
}

/// How far apart the marks in the background pattern sit, in points: two to a cell, staggered.
const TILE: f32 = 150.0;
/// Cells along each side of the texture before the pattern repeats: wide enough that which marks are in colour
/// does not show a grid.
const CELLS: usize = 4;

/// The faint pattern of marks behind every page, drifting down and to the right, some in the mark's own colours
/// and the rest in white. It is laid out in window coordinates, so it does not jump as the sidebar opens and
/// closes. One texture that repeats does the whole page, which costs a frame next to nothing.
pub fn paint_monogram(ui: &Ui, t: f32) {
    ui.painter().add(monogram(ui.ctx(), ui.clip_rect(), 0.into(), t, 1.0));
}

/// That pattern over `rect`, as a shape to paint, with its marks at `scale` times the size they are behind the
/// page.
pub fn monogram(ctx: &egui::Context, rect: Rect, round: egui::CornerRadius, t: f32, scale: f32) -> egui::Shape {
    let id = Id::new("monogram");
    let texture = ctx.data(|d| d.get_temp::<egui::TextureHandle>(id)).unwrap_or_else(|| {
        let made = ctx.load_texture("monogram", monogram_tile(), egui::TextureOptions::LINEAR_REPEAT);
        ctx.data_mut(|d| d.insert_temp(id, made.clone()));
        made
    });
    let drift = if calm() { Vec2::ZERO } else { vec2(9.0, 5.0) * t };
    let span = TILE * CELLS as f32 * scale;
    let uv = Rect::from_min_max(((rect.min.to_vec2() - drift) / span).to_pos2(), ((rect.max.to_vec2() - drift) / span).to_pos2());
    egui::epaint::RectShape::filled(rect, round, Color32::WHITE).with_texture(texture.id(), uv).into()
}

/// The pattern's texture, at one and a half times the size it is shown, already as faint as it is drawn. About
/// three marks in eight take the logo's gradient; which ones is fixed, so the mix is the same every time.
fn monogram_tile() -> egui::ColorImage {
    const SCALE: f32 = 1.5;
    let n = (TILE * CELLS as f32 * SCALE) as usize;
    let (cell, mut pixels) = (TILE * SCALE, vec![Color32::TRANSPARENT; n * n]);
    let mark = cell * 0.32;
    for k in 0..CELLS * CELLS * 2 {
        let (row, column, second) = (k / 2 / CELLS, k / 2 % CELLS, k % 2 == 1);
        let at = if second { 0.75 } else { 0.25 };
        let (left, top) = ((column as f32 + at) * cell - mark / 2.0, (row as f32 + at) * cell - mark / 2.0);
        // Knuth's multiplicative hash: a spread that looks random without a random number crate.
        let coloured = (k as u32).wrapping_mul(2_654_435_761) >> 29 < 3;
        for bar in logo::bars(13) {
            let (x0, x1) = ((left + bar.x0 * mark).round() as usize, (left + bar.x1 * mark).round() as usize);
            let (y0, y1) = ((top + bar.y0 * mark).round() as usize, (top + bar.y1 * mark).round() as usize);
            for y in y0..y1.min(n) {
                for x in x0..x1.min(n) {
                    pixels[y * n + x] = if coloured {
                        let [r, g, b] = logo::color((x as f32 - left) / mark, (y as f32 - top) / mark, 0.0);
                        // Stronger than the white ones, as purple on near black is the dimmer of the two.
                        Color32::from_rgba_unmultiplied((r * 255.0) as u8, (g * 255.0) as u8, (b * 255.0) as u8, 11)
                    } else {
                        Color32::from_white_alpha(4)
                    };
                }
            }
        }
    }
    egui::ColorImage { size: [n, n], pixels }
}

/// Points of dotted line for each millisecond of a wait: a second is 100 points, and there is a dot every 50 ms.
const PER_MS: f32 = 0.1;
/// The longest a wait's line is drawn, 1.6 seconds of it. A longer wait still says its full length above it.
const LONGEST: f32 = 160.0;
/// The break a preview takes between runs of a macro that runs once per press.
const BETWEEN: f32 = 0.6;

/// Draws a macro's steps in order inside `rect`: a key cap for each press, and for each wait its length over a
/// dotted line as long as the wait, so two waits compare at a glance. With `playing` (seconds into a preview) the
/// steps play in real time: a cap lights as its key goes down and stays lit while it is held, and each wait's line
/// fills as it passes. `again` is for a macro that repeats, whose runs follow each other with no break between.
/// Steps that do not fit are counted at the end.
pub fn paint_steps(ui: &Ui, rect: Rect, steps: &[Step], playing: Option<f32>, opacity: f32, again: bool) {
    let mut painter = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
    painter.multiply_opacity(opacity);
    let secs = |step: &Step| if let Step::Wait(ms) = step { *ms as f32 / 1000.0 } else { 0.0 };
    // When each step comes, in seconds from the start of a run.
    let at: Vec<f32> = steps.iter().scan(0.0, |t, step| Some(std::mem::replace(t, *t + secs(step)))).collect();
    let round = (steps.iter().map(secs).sum::<f32>() + if again { 0.0 } else { BETWEEN }).max(0.3);
    let now = playing.map(|t| t % round);
    let (mut x, mid) = (rect.left(), rect.center().y);
    for (i, step) in steps.iter().enumerate() {
        let label = match step {
            Step::Tap(key) => key.clone(),
            Step::Wait(ms) => format!("{ms} ms"),
            other => other.says(),
        };
        // A key bind no key is known for yet is shown by its name.
        let label = label.replace('@', "");
        let line = if let Step::Wait(ms) = step { (*ms as f32 * PER_MS).clamp(1.5, LONGEST) } else { 0.0 };
        let width = match step {
            Step::Wait(_) => line.max(painter.layout_no_wrap(label.clone(), FontId::proportional(12.0), MUTED).size().x) + 12.0,
            _ => key_width(ui, &label),
        };
        if x + width > rect.right() - if i + 1 < steps.len() { 26.0 } else { 0.0 } {
            painter.text(pos2(x, mid), Align2::LEFT_CENTER, format!("+{}", steps.len() - i), FontId::proportional(12.5), MUTED);
            break;
        }
        // Seconds since the preview reached this step in the run playing, if it has.
        let since = now.map(|now| now - at[i]).filter(|since| *since >= 0.0);
        if let Step::Wait(_) = step {
            let waited = since.map_or(0.0, |since| since / secs(step).max(0.001));
            painter.text(pos2(x + width / 2.0, mid - 3.0), Align2::CENTER_CENTER, &label, FontId::proportional(12.0), MUTED);
            // The line, centred under the length, cut off where the wait ends: its last dot may be a part of one.
            let (start, end) = (x + (width - line) / 2.0, x + (width + line) / 2.0);
            let mut dot = start;
            while dot < end {
                let passed = waited <= 1.0 && dot - start < line * waited;
                let ink = if passed { INK } else { LINE };
                painter.line_segment([pos2(dot, mid + 9.0), pos2((dot + 2.0).min(end), mid + 9.0)], Stroke::new(1.5_f32, ink));
                dot += 5.0;
            }
        } else {
            // A key held down stays lit until the step that lets it go; anything else flashes and fades.
            let held = match step {
                Step::Down(key) => steps[i..].iter().position(|later| *later == Step::Up(key.clone())).map_or(0.0, |n| at[i + n] - at[i]),
                _ => 0.0,
            };
            let lit = since.map_or(0.0, |since| (1.0 - (since - held).max(0.0) / 0.45).max(0.0));
            paint_key(&painter, Rect::from_min_size(pos2(x, mid - 12.0), vec2(width, 24.0)), &label, lit, lit);
        }
        x += width + 6.0;
    }
}

/// cubic-bezier(.86, 0, .14, 1) at `p`. The point on the curve whose x is `p` is found by halving; its y is the
/// answer.
fn ease(p: f32) -> f32 {
    let curve = |a: f32, b: f32, s: f32| 3.0 * a * s * (1.0 - s).powi(2) + 3.0 * b * s * s * (1.0 - s) + s.powi(3);
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..24 {
        let mid = (low + high) / 2.0;
        if curve(EASE[0], EASE[2], mid) < p {
            low = mid;
        } else {
            high = mid;
        }
    }
    curve(EASE[1], EASE[3], (low + high) / 2.0)
}

/// How far through its trip a piece is `u` seconds into the intro, and how fast it is going on the sample's
/// scale: the slope of the curve over 3.6, kept between 0 and 1.
fn flight(u: f32) -> (f32, f32) {
    let p = ((u - MOVE.0) / (MOVE.1 - MOVE.0)).clamp(0.0, 1.0);
    let speed = if p > 0.0 && p < 1.0 { (ease((p + 0.01).min(1.0)) - ease((p - 0.01).max(0.0))) / 0.02 / 3.6 } else { 0.0 };
    (ease(p), speed.clamp(0.0, 1.0))
}

/// Paints the mark into `rect`, `t` seconds into its gradient. With `intro` (seconds into the intro) the pieces
/// are on their way in from the sides: each stretches with its speed, smears along its path as a camera would
/// record it, and trails speed lines and four ghosts. They stop where the cracks leave them, so the mark comes
/// together broken.
pub fn paint_mark(painter: &egui::Painter, rect: Rect, t: f32, alpha: f32, intro: Option<f32>) {
    let px = painter.ctx().pixels_per_point();
    let snap = |v: f32| (v * px).round() / px;
    // A small mark gets fewer, thicker lines, so each is still a pixel or two tall.
    let rows = if rect.height() < 80.0 { 13 } else { 26 };
    let bars = logo::bars(rows);
    let place = |x: f32, y: f32| pos2(rect.left() + x * rect.width(), rect.top() + y * rect.height());
    let colour = |x: f32, y: f32, strength: f32| {
        let [r, g, b] = logo::color(x, y, t).map(|c| (c * 255.0) as u8);
        Color32::from_rgb(r, g, b).gamma_multiply(alpha * strength)
    };
    let boxes: [Rect; 4] = std::array::from_fn(|piece| {
        bars.iter().filter(|b| b.piece == piece).fold(Rect::NOTHING, |all, b| all.union(Rect::from_min_max(place(b.x0, b.y0), place(b.x1, b.y1))))
    });
    let u = intro.unwrap_or(MOVE.1);
    let speed = flight(u).1;
    // How far each piece was from its place `lag` seconds ago.
    let away = |lag: f32| FROM.map(|side| side * TRAVEL * (1.0 - flight(u - lag).0));
    let here = away(0.0);

    // Three speed lines behind each piece, as long as the sample's and as thick as the mark's own lines.
    if speed > 0.05 {
        for (piece, area) in boxes.iter().enumerate() {
            let back = area.center().x + here[piece] + FROM[piece] * area.width() / 2.0;
            let at = (area.center() - rect.min) / rect.size();
            for (dy, length) in [(-20.0 / 31.0, 1.0), (0.0, 1.25), (20.0 / 31.0, 0.8)] {
                let y = snap(area.center().y + dy * area.height() / 2.0);
                let ends = [pos2(back, y), pos2(back + FROM[piece] * 150.0 * speed * length, y)];
                painter.line_segment(ends, Stroke::new(rect.height() / rows as f32 * 0.64, colour(at.x, at.y, 0.9 * speed)));
            }
        }
    }

    // (seconds behind, grown by, strength, a ghost), back to front.
    let mut layers: Vec<(f32, f32, f32, bool)> = Vec::new();
    if intro.is_some() {
        // The sample's ghosts: four copies 0.035 s apart, the nearest the strongest.
        layers.extend((1..=4).rev().map(|g| (g as f32 * 0.035, 0.0, 0.16 * (5 - g) as f32 / 4.0 + 0.06, true)));
        // A faint glow, which is the same bars larger.
        layers.extend([(0.0, 5.0, 0.05, false), (0.0, 2.5, 0.09, false)]);
    }
    if speed > 0.0 {
        // Motion blur: the mark as it was at twelve moments while the shutter was open, each one faint. Where
        // they all land on the same spot they add up to solid; along the direction of travel they smear.
        const SAMPLES: usize = 12;
        layers.extend((0..SAMPLES).rev().map(|n| (SHUTTER * n as f32 / SAMPLES as f32, 0.0, 0.28, false)));
    } else {
        layers.push((0.0, 0.0, 1.0, false));
    }
    let mut mesh = egui::Mesh::default();
    for (lag, grow, strength, ghost) in layers {
        // The mark stretches with its speed, up to half as wide again and a fifth flatter. Its ghosts do not.
        let (wide, flat) = if ghost { (1.0, 1.0) } else { (1.0 + 0.5 * speed, 1.0 - 0.2 * speed) };
        let shifts = away(lag);
        for bar in &bars {
            let shift = shifts[bar.piece];
            // A ghost shows only once it is more than 3 points behind.
            if ghost && (shift - here[bar.piece]).abs() <= 3.0 {
                continue;
            }
            let (centre, from, to) = (boxes[bar.piece].center(), place(bar.x0, bar.y0), place(bar.x1, bar.y1));
            let (x0, x1) = (centre.x + (from.x - centre.x) * wide + shift - grow, centre.x + (to.x - centre.x) * wide + shift + grow);
            let y0 = snap(centre.y + (from.y - centre.y) * flat) - grow;
            let y1 = y0 + snap((to.y - from.y) * flat).max(1.0 / px) + grow * 2.0;
            let i = mesh.vertices.len() as u32;
            for (x, y, at) in [(x0, y0, bar.x0), (x1, y0, bar.x1), (x1, y1, bar.x1), (x0, y1, bar.x0)] {
                mesh.colored_vertex(pos2(x, y), colour(at, bar.y0, strength));
            }
            mesh.add_triangle(i, i + 1, i + 2);
            mesh.add_triangle(i, i + 2, i + 3);
        }
    }
    painter.add(egui::Shape::mesh(mesh));
}

/// A number from 0 to 1 that is always the same for the same `n`.
fn roll(n: u32) -> f32 {
    let n = (n ^ (n >> 16)).wrapping_mul(0x7feb_352d);
    let n = (n ^ (n >> 15)).wrapping_mul(0x846c_a68b);
    ((n ^ (n >> 16)) >> 8) as f32 / (1u32 << 24) as f32
}

/// Paints the name. It rests in Coolvetica. For the half second after `since` passes 0, which is when the mark
/// lands in the intro or the loader, it flickers between that and Consolas, jumping sideways with a violet
/// double behind it. After that it stays still.
pub fn paint_name(painter: &egui::Painter, at: Pos2, anchor: Align2, size: f32, since: f32, ink: Color32) {
    let glitching = !calm() && (0.0..0.5).contains(&since);
    let frame = (since.max(0.0) / 0.055) as u32;
    let (font, jump) = if glitching {
        let consolas = FontId::new(size * 0.92, FontFamily::Name("glitch".into()));
        (if roll(frame) < 0.5 { consolas } else { FontId::proportional(size) }, (roll(frame + 977) - 0.5) * size * 0.16)
    } else {
        (FontId::proportional(size), 0.0)
    };
    let name = painter.layout_no_wrap("Lore".to_owned(), font, ink);
    let corner = anchor.anchor_size(at, name.size()).min;
    if glitching {
        painter.galley_with_override_text_color(corner - vec2(jump * 1.6, 0.0), name.clone(), VIOLET.gamma_multiply(ink.a() as f32 / 255.0 * 0.7));
    }
    painter.galley(corner + vec2(jump, 0.0), name, ink);
}

/// True when Windows is set not to show animations ("Animation effects" off). Other systems are not asked.
fn reduced_motion() -> bool {
    #[cfg(windows)]
    {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn SystemParametersInfoW(action: u32, param: u32, value: *mut std::ffi::c_void, ini: u32) -> i32;
        }
        const SPI_GETCLIENTAREAANIMATION: u32 = 0x1042;
        let mut on: i32 = 1;
        let ok = unsafe { SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&mut on as *mut i32).cast(), 0) };
        ok != 0 && on == 0
    }
    #[cfg(not(windows))]
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every text colour against every ground it is used on, at the 4.5:1 that small text needs.
    #[test]
    fn every_ink_reads_on_its_ground() {
        let light = |c: Color32| {
            let part = |v: u8| if v <= 10 { v as f32 / 255.0 / 12.92 } else { ((v as f32 / 255.0 + 0.055) / 1.055).powf(2.4) };
            0.2126 * part(c.r()) + 0.7152 * part(c.g()) + 0.0722 * part(c.b())
        };
        let pairs = [
            (INK, GROUND),
            (INK, CARD),
            (INK, SIDE),
            (INK, RAISED_LIT),
            (MUTED, GROUND),
            (MUTED, CARD),
            (MUTED, SIDE),
            (MUTED, WELL),
            (MUTED, RAISED),
            (GROUND, PAPER),
        ];
        for (ink, ground) in pairs {
            let (a, b) = (light(ink).max(light(ground)), light(ink).min(light(ground)));
            assert!((a + 0.05) / (b + 0.05) >= 4.5, "{ink:?} on {ground:?}");
        }
    }

    #[test]
    fn the_intro_curve_starts_slowly_and_ends_where_it_should() {
        assert!(ease(0.0).abs() < 0.001 && (ease(1.0) - 1.0).abs() < 0.001);
        assert!(ease(0.25) < 0.05 && (ease(0.5) - 0.5).abs() < 0.01 && ease(0.75) > 0.95);
        assert_eq!(flight(MOVE.1 + 1.0), (1.0, 0.0));
    }
}
