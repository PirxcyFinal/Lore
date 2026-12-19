//! The window: the intro, the three pages, and what is kept between sessions.
//!
//! The library, the master switch and the pasted settings are saved through eframe's own storage (a file in the
//! system's app-data folder). Everything that changes which macros can fire ends in `App::sync`, which hands
//! the engine the new list. The parts the pages are drawn with live in `widgets`.

use crate::api::{self, Failed, Login};
use crate::discord::Discord;
use crate::engine::{Capture, Engine, Event, Recording};
use crate::instance::{self, Claim};
use crate::logo;
use crate::look;
use crate::macros::{self, Input, Macro, Mode, Sight, Step};
use crate::settings::{self, Bind};
use crate::tray;
use crate::widgets::*;
use eframe::egui::{
    self, Align, Align2, Color32, FontId, Frame, Id, Layout, Margin, Rect, RichText, Sense, Stroke, StrokeKind, Ui, UiBuilder, Vec2, pos2, vec2,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

/// How long the intro stays up once the pieces have landed, and how long it takes to fade into the app.
const INTRO: f32 = MOVE.1 + 0.8;
const INTRO_FADE: f32 = 0.45;
const SIDE_WIDTH: f32 = 220.0;
/// The sidebar closed: a strip just wide enough for the mark and the page icons.
const NARROW: f32 = 64.0;
/// How long a notice stays, and how long a removed row takes to fade.
const NOTICE: f64 = 5.0;
/// The notice shown on a first launch and after each update (`not_for_sale`): the author's words from rbxcache,
/// word for word.
const NOT_FOR_SALE: &str = "THIS SOFTWARE MUST NOT BE SOLD.\nNEITHER ALONE NOR AS PART OF A BUNDLE.";
const PAID_FOR_IT: &str = "IF YOU PAID FOR THIS SOFTWARE OR RECEIVED IT AS PART OF A BUNDLE FOLLOWING PAYMENT,\nYOU HAVE BEEN SCAMMED AND SHOULD DEMAND YOUR MONEY BACK IMMEDIATELY.";
/// This build's version: the notice comes back when it changes.
const VERSION: &str = env!("CARGO_PKG_VERSION");
/// Seconds the notice stays up before its Continue button comes in.
const NOTICE_WAIT: f64 = 3.0;
/// The one red in Lore: the notice's, as rbxcache has it.
const WARNING: Color32 = Color32::from_rgb(255, 40, 40);
const LEAVE: f64 = 0.16;
/// How long Discovery shows the mark coming together before its list: until the pieces have landed and
/// the name has been read.
// The list is fetched meanwhile; a slower fetch keeps the loader up until it is in.
const LOADING: f32 = MOVE.1 + 0.55;

/// A picture of the window to take and then exit: `lore shot`.
pub struct Shot {
    pub path: std::path::PathBuf,
    pub page: String,
    pub seconds: f32,
    /// Where to pretend the pointer is, so a picture can show something pointed at.
    pub hover: Option<egui::Pos2>,
    /// Where to pretend it drags to from there, pressed, over the second that ends half a second before the
    /// picture; and whether it lets go once there, or is still holding on in the picture. To the same place and
    /// letting go, it is a click.
    pub drag: Option<(egui::Pos2, bool)>,
    /// Whether the pretended button is down.
    pub held: bool,
}

/// Opens the window, with `open` (a `.lore` file) added to the library, unless a window is open already: then
/// that one is brought forward and given the file, and this returns at once.
pub fn run(shot: Option<Shot>, open: Option<PathBuf>) -> eframe::Result {
    // A second copy would fire every macro a second time. A copy that is only taking a picture is not one.
    let listener = match shot.is_none().then(|| instance::claim(open.as_deref())) {
        Some(Claim::Second) => return Ok(()),
        Some(Claim::First(listener)) => Some(listener),
        _ => None,
    };
    let icon = egui::IconData { rgba: logo::icon(256), width: 256, height: 256 };
    let viewport =
        egui::ViewportBuilder::default().with_title("Lore").with_inner_size([980.0, 660.0]).with_min_inner_size([780.0, 520.0]).with_icon(icon);
    // LORE_DATA names another file to keep everything in, so a test run leaves the real library alone.
    let persistence_path = std::env::var_os("LORE_DATA").map(Into::into);
    eframe::run_native(
        "Lore",
        eframe::NativeOptions { viewport, persistence_path, ..Default::default() },
        Box::new(|cc| Ok(Box::new(App::new(cc, shot, open, listener)))),
    )
}

#[derive(Serialize, Deserialize)]
#[serde(default)]
struct Saved {
    macros: Vec<Macro>,
    on: bool,
    settings: String,
    /// Whether Lore shows on the player's Discord profile.
    discord: bool,
    /// The macro being made, kept as it is until it is done.
    draft: Macro,
    /// Whether the sidebar is closed down to its icons.
    narrow: bool,
    /// The version whose not-for-sale notice was last acknowledged; another (a first launch, or an update) shows it.
    seen: String,
    /// Who is logged in to Lore's API. Only they can publish.
    login: Option<Login>,
    /// Whether closing the window keeps Lore in the system tray, with its macros on.
    tray: bool,
    /// Whether macros stop while the player types in Roblox's chat.
    chat: bool,
    /// Whether the keyboard is drawn under the library.
    keyboard: bool,
}

impl Default for Saved {
    fn default() -> Self {
        Saved {
            macros: Vec::new(),
            on: true,
            settings: String::new(),
            discord: true,
            draft: Macro::default(),
            narrow: false,
            seen: String::new(),
            login: None,
            tray: false,
            chat: false,
            keyboard: true,
        }
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Page {
    Library,
    Maker,
    Market,
    Settings,
}

struct App {
    /// Where each macro last handed to the engine is in the library.
    sent: std::cell::RefCell<Vec<usize>>,
    saved: Saved,
    directory: Vec<Macro>,
    engine: Engine,
    discord: Discord,
    page: Page,
    /// When the page was opened, on egui's clock: its content comes up from then.
    page_since: f64,
    started: Instant,
    intro: bool,
    /// The macro whose trigger is waiting for a key.
    binding: Option<Target>,
    /// What just happened, whether it went wrong, and when.
    notice: Option<(String, bool, f64)>,
    /// The row fading out before it is removed, and since when.
    leaving: Option<(usize, f64)>,
    /// When the library last grew: its count in the sidebar lights up for a moment.
    grew: f64,
    /// When Discovery or the maker was last opened, which is when the loader began.
    loading_since: Option<f64>,
    search: String,
    filter: Option<Mode>,
    sort: Sort,
    /// How many settings the pasted code holds, or why it could not be read; and the key binds in it.
    read: Result<usize, String>,
    binds: Vec<Bind>,
    /// Whether the player has Easy Slide on in Rivals, when their code says.
    easy_slide: Option<bool>,
    /// A Discovery macro that slides, waiting for the player to say which key it slides on, and since when.
    asking: Option<(Macro, f64)>,
    /// The file this copy was started to open, then one message for each later start of Lore, with its file.
    opened: mpsc::Receiver<Option<PathBuf>>,
    shot: Option<Shot>,
    /// Answers from Lore's API, which is called on threads of its own, and where those threads send them.
    replies: mpsc::Receiver<Reply>,
    reply: mpsc::Sender<Reply>,
    /// A login waiting on the browser: setting it calls the login off.
    logging_in: Option<Arc<AtomicBool>>,
    /// Whether Discovery's online list is on its way.
    fetching: bool,
    /// Whether the settings code, once read, is out to be changed. It is kept out of sight otherwise.
    code_open: bool,
    /// When Remove from Discovery was first pressed: a second press within a few seconds takes the macro down.
    removing: Option<f64>,
    /// A macro from the library open in the maker: where it is in the library, and the copy being changed. The
    /// maker's own unfinished macro waits untouched meanwhile.
    editing: Option<(usize, Macro)>,
    /// A Discovery macro open in the maker, to change it there: the player's own, or anyone's for an admin.
    listing: Option<Macro>,
    faces: Faces,
    /// When Discovery's list came up out of the loader, for its tiles to come in one after another from then.
    list_since: Option<f64>,
    /// How many presses and releases a recording going on has caught so far.
    recorded: Option<usize>,
    /// When the not-for-sale notice could first be seen, for the wait before its button.
    notice_from: Option<f64>,
    /// How wide the sidebar is this frame, as it opens and closes: what sits over the page is centred on the rest.
    side_width: f32,
    /// The Discovery macro open in the overlay, and when it opened.
    detail: Option<(Macro, f64)>,
    /// The step being dragged to another place in the maker: where it is now, and how far into it it was taken hold of.
    carrying: Option<(usize, f32)>,
    /// Where each step in the maker is drawn, from the left of their row: a step travels to its place from here.
    step_at: Vec<f32>,
}

/// The order Discovery's macros are in.
#[derive(Clone, Copy, PartialEq)]
enum Sort {
    /// As the list comes: the ones that ship with Lore, then verified authors, then the newest.
    Featured,
    Downloads,
    Newest,
    Name,
}

impl Sort {
    const ALL: [(Sort, &str); 4] =
        [(Sort::Featured, "Featured"), (Sort::Downloads, "Most downloaded"), (Sort::Newest, "Newest"), (Sort::Name, "A to Z")];
}

/// A count in little room: 950, 1.2k, 3.4m.
fn short(n: u64) -> String {
    match n {
        0..1_000 => n.to_string(),
        1_000..1_000_000 => format!("{:.1}k", n as f64 / 1e3),
        _ => format!("{:.1}m", n as f64 / 1e6),
    }
}

/// What came back from Lore's API.
enum Reply {
    Listed(Result<Vec<Macro>, Failed>),
    LoggedIn(Result<Login, Failed>),
    Published(Result<Macro, Failed>),
    /// A Discovery macro changed in place, as the API now lists it.
    Changed(Result<Macro, Failed>),
    /// The logged-in player's name and picture now, checked when Lore starts.
    Named(Result<Login, Failed>),
    /// One of the player's own macros taken out of Discovery: its number there and its name.
    Removed(u64, String, Result<(), Failed>),
    /// A macro's number in Discovery and its count, now that it has been added here.
    Downloaded(u64, Result<u64, Failed>),
    /// A profile picture, from its address: round RGBA pixels `FACE` across, or None if it couldn't be had.
    Picture(String, Option<Vec<u8>>),
}

/// How many pixels across a profile picture is fetched at: enough for the largest it is drawn, on a 2x screen.
const FACE: u32 = 64;

/// Profile pictures, each fetched once by its address and then kept for as long as Lore is open.
struct Faces {
    /// None while it is on its way, and for good if it couldn't be had.
    known: HashMap<String, Option<egui::TextureHandle>>,
    /// The mark, for the macros that ship with Lore.
    lore: Option<egui::TextureHandle>,
}

impl Faces {
    /// The picture for an author with the picture at `url`: Lore's mark for its own macros, and none (yet) for
    /// one that is still on its way.
    fn of(&mut self, ctx: &egui::Context, reply: &mpsc::Sender<Reply>, author: &str, url: &str) -> Option<egui::TextureId> {
        if url.is_empty() {
            if author != "Lore" {
                return None;
            }
            let mark = || ctx.load_texture("lore face", image(api::round(logo::icon(FACE), FACE)), egui::TextureOptions::LINEAR);
            return Some(self.lore.get_or_insert_with(mark).id());
        }
        if let Some(known) = self.known.get(url) {
            return known.as_ref().map(egui::TextureHandle::id);
        }
        self.known.insert(url.into(), None);
        let (reply, ctx, url) = (reply.clone(), ctx.clone(), url.to_owned());
        std::thread::spawn(move || {
            let _ = reply.send(Reply::Picture(url.clone(), api::picture(&url, FACE)));
            ctx.request_repaint();
        });
        None
    }

    fn take(&mut self, ctx: &egui::Context, url: String, rgba: Option<Vec<u8>>) {
        let texture = rgba.map(|rgba| ctx.load_texture(url.as_str(), image(rgba), egui::TextureOptions::LINEAR));
        self.known.insert(url, texture);
    }
}

fn image(rgba: Vec<u8>) -> egui::ColorImage {
    egui::ColorImage::from_rgba_unmultiplied([FACE as usize; 2], &rgba)
}

/// A profile picture in a circle `size` across, or a plain circle while there is none.
fn paint_face(ui: &Ui, center: egui::Pos2, size: f32, face: Option<egui::TextureId>) {
    let rect = Rect::from_center_size(center, Vec2::splat(size));
    match face {
        Some(face) => {
            ui.painter().image(face, rect, Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)), Color32::WHITE);
        }
        None => {
            ui.painter().circle_filled(center, size / 2.0, Color32::from_gray(0x2e));
        }
    }
}

/// What a key pressed for "press a key" is for: a macro in the library, or the one being made.
#[derive(Clone, Copy, PartialEq)]
enum Target {
    Row(usize),
    Draft,
    /// The on/off key of the macro in the maker.
    Switch,
}

impl App {
    fn new(cc: &eframe::CreationContext<'_>, shot: Option<Shot>, open: Option<PathBuf>, listener: Option<TcpListener>) -> App {
        style(&cc.egui_ctx);
        let directory = macros::bundled();
        let mut saved: Saved = match (&shot, cc.storage) {
            (None, Some(storage)) => eframe::get_value(storage, eframe::APP_KEY).unwrap_or_default(),
            // A picture shows a library with something in it, and leaves the real one alone.
            _ => {
                let given = |name: &str| std::env::var(name).unwrap_or_default();
                // Every picture but the notice's own is taken as if the notice had been seen.
                let notice = shot.as_ref().is_some_and(|s| s.page == "notice");
                // The two halves of a hyperslide, on the side mouse buttons, as a player would have them.
                let keys = ["Mouse5", "Mouse4"].map(String::from);
                let mut macros: Vec<Macro> = directory.iter().zip(keys).map(|(m, trigger)| Macro { enabled: true, trigger, ..m.clone() }).collect();
                macros.extend(macros::parse(&given("LORE_MACRO")).unwrap_or_default().into_iter().map(|m| Macro { enabled: true, ..m }));
                // The macro in the maker: one handed in, or else one of Lore's own.
                let draft = macros::parse(&given("LORE_DRAFT")).ok().and_then(|given| given.into_iter().next());
                let draft = draft.or_else(|| directory.iter().find(|m| m.name == "Hyperslide: double jump").cloned()).unwrap_or_default();
                Saved {
                    macros,
                    settings: given("LORE_SETTINGS"),
                    draft,
                    narrow: given("LORE_NARROW") == "1",
                    seen: if notice { String::new() } else { VERSION.into() },
                    // A picture can be taken as if someone were logged in.
                    login: std::env::var("LORE_ACCOUNT").ok().map(|name| Login {
                        token: String::new(),
                        name,
                        avatar: std::env::var("LORE_AVATAR").unwrap_or_default(),
                        id: "shot".into(),
                        admin: false,
                    }),
                    ..Default::default()
                }
            }
        };
        // The file may have been edited, or written by a version with other rules.
        saved.macros.retain(|m| m.check().is_ok());
        let page = match shot.as_ref().map(|s| s.page.as_str()) {
            Some("market" | "loading" | "detail" | "slide") => Page::Market,
            Some("settings") => Page::Settings,
            Some("maker" | "edit") => Page::Maker,
            _ => Page::Library,
        };
        // A picture of Discovery loading is taken without the intro over it.
        let intro = shot.as_ref().is_none_or(|s| s.page != "loading");
        // A picture of the maker changing the first macro in the library.
        let editing = shot.as_ref().filter(|s| s.page == "edit").and_then(|_| saved.macros.first()).map(|m| (0, m.clone()));
        let (files, opened) = mpsc::channel();
        let (reply, replies) = mpsc::channel();
        if open.is_some() {
            let _ = files.send(open);
        }
        if let Some(listener) = listener {
            let ctx = cc.egui_ctx.clone();
            // Started again while in the tray, Lore comes back out of it.
            instance::listen(listener, files, move || {
                tray::show();
                ctx.request_repaint();
            });
        }
        // A picture of the overlay opens it on the hyperslide macro.
        let detail = shot.as_ref().filter(|s| s.page == "detail").and_then(|_| directory.iter().find(|m| m.name == "Hyperslide: double jump"));
        // Logged in, it is shown as the player's own, with the way to take it down.
        let own = |m: Macro| match &saved.login {
            Some(login) => Macro { id: Some(1), author_id: login.id.clone(), author: login.name.clone(), avatar: login.avatar.clone(), ..m },
            None => m,
        };
        let detail = detail.cloned().map(|m| (own(m), 0.0));
        // A picture of the slide question asks it about Infinite Slides.
        let asking = shot.as_ref().filter(|s| s.page == "slide").and_then(|_| directory.iter().find(|m| m.name == "Infinite Slides"));
        let asking = asking.cloned().map(|m| (m, 0.0));
        let mut app = App {
            sent: Default::default(),
            saved,
            directory,
            engine: Engine::start(),
            discord: Discord::start(),
            page,
            // The first page comes up as the intro fades off it.
            page_since: if !intro {
                0.0
            } else if calm() {
                1.2
            } else {
                INTRO as f64
            },
            started: Instant::now(),
            intro,
            loading_since: None,
            binding: None,
            replies,
            reply,
            logging_in: None,
            fetching: false,
            code_open: false,
            removing: None,
            editing,
            listing: None,
            faces: Faces { known: HashMap::new(), lore: None },
            list_since: None,
            recorded: None,
            detail,
            notice: None,
            leaving: None,
            grew: f64::MIN,
            search: String::new(),
            filter: None,
            sort: Sort::Featured,
            read: Ok(0),
            binds: Vec::new(),
            easy_slide: None,
            side_width: SIDE_WIDTH,
            carrying: None,
            step_at: Vec::new(),
            notice_from: None,
            asking,
            opened,
            shot,
        };
        app.read_settings();
        // A library from before one key started one macro: the later of two on the same key stays on.
        let off: Vec<String> = (0..app.saved.macros.len()).rev().filter_map(|i| one_per_key(&mut app.saved.macros, i)).collect();
        if !off.is_empty() {
            app.say(&cc.egui_ctx, off.join(" "), false);
        }
        if app.shot.is_none() {
            let ctx = cc.egui_ctx.clone();
            tray::start(cc, move || ctx.request_repaint());
            if let Some(token) = app.saved.login.as_ref().map(|login| login.token.clone()) {
                app.call(&cc.egui_ctx, move || Reply::Named(api::me(&token)));
            }
            if !app.ready() {
                app.page = Page::Settings;
            }
            app.sync();
        } else if app.page == Page::Market && std::env::var_os("LORE_API").is_some() {
            // A picture of Discovery leaves the network alone, unless it was pointed at an API of its own.
            app.fetching = true;
            app.call(&cc.egui_ctx, || Reply::Listed(api::list()));
        }
        app
    }

    /// Whether Lore has the player's key binds. Until it does, nothing can be added and nothing runs.
    fn ready(&self) -> bool {
        !self.binds.is_empty()
    }

    /// Hands the engine the macros that are on, each with the player's own keys in place of its key binds. One
    /// whose keys cannot be worked out is left out; its row says why.
    fn sync(&self) {
        self.engine.set_on(self.saved.on);
        self.engine.set_chat(self.saved.chat);
        // Those off go too when they have an on/off key, for the engine to watch it.
        let run = self.saved.macros.iter().enumerate().filter(|(_, m)| (m.enabled || !m.switch.is_empty()) && self.ready());
        let (sent, run): (Vec<usize>, Vec<Macro>) = run.filter_map(|(i, m)| Some((i, m.runnable(&self.binds).ok()?))).unzip();
        *self.sent.borrow_mut() = sent;
        self.engine.set_macros(run);
        self.show_status();
    }

    fn show_status(&self) {
        let on = self.saved.macros.iter().filter(|m| m.enabled).count();
        self.discord.show(self.saved.discord.then_some((on, self.saved.macros.len())));
    }

    /// Takes in the macros switched on or off with their on/off keys. The engine has already done it, so it is
    /// told again only if that switched another macro off.
    fn take_switched(&mut self, ctx: &egui::Context) {
        let switched = self.engine.switched();
        for &(n, on) in &switched {
            let Some(i) = self.sent.borrow().get(n).copied() else { continue };
            let Some(m) = self.saved.macros.get_mut(i) else { continue };
            m.enabled = on;
            let said = format!("{} is {}.", m.name, if on { "on" } else { "off" });
            match on.then(|| one_per_key(&mut self.saved.macros, i)).flatten() {
                Some(off) => {
                    self.say(ctx, format!("{said} {off}"), false);
                    self.sync();
                }
                None => self.say(ctx, said, false),
            }
        }
        if !switched.is_empty() {
            self.show_status();
        }
    }

    fn read_settings(&mut self) {
        let read = if self.saved.settings.trim().is_empty() { Ok((0, Vec::new(), None)) } else { settings::read(&self.saved.settings) };
        (self.read, self.binds, self.easy_slide) = match read {
            Ok((count, binds, easy_slide)) => (Ok(count), binds, easy_slide),
            Err(why) => (Err(why), Vec::new(), None),
        };
    }

    fn say(&mut self, ctx: &egui::Context, what: impl Into<String>, bad: bool) {
        self.notice = Some((what.into(), bad, ctx.input(|i| i.time)));
    }

    /// The macro the maker is working on: one from the library being changed, or the maker's own.
    fn draft(&mut self) -> &mut Macro {
        if let Some(m) = &mut self.listing {
            return m;
        }
        match &mut self.editing {
            Some((_, m)) => m,
            None => &mut self.saved.draft,
        }
    }

    /// Opens a macro from the library in the maker, to change it there.
    fn edit(&mut self, ctx: &egui::Context, i: usize) {
        let Some(m) = self.saved.macros.get(i) else { return };
        self.editing = Some((i, m.clone()));
        self.listing = None;
        if self.binding.take_if(|target| matches!(target, Target::Draft | Target::Switch)).is_some() {
            self.engine.end_capture();
        }
        self.open(ctx, Page::Maker);
    }

    /// Sends a macro to Discovery under the logged-in player's name, logging them in first if need be.
    fn publish(&mut self, ctx: &egui::Context, m: &Macro) {
        let Some(login) = &self.saved.login else { return self.log_in(ctx) };
        // The API can't know what ships with Lore, so a copy of one of those is caught here.
        if let Some(own) = macros::bundled().into_iter().find(|own| own.plays_like(m)) {
            return self.say(ctx, format!("This plays the same as \"{}\", which comes with Lore and is already in Discovery.", own.name), true);
        }
        let m = Macro { author: login.name.clone(), verified: false, avatar: String::new(), ..m.clone() };
        let token = login.token.clone();
        self.say(ctx, format!("Publishing {}...", m.name), false);
        self.call(ctx, move || Reply::Published(api::publish(&token, &m)));
    }

    /// Asks for a PNG file and makes it the picture step `at` clicks, or that of a new step at the end.
    fn pick_image(&mut self, ctx: &egui::Context, at: Option<usize>) {
        let dialog = rfd::FileDialog::new().set_title("Pick the image to click").add_filter("PNG image", &["png"]);
        let Some(file) = dialog.pick_file() else { return };
        match std::fs::read(&file).map_err(|why| why.to_string()).and_then(|png| look::text(&png)) {
            Ok(png) => {
                let steps = &mut self.draft().steps;
                match at.and_then(|i| steps.get_mut(i)) {
                    // Another picture for a step that has one keeps how that step clicks.
                    Some(Step::Image(sight)) => sight.png = png,
                    Some(step) => *step = Step::Image(Sight::of(png)),
                    None => steps.push(Step::Image(Sight::of(png))),
                }
            }
            Err(why) => self.say(ctx, format!("Could not use {}: {}.", file.display(), why.replacen("its image", "the image", 1)), true),
        }
    }

    /// Runs `job` (a call to Lore's API) on a thread of its own; its answer is taken in `take_replies`.
    fn call(&self, ctx: &egui::Context, job: impl FnOnce() -> Reply + Send + 'static) {
        let (reply, ctx) = (self.reply.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = reply.send(job());
            ctx.request_repaint();
        });
    }

    /// Starts a login through the browser, or calls off one that is waiting.
    fn log_in(&mut self, ctx: &egui::Context) {
        if let Some(cancel) = self.logging_in.take() {
            return cancel.store(true, Ordering::Relaxed);
        }
        let cancel = Arc::new(AtomicBool::new(false));
        self.logging_in = Some(cancel.clone());
        self.say(ctx, "Log in with Discord in your browser, then come back here.", false);
        self.call(ctx, move || Reply::LoggedIn(api::log_in(api::open_in_browser, &cancel)));
    }

    fn log_out(&mut self, ctx: &egui::Context) {
        if let Some(login) = self.saved.login.take() {
            std::thread::spawn(move || api::log_out(&login.token));
            self.say(ctx, "Logged out.", false);
        }
    }

    fn take_replies(&mut self, ctx: &egui::Context) {
        for reply in self.replies.try_iter().collect::<Vec<_>>() {
            match reply {
                Reply::Listed(listed) => {
                    self.fetching = false;
                    match listed {
                        Ok(online) => self.directory = macros::listed(online),
                        Err(Failed::LoggedOut) => {}
                        Err(Failed::Said(why)) => self.say(ctx, format!("Only the macros that ship with Lore are here. {why}"), true),
                    }
                }
                Reply::LoggedIn(Ok(login)) => {
                    self.logging_in = None;
                    self.say(ctx, format!("Logged in as {}.", login.name), false);
                    self.saved.login = Some(login);
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                }
                Reply::LoggedIn(Err(why)) => {
                    self.logging_in = None;
                    self.say(ctx, failed(why), true);
                }
                Reply::Published(Ok(m)) => {
                    self.say(ctx, format!("Published {}. It is in Discovery for everyone now.", m.name), false);
                }
                Reply::Published(Err(Failed::LoggedOut)) | Reply::Changed(Err(Failed::LoggedOut)) | Reply::Named(Err(Failed::LoggedOut)) => {
                    if self.saved.login.take().is_some() {
                        self.say(ctx, "Your login ran out. Log in again to publish.", true);
                    }
                }
                Reply::Published(Err(why)) | Reply::Changed(Err(why)) => self.say(ctx, failed(why), true),
                Reply::Changed(Ok(m)) => {
                    self.listing = None;
                    self.say(ctx, format!("Saved {} to Discovery.", m.name), false);
                    // Back to Discovery, which fetches the list afresh with the change in it.
                    if self.page == Page::Maker {
                        self.open(ctx, Page::Market);
                    }
                }
                Reply::Named(Ok(now)) => {
                    if let Some(login) = &mut self.saved.login {
                        *login = Login { token: std::mem::take(&mut login.token), ..now };
                    }
                }
                Reply::Removed(id, name, Ok(())) => {
                    self.directory.retain(|m| m.id != Some(id));
                    self.say(ctx, format!("Took {name} out of Discovery."), false);
                }
                Reply::Removed(_, _, Err(Failed::LoggedOut)) => {
                    self.saved.login = None;
                    self.say(ctx, "Your login ran out. Log in again to take it down.", true);
                }
                Reply::Removed(_, _, Err(why)) => self.say(ctx, failed(why), true),
                Reply::Downloaded(id, Ok(count)) => {
                    if let Some(m) = self.directory.iter_mut().find(|m| m.id == Some(id)) {
                        m.downloads = count;
                    }
                }
                // The macro was added all the same; only its count is behind.
                Reply::Downloaded(_, Err(_)) => {}
                Reply::Picture(url, rgba) => self.faces.take(ctx, url, rgba),
                // Offline, say: the login is kept for when the API can be reached.
                Reply::Named(Err(_)) => {}
            }
        }
    }

    fn open(&mut self, ctx: &egui::Context, page: Page) {
        if self.page != page {
            self.page = page;
            self.page_since = ctx.input(|i| i.time);
            // Every visit fetches the list afresh, and the loader plays while it does. A picture shows the macros
            // that ship with Lore.
            if page == Page::Market && self.shot.is_none() && !self.fetching {
                self.fetching = true;
                self.call(ctx, || Reply::Listed(api::list()));
            }
            if matches!(page, Page::Market | Page::Maker) {
                self.loading_since = None;
                self.list_since = None;
            }
            self.detail = None;
        }
    }

    fn import(&mut self, ctx: &egui::Context, text: &str) {
        if !self.ready() {
            self.open(ctx, Page::Settings);
            return self.say(ctx, "Paste your Rivals settings code first, then add the macro again.", true);
        }
        if text.len() > 1_000_000 {
            return self.say(ctx, "That is too long to be a macro", true);
        }
        match macros::parse(text) {
            Ok(new) => {
                let what = if new.len() == 1 { new[0].name.clone() } else { format!("{} macros", new.len()) };
                // Off until its steps have been looked at: pasted text can come from anywhere.
                self.saved.macros.extend(new.into_iter().map(|m| Macro { enabled: false, ..m.unlisted() }));
                self.grew = ctx.input(|i| i.time);
                self.say(ctx, format!("Added {what}. Switch it on to use it."), false);
            }
            Err(why) => self.say(ctx, why, true),
        }
    }

    /// Takes a settings code from the clipboard in place of the one held. One that cannot be used is refused, so
    /// a stray paste never costs the player the code that works.
    fn paste_code(&mut self, ctx: &egui::Context, text: String) {
        let read = if text.len() > 200_000 { Err("That is too long to be a settings code".into()) } else { settings::read(&text) };
        match read {
            Err(why) => self.say(ctx, why, true),
            Ok((_, binds, _)) if binds.is_empty() => self.say(ctx, "That code has no keyboard binds in it", true),
            Ok(_) => {
                let was = self.ready();
                self.saved.settings = text;
                self.read_settings();
                self.sync();
                self.say(ctx, if was { "Key binds read again." } else { "Key binds read. You can add macros now." }, false);
            }
        }
    }

    /// Adds the macros in a `.lore` file: one opened with Lore, or dropped on the window.
    fn import_file(&mut self, ctx: &egui::Context, file: &Path) {
        self.open(ctx, Page::Library);
        if std::fs::metadata(file).is_ok_and(|about| about.len() > 1_000_000) {
            return self.say(ctx, "That file is too big to be a macro", true);
        }
        match std::fs::read_to_string(file) {
            Ok(text) => self.import(ctx, &text),
            Err(why) => self.say(ctx, format!("Could not read {}: {why}", file.display()), true),
        }
    }

    /// Moves a finished "press a key" into the macro it was for.
    fn take_capture(&mut self, ctx: &egui::Context) {
        let Some(target) = self.binding else { return };
        match self.engine.captured() {
            Capture::Waiting => {}
            Capture::Idle => self.binding = None,
            Capture::Got(input) => {
                self.engine.end_capture();
                self.binding = None;
                // The new macro's keys are checked with the rest of it, when it is kept.
                match target {
                    Target::Row(i) => self.set_key(ctx, i, input),
                    Target::Draft => self.draft().trigger = input.name().into(),
                    Target::Switch => self.draft().switch = input.name().into(),
                }
            }
        }
    }

    /// Pins macro `i` to the top of the library, or lets it go from there. The pinned ones come first, each group in
    /// the order it had; the rows travel to their new places on their own.
    fn pin(&mut self, i: usize) {
        let Some(m) = self.saved.macros.get_mut(i) else { return };
        m.pinned = !m.pinned;
        // Whatever holds a place in the library keeps hold of the same macro.
        let order = pinned_first(&self.saved.macros);
        let now = |old: usize| order.iter().position(|&at| at == old).unwrap_or(old);
        if let Some((at, _)) = &mut self.editing {
            *at = now(*at);
        }
        if let Some(Target::Row(at)) = &mut self.binding {
            *at = now(*at);
        }
        self.saved.macros = order.iter().map(|&at| self.saved.macros[at].clone()).collect();
        self.sync();
    }

    /// Gives macro `i` in the library the key that starts it: one pressed when asked for, or one the macro was
    /// dragged onto.
    fn set_key(&mut self, ctx: &egui::Context, i: usize, input: Input) {
        let Some(m) = self.saved.macros.get_mut(i) else { return };
        let before = std::mem::replace(&mut m.trigger, input.name().into());
        match m.check() {
            // Its first key: it was asked for as it was added or switched on, so on it goes.
            Ok(()) if before.is_empty() => {
                m.enabled = true;
                let said = format!("{} is on, and starts with {}.", m.name, m.trigger);
                let off = one_per_key(&mut self.saved.macros, i);
                self.say(ctx, off.map_or(said.clone(), |off| format!("{said} {off}")), false);
                self.sync();
            }
            Ok(()) => {
                let said = format!("{} starts with {} now.", m.name, m.trigger);
                let off = one_per_key(&mut self.saved.macros, i);
                self.say(ctx, off.map_or(said.clone(), |off| format!("{said} {off}")), false);
                self.sync();
            }
            Err(why) => {
                m.trigger = before;
                self.say(ctx, why, true);
            }
        }
    }

    /// The sidebar. `open` runs from 0, closed down to its icons, to 1, open: words fade as it closes, and
    /// nothing is laid out wider than the strip, so the panel can get that narrow.
    fn side(&mut self, ui: &mut Ui, t: f32, open: f32) {
        let now = ui.input(|i| i.time);
        let (head, name) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::hover());
        name.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, "Lore"));
        paint_mark(ui.painter(), Rect::from_min_size(head.min, Vec2::splat(40.0)), t, 1.0, None);
        // Painted at a fixed place, as the name changes width when it flickers.
        let words = ui.painter().with_clip_rect(head.intersect(ui.clip_rect()));
        paint_name(&words, head.left_center() + vec2(48.0, 0.0), Align2::LEFT_CENTER, 26.0, t - MOVE.1, INK.gamma_multiply(open));
        // The switch sits at the end of the name when open, and under the mark when closed.
        let wide = pos2(head.right() - 14.0, head.center().y);
        let closed = pos2(head.left() + 20.0, head.bottom() + 26.0);
        let spot = Rect::from_center_size(closed + (wide - closed) * open, Vec2::splat(30.0));
        let what = if self.saved.narrow { "Open the sidebar" } else { "Close the sidebar" };
        if icon_button_at(ui, spot, Id::new("side switch"), Icon::Panel, what).on_hover_text(what).clicked() {
            self.saved.narrow = !self.saved.narrow;
        }
        ui.add_space(20.0 + 32.0 * (1.0 - open));

        let pages = [
            (Page::Library, Icon::Rows, "Your macros"),
            (Page::Market, Icon::Grid, "Discovery"),
            (Page::Maker, Icon::Plus, "Make a macro"),
            (Page::Settings, Icon::Sliders, "Settings"),
        ];
        let (_, area) = ui.allocate_space(vec2(ui.available_width(), pages.len() as f32 * 42.0 - 4.0));
        let slot = |i: usize| Rect::from_min_size(area.min + vec2(0.0, i as f32 * 42.0), vec2(area.width(), 38.0));
        let chosen = pages.iter().position(|p| p.0 == self.page).unwrap_or(0);
        // The plate behind the open page slides to it.
        let plate = slide(ui.ctx(), Id::new("nav plate"), slot(chosen).top(), slot(chosen).top());
        ui.painter().rect_filled(slot(0).translate(vec2(0.0, plate - area.top())), 9.0, RAISED);
        for (i, (page, icon, label)) in pages.into_iter().enumerate() {
            let rect = slot(i);
            let mut response = ui.interact(rect, Id::new(("nav", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            if open < 0.5 {
                // With the words gone, pointing at a page's icon says which it is.
                response = response.on_hover_text(label);
            }
            response.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, i == chosen, label));
            let lit = glide(ui.ctx(), response.id.with("lit"), 0.0, f32::from(i == chosen || response.hovered() || response.has_focus()));
            let ink = MUTED.lerp_to_gamma(INK, lit);
            paint_icon(ui, rect.left_center() + vec2(20.0, 0.0), icon, ink, 1.0);
            // The words, the lock and the count go as the sidebar closes, clipped to the strip so none spills out.
            let words = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
            words.text(rect.left_center() + vec2(40.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(15.0), ink.gamma_multiply(open));
            let end = rect.left_center() + vec2(SIDE_WIDTH - 32.0, 0.0);
            if page != Page::Settings && !self.ready() {
                paint_icon(ui, end - vec2(19.0, 0.0), Icon::Lock, MUTED.gamma_multiply(open), 1.0);
            } else if page == Page::Library && !self.saved.macros.is_empty() {
                let fresh = (1.0 - (now - self.grew) / 0.9).clamp(0.0, 1.0) as f32;
                let count = self.saved.macros.len().to_string();
                let ink = MUTED.lerp_to_gamma(INK, fresh).gamma_multiply(open);
                words.text(end - vec2(13.0, 0.0), Align2::RIGHT_CENTER, count, FontId::proportional(13.0), ink);
            }
            if response.has_focus() {
                ui.painter().rect_stroke(rect, 9.0, Stroke::new(1.5_f32, INK), StrokeKind::Inside);
            }
            if response.clicked() {
                self.open(ui.ctx(), page);
            }
        }

        ui.with_layout(Layout::bottom_up(Align::Min), |ui| {
            let (title, status) = if self.engine.blocked() {
                let why = if cfg!(target_os = "macos") {
                    "Allow Lore under Accessibility in System Settings, then open it again."
                } else {
                    "Lore needs an X11 session to read the keyboard."
                };
                ("Macros cannot run", why)
            } else if !self.ready() {
                ("Macros waiting", "Paste your settings code first.")
            } else if self.saved.on && self.engine.chatting() {
                ("Macros paused", "You are typing in chat. Enter or Esc brings them back.")
            } else if self.saved.on {
                ("Macros on", if crate::engine::ONLY_IN_ROBLOX { "They fire while Roblox is in front." } else { "Ready to fire." })
            } else {
                ("Macros off", "Nothing will fire.")
            };
            // Measured first and then painted: a box that grows upward from the bottom has to know its height. The
            // words are laid out for the open sidebar, and shrink away with it to leave the switch alone.
            let status = ui.painter().layout(status.into(), FontId::proportional(13.0), MUTED, SIDE_WIDTH - 32.0 - 74.0);
            let height = 38.0 + (status.size().y + 7.0) * open;
            let (rect, panel) = ui.allocate_exact_size(vec2(ui.available_width(), height), Sense::hover());
            panel.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{title}. {}", status.text())));
            // Closed, the box goes too and leaves the switch on its own.
            ui.painter().rect(rect, 12.0, CARD.gamma_multiply(open), Stroke::new(1.0_f32, LINE.gamma_multiply(open)), StrokeKind::Inside);
            let words = ui.painter().with_clip_rect(rect.shrink(1.0).intersect(ui.clip_rect()));
            words.text(rect.min + vec2(12.0, 11.0), Align2::LEFT_TOP, title, FontId::proportional(15.0), INK.gamma_multiply(open));
            words.galley_with_override_text_color(rect.min + vec2(12.0, 32.0), status, MUTED.gamma_multiply(open));
            let x = rect.center().x + (rect.right() - 31.0 - rect.center().x) * open;
            let switch = Rect::from_center_size(pos2(x, rect.center().y), vec2(38.0, 22.0));
            if toggle_at(ui, switch, Id::new("master"), &mut self.saved.on, "Macros").changed() {
                self.sync();
            }
            // Who is logged in, by their Discord picture; it opens Settings, where they can log out.
            if let Some(login) = self.saved.login.clone() {
                ui.add_space(8.0);
                let (rect, response) = ui.allocate_exact_size(vec2(ui.available_width(), 40.0), Sense::click());
                let said = format!("Logged in as {}", login.name);
                let response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
                let response = if open < 0.5 { response.on_hover_text(&said) } else { response };
                response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &said));
                let lit = glide(ui.ctx(), response.id.with("lit"), 0.0, f32::from(response.hovered() || response.has_focus()));
                ui.painter().rect_filled(rect, 9.0, RAISED.gamma_multiply(lit));
                let face = self.faces.of(ui.ctx(), &self.reply, &login.name, &login.avatar);
                paint_face(ui, rect.left_center() + vec2(20.0, 0.0), 26.0, face);
                let words = ui.painter().with_clip_rect(rect.intersect(ui.clip_rect()));
                let name = FontId::proportional(14.5);
                words.text(rect.left_center() + vec2(42.0, 0.0), Align2::LEFT_CENTER, &login.name, name, INK.gamma_multiply(open));
                if response.has_focus() {
                    ui.painter().rect_stroke(rect, 9.0, Stroke::new(1.5_f32, INK), StrokeKind::Inside);
                }
                if response.clicked() {
                    self.open(ui.ctx(), Page::Settings);
                }
            }
        });
    }

    /// What the library and Discovery show until a settings code has given Lore the player's keys.
    fn gate(&mut self, ui: &mut Ui, title: &str) {
        head(ui, title, "Locked until Lore has your key binds.", |_| {});
        Frame::new().fill(CARD).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(14).inner_margin(Margin::same(22)).show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new("Your key binds come first").size(19.0));
            let why = "A macro presses the keys you play with, so Lore reads them from your Rivals settings before it adds or runs one.";
            ui.label(RichText::new(why).color(MUTED));
            ui.add_space(8.0);
            if button(ui, Some(Icon::Sliders), "Open Settings", Kind::Primary).clicked() {
                self.open(ui.ctx(), Page::Settings);
            }
        });
    }

    fn library(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        let about = match self.saved.macros.iter().filter(|m| m.enabled).count() {
            _ if self.saved.macros.is_empty() => "The macros you add are kept here.".to_owned(),
            on if !self.saved.on => format!("All off for now. Turn them back on and the {on} that were on carry on."),
            on => format!("{on} of {} switched on. One that is on runs whenever its key is pressed.", self.saved.macros.len()),
        };
        let (mut paste, mut rest) = (false, false);
        let (some, on, keyboard) = (!self.saved.macros.is_empty(), self.saved.on, &mut self.saved.keyboard);
        head(ui, "Your macros", &about, |ui| {
            paste = button(ui, Some(Icon::Paste), "Paste a macro", Kind::Plain).clicked();
            if !some {
                return;
            }
            // One press stops every macro, and the next brings back the ones that were on.
            let (label, kind) = if on { ("Turn all off", Kind::Plain) } else { ("Turn back on", Kind::Primary) };
            rest = button(ui, Some(Icon::Switch), label, kind).clicked();
            let (spot, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
            let what = if *keyboard { "Hide the keyboard" } else { "Show the keyboard" };
            if icon_button_at(ui, spot, Id::new("keyboard switch"), Icon::Keys, what).on_hover_text(what).clicked() {
                *keyboard = !*keyboard;
            }
        });
        if rest {
            self.saved.on = !self.saved.on;
            self.sync();
        }
        if self.saved.macros.is_empty() {
            Frame::new().fill(CARD).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(14).inner_margin(Margin::same(22)).show(ui, |ui| {
                ui.set_width(ui.available_width());
                ui.label(RichText::new("No macros yet").size(19.0));
                ui.label(
                    RichText::new("Pick some from Discovery, open a .lore file someone sent you, or copy a macro and paste it here.").color(MUTED),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if button(ui, Some(Icon::Grid), "Open Discovery", Kind::Primary).clicked() {
                        self.open(ui.ctx(), Page::Market);
                    }
                    paste |= button(ui, Some(Icon::Paste), "Paste a macro", Kind::Quiet).clicked();
                });
            });
        }
        if paste {
            // The clipboard comes back as a paste event, the same as Ctrl+V.
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
        }
        if self.saved.macros.is_empty() {
            return;
        }

        const ROW: f32 = 62.0;
        let keys = keys(&self.saved.macros);
        let (mut changed, mut bind, mut share, mut remove, mut on) = (false, None, None, None, None);
        let (mut edit, mut publish, mut pin) = (None, None, None);
        // A macro taken hold of in the list is carried to a key on the keyboard under it.
        let carried = egui::DragAndDrop::payload::<usize>(ui.ctx()).map(|i| *i);
        let mut dropped = None;
        if self.saved.keyboard {
            egui::TopBottomPanel::bottom("keyboard").frame(Frame::new()).show_separator_line(false).show_inside(ui, |ui| {
                ui.add_space(12.0);
                Frame::new().fill(CARD).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(14).inner_margin(Margin::same(14)).show(ui, |ui| {
                    let t = self.started.elapsed().as_secs_f32();
                    // The pattern behind the page, smaller, fills the room the keys leave. Its place is kept under
                    // all the card holds, and it is painted once the card's size is known.
                    let pattern = ui.painter().add(egui::Shape::Noop);
                    ui.horizontal(|ui| {
                        ui.label(RichText::new("Drag a macro onto a key, or click a key, to start it with that key.").small().color(MUTED));
                        // What the two kinds of key that stand out mean.
                        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                            for (label, on) in [("Macro off", false), ("Macro on", true)] {
                                ui.label(RichText::new(label).small().color(MUTED));
                                let (swatch, _) = ui.allocate_exact_size(vec2(17.0, 15.0), Sense::hover());
                                let glow = on.then(|| mark_colour(0.5, 0.5, t));
                                let (cap, _) = paint_cap(ui.painter(), swatch, 4.into(), 3.0, 0.0, f32::from(on), 0.0, glow);
                                if !on {
                                    ui.painter().rect_stroke(cap, 4.0, Stroke::new(1.0_f32, MUTED), StrokeKind::Inside);
                                }
                                ui.add_space(8.0);
                            }
                        });
                    });
                    ui.add_space(8.0);
                    dropped = board(ui, &self.saved.macros, self.saved.on, carried.is_some(), t);
                    ui.painter().set(pattern, monogram(ui.ctx(), ui.min_rect().expand(13.0), 13.into(), t, 0.6));
                });
            });
        }
        // With all of them off, the list steps back.
        let awake = 0.5 + 0.5 * glide(ui.ctx(), Id::new("awake"), f32::from(self.saved.on), f32::from(self.saved.on));
        let draggable = self.saved.keyboard;
        // The key of the macro pointed at, for the keyboard to ring.
        let mut pointed = String::new();
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let (_, area) = ui.allocate_space(vec2(ui.available_width(), ROW * keys.len() as f32));
            // One panel holds every row, with a line between each two.
            ui.painter().rect(area, 14.0, CARD, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
            for (i, m) in self.saved.macros.iter_mut().enumerate() {
                let home = i as f32 * ROW;
                if i > 0 {
                    ui.painter().hline(area.x_range().shrink(18.0), area.top() + home, Stroke::new(1.0_f32, LINE));
                }
                // A row travels to its place: when one above it goes, the rest slide up.
                let top = slide(ui.ctx(), keys[i].with("top"), home, home);
                let rect = Rect::from_min_size(area.min + vec2(0.0, top), vec2(area.width(), ROW));
                let gone = self.leaving.filter(|l| l.0 == i).map_or(0.0, |l| ((now - l.1) / LEAVE) as f32);
                let shown = glide(ui.ctx(), keys[i].with("shown"), 0.0, 1.0) * (1.0 - gone).max(0.0) * awake;
                if ui.rect_contains_pointer(rect) {
                    pointed.clone_from(&m.trigger);
                }
                let acted = row(ui, rect, keys[i], m, &self.binds, shown, self.binding == Some(Target::Row(i)), draggable);
                changed |= acted.changed;
                if acted.drag {
                    egui::DragAndDrop::set_payload(ui.ctx(), i);
                }
                if acted.pin {
                    pin = Some(i);
                }
                // Switched on with no key to start it: it stays off and asks for one, and comes on once it has it.
                if acted.changed && m.enabled && m.trigger.is_empty() && m.mode != Mode::Snap {
                    m.enabled = false;
                    bind = Some(i);
                } else if acted.changed && m.enabled {
                    on = Some(i);
                }
                if acted.bind {
                    bind = Some(i);
                }
                if acted.share {
                    share = Some(i);
                }
                if acted.edit {
                    edit = Some(i);
                }
                if acted.publish {
                    publish = Some(i);
                }
                if acted.remove {
                    remove = Some(i);
                }
            }
        });
        ui.data_mut(|d| d.insert_temp(Id::new("pointed macro key"), pointed));
        if let Some(m) = share.and_then(|i| self.saved.macros.get(i)).cloned() {
            self.share(ui.ctx(), &m);
        }
        if let Some(m) = publish.and_then(|i| self.saved.macros.get(i)).cloned() {
            self.publish(ui.ctx(), &m);
        }
        if let Some(i) = edit {
            self.edit(ui.ctx(), i);
        }
        if let Some(i) = bind {
            self.binding = Some(Target::Row(i));
            self.engine.capture();
        }
        if let Some(i) = remove.filter(|_| self.leaving.is_none()) {
            // It fades first; `update` takes it out of the list once it has.
            self.leaving = Some((i, now));
            self.binding = None;
            self.engine.end_capture();
        }
        if let Some(off) = on.and_then(|i| one_per_key(&mut self.saved.macros, i)) {
            self.say(ui.ctx(), off, false);
        }
        if changed {
            self.sync();
        }
        if let Some((i, input)) = dropped {
            self.set_key(ui.ctx(), i, input);
        }
        if let Some(i) = pin.filter(|_| self.leaving.is_none()) {
            self.pin(i);
        }
        // Its name goes with the pointer while it is carried.
        if let (Some(m), Some(at)) = (carried.and_then(|i| self.saved.macros.get(i)), ui.input(|i| i.pointer.interact_pos())) {
            let painter = ui.ctx().layer_painter(egui::LayerId::new(egui::Order::Tooltip, Id::new("carried macro")));
            let words = painter.layout_no_wrap(m.name.clone(), FontId::proportional(14.0), INK);
            // Clear of the key under the pointer, which shows where it would land.
            let plate = Rect::from_min_size(at + vec2(18.0, 22.0), words.size() + vec2(24.0, 14.0));
            painter.rect(plate, 9.0, RAISED, Stroke::new(1.0_f32, MUTED), StrokeKind::Inside);
            painter.galley(plate.min + vec2(12.0, 7.0), words, INK);
            ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
        }
    }

    /// Turns a finished recording into steps at the end of the macro being made.
    fn take_recording(&mut self, ctx: &egui::Context, events: &[Event]) {
        self.recorded = None;
        let start = events.first().map(|event| event.2);
        let timed: Vec<_> = events.iter().map(|&(input, down, at)| (input, down, start.map_or_else(Default::default, |start| at - start))).collect();
        let steps = macros::recorded(&timed, &self.binds);
        if steps.is_empty() {
            return self.say(ctx, "Nothing was recorded. Press Record keys, play the keys, then Stop.", true);
        }
        let room = 500usize.saturating_sub(self.draft().steps.len());
        let kept = steps.len().min(room);
        self.draft().steps.extend(steps.into_iter().take(room));
        self.say(ctx, format!("Recorded {kept} steps."), false);
    }

    /// Saves a macro as a `.lore` file, where the player picks in the system's own save dialog. The window waits
    /// behind it; macros go on firing.
    fn share(&mut self, ctx: &egui::Context, m: &Macro) {
        let name: String = m.name.chars().map(|c| if c.is_alphanumeric() || " -_".contains(c) { c } else { '_' }).collect();
        let dialog = rfd::FileDialog::new().set_title("Share this macro").set_file_name(format!("{name}.lore"));
        if let Some(file) = dialog.add_filter("Lore macro", &["lore"]).save_file() {
            match std::fs::write(&file, m.shared()) {
                Ok(()) => self.say(ctx, format!("Saved {}. Anyone with Lore can open it.", file.display()), false),
                Err(why) => self.say(ctx, format!("Could not save {}: {why}", file.display()), true),
            }
        }
    }

    /// A macro built step by step: kept in the library, saved as a file, or published by someone logged in.
    fn maker(&mut self, ui: &mut Ui) {
        /// A change to the steps, made once they have all been drawn.
        enum Edit {
            Back(usize),
            Drop(usize),
            Wait(usize),
        }
        #[derive(PartialEq)]
        enum Made {
            Keep,
            Share,
            Publish,
            Change,
        }
        let mut fresh = false;
        let editing = self.editing.as_ref().map(|(i, _)| self.saved.macros.get(*i).map_or(String::new(), |m| m.name.clone()));
        let listing = self.listing.as_ref().map(|m| (m.name.clone(), m.author.clone()));
        let online = listing.is_some();
        match (&listing, &editing) {
            (Some((name, author)), _) => {
                let about = format!("Changing {name} by {author} in Discovery. Save it there, or cancel to leave it as it was.");
                head(ui, "Edit a Discovery macro", &about, |ui| fresh = button(ui, None, "Cancel", Kind::Quiet).clicked());
            }
            (None, Some(name)) => {
                let about = format!("Changing {name} in your macros. Save the changes, or cancel to leave it as it was.");
                head(ui, "Edit a macro", &about, |ui| fresh = button(ui, None, "Cancel", Kind::Quiet).clicked());
            }
            (None, None) => {
                let about = "Build one step by step, then keep it, send it as a file, or publish it to Discovery.";
                head(ui, "Make a macro", about, |ui| fresh = button(ui, None, "Start again", Kind::Quiet).clicked());
            }
        }
        if fresh {
            // Cancelling an edit goes back to the maker's own macro, which was left as it was.
            if self.listing.take().is_some() {
                self.open(ui.ctx(), Page::Market);
            } else if self.editing.take().is_none() {
                self.saved.draft = Macro::default();
            }
            if self.binding.take_if(|target| matches!(target, Target::Draft | Target::Switch)).is_some() {
                self.engine.end_capture();
            }
        }
        // The same loader as Discovery's, then the maker comes up out of it.
        let now = ui.input(|i| i.time);
        let since = *self.loading_since.get_or_insert(now);
        let waited = if calm() { 0.0 } else { LOADING };
        if ((now - since) as f32) < waited {
            return loader(ui, self.started.elapsed().as_secs_f32(), (now - since) as f32, "Loading the macro maker");
        }
        let shown = ease_out(((now - self.page_since.max(since + waited as f64)) / 0.3) as f32);
        ui.multiply_opacity(shown);
        if shown < 1.0 {
            ui.ctx().request_repaint();
        }
        let waiting = self.binding == Some(Target::Draft);
        let waiting_switch = self.binding == Some(Target::Switch);
        let draft = match (&mut self.listing, &mut self.editing) {
            (Some(m), _) | (None, Some((_, m))) => m,
            (None, None) => &mut self.saved.draft,
        };
        let (binds, account) = (&self.binds, self.saved.login.as_ref().map(|login| &login.name));
        let (carrying, step_at) = (&mut self.carrying, &mut self.step_at);
        // The player's own binds first, as those are what a macro for anyone should press.
        let own = binds.iter().filter_map(|b| b.input.map(|input| (format!("@{}", b.action), format!("Your {} key ({})", b.action, input.name()))));
        let mut options: Vec<(String, String)> = own.collect();
        let own = options.len();
        options.extend(Input::every().map(|input| (input.name().to_owned(), input.name().to_owned())));
        let (mut bind, mut made, mut record, mut stop, recorded) = (false, None, false, false, self.recorded);
        let mut bind_switch = false;
        // An image step that wants a picture picked: one that is there, or a new one at the end.
        let mut image: Option<Option<usize>> = None;
        let waiting_login = self.logging_in.is_some();
        // The verdict and the ways out stay in reach under the steps, however many there are.
        egui::TopBottomPanel::bottom("maker actions").frame(Frame::new()).show_separator_line(false).show_inside(ui, |ui| {
            ui.add_space(12.0);
            match draft_problem(draft, binds, !online) {
                Some(why) => note(ui, Icon::Warning, &why, MUTED),
                None if draft.mode == Mode::Snap => note(ui, Icon::Check, "Ready. While both keys are held, the one pressed last wins.", MUTED),
                None => note(ui, Icon::Check, "Ready. It presses your keys, and each player's own once shared.", MUTED),
            }
            ui.add_space(8.0);
            ui.horizontal(|ui| {
                if online {
                    if button(ui, Some(Icon::Check), "Save to Discovery", Kind::Primary).clicked() {
                        made = Some(Made::Change);
                    }
                    return;
                }
                let keep = if editing.is_some() { (Icon::Check, "Save changes") } else { (Icon::Plus, "Add to my macros") };
                if button(ui, Some(keep.0), keep.1, Kind::Primary).clicked() {
                    made = Some(Made::Keep);
                }
                if button(ui, Some(Icon::Share), "Save as a file", Kind::Plain).clicked() {
                    made = Some(Made::Share);
                }
                let publish = match (account, waiting_login) {
                    (Some(_), _) => (Icon::Grid, "Publish"),
                    (None, false) => (Icon::Lock, "Log in to publish"),
                    (None, true) => (Icon::Close, "Cancel login"),
                };
                if button(ui, Some(publish.0), publish.1, Kind::Plain).clicked() {
                    made = Some(Made::Publish);
                }
            });
            ui.add_space(4.0);
            let who = match (&listing, account) {
                (Some((_, author)), _) => format!("It stays under {author}'s name, with its downloads. Players pick their own key for it."),
                (None, Some(name)) => format!("Publishing as {name}. A published macro shows in Discovery for everyone."),
                (None, None) => "Only players logged in with Discord can publish to Discovery.".into(),
            };
            ui.label(RichText::new(who).small().color(MUTED));
        });
        // It opens at the top: as the page comes up out of the loader, egui would otherwise keep it scrolled.
        let page = egui::ScrollArea::vertical().auto_shrink(false);
        let page = if shown < 1.0 { page.vertical_scroll_offset(0.0) } else { page };
        page.show(ui, |ui| {
            card(ui, |ui| {
                // Side by side, so the steps below are in view without scrolling.
                ui.columns(2, |halves| {
                    let label = halves[0].label(RichText::new("Name").color(MUTED));
                    let name = egui::TextEdit::singleline(&mut draft.name).hint_text("What to call it").margin(Margin::symmetric(10, 7));
                    halves[0].add(name.char_limit(60).desired_width(f32::INFINITY)).labelled_by(label.id);
                    let label = halves[1].label(RichText::new("Description").color(MUTED));
                    let description =
                        egui::TextEdit::singleline(&mut draft.description).hint_text("What it does, in a line").margin(Margin::symmetric(10, 7));
                    halves[1].add(description.char_limit(200).desired_width(f32::INFINITY)).labelled_by(label.id);
                });
                ui.add_space(10.0);
                ui.horizontal_wrapped(|ui| {
                    // A Discovery macro has no key of its own: each player picks one when they add it. Snap tap has
                    // none at all: it is at work whenever it is on.
                    if !online && draft.mode != Mode::Snap {
                        ui.label(RichText::new("Fires on").color(MUTED));
                        let label = if waiting {
                            "Press a key"
                        } else if draft.trigger.is_empty() {
                            "Pick a key"
                        } else {
                            draft.trigger.as_str()
                        };
                        let (cap, _) = ui.allocate_exact_size(vec2(key_width(ui, label), 26.0), Sense::hover());
                        bind = key_button_at(ui, cap, Id::new("draft key"), label, waiting).clicked();
                        ui.add_space(16.0);
                    }
                    let modes =
                        [(Mode::Press, "Once per press"), (Mode::Hold, "While held"), (Mode::Toggle, "Start and stop"), (Mode::Snap, "Snap tap")];
                    for (mode, label) in modes {
                        if chip(ui, Some(mode_icon(mode)), label, draft.mode == mode).on_hover_text(mode.says()).clicked() {
                            draft.mode = mode;
                            // Snap tap starts from the two keys most players want it on.
                            if mode == Mode::Snap && draft.steps.is_empty() {
                                draft.steps = vec![Step::Tap("A".into()), Step::Tap("D".into())];
                            }
                        }
                    }
                });
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if !online {
                        let about = ui.label(RichText::new("On/off key").color(MUTED));
                        about.on_hover_text("A key that switches this macro on and off while you play, so you need not come back to Lore");
                        let label = if waiting_switch {
                            "Press a key"
                        } else if draft.switch.is_empty() {
                            "None"
                        } else {
                            draft.switch.as_str()
                        };
                        let (cap, _) = ui.allocate_exact_size(vec2(key_width(ui, label), 26.0), Sense::hover());
                        bind_switch =
                            key_button_at(ui, cap, Id::new("draft switch"), label, waiting_switch).on_hover_text("Pick the on/off key").clicked();
                        if !draft.switch.is_empty() {
                            let clear = Rect::from_center_size(pos2(cap.right() + 18.0, cap.center().y), vec2(26.0, 26.0));
                            ui.allocate_rect(Rect::from_min_max(cap.right_top(), clear.right_bottom()), Sense::hover());
                            if icon_button_at(ui, clear, Id::new("clear switch"), Icon::Close, "Clear the on/off key").clicked() {
                                draft.switch.clear();
                            }
                        }
                        ui.add_space(16.0);
                    }
                    // Snap tap presses nothing on its own, so it has no pace to keep.
                    if draft.mode == Mode::Snap {
                        return;
                    }
                    let about = ui.label(RichText::new("Input limit").color(MUTED));
                    let about = about.on_hover_text(
                        "The most keys it presses a second. It holds back a macro that is faster than the game can follow, \
                         and paces one that repeats with no waits of its own.",
                    );
                    let limit = egui::DragValue::new(&mut draft.limit)
                        .range(0..=macros::LIMIT)
                        .speed(0.5)
                        .custom_formatter(|n, _| if n == 0.0 { "None".into() } else { format!("{n} a second") })
                        .custom_parser(|text| {
                            if text.trim().eq_ignore_ascii_case("none") { Some(0.0) } else { text.split_whitespace().next()?.parse().ok() }
                        });
                    ui.add(limit).labelled_by(about.id);
                });
            });
            ui.add_space(12.0);
            card(ui, |ui| {
                let snap = draft.mode == Mode::Snap;
                // Recording sits by the title: the ways to add a step fill the row under the steps.
                ui.horizontal(|ui| {
                    ui.label(RichText::new(if snap { "Keys" } else { "Steps" }).size(17.0));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if snap {
                        } else if recorded.is_some() {
                            stop = button(ui, Some(Icon::Record), "Stop recording", Kind::Primary).clicked();
                        } else {
                            record = button(ui, Some(Icon::Record), "Record keys", Kind::Plain)
                                .on_hover_text("Play the keys, in Rivals or here, and they become steps with their timing")
                                .clicked();
                        }
                    });
                });
                let about = if snap {
                    "The two keys that oppose each other, such as A and D. While you hold both, Lore lets go of the one you pressed first, \
                     and presses it again if you are still holding it when the other comes up."
                } else {
                    "They run left to right, and the wait between two steps sits in the gap. Drag a step to move it. A key can be one of \
                     your binds, so it presses whatever key each player has on it."
                };
                ui.label(RichText::new(about).color(MUTED));
                ui.add_space(8.0);
                let waits: Vec<bool> = draft.steps.iter().map(|step| matches!(step, Step::Wait(_))).collect();
                let mut edit = None;
                let strip = egui::ScrollArea::horizontal().id_salt("steps").show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.spacing_mut().item_spacing.x = 0.0;
                        // Where the row starts, and the pointer while its button is down: a step taken hold of goes with it.
                        let origin = ui.cursor().left();
                        let pointer = ui.input(|i| i.pointer.interact_pos().filter(|_| i.pointer.primary_down()));
                        if pointer.is_none() {
                            *carrying = None;
                        }
                        if step_at.len() != waits.len() {
                            step_at.clear();
                        }
                        let chase = if calm() { 1.0 } else { 1.0 - (-ui.input(|i| i.stable_dt).min(0.05) * 18.0).exp() };
                        let mut homes: Vec<Rect> = Vec::new();
                        for (i, step) in draft.steps.iter_mut().enumerate() {
                            // Two steps with nothing between them meet at a gap that can take a wait.
                            if i > 0 && !waits[i] && !waits[i - 1] {
                                let (gap, _) = ui.allocate_exact_size(vec2(36.0, NODE), Sense::hover());
                                dotted(ui, gap.shrink2(vec2(3.0, 0.0)));
                                let plus = Rect::from_center_size(gap.center(), Vec2::splat(22.0));
                                let named = format!("Add a wait before step {}", i + 1);
                                if icon_button_at(ui, plus, Id::new(("wait before", i)), Icon::Plus, &named)
                                    .on_hover_text("Add a wait here")
                                    .clicked()
                                {
                                    edit = Some(Edit::Wait(i));
                                }
                            }
                            let node = if waits[i] { vec2(112.0, NODE) } else { vec2(176.0, NODE) };
                            let (home, all) = ui.allocate_exact_size(node, Sense::hover());
                            homes.push(home);
                            // It is drawn where it has got to on the way to its place, or where it is being carried.
                            let slot = home.left() - origin;
                            if step_at.len() <= i {
                                step_at.push(slot);
                            }
                            let held = carrying.filter(|carried| carried.0 == i).zip(pointer);
                            step_at[i] = match held {
                                Some(((_, grip), at)) => at.x - grip - origin,
                                None if (slot - step_at[i]).abs() < 0.5 => slot,
                                None => step_at[i] + (slot - step_at[i]) * chase,
                            };
                            if step_at[i] != slot {
                                ui.ctx().request_repaint();
                            }
                            let rect = home.translate(vec2(step_at[i] - slot, 0.0));
                            // The whole step is the handle. Its own controls are laid over it after this, and keep their clicks.
                            let grab = ui.interact(rect, Id::new(("grab step", i)), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab);
                            if grab.drag_started()
                                && let Some(at) = pointer
                            {
                                *carrying = Some((i, at.x - rect.left()));
                            }
                            let held = held.is_some();
                            let lit = glide(ui.ctx(), Id::new(("node", i)), 0.0, f32::from(held || ui.rect_contains_pointer(rect)));
                            let mut build = UiBuilder::new().max_rect(rect).id_salt(("node", i)).layout(Layout::top_down(Align::Min));
                            if held {
                                // Over its neighbours while it is carried, and the row follows it to either end.
                                build = build.layer_id(egui::LayerId::new(egui::Order::Tooltip, Id::new("carried step")));
                                ui.scroll_to_rect(rect, None);
                                ui.ctx().set_cursor_icon(egui::CursorIcon::Grabbing);
                            }
                            let mut inside = ui.new_child(build);
                            if held {
                                // Lifted off the row: a shadow under it, and a plate for a wait, which has none of its own.
                                inside.painter().rect_filled(rect.translate(vec2(0.0, 5.0)), 12.0, Color32::from_black_alpha(120));
                                inside.painter().rect(rect, 12.0, CARD, Stroke::new(1.0_f32, MUTED), StrokeKind::Inside);
                            }
                            // A wait's buttons sit under its length; a step's in its top corner, out of the way of its key.
                            let corner =
                                if waits[i] { pos2(rect.center().x + 13.0, rect.bottom() - 15.0) } else { rect.right_top() + vec2(-19.0, 19.0) };
                            if let Step::Wait(ms) = step {
                                // A wait is the gap itself: its length sits on the line from one step to the next.
                                all.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("Step {}: Wait {ms} ms", i + 1)));
                                dotted(&inside, rect.shrink2(vec2(3.0, 0.0)));
                                let field = Rect::from_center_size(rect.center(), vec2(76.0, 24.0));
                                inside.put(field, egui::DragValue::new(ms).range(0..=60_000).suffix(" ms"));
                            } else {
                                let edge = if held { INK } else { LINE.lerp_to_gamma(MUTED, 0.6 * lit) };
                                inside.painter().rect(rect, 12.0, WELL.lerp_to_gamma(CARD, lit), Stroke::new(1.0_f32, edge), StrokeKind::Inside);
                                // Its place in the run, and what it does, small along the top.
                                let number = (i + 1).to_string();
                                inside.painter().text(
                                    rect.left_top() + vec2(12.0, 19.0),
                                    Align2::LEFT_CENTER,
                                    number,
                                    FontId::proportional(12.0),
                                    MUTED,
                                );
                                let mut kind = kind_of(step);
                                let named = format!("Step {}: {}", i + 1, KINDS[kind]);
                                let head = Rect::from_min_size(rect.left_top() + vec2(28.0, 8.0), vec2(rect.width() - 90.0, 22.0));
                                let mut top = inside.new_child(UiBuilder::new().max_rect(head).layout(Layout::top_down(Align::Min)));
                                let pick =
                                    egui::ComboBox::from_id_salt(("kind", i)).width(head.width()).selected_text(RichText::new(KINDS[kind]).small());
                                let pick = pick.show_ui(&mut top, |ui| {
                                    for (n, name) in KINDS.iter().enumerate() {
                                        ui.selectable_value(&mut kind, n, *name);
                                    }
                                });
                                pick.response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, &named));
                                if kind != kind_of(step) {
                                    *step = with_kind(step, kind);
                                }
                                let body = Rect::from_min_max(rect.left_top() + vec2(10.0, 36.0), rect.right_bottom() - vec2(10.0, 10.0));
                                match step {
                                    Step::Tap(k) | Step::Down(k) | Step::Up(k) => {
                                        // The key as a key: a bind shows the action, with the key it is on for this player under it.
                                        let bind = k.strip_prefix('@').map(|action| settings::find(binds, action));
                                        let (cap, under) = match bind {
                                            Some(Some(Bind { action, input: Some(input), .. })) => {
                                                (action.as_str(), format!("Your key: {}", input.name()))
                                            }
                                            Some(_) => (k.trim_start_matches('@'), "Not in your settings".to_owned()),
                                            None => (k.as_str(), "Same key for everyone".to_owned()),
                                        };
                                        let shown = options.iter().find(|o| o.0 == *k).map_or(k.trim_start_matches('@'), |o| o.1.as_str());
                                        let named = format!("Step {} key: {shown}", i + 1);
                                        let width = (key_width(&inside, cap) + 12.0).clamp(84.0, body.width());
                                        let place = Rect::from_center_size(body.center() - vec2(0.0, 9.0), vec2(width, 32.0));
                                        let cap = key_button_at(&inside, place, Id::new(("key", i)), cap, false).on_hover_text("Pick the key");
                                        cap.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, &named));
                                        let painter = inside.painter();
                                        painter.text(
                                            pos2(body.center().x, place.bottom() + 13.0),
                                            Align2::CENTER_CENTER,
                                            under,
                                            FontId::proportional(11.5),
                                            MUTED,
                                        );
                                        // The list of keys opens under the cap: the player's binds first, then every key.
                                        let list = Id::new(("key list", i));
                                        if cap.clicked() {
                                            inside.memory_mut(|memory| memory.toggle_popup(list));
                                        }
                                        let close = egui::PopupCloseBehavior::CloseOnClickOutside;
                                        egui::popup_below_widget(&inside, list, &cap, close, |ui| {
                                            ui.set_min_width(230.0);
                                            egui::ScrollArea::vertical().max_height(300.0).show(ui, |ui| {
                                                for (n, (value, label)) in options.iter().enumerate() {
                                                    if n == 0 && own > 0 {
                                                        ui.label(RichText::new("Your binds").small().color(MUTED));
                                                    }
                                                    if n == own {
                                                        ui.label(RichText::new("Every key").small().color(MUTED));
                                                    }
                                                    if ui.selectable_label(k == value, label).clicked() {
                                                        *k = value.clone();
                                                        ui.memory_mut(|memory| memory.close_popup());
                                                    }
                                                }
                                            });
                                        });
                                    }
                                    Step::Move(x, y) => {
                                        let fields = Rect::from_center_size(body.center() - vec2(0.0, 9.0), vec2(body.width(), 24.0));
                                        inside.scope_builder(UiBuilder::new().max_rect(fields).layout(Layout::left_to_right(Align::Center)), |ui| {
                                            ui.add(egui::DragValue::new(x).range(-2000..=2000).prefix("right "));
                                            ui.add(egui::DragValue::new(y).range(-2000..=2000).prefix("down "));
                                        });
                                        let under = pos2(body.center().x, fields.bottom() + 13.0);
                                        inside.painter().text(under, Align2::CENTER_CENTER, "Moves the mouse", FontId::proportional(11.5), MUTED);
                                    }
                                    Step::Scroll(notches) => {
                                        // Which way, as a key that flips it, and how far beside it.
                                        let row = Rect::from_center_size(body.center() - vec2(0.0, 9.0), vec2(body.width(), 28.0));
                                        let way = if *notches < 0 { "Up" } else { "Down" };
                                        let cap = Rect::from_min_size(row.left_top() + vec2(14.0, 0.0), vec2(58.0, 28.0));
                                        let flip = key_button_at(&inside, cap, Id::new(("scroll way", i)), way, false);
                                        if flip.on_hover_text("Scroll the other way").clicked() {
                                            *notches = -*notches;
                                        }
                                        let mut far = notches.abs();
                                        let field =
                                            Rect::from_min_max(pos2(cap.right() + 8.0, row.top() + 2.0), pos2(row.right() - 8.0, row.bottom() - 2.0));
                                        let most = macros::SCROLL as i32;
                                        let dragged = inside.put(field, egui::DragValue::new(&mut far).range(1..=most).speed(0.1).suffix(" notches"));
                                        dragged.widget_info(|| {
                                            egui::WidgetInfo::labeled(egui::WidgetType::DragValue, true, format!("Step {} notches", i + 1))
                                        });
                                        *notches = if *notches < 0 { -far } else { far };
                                        let under = pos2(body.center().x, row.bottom() + 11.0);
                                        inside.painter().text(
                                            under,
                                            Align2::CENTER_CENTER,
                                            "Turns the mouse wheel",
                                            FontId::proportional(11.5),
                                            MUTED,
                                        );
                                    }
                                    Step::Image(sight) => {
                                        let place = Rect::from_center_size(body.center() - vec2(0.0, 9.0), vec2(body.width(), 32.0));
                                        let picked = match thumb(inside.ctx(), &sight.png) {
                                            // The picture itself, as large as fits, is the button that picks another.
                                            Some(texture) => {
                                                let size = texture.size_vec2();
                                                let fit = size * (place.width() / size.x).min(place.height() / size.y).min(1.0);
                                                let named = format!("Step {} image, {} by {} pixels. Pick another", i + 1, size.x, size.y);
                                                let button = inside.interact(place, Id::new(("image", i)), Sense::click());
                                                button.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &named));
                                                let whole = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
                                                inside.painter().image(
                                                    texture.id(),
                                                    Rect::from_center_size(place.center(), fit),
                                                    whole,
                                                    Color32::WHITE,
                                                );
                                                button.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Pick another image")
                                            }
                                            None => key_button_at(&inside, place, Id::new(("image", i)), "Pick an image", false),
                                        };
                                        if picked.clicked() {
                                            image = Some(Some(i));
                                        }
                                        // How it is clicked, in a few words that open the times to change.
                                        let moves = if sight.glide == 0 { "Snaps to it".to_owned() } else { format!("Glides {} ms", sight.glide) };
                                        let waits =
                                            if sight.timeout == 0 { "no time limit".to_owned() } else { format!("{} s limit", sight.timeout / 1000) };
                                        let (about, named) =
                                            (format!("{moves} \u{b7} {waits}"), format!("Step {} image options: {moves}, {waits}", i + 1));
                                        let under = Rect::from_center_size(pos2(body.center().x, place.bottom() + 13.0), vec2(body.width(), 18.0));
                                        let how = inside.interact(under, Id::new(("image how", i)), Sense::click());
                                        how.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, &named));
                                        let lit = glide(inside.ctx(), how.id.with("hover"), 0.0, f32::from(how.hovered() || how.has_focus()));
                                        let words = inside.painter().text(
                                            under.center(),
                                            Align2::CENTER_CENTER,
                                            about,
                                            FontId::proportional(11.5),
                                            MUTED.lerp_to_gamma(INK, lit),
                                        );
                                        // Underlined, as the one line under a step that can be pressed.
                                        inside.painter().hline(
                                            words.x_range(),
                                            words.bottom() + 1.0,
                                            Stroke::new(1.0_f32, MUTED.gamma_multiply(0.5 + 0.5 * lit)),
                                        );
                                        let list = Id::new(("image options", i));
                                        if how.clicked() {
                                            inside.memory_mut(|memory| memory.toggle_popup(list));
                                        }
                                        let how = how.on_hover_cursor(egui::CursorIcon::PointingHand).on_hover_text("Change how it is clicked");
                                        egui::popup_below_widget(&inside, list, &how, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
                                            ui.set_min_width(250.0);
                                            let small = |text: &str| RichText::new(text).small().color(MUTED);
                                            ui.label(small("How the pointer gets to it"));
                                            ui.horizontal(|ui| {
                                                if chip(ui, None, "Glide", sight.glide > 0).clicked() && sight.glide == 0 {
                                                    sight.glide = Sight::GLIDE;
                                                }
                                                if chip(ui, None, "Snap", sight.glide == 0)
                                                    .on_hover_text("It is there at once, in one jump")
                                                    .clicked()
                                                {
                                                    sight.glide = 0;
                                                }
                                                if sight.glide > 0 {
                                                    ui.add(
                                                        egui::DragValue::new(&mut sight.glide)
                                                            .range(10..=Sight::SLOWEST)
                                                            .prefix("over ")
                                                            .suffix(" ms"),
                                                    );
                                                }
                                            });
                                            ui.add_space(6.0);
                                            ui.label(small("Rest on it before the click"));
                                            ui.add(egui::DragValue::new(&mut sight.rest).range(0..=Sight::SLOWEST).suffix(" ms"));
                                            ui.add_space(6.0);
                                            ui.label(small("Give up if it is not found in"));
                                            let mut seconds = sight.timeout / 1000;
                                            let never = |n: f64, _| if n < 1.0 { "No limit".to_owned() } else { format!("{n:.0} s") };
                                            let field = egui::DragValue::new(&mut seconds)
                                                .range(0..=Sight::PATIENCE / 1000)
                                                .speed(0.2)
                                                .custom_formatter(never);
                                            if ui.add(field).changed() {
                                                sight.timeout = seconds * 1000;
                                            }
                                            ui.label(small("A run that gives up ends there. A macro that repeats starts again from its first step."));
                                        });
                                    }
                                    Step::Wait(_) => {}
                                }
                            }
                            // Every step can go, and every one but the first can move back a place.
                            let drop = Rect::from_center_size(corner, Vec2::splat(22.0));
                            if icon_button_at(&inside, drop, Id::new(("drop step", i)), Icon::Close, &format!("Remove step {}", i + 1)).clicked() {
                                edit = Some(Edit::Drop(i));
                            }
                            let left = drop.translate(vec2(-26.0, 0.0));
                            if i > 0
                                && icon_button_at(&inside, left, Id::new(("back step", i)), Icon::Left, &format!("Move step {} left", i + 1))
                                    .clicked()
                            {
                                edit = Some(Edit::Back(i));
                            }
                        }
                        // Carried past the middle of a neighbour, it takes the neighbour's place, and the neighbour
                        // travels to the one it left.
                        if let Some((from, _)) = carrying.as_mut().filter(|carried| carried.0 < homes.len()) {
                            let middles: Vec<f32> = homes.iter().map(|home| home.center().x).collect();
                            let to = place(origin + step_at[*from] + homes[*from].width() / 2.0, *from, &middles);
                            draft.steps.swap(*from, to);
                            step_at.swap(*from, to);
                            *from = to;
                        }
                    });
                });
                // The wheel goes through the steps while the pointer is over them, as few mice have one that turns
                // sideways. It is taken here, before the page gets it, so the page stays where it is meanwhile.
                let room = strip.content_size.x - strip.inner_rect.width();
                if room > 0.0 && ui.rect_contains_pointer(strip.inner_rect) {
                    let turned = ui.input_mut(|i| std::mem::take(&mut i.smooth_scroll_delta.y));
                    if turned != 0.0 {
                        let mut state = strip.state;
                        state.offset.x = (state.offset.x - turned).clamp(0.0, room);
                        state.store(ui.ctx(), strip.id);
                    }
                }
                match edit {
                    Some(Edit::Back(i)) => {
                        draft.steps.swap(i - 1, i);
                        step_at.swap(i - 1, i);
                    }
                    Some(Edit::Drop(i)) => drop(draft.steps.remove(i)),
                    Some(Edit::Wait(i)) => draft.steps.insert(i, Step::Wait(20)),
                    None => {}
                }
                ui.add_space(6.0);
                ui.horizontal_wrapped(|ui| {
                    if button(ui, Some(Icon::Plus), "Add a key", Kind::Plain).clicked() {
                        draft.steps.push(Step::Tap("Space".into()));
                    }
                    if button(ui, Some(Icon::Plus), "Add a wait", Kind::Plain).clicked() {
                        draft.steps.push(Step::Wait(20));
                    }
                    if button(ui, Some(Icon::Plus), "Add a move", Kind::Quiet).on_hover_text("Moves the mouse").clicked() {
                        draft.steps.push(Step::Move(0, 0));
                    }
                    if button(ui, Some(Icon::Plus), "Add a scroll", Kind::Quiet).on_hover_text("Turns the mouse wheel up or down").clicked() {
                        draft.steps.push(Step::Scroll(1));
                    }
                    let add = button(ui, Some(Icon::Plus), "Add an image", Kind::Quiet);
                    if add.on_hover_text("Snip it off your screen with Win+Shift+S, then pick the file here").clicked() {
                        image = Some(None);
                    }
                });
                if let Some(count) = recorded {
                    // A dot that breathes while it listens.
                    let breath = if calm() { 1.0 } else { 0.55 + 0.45 * (ui.input(|i| i.time) * 4.0).sin() as f32 };
                    let what = format!(
                        "Recording, {count} presses and releases so far. Play it in Rivals or here, then press Stop or Esc. Clicks of the left \
                         and right mouse buttons are left out."
                    );
                    ui.horizontal(|ui| {
                        let (dot, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
                        paint_icon(ui, dot.center(), Icon::Record, INK.gamma_multiply(breath), 1.0);
                        ui.label(RichText::new(what).color(MUTED));
                    });
                    ui.ctx().request_repaint();
                }
                if !draft.steps.is_empty() && !snap {
                    // The steps as they will play, for as long as the pointer is on them.
                    ui.add_space(10.0);
                    let (rect, strip) = ui.allocate_exact_size(vec2(ui.available_width(), 44.0), Sense::hover());
                    strip.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, "Preview"));
                    ui.painter().rect_filled(rect, 10.0, WELL);
                    let again = draft.mode != Mode::Press;
                    paint_steps(ui, rect.shrink2(vec2(12.0, 8.0)), &draft.steps, hover_time(ui, strip.id, strip.hovered()), 1.0, again);
                }
            });
        });

        if bind {
            self.binding = Some(Target::Draft);
            self.engine.capture();
        }
        if bind_switch {
            self.binding = Some(Target::Switch);
            self.engine.capture();
        }
        if let Some(at) = image {
            self.pick_image(ui.ctx(), at);
        }
        if record {
            self.engine.record();
            self.recorded = Some(0);
        }
        if stop && let Recording::Done(events) = self.engine.recording(true) {
            self.take_recording(ui.ctx(), &events);
        }
        let Some(made) = made else { return };
        let ctx = ui.ctx();
        if matches!(made, Made::Publish | Made::Change) && self.saved.login.is_none() {
            return self.log_in(ctx);
        }
        let draft = self.draft().clone();
        if let Some(why) = draft_problem(&draft, &self.binds, made != Made::Change) {
            return self.say(ctx, why, true);
        }
        // It stays open until the API takes it, so a refusal can be put right.
        if made == Made::Change
            && let (Some(id), Some(login)) = (draft.id, &self.saved.login)
        {
            let (token, m) = (login.token.clone(), Macro { trigger: String::new(), switch: String::new(), ..draft });
            self.say(ctx, format!("Saving {} to Discovery...", m.name), false);
            return self.call(ctx, move || Reply::Changed(api::change(&token, id, &m)));
        }
        if made == Made::Keep
            && let Some((i, _)) = self.editing.take()
            && i < self.saved.macros.len()
        {
            self.saved.macros[i] = draft;
            let said = format!("Saved the changes to {}.", self.saved.macros[i].name);
            let off = one_per_key(&mut self.saved.macros, i);
            self.say(ctx, off.map_or(said.clone(), |off| format!("{said} {off}")), false);
            self.sync();
            return self.open(ctx, Page::Library);
        }
        let author = self.saved.login.as_ref().map(|login| login.name.clone()).unwrap_or_default();
        let m = Macro { author, enabled: true, verified: false, avatar: String::new(), ..draft };
        match made {
            Made::Keep => {
                let said = if m.trigger.is_empty() {
                    format!("Added {}. It is on.", m.name)
                } else {
                    format!("Added {}. It is on, and fires on {}.", m.name, m.trigger)
                };
                self.saved.macros.push(m);
                let last = self.saved.macros.len() - 1;
                let off = one_per_key(&mut self.saved.macros, last);
                self.say(ctx, off.map_or(said.clone(), |off| format!("{said} {off}")), false);
                self.grew = ui.input(|i| i.time);
                self.sync();
            }
            Made::Share => self.share(ctx, &m),
            Made::Publish => self.publish(ctx, &m),
            Made::Change => {}
        }
    }

    fn market(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        head(ui, "Discovery", "Ready-made macros: a few that ship with Lore, and the ones players publish.", |ui| {
            let field = egui::TextEdit::singleline(&mut self.search).hint_text("Search macros").desired_width(200.0);
            let field = ui.add(field.margin(Margin { left: 34, right: 10, top: 8, bottom: 8 }));
            // The field's own rectangle is where its text goes; the icon sits in the margin to its left.
            paint_icon(ui, field.rect.left_center() - vec2(17.0, 0.0), Icon::Search, MUTED, 1.0);
            let chosen = Sort::ALL.iter().find(|(sort, _)| *sort == self.sort).map_or("", |(_, name)| name);
            // As tall as the search field beside it.
            ui.spacing_mut().button_padding = vec2(12.0, 8.0);
            ui.spacing_mut().interact_size.y = 34.0;
            let pick = egui::ComboBox::from_id_salt("sort").width(150.0).selected_text(chosen).show_ui(ui, |ui| {
                for (sort, name) in Sort::ALL {
                    ui.selectable_value(&mut self.sort, sort, name);
                }
            });
            pick.response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::ComboBox, true, format!("Sort by: {chosen}")));
        });
        let since = *self.loading_since.get_or_insert(now);
        let waited = if calm() { 0.0 } else { LOADING };
        if ((now - since) as f32) < waited || self.fetching {
            ui.ctx().request_repaint();
            return loader(ui, self.started.elapsed().as_secs_f32(), (now - since) as f32, "Loading Discovery");
        }
        // The list comes up when the page opens, or when the loader lets go of it.
        let ready = *self.list_since.get_or_insert(now.max(self.page_since));
        ui.horizontal(|ui| {
            for (filter, label) in [
                (None, "All"),
                (Some(Mode::Press), "Once per press"),
                (Some(Mode::Hold), "While held"),
                (Some(Mode::Toggle), "Start and stop"),
                (Some(Mode::Snap), "Snap tap"),
            ] {
                let count = self.directory.iter().filter(|m| filter.is_none_or(|mode| m.mode == mode)).count();
                if chip(ui, filter.map(mode_icon), &format!("{label}  {count}"), self.filter == filter).clicked() {
                    self.filter = filter;
                }
            }
        });
        ui.add_space(8.0);

        let wanted = self.search.trim().to_lowercase();
        let fits = |m: &&Macro| {
            let said = [&m.name, &m.author, &m.description].iter().any(|text| text.to_lowercase().contains(&wanted));
            self.filter.is_none_or(|mode| m.mode == mode) && said
        };
        let mut found: Vec<&Macro> = self.directory.iter().filter(fits).collect();
        // Each keeps the list's own order among equals; the macros that ship with Lore have no count or date.
        match self.sort {
            Sort::Featured => {}
            Sort::Downloads => found.sort_by_key(|m| std::cmp::Reverse(m.downloads)),
            Sort::Newest => found.sort_by_key(|m| std::cmp::Reverse(m.updated)),
            Sort::Name => found.sort_by_key(|m| m.name.to_lowercase()),
        }
        if found.is_empty() {
            ui.add_space(28.0);
            let mut clear = false;
            ui.vertical_centered(|ui| {
                ui.label(RichText::new("Nothing matches").size(19.0));
                ui.label(RichText::new("No macro here fits that search and filter.").color(MUTED));
                ui.add_space(6.0);
                clear = button(ui, None, "Show them all", Kind::Plain).clicked();
            });
            if clear {
                self.search.clear();
                self.filter = None;
            }
            return;
        }

        const GAP: f32 = 14.0;
        let (mut add, mut open) = (None, None);
        egui::ScrollArea::vertical().auto_shrink(false).show(ui, |ui| {
            let width = ui.available_width();
            let columns = ((width + GAP) / (280.0 + GAP)).floor().max(1.0) as usize;
            let tile_size = vec2((width - GAP * (columns - 1) as f32) / columns as f32, 76.0);
            let (_, area) = ui.allocate_space(vec2(width, found.len().div_ceil(columns) as f32 * (tile_size.y + GAP) - GAP));
            for (n, m) in found.iter().enumerate() {
                let key = Id::new(("tile", &m.name, &m.author));
                // A tile travels to its place: when the search or the window changes, the grid rearranges itself.
                let home = vec2((n % columns) as f32 * (tile_size.x + GAP), (n / columns) as f32 * (tile_size.y + GAP));
                let at = vec2(slide(ui.ctx(), key.with("x"), home.x, home.x), slide(ui.ctx(), key.with("y"), home.y, home.y));
                // When the page opens the tiles come up one after another.
                let arrived = ease_out(((now - ready) as f32 - 0.045 * n.min(8) as f32) / 0.3);
                let rise = if calm() { 0.0 } else { 12.0 * (1.0 - arrived) };
                let added = self.saved.macros.iter().any(|mine| mine.name == m.name && mine.author == m.author);
                let face = self.faces.of(ui.ctx(), &self.reply, &m.author, &m.avatar);
                let (added_now, opened) = tile(ui, Rect::from_min_size(area.min + at + vec2(0.0, rise), tile_size), key, m, added, arrived, face);
                if added_now {
                    add = Some((*m).clone());
                }
                if opened {
                    open = Some((*m).clone());
                }
            }
        });
        if let Some(m) = open {
            self.detail = Some((m, now));
        }
        if let Some((m, since)) = self.detail.clone()
            && self.overlay(ui.ctx(), &m, since)
        {
            add = Some(m);
        }
        if let Some(m) = add {
            match (m.sliding_on("Slide"), self.easy_slide) {
                // Without Easy Slide, crouching does not slide: only the slide key will do.
                (Some(slid), Some(false)) => self.add(ui.ctx(), slid, now),
                // With it, either key slides, so the player picks. A code that does not say is asked too.
                (Some(_), _) => self.asking = Some((m, now)),
                (None, _) => self.add(ui.ctx(), m, now),
            }
        }
        if let Some((m, since)) = self.asking.clone()
            && let Some(picked) = self.slide_question(ui.ctx(), &m, since)
        {
            self.asking = None;
            if let Some(action) = picked {
                self.add(ui.ctx(), m.sliding_on(action).unwrap_or(m), now);
            }
        }
    }

    /// Puts a Discovery macro in the library. It comes without a key to start it: the player is asked for one
    /// straight away, and it stays off until they press it. Escape leaves it in the library to pick one later.
    fn add(&mut self, ctx: &egui::Context, m: Macro, now: f64) {
        if let Some(id) = m.id {
            self.call(ctx, move || Reply::Downloaded(id, api::downloaded(id)));
        }
        // Its author's picture stays with it; what Discovery counts and lists does not.
        let avatar = m.avatar.clone();
        // Snap tap has no key to ask for, so it is on from the start.
        let snap = m.mode == Mode::Snap;
        self.saved.macros.push(Macro { enabled: snap, trigger: String::new(), avatar, ..m.unlisted() });
        self.grew = now;
        if snap {
            self.say(ctx, format!("Added {}. It is on.", m.name), false);
        } else {
            self.binding = Some(Target::Row(self.saved.macros.len() - 1));
            self.engine.capture();
        }
        self.sync();
    }

    /// Asks which key a macro that slides should slide on, as Easy Slide lets the crouch key slide too. Returns
    /// None while it is still asking, then the bind picked, or None inside when the player backs out.
    fn slide_question(&mut self, ctx: &egui::Context, m: &Macro, since: f64) -> Option<Option<&'static str>> {
        let now = ctx.input(|i| i.time);
        let shown = if calm() { 1.0 } else { ease_out(((now - since) / 0.22) as f32) };
        let id = Id::new("slide question");
        let area = egui::Modal::default_area(id).anchor(Align2::CENTER_CENTER, vec2(self.side_width / 2.0, 14.0 * (1.0 - shown)));
        let frame = Frame::new().fill(CARD).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(16).inner_margin(Margin::same(24));
        let backdrop = Color32::from_black_alpha((170.0 * shown) as u8);
        let mut picked = None;
        let response = egui::Modal::new(id).area(area).frame(frame).backdrop_color(backdrop).show(ctx, |ui| {
            ui.multiply_opacity(shown);
            ui.set_width(460.0);
            if shown < 1.0 {
                ui.ctx().request_repaint();
            }
            ui.horizontal(|ui| {
                ui.label(RichText::new(format!("Which key should {} slide on?", m.name)).size(20.0).color(INK));
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    let (spot, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    if icon_button_at(ui, spot, Id::new("close slide question"), Icon::Close, "Close").clicked() {
                        picked = Some(None);
                    }
                });
            });
            ui.add_space(8.0);
            let why = match self.easy_slide {
                Some(true) => "Easy Slide is on in your Rivals settings, so your crouch key slides as well as your slide key.",
                _ => "Your settings code does not say whether Easy Slide is on. With it on, your crouch key slides too; with it off, only your slide key does.",
            };
            ui.label(RichText::new(why).color(MUTED));
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                for (n, action) in ["Crouch", "Slide"].into_iter().enumerate() {
                    let bind = settings::find(&self.binds, action);
                    let key = match bind {
                        Some(Bind { input: Some(input), .. }) => input.name().to_owned(),
                        Some(bind) if bind.key != "nil" => format!("{}, which Lore cannot press yet", bind.key),
                        _ => "not set".to_owned(),
                    };
                    let kind = if n == 0 { Kind::Primary } else { Kind::Plain };
                    if button(ui, None, &format!("{action} key: {key}"), kind).clicked() {
                        picked = Some(Some(action));
                    }
                }
            });
        });
        if response.should_close() && picked.is_none() {
            picked = Some(None);
        }
        picked
    }

    /// One Discovery macro, larger, over the page: all there is to know about it, with its steps playing over
    /// and over. Returns whether it is to be added; a click outside it, Escape or Close puts it away.
    fn overlay(&mut self, ctx: &egui::Context, m: &Macro, since: f64) -> bool {
        let now = ctx.input(|i| i.time);
        let shown = if calm() { 1.0 } else { ease_out(((now - since) / 0.22) as f32) };
        let added = self.saved.macros.iter().any(|mine| mine.name == m.name && mine.author == m.author);
        let face = self.faces.of(ctx, &self.reply, &m.author, &m.avatar);
        // The player's own, by their Discord ID: names aren't unique.
        let own = m.id.is_some() && self.saved.login.as_ref().is_some_and(|login| !login.id.is_empty() && login.id == m.author_id);
        // An admin can change or take down anyone's; the API checks it again.
        let admin = m.id.is_some() && self.saved.login.as_ref().is_some_and(|login| login.admin);
        let (mut remove, mut change) = (false, false);
        let id = Id::new("detail");
        // It rises into place as it fades in.
        let area = egui::Modal::default_area(id).anchor(Align2::CENTER_CENTER, vec2(self.side_width / 2.0, 14.0 * (1.0 - shown)));
        let frame = Frame::new().fill(CARD).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(16).inner_margin(Margin::same(24));
        let backdrop = Color32::from_black_alpha((170.0 * shown) as u8);
        let (mut add, mut close) = (false, false);
        let real = m.resolved(&self.binds);
        let response = egui::Modal::new(id).area(area).frame(frame).backdrop_color(backdrop).show(ctx, |ui| {
            ui.multiply_opacity(shown);
            ui.set_width(540.0);
            ui.horizontal(|ui| {
                let (badge, _) = ui.allocate_exact_size(Vec2::splat(48.0), Sense::hover());
                ui.painter().rect_filled(badge, 12.0, RAISED);
                paint_icon(ui, badge.center(), mode_icon(m.mode), INK, 1.0);
                ui.vertical(|ui| {
                    ui.label(RichText::new(&m.name).size(22.0).color(INK));
                    ui.horizontal(|ui| {
                        let (spot, _) = ui.allocate_exact_size(Vec2::splat(20.0), Sense::hover());
                        paint_face(ui, spot.center(), 20.0, face);
                        ui.label(RichText::new(&m.author).color(MUTED));
                        if m.verified {
                            let (tick, about) = ui.allocate_exact_size(Vec2::splat(14.0), Sense::hover());
                            paint_tick(ui, tick.center());
                            about.on_hover_text("A verified author");
                        }
                    });
                });
                ui.with_layout(Layout::right_to_left(Align::Min), |ui| {
                    let (spot, _) = ui.allocate_exact_size(Vec2::splat(30.0), Sense::hover());
                    close = icon_button_at(ui, spot, Id::new("close detail"), Icon::Close, "Close").clicked();
                });
            });
            ui.add_space(12.0);
            if !m.description.is_empty() {
                ui.label(RichText::new(&m.description).color(MUTED));
                ui.add_space(14.0);
            }
            // The steps, over and over, with the player's keys in where they are known.
            let steps = real.as_ref().map_or_else(|_| m.steps.clone(), |real| real.steps.clone());
            let (well, strip) = ui.allocate_exact_size(vec2(ui.available_width(), 68.0), Sense::hover());
            let said: Vec<String> = steps.iter().map(Step::says).collect();
            strip.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("Sequence: {}", said.join(", "))));
            ui.painter().rect_filled(well, 12.0, WELL);
            paint_steps(ui, well.shrink2(vec2(18.0, 16.0)), &steps, (!calm()).then_some((now - since) as f32), 1.0, m.mode != Mode::Press);
            ui.ctx().request_repaint();
            ui.add_space(16.0);
            egui::Grid::new("detail facts").num_columns(2).spacing([22.0, 10.0]).show(ui, |ui| {
                fact(ui, "Starts with");
                if m.mode == Mode::Snap {
                    ui.label("Nothing: it is at work whenever it is on");
                } else if m.trigger.is_empty() {
                    ui.label("The key you choose when you add it");
                } else {
                    let (cap, _) = ui.allocate_exact_size(vec2(key_width(ui, &m.trigger), 26.0), Sense::hover());
                    key_at(ui, cap, &m.trigger);
                }
                ui.end_row();
                fact(ui, "Runs");
                ui.label(m.mode.says());
                ui.end_row();
                let waited: u64 = m.steps.iter().map(|step| if let Step::Wait(ms) = step { *ms } else { 0 }).sum();
                fact(ui, "Steps");
                ui.label(format!("{} steps, with {waited} ms of waiting each run", m.steps.len()));
                ui.end_row();
                if m.id.is_some() {
                    fact(ui, "Downloads");
                    ui.label(m.downloads.to_string());
                    ui.end_row();
                }
                // Each key bind it uses, and the key it is on for this player.
                let mut actions: Vec<&str> = Vec::new();
                for step in &m.steps {
                    if let Step::Tap(k) | Step::Down(k) | Step::Up(k) = step
                        && let Some(action) = k.strip_prefix('@')
                        && !actions.contains(&action)
                    {
                        actions.push(action);
                    }
                }
                for (n, action) in actions.iter().enumerate() {
                    fact(ui, if n == 0 { "Your keys" } else { "" });
                    let key = settings::find(&self.binds, action).and_then(|b| b.input);
                    ui.label(key.map_or_else(|| format!("{action}: not in your settings"), |input| format!("{action}: {}", input.name())));
                    ui.end_row();
                }
            });
            if let Err(why) = &real {
                ui.add_space(10.0);
                note(ui, Icon::Warning, &format!("Cannot run yet. {}.", why.strip_prefix(&format!("{}: ", m.name)).unwrap_or(why)), INK);
            }
            ui.add_space(18.0);
            ui.horizontal(|ui| {
                if added {
                    note(ui, Icon::Check, "In your macros", MUTED);
                } else {
                    add = button(ui, Some(Icon::Plus), "Add to my macros", Kind::Primary).clicked();
                }
                // Its author, or an admin, can change it or take it down. The first press of Remove asks, a second
                // one within a few seconds does it.
                if own || admin {
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        let asked = self.removing.is_some_and(|at| now - at < 4.0);
                        let label = if asked { "Press again to take it down" } else { "Remove from Discovery" };
                        if button(ui, Some(Icon::Close), label, Kind::Plain).clicked() {
                            remove = asked;
                            self.removing = (!asked).then_some(now);
                        }
                        change = button(ui, Some(Icon::Edit), "Edit", Kind::Plain).clicked();
                        if asked {
                            ui.ctx().request_repaint();
                        }
                    });
                }
            });
        });
        if remove && let (Some(id), Some(login)) = (m.id, &self.saved.login) {
            let (token, name) = (login.token.clone(), m.name.clone());
            self.say(ctx, format!("Taking {name} out of Discovery..."), false);
            self.call(ctx, move || {
                let removed = api::remove(&token, id);
                Reply::Removed(id, name, removed)
            });
        }
        if change {
            self.editing = None;
            if self.binding.take_if(|target| matches!(target, Target::Draft | Target::Switch)).is_some() {
                self.engine.end_capture();
            }
            self.listing = Some(m.clone());
            self.open(ctx, Page::Maker);
        }
        if close || add || remove || change || response.should_close() {
            self.detail = None;
            self.removing = None;
        }
        add
    }

    fn settings(&mut self, ui: &mut Ui) {
        let about = "Paste the settings code you copy out of Rivals. Lore reads your key binds from it, so a macro presses your keys.";
        // A strip along the bottom, clear of the code and the key binds above it.
        let (mut log_in, mut log_out) = (false, false);
        egui::TopBottomPanel::bottom("discord").frame(Frame::new()).show_separator_line(false).show_inside(ui, |ui| {
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
            ui.painter().rect(rect, 14.0, CARD, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
            let (title, about) = match (&self.saved.login, &self.logging_in) {
                (Some(login), _) => (format!("Logged in as {}", login.name), "Macros you publish show in Discovery under this name."),
                (None, Some(_)) => ("Logging in".into(), "Finish in your browser: Discord asks whether Lore may see who you are."),
                (None, None) => ("Not logged in".into(), "Log in with Discord to publish macros to Discovery."),
            };
            ui.painter().text(rect.min + vec2(18.0, 10.0), Align2::LEFT_TOP, title, FontId::proportional(15.0), INK);
            ui.painter().text(rect.min + vec2(18.0, 31.0), Align2::LEFT_TOP, about, FontId::proportional(13.0), MUTED);
            let spot = Rect::from_min_max(pos2(rect.right() - 260.0, rect.top()), pos2(rect.right() - 18.0, rect.bottom()));
            ui.scope_builder(UiBuilder::new().max_rect(spot).layout(Layout::right_to_left(Align::Center)), |ui| {
                match (&self.saved.login, &self.logging_in) {
                    (Some(_), _) => log_out = button(ui, None, "Log out", Kind::Plain).clicked(),
                    (None, Some(_)) => log_in = button(ui, None, "Cancel", Kind::Plain).clicked(),
                    (None, None) => log_in = button(ui, None, "Log in with Discord", Kind::Primary).clicked(),
                }
            });
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
            ui.painter().rect(rect, 14.0, CARD, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
            ui.painter().text(rect.min + vec2(18.0, 10.0), Align2::LEFT_TOP, "Discord status", FontId::proportional(15.0), INK);
            let about = "Shows Lore on your Discord profile, with how many macros are on.";
            ui.painter().text(rect.min + vec2(18.0, 31.0), Align2::LEFT_TOP, about, FontId::proportional(13.0), MUTED);
            let switch = Rect::from_min_size(pos2(rect.right() - 56.0, rect.center().y - 11.0), vec2(38.0, 22.0));
            if toggle_at(ui, switch, Id::new("discord"), &mut self.saved.discord, "Discord status").changed() {
                self.sync();
            }
            ui.add_space(10.0);
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
            ui.painter().rect(rect, 14.0, CARD, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
            ui.painter().text(rect.min + vec2(18.0, 10.0), Align2::LEFT_TOP, "Roblox Chat detection", FontId::proportional(15.0), INK);
            let about = "Stops every macro while you type in chat: from the / that opens it until Enter or Esc.";
            ui.painter().text(rect.min + vec2(18.0, 31.0), Align2::LEFT_TOP, about, FontId::proportional(13.0), MUTED);
            let switch = Rect::from_min_size(pos2(rect.right() - 56.0, rect.center().y - 11.0), vec2(38.0, 22.0));
            if toggle_at(ui, switch, Id::new("chat"), &mut self.saved.chat, "Roblox Chat detection").changed() {
                self.sync();
            }
            if tray::AVAILABLE {
                ui.add_space(10.0);
                let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 56.0), Sense::hover());
                ui.painter().rect(rect, 14.0, CARD, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
                ui.painter().text(rect.min + vec2(18.0, 10.0), Align2::LEFT_TOP, "Close to system tray", FontId::proportional(15.0), INK);
                let about = "Closing the window keeps Lore in the system tray, with your macros on.";
                ui.painter().text(rect.min + vec2(18.0, 31.0), Align2::LEFT_TOP, about, FontId::proportional(13.0), MUTED);
                let switch = Rect::from_min_size(pos2(rect.right() - 56.0, rect.center().y - 11.0), vec2(38.0, 22.0));
                toggle_at(ui, switch, Id::new("tray"), &mut self.saved.tray, "Close to system tray");
            }
        });
        if log_in {
            self.log_in(ui.ctx());
        }
        if log_out {
            self.log_out(ui.ctx());
        }
        let was = self.ready();
        head(ui, "Settings", about, |ui| {
            // The one thing to do here until it is done; after that, a way to swap the code for a newer one.
            if button(ui, Some(Icon::Paste), "Paste your code", if was { Kind::Plain } else { Kind::Primary }).clicked() {
                // The clipboard comes back as a paste event, which replaces the code unless the box below has the caret.
                ui.memory_mut(|memory| memory.surrender_focus(code_id()));
                ui.ctx().send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            }
            // A code that has been read is kept out of sight, as it is long and nobody else's to see.
            if was && button(ui, Some(Icon::Edit), if self.code_open { "Hide code" } else { "Edit code" }, Kind::Plain).clicked() {
                self.code_open = !self.code_open;
            }
            ui.label(RichText::new(concat!("Lore ", env!("CARGO_PKG_VERSION"))).small().color(MUTED));
        });
        if !was || self.code_open {
            let code = egui::ScrollArea::vertical().id_salt("code").max_height(96.0).show(ui, |ui| {
                let edit = egui::TextEdit::multiline(&mut self.saved.settings).id(code_id()).font(egui::TextStyle::Monospace);
                // A code is a few thousand characters; this is room for a far longer one.
                let edit = edit.desired_rows(4).desired_width(f32::INFINITY).char_limit(200_000);
                ui.add(edit.hint_text("Paste your settings code here").margin(Margin::same(12)))
            });
            if code.inner.changed() {
                self.read_settings();
                self.sync();
                if !was && self.ready() {
                    self.say(ui.ctx(), "Key binds read. You can add macros now.", false);
                }
            }
            ui.add_space(2.0);
        }
        match &self.read {
            Err(why) => note(ui, Icon::Warning, why, INK),
            Ok(_) if self.saved.settings.trim().is_empty() => {
                note(ui, Icon::Lock, "Lore needs this before it can add or run a macro. Your settings stay on this computer.", MUTED);
            }
            Ok(count) if self.binds.is_empty() => {
                note(ui, Icon::Warning, &format!("Read {count} settings, but none is a keyboard bind. Lore stays locked until it has some."), INK);
            }
            Ok(count) => note(ui, Icon::Check, &format!("Read {count} settings, {} of them keyboard binds.", self.binds.len()), MUTED),
        }
        if self.binds.is_empty() {
            return;
        }
        ui.add_space(6.0);
        egui::ScrollArea::vertical().id_salt("binds").auto_shrink(false).show(ui, |ui| {
            let width = ui.available_width();
            let columns = (width / 250.0).floor().max(1.0) as usize;
            let rows = self.binds.len().div_ceil(columns);
            let (_, area) = ui.allocate_space(vec2(width, rows as f32 * 40.0 + 12.0));
            ui.painter().rect(area, 14.0, CARD, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
            for (n, bind) in self.binds.iter().enumerate() {
                // Down each column in turn, so the list keeps the order the game gives it.
                let cell = Rect::from_min_size(
                    area.min + vec2((n / rows) as f32 * width / columns as f32, (n % rows) as f32 * 40.0 + 6.0),
                    vec2(width / columns as f32, 40.0),
                );
                let cell = cell.shrink2(vec2(18.0, 0.0));
                let key = bind.input.map_or(bind.key.as_str(), |input| input.name());
                let all = ui.interact(cell, Id::new(("bind", n)), Sense::hover());
                all.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{}: {key}", bind.action)));
                let left = if bind.input.is_some() {
                    let cap = Rect::from_min_size(pos2(cell.right() - key_width(ui, key), cell.center().y - 13.0), vec2(key_width(ui, key), 26.0));
                    key_at(ui, cap, key);
                    cap.left()
                } else {
                    // Nothing on it, or a key Lore has no way to press.
                    all.on_hover_text(if key == "nil" { "No key is set for this in Rivals" } else { "Lore cannot press this key" });
                    let text = if key == "nil" { "Not set" } else { key };
                    let left = ui.painter().text(cell.right_center(), Align2::RIGHT_CENTER, text, FontId::proportional(13.0), MUTED).left();
                    if key == "nil" {
                        left
                    } else {
                        paint_icon(ui, pos2(left - 13.0, cell.center().y), Icon::Warning, INK, 1.0);
                        left - 20.0
                    }
                };
                let words = ui.painter().with_clip_rect(cell.with_max_x(left - 10.0).intersect(ui.clip_rect()));
                words.text(cell.left_center(), Align2::LEFT_CENTER, &bind.action, FontId::proportional(14.5), INK);
            }
        });
    }

    /// The latest notice, or what to do while a key is awaited, in a plate that comes up from the bottom.
    /// Shown on a first launch and after every update, once the intro is over, until its button is pressed: Lore
    /// is free, so anyone who was charged for it was scammed. A black screen with the mark and the author's words
    /// in red; Escape and clicks outside do not close it, and the button comes after a short wait.
    fn not_for_sale(&mut self, ctx: &egui::Context, t: f32) {
        if self.saved.seen == VERSION || self.intro {
            return;
        }
        let now = ctx.input(|i| i.time);
        let left = (NOTICE_WAIT - (now - *self.notice_from.get_or_insert(now))).max(0.0);
        let shown = if left > 0.0 || calm() { f32::from(left <= 0.0) } else { glide(ctx, Id::new("notice button"), 0.0, 1.0) };
        if left > 0.0 {
            ctx.request_repaint_after(Duration::from_millis(100));
        }
        let mut close = false;
        egui::Modal::new(Id::new("not for sale"))
            .backdrop_color(Color32::BLACK)
            .frame(Frame::new().fill(Color32::BLACK).inner_margin(Margin::same(36)))
            .show(ctx, |ui| {
                ui.set_width((ctx.screen_rect().width() - 100.0).clamp(320.0, 900.0));
                ui.vertical_centered(|ui| {
                    let (mark, _) = ui.allocate_exact_size(Vec2::splat(128.0), Sense::hover());
                    paint_mark(ui.painter(), mark, t, 1.0, None);
                    ui.add_space(26.0);
                    for (text, size) in [(NOT_FOR_SALE, 38.0), (PAID_FOR_IT, 20.0)] {
                        ui.add(egui::Label::new(RichText::new(text).size(size).color(WARNING)).wrap());
                        ui.add_space(26.0);
                    }
                    // The seconds left, then the button in their place, rising a little as it fades in; the row
                    // keeps its height so nothing above it moves.
                    ui.scope(|ui| {
                        ui.set_min_height(40.0);
                        if left > 0.0 {
                            ui.label(RichText::new((left.ceil() as u32).to_string()).size(24.0).color(MUTED));
                        } else {
                            ui.add_space((1.0 - shown) * 10.0);
                            ui.set_opacity(shown);
                            close = button(ui, None, "Continue", Kind::Primary).clicked();
                        }
                    });
                });
            });
        if close {
            self.saved.seen = VERSION.into();
        }
    }

    fn toast(&self, ctx: &egui::Context) {
        let now = ctx.input(|i| i.time);
        let waiting = match self.binding {
            Some(Target::Row(i)) => self.saved.macros.get(i).map(|m| m.name.as_str()),
            Some(Target::Draft) => Some("the new macro"),
            Some(Target::Switch) => Some("switching the macro on and off"),
            None => None,
        };
        let waiting = waiting
            .map(|name| (format!("Press the key or mouse button for {name}. For left or right click, hold it down. Esc cancels."), false, 1.0));
        let said = self.notice.as_ref().map(|(what, bad, since)| {
            let age = now - since;
            (what.clone(), *bad, (age / 0.18).min((NOTICE - age) / 0.3).clamp(0.0, 1.0) as f32)
        });
        let Some((what, bad, shown)) = waiting.or(said) else { return };
        let rise = if calm() { 0.0 } else { 12.0 * (1.0 - ease_out(shown)) };
        let area =
            egui::Area::new("toast".into()).order(egui::Order::Tooltip).anchor(Align2::CENTER_BOTTOM, vec2(self.side_width / 2.0, rise - 22.0));
        area.interactable(false).show(ctx, |ui| {
            ui.set_opacity(shown);
            // Something that went wrong is told apart by its outline and its icon, not by a colour.
            let edge = if bad { INK } else { LINE };
            Frame::new().fill(RAISED).stroke(Stroke::new(1.0_f32, edge)).corner_radius(10).inner_margin(Margin::symmetric(14, 9)).show(ui, |ui| {
                note(ui, if bad { Icon::Warning } else { Icon::Check }, &what, INK);
            });
        });
        ctx.request_repaint();
    }

    /// The broken pi coming together, the name under it, then a fade into the app. A click or a key skips it.
    fn intro(&mut self, ctx: &egui::Context, t: f32) {
        let end = if calm() { 1.2 } else { INTRO } + INTRO_FADE;
        let screen = ctx.screen_rect();
        let skipped = egui::Area::new("intro".into()).order(egui::Order::Foreground).fixed_pos(screen.min).show(ctx, |ui| {
            let alpha = ((end - t) / INTRO_FADE).clamp(0.0, 1.0);
            ui.painter().rect_filled(screen, 0.0, GROUND.gamma_multiply(alpha));
            let size = (screen.height() * 0.36).clamp(120.0, 240.0);
            let mark = Rect::from_center_size(screen.center() - vec2(0.0, size * 0.16), Vec2::splat(size));
            // With less motion asked for, the pieces are simply in place.
            paint_mark(ui.painter(), mark, t, alpha * (t / MOVE.0).min(1.0), Some(if calm() { MOVE.1 } else { t }));
            // The name comes up as the pieces land, flickering as it does.
            let landed = if calm() { 0.3 } else { MOVE.1 };
            let ink = INK.gamma_multiply(alpha * ((t - landed + 0.15) / 0.2).clamp(0.0, 1.0));
            paint_name(ui.painter(), pos2(screen.center().x, mark.bottom() - size * 0.08), Align2::CENTER_TOP, size * 0.26, t - MOVE.1, ink);
            ui.allocate_rect(screen, Sense::click()).clicked()
        });
        let skipped = skipped.inner || ctx.input(|i| i.events.iter().any(|e| matches!(e, egui::Event::Key { pressed: true, .. })));
        if skipped && t < end - INTRO_FADE {
            // Skipped while the page was still covered, so it comes up now.
            self.page_since = ctx.input(|i| i.time);
        }
        self.intro = !skipped && t < end;
    }
}

impl eframe::App for App {
    fn update(&mut self, ctx: &egui::Context, frame: &mut eframe::Frame) {
        let (t, now) = (self.started.elapsed().as_secs_f32(), ctx.input(|i| i.time));
        // Closed with "Close to system tray" on: the window goes to the tray and the macros stay on. Quit from
        // the tray icon's menu is a close like any other, and so is one that comes while Lore is in the tray
        // (the system shutting down, say).
        // First, before anything this frame hands the engine its macros again.
        self.take_switched(ctx);
        let to_tray = self.saved.tray && self.shot.is_none() && !tray::quitting() && !tray::hidden();
        if to_tray && ctx.input(|i| i.viewport().close_requested()) && tray::hide() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            // Nothing is saved while the window is hidden, so it is saved now.
            if let Some(storage) = frame.storage_mut() {
                eframe::App::save(self, storage);
                storage.flush();
            }
        }
        // In the tray nothing is drawn and nothing asks for another frame, so Lore rests until it is brought back,
        // which asks for one.
        if tray::hidden() {
            if ctx.input(|i| i.viewport().close_requested()) {
                tray::leave();
            }
            return;
        }
        self.take_capture(ctx);
        self.take_replies(ctx);
        match self.engine.recording(false) {
            Recording::On(count) => self.recorded = Some(count),
            Recording::Done(events) => self.take_recording(ctx, &events),
            Recording::Off => self.recorded = None,
        }
        self.notice.take_if(|(_, _, since)| now - *since > NOTICE);
        if let Some((i, _)) = self.leaving.take_if(|(_, since)| now - *since > LEAVE) {
            self.saved.macros.remove(i);
            // The one open in the maker keeps its place in the library, or stops being edited if it went.
            match &mut self.editing {
                Some((at, _)) if *at == i => self.editing = None,
                Some((at, _)) if *at > i => *at -= 1,
                _ => {}
            }
            self.sync();
        }
        for file in self.opened.try_iter().collect::<Vec<_>>() {
            // Lore was started again, perhaps to open a file: this window comes forward and takes the file.
            ctx.send_viewport_cmd(egui::ViewportCommand::Minimized(false));
            ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
            if let Some(file) = file {
                self.import_file(ctx, &file);
            }
        }
        let dropped: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|file| file.path.clone()).collect());
        for file in dropped {
            self.import_file(ctx, &file);
        }
        let pasted = ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Paste(text) = e { Some(text.clone()) } else { None }));
        if let Some(text) = pasted.filter(|_| !self.intro) {
            match self.page {
                // With no text box on the page, a paste can only mean a macro.
                Page::Library => self.import(ctx, &text),
                // With the caret in the code box the paste goes in at the caret, as typing would.
                Page::Settings if !ctx.memory(|memory| memory.has_focus(code_id())) => self.paste_code(ctx, text),
                _ => {}
            }
        }

        let target = if self.saved.narrow { 0.0 } else { 1.0 };
        let open = slide(ctx, Id::new("side open"), target, target);
        self.side_width = NARROW + (SIDE_WIDTH - NARROW) * open;
        let margin = Margin::same((12.0 + 4.0 * open).round() as i8);
        egui::SidePanel::left("side")
            .exact_width(self.side_width)
            .resizable(false)
            .frame(Frame::new().fill(SIDE).inner_margin(margin))
            .show(ctx, |ui| self.side(ui, t, open));
        egui::CentralPanel::default().frame(Frame::new().fill(GROUND).inner_margin(Margin::symmetric(30, 24))).show(ctx, |ui| {
            paint_monogram(ui, t);
            // A page comes up into place as it opens.
            let arrived = ease_out(((now - self.page_since) / 0.24) as f32);
            ui.set_opacity(arrived);
            if !calm() {
                ui.add_space(10.0 * (1.0 - arrived));
            }
            if arrived < 1.0 {
                ctx.request_repaint();
            }
            match self.page {
                Page::Library if !self.ready() => self.gate(ui, "Your macros"),
                Page::Market if !self.ready() => self.gate(ui, "Discovery"),
                Page::Maker if !self.ready() => self.gate(ui, "Make a macro"),
                Page::Maker => self.maker(ui),
                Page::Library => self.library(ui),
                Page::Market => self.market(ui),
                Page::Settings => self.settings(ui),
            }
        });
        self.toast(ctx);
        self.not_for_sale(ctx, t);
        if self.intro {
            self.intro(ctx, t);
        }

        if let Some(shot) = &mut self.shot {
            if t >= shot.seconds && !std::mem::replace(&mut shot.page, "asked".into()).eq("asked") {
                ctx.send_viewport_cmd(egui::ViewportCommand::Screenshot(Default::default()));
            }
            let taken =
                ctx.input(|i| i.events.iter().find_map(|e| if let egui::Event::Screenshot { image, .. } = e { Some(image.clone()) } else { None }));
            if let Some(image) = taken {
                let saved = image::save_buffer(&shot.path, image.as_raw(), image.size[0] as u32, image.size[1] as u32, image::ColorType::Rgba8);
                saved.unwrap_or_else(|e| eprintln!("could not save the picture: {e}"));
                ctx.send_viewport_cmd(egui::ViewportCommand::Close);
            }
        }

        if self.intro || self.shot.is_some() {
            ctx.request_repaint();
        } else if !ctx.input(|i| i.viewport().minimized.unwrap_or(false)) {
            // The mark's gradient keeps drifting for as long as the mark can be seen. Behind another window it is
            // drawn 10 times a second instead of 30: a frame was measured at about 2 ms of processor time, and
            // behind a game that time is the game's.
            ctx.request_repaint_after(Duration::from_millis(if ctx.input(|i| i.focused) { 33 } else { 100 }));
        }
    }

    fn raw_input_hook(&mut self, _ctx: &egui::Context, input: &mut egui::RawInput) {
        let Some(shot) = &mut self.shot else { return };
        let Some(from) = shot.hover else { return };
        let Some((to, lets_go)) = shot.drag else { return input.events.push(egui::Event::PointerMoved(from)) };
        let into = self.started.elapsed().as_secs_f32() - (shot.seconds - 1.5);
        let at = from + (to - from) * into.clamp(0.0, 1.0);
        input.events.push(egui::Event::PointerMoved(at));
        // Going nowhere, it is a click, which has to be let go sooner to count as one.
        let down = into >= 0.0 && !(lets_go && into > if from == to { 0.2 } else { 1.15 });
        if std::mem::replace(&mut shot.held, down) != down {
            input.events.push(egui::Event::PointerButton {
                pos: at,
                button: egui::PointerButton::Primary,
                pressed: down,
                modifiers: Default::default(),
            });
        }
    }

    fn save(&mut self, storage: &mut dyn eframe::Storage) {
        if self.shot.is_none() {
            eframe::set_value(storage, eframe::APP_KEY, &self.saved);
        }
    }
}

/// A name for each macro that stays the same while the list around it changes: what it is called and by whom,
/// and which copy it is when two are alike.
fn keys(macros: &[Macro]) -> Vec<Id> {
    let alike = |a: &Macro, b: &Macro| a.name == b.name && a.author == b.author;
    macros
        .iter()
        .enumerate()
        .map(|(i, m)| Id::new(("row", &m.name, &m.author, macros[..i].iter().filter(|earlier| alike(earlier, m)).count())))
        .collect()
}

/// How tall each step is in the maker's row of them.
const NODE: f32 = 112.0;

/// The line a wait sits on, across the middle of `rect`: it runs from one step to the next.
fn dotted(ui: &Ui, rect: Rect) {
    let mut x = rect.left();
    while x < rect.right() {
        ui.painter().line_segment([pos2(x, rect.center().y), pos2((x + 3.0).min(rect.right()), rect.center().y)], Stroke::new(1.5_f32, LINE));
        x += 6.0;
    }
}

/// A panel the maker's parts sit in.
fn card(ui: &mut Ui, add: impl FnOnce(&mut Ui)) {
    Frame::new().fill(CARD).stroke(Stroke::new(1.0_f32, LINE)).corner_radius(14).inner_margin(Margin::same(18)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        add(ui);
    });
}

/// What each kind of step is called in the maker, in the order `kind_of` numbers them.
const KINDS: [&str; 7] = ["Tap", "Hold down", "Let go", "Wait", "Move the mouse", "Click image", "Scroll"];

/// The picture of an image step, to draw in the maker. None if there is none yet.
// shortcut: a picture stays in memory until Lore closes, even once its step is gone; they are small and few.
fn thumb(ctx: &egui::Context, png: &str) -> Option<egui::TextureHandle> {
    let id = Id::new(("image step", png));
    if let Some(known) = ctx.data(|data| data.get_temp::<Option<egui::TextureHandle>>(id)) {
        return known;
    }
    let made = look::Picture::read(png).ok().map(|picture| {
        let pixels = egui::ColorImage::from_rgba_unmultiplied([picture.width, picture.height], &picture.rgba);
        ctx.load_texture("image step", pixels, egui::TextureOptions::LINEAR)
    });
    ctx.data_mut(|data| data.insert_temp(id, made.clone()));
    made
}

fn kind_of(step: &Step) -> usize {
    match step {
        Step::Tap(_) => 0,
        Step::Down(_) => 1,
        Step::Up(_) => 2,
        Step::Wait(_) => 3,
        Step::Move(..) => 4,
        Step::Image(_) => 5,
        Step::Scroll(_) => 6,
    }
}

/// The step made into another kind, keeping its key when both have one.
fn with_kind(step: &Step, kind: usize) -> Step {
    let key = match step {
        Step::Tap(k) | Step::Down(k) | Step::Up(k) => k.clone(),
        _ => "Space".into(),
    };
    match kind {
        0 => Step::Tap(key),
        1 => Step::Down(key),
        2 => Step::Up(key),
        3 => Step::Wait(20),
        4 => Step::Move(0, 0),
        5 => Step::Image(Sight::of(String::new())),
        _ => Step::Scroll(1),
    }
}

/// What stops the macro being made from being kept, in words, or nothing when it can be.
/// Switches off every other macro that is on with the same start key as macro `keep`, if it is on: one key starts
/// one macro, so a press never sets off two that fight over the same keys. What it switched off, as a sentence.
/// What to tell the player when a call to Lore's API came to nothing.
fn failed(why: Failed) -> String {
    match why {
        Failed::LoggedOut => "Your login ran out. Log in again.".into(),
        Failed::Said(why) => why,
    }
}

fn one_per_key(macros: &mut [Macro], keep: usize) -> Option<String> {
    let kept = macros.get(keep).filter(|m| m.enabled && !m.trigger.is_empty())?;
    let (key, name) = (kept.trigger.clone(), kept.name.clone());
    let mut off = Vec::new();
    for (i, m) in macros.iter_mut().enumerate() {
        if i != keep && m.enabled && m.trigger.eq_ignore_ascii_case(&key) {
            m.enabled = false;
            off.push(m.name.clone());
        }
    }
    (!off.is_empty()).then(|| format!("{} switched off: {key} starts {name} now.", off.join(" and ")))
}

/// What is wrong with a macro in the maker. A Discovery macro being changed has no key of its own, and is not run
/// here, so it needs only to keep Lore's rules, not to have the admin's own binds.
fn draft_problem(m: &Macro, binds: &[Bind], runs_here: bool) -> Option<String> {
    if m.name.trim().is_empty() {
        return Some("Give it a name.".into());
    }
    if runs_here && m.trigger.is_empty() && m.mode != Mode::Snap {
        return Some("Pick the key that fires it.".into());
    }
    if m.steps.is_empty() {
        return Some("Add a step.".into());
    }
    let why = if runs_here { m.runnable(binds).err()? } else { m.check().err()? };
    let why = why.strip_prefix(&format!("{}: ", m.name)).unwrap_or(&why);
    let mut letters = why.chars();
    Some(letters.next().map(|first| first.to_uppercase().chain(letters).collect::<String>() + ".").unwrap_or_default())
}

/// The box the settings code is kept in: a paste lands in it at the caret only while it has the caret.
fn code_id() -> Id {
    Id::new("settings code")
}

/// The page's title with what the page is for under it, and room on the right for the page's own controls.
fn head(ui: &mut Ui, title: &str, about: &str, controls: impl FnOnce(&mut Ui)) {
    ui.horizontal(|ui| {
        ui.label(RichText::new(title).size(28.0).color(INK));
        ui.with_layout(Layout::right_to_left(Align::Center), controls);
    });
    ui.label(RichText::new(about).color(MUTED));
    ui.add_space(12.0);
}

/// A line of words behind an icon.
fn note(ui: &mut Ui, icon: Icon, text: &str, ink: egui::Color32) {
    ui.horizontal(|ui| {
        let (rect, _) = ui.allocate_exact_size(Vec2::splat(16.0), Sense::hover());
        paint_icon(ui, rect.center(), icon, ink, 1.0);
        ui.label(RichText::new(text).color(ink));
    });
}

fn mode_icon(mode: Mode) -> Icon {
    match mode {
        Mode::Press => Icon::Once,
        Mode::Hold => Icon::Repeat,
        Mode::Toggle => Icon::Switch,
        Mode::Snap => Icon::Snap,
    }
}

/// The library's macros in the order it shows them, by where each is now: the pinned ones first, each group in
/// the order it had.
fn pinned_first(macros: &[Macro]) -> Vec<usize> {
    let mut order: Vec<usize> = (0..macros.len()).collect();
    order.sort_by_key(|&at| !macros[at].pinned);
    order
}

/// Where a step carried along the maker's row belongs: a neighbour's place, once its middle has passed that
/// neighbour's, or its own.
fn place(middle: f32, from: usize, middles: &[f32]) -> usize {
    if from > 0 && middle < middles[from - 1] {
        from - 1
    } else if middles.get(from + 1).is_some_and(|next| middle > *next) {
        from + 1
    } else {
        from
    }
}

/// The keyboard a row at a time: each key by the name Lore knows it by (none for a gap), what is written on it
/// where that is something else, and how wide it is in keys. The arrows and the keys over them end each row.
#[rustfmt::skip]
const BOARD: [&[(&str, &str, f32)]; 6] = [
    &[("Escape", "Esc", 1.0), ("", "", 1.0), ("F1", "", 1.0), ("F2", "", 1.0), ("F3", "", 1.0), ("F4", "", 1.0), ("", "", 0.5),
      ("F5", "", 1.0), ("F6", "", 1.0), ("F7", "", 1.0), ("F8", "", 1.0), ("", "", 0.5), ("F9", "", 1.0), ("F10", "", 1.0), ("F11", "", 1.0),
      ("F12", "", 1.0), ("", "", 0.5), ("PrintScreen", "PrtSc", 1.0), ("ScrollLock", "ScrLk", 1.0), ("Pause", "", 1.0)],
    &[("Grave", "`", 1.0), ("1", "", 1.0), ("2", "", 1.0), ("3", "", 1.0), ("4", "", 1.0), ("5", "", 1.0), ("6", "", 1.0), ("7", "", 1.0),
      ("8", "", 1.0), ("9", "", 1.0), ("0", "", 1.0), ("Minus", "-", 1.0), ("Equals", "=", 1.0), ("Backspace", "Back", 2.0), ("", "", 0.5),
      ("Insert", "Ins", 1.0), ("Home", "", 1.0), ("PageUp", "PgUp", 1.0)],
    &[("Tab", "", 1.5), ("Q", "", 1.0), ("W", "", 1.0), ("E", "", 1.0), ("R", "", 1.0), ("T", "", 1.0), ("Y", "", 1.0), ("U", "", 1.0),
      ("I", "", 1.0), ("O", "", 1.0), ("P", "", 1.0), ("LeftBracket", "[", 1.0), ("RightBracket", "]", 1.0), ("Backslash", "\\", 1.5),
      ("", "", 0.5), ("Delete", "Del", 1.0), ("End", "", 1.0), ("PageDown", "PgDn", 1.0)],
    &[("CapsLock", "Caps", 1.75), ("A", "", 1.0), ("S", "", 1.0), ("D", "", 1.0), ("F", "", 1.0), ("G", "", 1.0), ("H", "", 1.0),
      ("J", "", 1.0), ("K", "", 1.0), ("L", "", 1.0), ("Semicolon", ";", 1.0), ("Apostrophe", "'", 1.0), ("Enter", "", 2.25)],
    &[("LShift", "Shift", 2.25), ("Z", "", 1.0), ("X", "", 1.0), ("C", "", 1.0), ("V", "", 1.0), ("B", "", 1.0), ("N", "", 1.0),
      ("M", "", 1.0), ("Comma", ",", 1.0), ("Period", ".", 1.0), ("Slash", "/", 1.0), ("RShift", "Shift", 2.75), ("", "", 1.5),
      ("Up", "", 1.0)],
    &[("LControl", "Ctrl", 1.25), ("LWin", "Win", 1.25), ("LAlt", "Alt", 1.25), ("Space", "", 6.25), ("RAlt", "Alt", 1.25),
      ("RWin", "Win", 1.25), ("Menu", "", 1.25), ("RControl", "Ctrl", 1.25), ("", "", 0.5), ("Left", "", 1.0), ("Down", "", 1.0),
      ("Right", "", 1.0)],
];

/// A picture of the keyboard and the mouse: the keys stand in a tray, the mouse lies beside it, `t` seconds into
/// the gradient of the mark on its palm. A key that starts a macro stands taller: white while the macro is on,
/// outlined while it is off, and ringed while its macro is pointed at in the list. While a macro is `carried`
/// from the list a key sinks under it, and the macro and the key are returned once it is let go there.
fn board(ui: &mut Ui, macros: &[Macro], awake: bool, carried: bool, t: f32) -> Option<(usize, Input)> {
    /// How wide the keyboard, the gap and the mouse are together, in keys; and the tray's rim, in points.
    const WIDE: f32 = 22.5;
    const RIM: f32 = 8.0;
    let unit = ((ui.available_width() - 2.0 * RIM) / WIDE).clamp(18.0, 36.0).floor();
    // The row of F keys stands a little apart from the rest, as on a keyboard.
    let apart = (0.3 * unit).round();
    let (area, _) = ui.allocate_exact_size(vec2(ui.available_width(), unit * 6.0 + apart + 2.0 * RIM), Sense::hover());
    let left = (area.center().x - unit * WIDE / 2.0).round();
    let (at, released) = ui.input(|i| (i.pointer.interact_pos(), i.pointer.any_released()));
    // The key of the macro pointed at in the list above, as of the last frame.
    let shown: String = ui.data(|d| d.get_temp(Id::new("pointed macro key"))).unwrap_or_default();
    let corner = (unit * 0.17).round() as u8;
    let (letters, words) = ((unit * 0.34).clamp(8.5, 12.5), (unit * 0.27).clamp(7.5, 10.0));
    let mut dropped = None;
    // The light under each key whose macro is on. It goes under every key, so it is painted into a place kept for
    // it before them.
    let glows = std::cell::RefCell::new(Vec::new());
    let mut key = |rect: Rect, round: egui::CornerRadius, name: &str, label: &str| {
        let input = Input::named(name);
        // Escape calls off the choice of a key, so it starts nothing.
        let takes = input.filter(|_| name != "Escape");
        let starts: Vec<&Macro> = macros.iter().filter(|m| m.mode != Mode::Snap && m.trigger.eq_ignore_ascii_case(name)).collect();
        // With every macro turned off for now, none of the keys is live.
        let on = awake && starts.iter().any(|m| m.enabled);
        let names: Vec<String> = starts.iter().map(|m| if m.enabled { m.name.clone() } else { format!("{} (off)", m.name) }).collect();
        let said = match (takes, names.is_empty()) {
            (None, _) => format!("{name}: a macro cannot start with this key."),
            (Some(_), true) => format!("{name}: no macro. Click to pick one, or drag one here."),
            (Some(_), false) => format!("{name} starts {}. Click to pick another.", names.join(" and ")),
        };
        let id = Id::new(("board", name));
        let mut response = ui.interact(rect, id, if takes.is_some() { Sense::click() } else { Sense::hover() });
        response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, takes.is_some(), &said));
        let pointed = at.is_some_and(|at| rect.contains(at));
        let over = carried && takes.is_some() && pointed;
        // A click on a key opens the list of macros over it, to pick the one this key starts.
        if let Some(input) = takes {
            response = response.on_hover_cursor(egui::CursorIcon::PointingHand);
            let list = id.with("list");
            if response.clicked() {
                ui.memory_mut(|memory| memory.toggle_popup(list));
            }
            let close = egui::PopupCloseBehavior::CloseOnClickOutside;
            egui::popup_above_or_below_widget(ui, list, &response, egui::AboveOrBelow::Above, close, |ui| {
                ui.set_min_width(210.0);
                ui.label(RichText::new(format!("Start with {name}")).small().color(MUTED));
                let font = |size: f32, color: Color32| egui::TextFormat { font_id: FontId::proportional(size), color, ..Default::default() };
                egui::ScrollArea::vertical().max_height(220.0).show(ui, |ui| {
                    // Snap tap has no key to start it, so it is not one of the choices.
                    for (i, m) in macros.iter().enumerate().filter(|(_, m)| m.mode != Mode::Snap) {
                        let mut line = egui::text::LayoutJob::default();
                        line.append(&m.name, 0.0, font(14.0, INK));
                        line.append(&m.trigger, 10.0, font(11.5, MUTED));
                        let here = m.trigger.eq_ignore_ascii_case(name);
                        let choice = ui.selectable_label(here, line);
                        // Read out as what it does, not as the name run into the key it has now.
                        let says = format!("Put {} on {name}", m.name);
                        choice.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::SelectableLabel, true, here, &says));
                        if choice.clicked() {
                            dropped = Some((i, input));
                            ui.memory_mut(|memory| memory.close_popup());
                        }
                    }
                });
                if macros.iter().all(|m| m.mode == Mode::Snap) {
                    ui.label(RichText::new("No macro to put here yet.").color(MUTED));
                }
            });
        }
        if !carried {
            response.on_hover_text(&said);
        }
        let ctx = ui.ctx();
        let lit = glide(ctx, id.with("lit"), f32::from(on), f32::from(on));
        let has = glide(ctx, id.with("has"), 0.0, f32::from(!starts.is_empty()));
        let down = if calm() { 0.0 } else { glide(ctx, id.with("down"), 0.0, f32::from(over)) };
        let hover = glide(ctx, id.with("hover"), 0.0, f32::from(pointed && takes.is_some()));
        let ring = glide(ctx, id.with("ring"), 0.0, f32::from(over || (!shown.is_empty() && shown.eq_ignore_ascii_case(name))));
        // A key with a macro on it stands a little taller than the rest.
        let rect = rect.with_min_y(rect.top() - 2.0 * has);
        let mut painter = ui.painter().clone();
        painter.multiply_opacity(if takes.is_some() { 1.0 } else { 0.4 });
        // A key whose macro is on is lit from under, faintly, in the colours of Lore's mark, which drift across the
        // board as they do across the mark.
        let middle = rect.center();
        let glow = mark_colour((middle.x - left) / (WIDE * unit), (middle.y - area.top()) / area.height(), t);
        if lit > 0.0 {
            let light = |blur: f32, drop: f32, strength: f32| {
                let (offset, blur) = ([0, (drop * unit) as i8], (blur * unit) as u8);
                egui::Shape::from(egui::epaint::Shadow { offset, blur, spread: 1, color: glow.gamma_multiply(strength * lit) }.as_shape(rect, round))
            };
            glows.borrow_mut().push(light(0.3, 0.0, 0.4));
        }
        let (cap, ink) = paint_cap(&painter, rect, round, 3.0 + 2.0 * has, down, lit, hover.max(f32::from(over)), Some(glow));
        if has > 0.0 && lit < 1.0 {
            painter.rect_stroke(cap, round, Stroke::new(1.0_f32, MUTED.gamma_multiply(has * (1.0 - lit))), StrokeKind::Inside);
        }
        if ring > 0.0 {
            painter.rect_stroke(rect.expand(2.0), round + 2, Stroke::new(1.5_f32, INK.gamma_multiply(ring)), StrokeKind::Outside);
        }
        // What is on the cap: a drawn sign for the keys that have one, or else its letters.
        let (mid, s, stroke) = (cap.center(), unit / 36.0, Stroke::new(1.4_f32, ink));
        let line = |points: [(f32, f32); 3]| {
            painter.add(egui::Shape::line(points.into_iter().map(|(x, y)| mid + vec2(x, y) * s).collect(), stroke));
        };
        match name {
            "Up" => line([(-3.5, 1.8), (0.0, -1.8), (3.5, 1.8)]),
            "Down" => line([(-3.5, -1.8), (0.0, 1.8), (3.5, -1.8)]),
            "Left" => line([(1.8, -3.5), (-1.8, 0.0), (1.8, 3.5)]),
            "Right" => line([(-1.8, -3.5), (1.8, 0.0), (-1.8, 3.5)]),
            "LWin" | "RWin" => {
                for (x, y) in [(-2.2, -2.2), (2.2, -2.2), (-2.2, 2.2), (2.2, 2.2)] {
                    painter.rect_filled(Rect::from_center_size(mid + vec2(x, y) * s, Vec2::splat(3.2 * s)), 0.5, ink);
                }
            }
            "Menu" => [-3.0, 0.0, 3.0].into_iter().for_each(|y| line([(-3.5, y), (0.0, y), (3.5, y)])),
            _ => {
                let size = if label.chars().count() == 1 { letters } else { words };
                painter.with_clip_rect(cap.intersect(painter.clip_rect())).text(mid, Align2::CENTER_CENTER, label, FontId::proportional(size), ink);
            }
        }
        if let (true, true, Some(input)) = (over, released, takes)
            && let Some(i) = egui::DragAndDrop::payload::<usize>(ctx)
        {
            dropped = Some((*i, input));
        }
    };
    // The tray the keys stand in.
    let tray = Rect::from_min_size(pos2(left, area.top()), vec2(18.5 * unit + 2.0 * RIM, area.height()));
    ui.painter().rect(tray, 12.0, WELL, Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
    let under = ui.painter().add(egui::Shape::Noop);
    for (row, keys) in BOARD.iter().enumerate() {
        let mut x = tray.left() + RIM;
        let y = tray.top() + RIM + row as f32 * unit + if row > 0 { apart } else { 0.0 };
        for &(name, label, wide) in *keys {
            let cell = Rect::from_min_size(pos2(x, y), vec2(wide * unit, unit));
            x += wide * unit;
            if !name.is_empty() {
                key(cell.shrink(1.5), corner.into(), name, if label.is_empty() { name } else { label });
            }
        }
    }
    ui.painter().set(under, egui::Shape::Vec(glows.take()));
    // The mouse, from above: its shell, the two buttons that follow its shoulders, the wheel in its slot between
    // them, and the side buttons on its left edge.
    let shell = Rect::from_center_size(pos2(tray.right() + 2.45 * unit, area.center().y), vec2(2.9, 5.0) * unit);
    let (shoulder, palm) = ((1.15 * unit) as u8, (1.45 * unit) as u8);
    let round = egui::CornerRadius { nw: shoulder, ne: shoulder, sw: palm, se: palm };
    let painter = ui.painter().clone();
    painter.add(egui::epaint::Shadow { offset: [0, 4], blur: 10, spread: 0, color: Color32::from_black_alpha(120) }.as_shape(shell, round));
    painter.rect_filled(shell.translate(vec2(0.0, 3.0)), round, Color32::BLACK);
    painter.rect(shell, round, Color32::from_gray(0x17), Stroke::new(1.0_f32, LINE), StrokeKind::Inside);
    let under = painter.add(egui::Shape::Noop);
    let (mid, seam, split) = (shell.center().x, 3.0, shell.top() + 2.05 * unit);
    let button = |from: f32, to: f32| Rect::from_min_max(pos2(from, shell.top() + seam), pos2(to, split));
    let fitted = shoulder.saturating_sub(seam as u8);
    key(button(shell.left() + seam, mid - 1.5), egui::CornerRadius { nw: fitted, ne: corner, sw: corner, se: corner }, "Mouse1", "L");
    key(button(mid + 1.5, shell.right() - seam), egui::CornerRadius { nw: corner, ne: fitted, sw: corner, se: corner }, "Mouse2", "R");
    let wheel = Rect::from_center_size(pos2(mid, shell.top() + 0.95 * unit), vec2(0.4, 1.1) * unit);
    painter.rect_filled(wheel.expand(seam), 0.2 * unit + seam, Color32::from_gray(0x17));
    key(wheel, ((0.2 * unit) as u8).into(), "Mouse3", "");
    // The side buttons sit over its left edge, the forward one above the back one.
    let side = |y: f32| Rect::from_min_size(shell.min + vec2(-0.2, y) * unit, vec2(0.5, 0.82) * unit);
    key(side(2.3), ((0.2 * unit) as u8).into(), "Mouse5", "5");
    key(side(3.22), ((0.2 * unit) as u8).into(), "Mouse4", "4");
    painter.set(under, egui::Shape::Vec(glows.take()));
    // Lore's mark on the palm, as a mouse wears its maker's.
    paint_mark(&painter, Rect::from_center_size(pos2(mid, shell.top() + 3.7 * unit), Vec2::splat(0.95 * unit)), t, 0.85, None);
    dropped
}

/// The mark coming together with the name under it, as in the intro, in the room the page has left. `into` is
/// how many seconds of it have played.
fn loader(ui: &mut Ui, t: f32, into: f32, what: &str) {
    let room = ui.available_rect_before_wrap();
    ui.allocate_rect(room, Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, what));
    let size = (room.height() * 0.34).clamp(90.0, 170.0);
    let mark = Rect::from_center_size(room.center() - vec2(0.0, size * 0.3), Vec2::splat(size));
    // It fades in as the intro does, and out just before the list takes its place.
    let alpha = (into / MOVE.0).min((LOADING - into) / 0.2).clamp(0.0, 1.0);
    // The pieces come in from beyond the page, so they are cut off at its edges and not drawn over the sidebar.
    paint_mark(ui.painter(), mark, t, alpha, Some(into));
    let ink = INK.gamma_multiply(alpha * ((into - MOVE.1 + 0.15) / 0.2).clamp(0.0, 1.0));
    paint_name(ui.painter(), pos2(room.center().x, mark.bottom() - size * 0.08), Align2::CENTER_TOP, size * 0.26, into - MOVE.1, ink);
    ui.ctx().request_repaint();
}

/// What was done to a row this frame: its switch changed, a new key was asked for, it is to be saved as a file,
/// changed in the maker, published, or removed; or it was taken hold of, to be carried to a key.
struct Acted {
    drag: bool,
    /// Its pin was pressed, to keep it at the top of the list or let it go from there.
    pin: bool,
    changed: bool,
    bind: bool,
    share: bool,
    edit: bool,
    publish: bool,
    remove: bool,
}

/// One macro in the library: its switch, its name, its steps, the key that fires it, and ways to share and
/// remove it.
#[allow(clippy::too_many_arguments)]
fn row(ui: &mut Ui, rect: Rect, key: Id, m: &mut Macro, binds: &[Bind], shown: f32, waiting: bool, draggable: bool) -> Acted {
    let mut ui = ui.new_child(UiBuilder::new().max_rect(rect));
    ui.set_opacity(shown);
    let pointed = ui.rect_contains_pointer(rect);
    // Snap tap has no key to start it, so there is none to show, and no key to carry it to.
    let snap = m.mode == Mode::Snap;
    // The row is the handle; its switch and buttons are laid over it after this, and keep their clicks.
    let drag = draggable && !snap && ui.interact(rect, key.with("drag"), Sense::drag()).on_hover_cursor(egui::CursorIcon::Grab).drag_started();
    let hover = glide(ui.ctx(), key.with("hover"), 0.0, f32::from(pointed));
    ui.painter().rect_filled(rect.shrink2(vec2(6.0, 5.0)), 9.0, RAISED.gamma_multiply(0.55 * hover));
    let mid = rect.center().y;

    let switch = Rect::from_min_size(pos2(rect.left() + 18.0, mid - 11.0), vec2(38.0, 22.0));
    let changed = mark_toggle_at(&ui, switch, key.with("switch"), &mut m.enabled, &m.name).changed();
    // A macro that is off steps back.
    let live = glide(ui.ctx(), key.with("live"), f32::from(m.enabled), f32::from(m.enabled));

    let remove = Rect::from_center_size(pos2(rect.right() - 30.0, mid), Vec2::splat(28.0));
    let removed = icon_button_at(&ui, remove, key.with("remove"), Icon::Close, &format!("Remove {}", m.name)).clicked();
    let share = remove.translate(vec2(-30.0, 0.0));
    let shared = icon_button_at(&ui, share, key.with("share"), Icon::Share, &format!("Share {}", m.name));
    let shared = shared.on_hover_text("Save it as a .lore file to send to someone").clicked();
    let publish = share.translate(vec2(-30.0, 0.0));
    let published = icon_button_at(&ui, publish, key.with("publish"), Icon::Grid, &format!("Publish {}", m.name));
    let published = published.on_hover_text("Publish it to Discovery").clicked();
    let edit = publish.translate(vec2(-30.0, 0.0));
    let edited = icon_button_at(&ui, edit, key.with("edit"), Icon::Edit, &format!("Edit {}", m.name));
    let edited = edited.on_hover_text("Change it in the macro maker").clicked();
    let pin = edit.translate(vec2(-30.0, 0.0));
    let (icon, what, about) =
        if m.pinned { (Icon::Pinned, "Unpin", "Let it go from the top of the list") } else { (Icon::Pin, "Pin", "Keep it at the top of the list") };
    let pinned = icon_button_at(&ui, pin, key.with("pin"), icon, &format!("{what} {}", m.name)).on_hover_text(about).clicked();
    if m.pinned {
        // A pin that is in stays lit.
        paint_icon(&ui, pin.center(), Icon::Pinned, INK, 1.0);
    }
    let label = if waiting {
        "Press a key"
    } else if m.trigger.is_empty() {
        "Pick a key"
    } else {
        m.trigger.as_str()
    };
    let width = if snap { 0.0 } else { key_width(&ui, label) };
    let cap = Rect::from_min_size(pos2(pin.left() - 10.0 - width, mid - 13.0), vec2(width, 26.0));
    let bind = !snap && key_button_at(&ui, cap, key.with("key"), label, waiting).on_hover_text("Change the key that fires this macro").clicked();

    let name = Rect::from_min_max(pos2(switch.right() + 14.0, rect.top()), pos2((switch.right() + 204.0).min(cap.left() - 12.0), rect.bottom()));
    let words = ui.painter().with_clip_rect(name.intersect(ui.clip_rect()));
    words.text(pos2(name.left(), mid - 9.0), Align2::LEFT_CENTER, &m.name, FontId::proportional(16.0), MUTED.lerp_to_gamma(INK, live));
    if !m.description.is_empty() {
        ui.interact(name, key.with("name"), Sense::hover()).on_hover_text(&m.description);
    }
    // The macro as the engine would run it, with the player's keys in.
    match m.runnable(binds) {
        Ok(real) => {
            paint_icon(&ui, pos2(name.left() + 6.5, mid + 10.0), mode_icon(m.mode), MUTED, 1.0);
            // With an on/off key the shorter name for how it runs, so the key fits beside it.
            let short = match m.mode {
                Mode::Press => "Once per press",
                Mode::Hold => "While held",
                Mode::Toggle => "Start and stop",
                Mode::Snap => "Snap tap",
            };
            // Snap tap's own words run past the room there is under a name.
            let long = if m.mode == Mode::Snap { "The key pressed last wins" } else { m.mode.says() };
            let says = if m.switch.is_empty() { long.to_owned() } else { format!("{short} · {} on/off", m.switch) };
            words.text(pos2(name.left() + 20.0, mid + 10.0), Align2::LEFT_CENTER, says, FontId::proportional(12.5), MUTED);
            // The steps take whatever room is left, and play while the row is pointed at.
            let steps = Rect::from_min_max(pos2(name.right() + 12.0, mid - 14.0), pos2(cap.left() - 16.0, mid + 14.0));
            if steps.width() > 70.0 {
                // Snap tap's two keys are not played: neither is pressed until the player holds both.
                let playing = hover_time(&ui, key.with("play"), pointed && !snap);
                paint_steps(&ui, steps, &real.steps, playing, 0.45 + 0.55 * live, m.mode != Mode::Press);
            }
        }
        Err(why) => {
            // It cannot run, and the reason takes the place of its steps.
            let why = why.strip_prefix(&format!("{}: ", m.name)).unwrap_or(&why);
            let why = format!("Cannot run: {why}.");
            let line = Rect::from_min_max(pos2(name.left(), mid + 1.0), pos2(cap.left() - 16.0, mid + 19.0));
            ui.interact(line, key.with("why"), Sense::hover())
                .on_hover_text(&why)
                .widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, &why));
            paint_icon(&ui, pos2(line.left() + 6.5, line.center().y), Icon::Warning, INK, 1.0);
            let words = ui.painter().with_clip_rect(line.intersect(ui.clip_rect()));
            words.text(line.left_center() + vec2(20.0, 0.0), Align2::LEFT_CENTER, &why, FontId::proportional(12.5), INK);
        }
    }
    Acted { drag, changed, bind, pin: pinned, share: shared, edit: edited, publish: published, remove: removed }
}

/// One macro in Discovery: its badge, what it is called and who made it. Returns whether Add was
/// pressed, and whether the rest of the tile was, which opens the macro over the page.
fn tile(ui: &mut Ui, rect: Rect, key: Id, m: &Macro, added: bool, shown: f32, face: Option<egui::TextureId>) -> (bool, bool) {
    let mut ui = ui.new_child(UiBuilder::new().max_rect(rect));
    ui.multiply_opacity(shown);
    let all = ui.interact(rect, key, Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
    let by = if m.verified { format!("{}, a verified author", m.author) } else { m.author.clone() };
    let by = if m.id.is_some() { format!("{by}, {} downloads", m.downloads) } else { by };
    all.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("Open {}, by {by}", m.name)));
    let pointed = ui.rect_contains_pointer(rect);
    let hover = glide(ui.ctx(), key.with("hover"), 0.0, f32::from(pointed));
    // 0 until it is added, 1 after; on the way its edge lights and the check is drawn.
    let have = glide(ui.ctx(), key.with("have"), f32::from(added), f32::from(added));
    let edge = LINE.lerp_to_gamma(MUTED, (0.6 * hover).max(4.0 * have * (1.0 - have)));
    ui.painter().rect(rect, 14.0, CARD.lerp_to_gamma(RAISED, 0.35 * hover), Stroke::new(1.0_f32, edge), StrokeKind::Inside);
    if all.has_focus() {
        ui.painter().rect_stroke(rect, 14.0, Stroke::new(1.5_f32, INK), StrokeKind::Inside);
    }

    // A badge for how the macro runs, then its name over its author, who has a blue tick if verified.
    let inner = rect.shrink2(vec2(16.0, 0.0));
    let badge = Rect::from_center_size(pos2(inner.left() + 20.0, rect.center().y), Vec2::splat(40.0));
    ui.painter().rect_filled(badge, 10.0, RAISED.lerp_to_gamma(Color32::from_gray(0x2e), hover));
    paint_icon(&ui, badge.center(), mode_icon(m.mode), INK, 1.0);
    let corner = Rect::from_center_size(pos2(inner.right() - 37.0, rect.center().y), vec2(74.0, 30.0));
    let words = ui.painter().with_clip_rect(Rect::from_min_max(rect.min, pos2(corner.left() - 8.0, rect.bottom())).intersect(ui.clip_rect()));
    words.text(badge.right_center() + vec2(12.0, -1.0), Align2::LEFT_BOTTOM, &m.name, FontId::proportional(17.0), INK);
    // The author's picture, then their name.
    paint_face(&ui, badge.right_center() + vec2(20.0, 11.0), 16.0, face);
    let author = words.text(badge.right_center() + vec2(32.0, 3.0), Align2::LEFT_TOP, &m.author, FontId::proportional(12.5), MUTED);
    if m.verified {
        paint_tick(&ui, author.right_center() + vec2(11.0, 0.0));
    }
    // How many players have added it, for one that players published.
    if m.id.is_some() {
        let at = author.right_center() + vec2(if m.verified { 34.0 } else { 16.0 }, 0.0);
        if words.clip_rect().contains(at + vec2(8.0, 0.0)) {
            paint_icon(&ui, at, Icon::Download, MUTED, 1.0);
        }
        words.text(at + vec2(11.0, 0.0), Align2::LEFT_CENTER, short(m.downloads), FontId::proportional(12.5), MUTED);
    }

    let mut add = false;
    if added {
        ui.interact(corner, key.with("added"), Sense::hover()).widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, "Added"));
        paint_icon(&ui, corner.left_center() + vec2(14.0, 0.0), Icon::Check, INK, have);
        ui.painter().text(corner.right_center(), Align2::RIGHT_CENTER, "Added", FontId::proportional(14.0), MUTED.gamma_multiply(have));
    } else {
        add = button_at(&ui, corner, key.with("add"), Some(Icon::Plus), "Add", Kind::Primary).clicked();
    }
    (add, all.clicked() && !add)
}

/// A name in the overlay's list of facts.
fn fact(ui: &mut Ui, name: &str) {
    ui.label(RichText::new(name).color(MUTED));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_saved_picture_step_is_read_back_whether_or_not_it_has_times() {
        struct Kept(std::collections::HashMap<String, String>);
        impl eframe::Storage for Kept {
            fn get_string(&self, key: &str) -> Option<String> {
                self.0.get(key).cloned()
            }
            fn set_string(&mut self, key: &str, value: String) {
                self.0.insert(key.into(), value);
            }
            fn flush(&mut self) {}
        }
        let mut kept = Kept(Default::default());
        let timed = Sight { glide: 0, timeout: 5000, ..Sight::of("abc".into()) };
        let steps = vec![Step::Image(Sight::of("abc".into())), Step::Image(timed), Step::Wait(40)];
        eframe::set_value(&mut kept, "steps", &steps);
        assert_eq!(eframe::get_value::<Vec<Step>>(&kept, "steps"), Some(steps), "{:?}", kept.0);
        // As a library from before a picture step had times holds one: were it not read, the library would be lost.
        kept.0.insert("old".into(), r#"[image("abc"),wait(40)]"#.into());
        assert_eq!(eframe::get_value::<Vec<Step>>(&kept, "old"), Some(vec![Step::Image(Sight::of("abc".into())), Step::Wait(40)]));
    }

    #[test]
    fn a_key_starts_one_macro_at_a_time() {
        let make = |name: &str, trigger: &str, enabled| Macro { name: name.into(), trigger: trigger.into(), enabled, ..Macro::default() };
        let mut macros = vec![make("Infinite Slides", "Mouse4", true), make("Crouch", "Mouse5", true), make("Double jump", "Mouse4", true)];
        let said = one_per_key(&mut macros, 2);
        assert_eq!(said.as_deref(), Some("Infinite Slides switched off: Mouse4 starts Double jump now."));
        assert_eq!(macros.iter().map(|m| m.enabled).collect::<Vec<_>>(), [false, true, true]);
        // Nothing to say when the key is its own, or the macro is off.
        assert_eq!(one_per_key(&mut macros, 1), None);
        assert_eq!(one_per_key(&mut macros, 0), None);
    }

    #[test]
    fn the_maker_says_what_is_missing() {
        let crouch = [Bind { action: "Crouch".into(), key: "LeftControl".into(), input: Input::named("LControl") }];
        let mut m = Macro::default();
        assert_eq!(draft_problem(&m, &crouch, true).as_deref(), Some("Give it a name."));
        m.name = "Slide".into();
        assert_eq!(draft_problem(&m, &crouch, true).as_deref(), Some("Pick the key that fires it."));
        m.trigger = "Mouse5".into();
        assert_eq!(draft_problem(&m, &crouch, true).as_deref(), Some("Add a step."));
        m.steps = vec![Step::Tap("@Crouch".into()), Step::Wait(20)];
        assert_eq!(draft_problem(&m, &crouch, true), None);
        assert!(draft_problem(&m, &[], true).is_some_and(|why| why.starts_with("Needs your Crouch key")));
        // Snap tap needs two keys, and no key to start it.
        let snap = Macro { name: "Snap".into(), mode: Mode::Snap, steps: vec![Step::Tap("A".into())], ..Macro::default() };
        assert!(draft_problem(&snap, &crouch, true).is_some_and(|why| why.starts_with("Snap tap takes two keys")));
        assert_eq!(draft_problem(&Macro { steps: vec![Step::Tap("A".into()), Step::Tap("D".into())], ..snap }, &crouch, true), None);
        // A Discovery macro being changed needs neither a key of its own nor the admin's binds.
        let listed = Macro { trigger: String::new(), ..m.clone() };
        assert_eq!(draft_problem(&listed, &[], false), None);
        m.mode = Mode::Hold;
        m.steps.pop();
        assert_eq!(draft_problem(&m, &crouch, true).as_deref(), Some("A repeating macro needs waits adding up to 5 ms or more, or an input limit."));
        assert!(draft_problem(&Macro { trigger: String::new(), ..m }, &[], false).is_some_and(|why| why.starts_with("A repeating macro")));
    }

    #[test]
    fn pinned_macros_come_first_in_the_order_they_had() {
        let make = |pinned| Macro { pinned, ..Macro::default() };
        assert_eq!(pinned_first(&[make(false), make(true), make(false), make(true)]), [1, 3, 0, 2]);
        assert_eq!(pinned_first(&[make(false), make(false)]), [0, 1]);
    }

    #[test]
    fn a_carried_step_takes_the_place_it_has_passed() {
        let middles = [50.0, 150.0, 250.0];
        assert_eq!([place(120.0, 1, &middles), place(49.0, 1, &middles), place(251.0, 1, &middles)], [1, 0, 2]);
        // There is nowhere past either end.
        assert_eq!([place(-40.0, 0, &middles), place(900.0, 2, &middles), place(10.0, 0, &[50.0])], [0, 2, 0]);
        // Every key drawn on the keyboard is one Lore knows.
        let drawn = BOARD.iter().flat_map(|row| row.iter()).map(|key| key.0);
        assert_eq!(drawn.filter(|name| !name.is_empty() && Input::named(name).is_none()).collect::<Vec<_>>(), Vec::<&str>::new());
        // No row is wider than the 15 keys of the main block, a gap, and the 3 beside it.
        assert!(BOARD.iter().all(|row| (15.0..=18.5).contains(&row.iter().map(|key| key.2).sum::<f32>())));
    }

    #[test]
    fn a_step_keeps_its_key_when_it_changes_kind() {
        assert_eq!(with_kind(&Step::Tap("@Jump".into()), 1), Step::Down("@Jump".into()));
        assert_eq!(with_kind(&Step::Wait(40), 0), Step::Tap("Space".into()));
        assert!((0..KINDS.len()).all(|n| kind_of(&with_kind(&Step::Wait(1), n)) == n));
    }
}
