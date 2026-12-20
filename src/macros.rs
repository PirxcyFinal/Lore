//! What a macro is, the key names it may use, and the checks one has to pass before it is kept.
//!
//! A macro is JSON, the shape the directory will serve later:
//! `{"name": "...", "trigger": "Mouse5", "mode": "hold", "steps": [{"tap": "E"}, {"wait": 40}]}`.
//! Pasted text and the bundled directory both come through `parse`, so nothing unchecked reaches the engine.

use crate::lang::tr;
use crate::look;
use crate::settings::Bind;
use device_query::Keycode as K;
use serde::{Deserialize, Serialize};

/// Name, the key as device_query reports it, its Windows virtual-key code (for reading it), its PC scancode (set 1;
/// Linux key codes are the same numbers), its Mac key code. The last two are positions on the keyboard, which is
/// what a game reads when the key is pressed for it.
// shortcut: no arrow keys, right Ctrl/Alt or numpad (their PC codes need the extended flag); add them when a macro needs one.
#[rustfmt::skip]
const KEYS: &[(&str, K, i32, u16, u16)] = &[
    ("A", K::A, 0x41, 0x1E, 0x00), ("B", K::B, 0x42, 0x30, 0x0B), ("C", K::C, 0x43, 0x2E, 0x08), ("D", K::D, 0x44, 0x20, 0x02),
    ("E", K::E, 0x45, 0x12, 0x0E), ("F", K::F, 0x46, 0x21, 0x03), ("G", K::G, 0x47, 0x22, 0x05), ("H", K::H, 0x48, 0x23, 0x04),
    ("I", K::I, 0x49, 0x17, 0x22), ("J", K::J, 0x4A, 0x24, 0x26), ("K", K::K, 0x4B, 0x25, 0x28), ("L", K::L, 0x4C, 0x26, 0x25),
    ("M", K::M, 0x4D, 0x32, 0x2E), ("N", K::N, 0x4E, 0x31, 0x2D), ("O", K::O, 0x4F, 0x18, 0x1F), ("P", K::P, 0x50, 0x19, 0x23),
    ("Q", K::Q, 0x51, 0x10, 0x0C), ("R", K::R, 0x52, 0x13, 0x0F), ("S", K::S, 0x53, 0x1F, 0x01), ("T", K::T, 0x54, 0x14, 0x11),
    ("U", K::U, 0x55, 0x16, 0x20), ("V", K::V, 0x56, 0x2F, 0x09), ("W", K::W, 0x57, 0x11, 0x0D), ("X", K::X, 0x58, 0x2D, 0x07),
    ("Y", K::Y, 0x59, 0x15, 0x10), ("Z", K::Z, 0x5A, 0x2C, 0x06),
    ("1", K::Key1, 0x31, 0x02, 0x12), ("2", K::Key2, 0x32, 0x03, 0x13), ("3", K::Key3, 0x33, 0x04, 0x14), ("4", K::Key4, 0x34, 0x05, 0x15),
    ("5", K::Key5, 0x35, 0x06, 0x17), ("6", K::Key6, 0x36, 0x07, 0x16), ("7", K::Key7, 0x37, 0x08, 0x1A), ("8", K::Key8, 0x38, 0x09, 0x1C),
    ("9", K::Key9, 0x39, 0x0A, 0x19), ("0", K::Key0, 0x30, 0x0B, 0x1D),
    ("F1", K::F1, 0x70, 0x3B, 0x7A), ("F2", K::F2, 0x71, 0x3C, 0x78), ("F3", K::F3, 0x72, 0x3D, 0x63), ("F4", K::F4, 0x73, 0x3E, 0x76),
    ("F5", K::F5, 0x74, 0x3F, 0x60), ("F6", K::F6, 0x75, 0x40, 0x61), ("F7", K::F7, 0x76, 0x41, 0x62), ("F8", K::F8, 0x77, 0x42, 0x64),
    ("F9", K::F9, 0x78, 0x43, 0x65), ("F10", K::F10, 0x79, 0x44, 0x6D), ("F11", K::F11, 0x7A, 0x57, 0x67), ("F12", K::F12, 0x7B, 0x58, 0x6F),
    ("Space", K::Space, 0x20, 0x39, 0x31), ("Tab", K::Tab, 0x09, 0x0F, 0x30), ("Enter", K::Enter, 0x0D, 0x1C, 0x24),
    ("Escape", K::Escape, 0x1B, 0x01, 0x35), ("Backspace", K::Backspace, 0x08, 0x0E, 0x33), ("CapsLock", K::CapsLock, 0x14, 0x3A, 0x39),
    ("LShift", K::LShift, 0xA0, 0x2A, 0x38), ("RShift", K::RShift, 0xA1, 0x36, 0x3C), ("LControl", K::LControl, 0xA2, 0x1D, 0x3B),
    // The left Alt key is the Option key on a Mac, and device_query has a name for each.
    ("LAlt", if cfg!(target_os = "macos") { K::LOption } else { K::LAlt }, 0xA4, 0x38, 0x3A),
];

/// The rest of the keyboard: name, the key as device_query reports it (where it has one; without, the key is
/// only seen on Windows), its Windows virtual-key code, and its PC scancode where Lore can press it (0 where it
/// cannot: such a key starts a macro, and that is all). The codes with 0xE0 in front are the extended keys.
// shortcut: pressed on Windows only, as Linux and Mac have other codes for these, none of them tried; a key that
// a macro there has to press moves up into KEYS with its codes. The numpad's digits, Pause, NumLock, Menu and
// the Windows keys are not pressed anywhere: enigo would send another key for their codes.
// shortcut: the punctuation is named for a US keyboard. On another layout the key picked is the key that starts
// the macro, under the name of the US key Windows files it with; name them by layout if that confuses anyone.
#[rustfmt::skip]
const MORE: &[(&str, Option<K>, i32, u16)] = &[
    ("F13", Some(K::F13), 0x7C, 0x64), ("F14", Some(K::F14), 0x7D, 0x65), ("F15", Some(K::F15), 0x7E, 0x66),
    ("F16", Some(K::F16), 0x7F, 0x67), ("F17", Some(K::F17), 0x80, 0x68), ("F18", Some(K::F18), 0x81, 0x69),
    ("F19", Some(K::F19), 0x82, 0x6A), ("F20", Some(K::F20), 0x83, 0x6B), ("F21", None, 0x84, 0x6C), ("F22", None, 0x85, 0x6D),
    ("F23", None, 0x86, 0x6E), ("F24", None, 0x87, 0x76),
    ("RControl", Some(K::RControl), 0xA3, 0xE01D),
    ("RAlt", Some(if cfg!(target_os = "macos") { K::ROption } else { K::RAlt }), 0xA5, 0xE038),
    ("LWin", Some(K::LMeta), 0x5B, 0), ("RWin", Some(K::RMeta), 0x5C, 0), ("Menu", None, 0x5D, 0),
    ("Up", Some(K::Up), 0x26, 0xE048), ("Down", Some(K::Down), 0x28, 0xE050), ("Left", Some(K::Left), 0x25, 0xE04B),
    ("Right", Some(K::Right), 0x27, 0xE04D), ("Insert", Some(K::Insert), 0x2D, 0xE052), ("Delete", Some(K::Delete), 0x2E, 0xE053),
    ("Home", Some(K::Home), 0x24, 0xE047), ("End", Some(K::End), 0x23, 0xE04F), ("PageUp", Some(K::PageUp), 0x21, 0xE049),
    ("PageDown", Some(K::PageDown), 0x22, 0xE051),
    ("PrintScreen", None, 0x2C, 0xE037), ("ScrollLock", None, 0x91, 0x46), ("Pause", None, 0x13, 0), ("NumLock", None, 0x90, 0),
    ("Numpad0", Some(K::Numpad0), 0x60, 0), ("Numpad1", Some(K::Numpad1), 0x61, 0), ("Numpad2", Some(K::Numpad2), 0x62, 0),
    ("Numpad3", Some(K::Numpad3), 0x63, 0), ("Numpad4", Some(K::Numpad4), 0x64, 0), ("Numpad5", Some(K::Numpad5), 0x65, 0),
    ("Numpad6", Some(K::Numpad6), 0x66, 0), ("Numpad7", Some(K::Numpad7), 0x67, 0), ("Numpad8", Some(K::Numpad8), 0x68, 0),
    ("Numpad9", Some(K::Numpad9), 0x69, 0), ("NumpadDecimal", Some(K::NumpadDecimal), 0x6E, 0),
    ("NumpadMultiply", Some(K::NumpadMultiply), 0x6A, 0x37), ("NumpadAdd", Some(K::NumpadAdd), 0x6B, 0x4E),
    ("NumpadSubtract", Some(K::NumpadSubtract), 0x6D, 0x4A), ("NumpadDivide", Some(K::NumpadDivide), 0x6F, 0xE035),
    ("Grave", Some(K::Grave), 0xC0, 0x29), ("Minus", Some(K::Minus), 0xBD, 0x0C), ("Equals", Some(K::Equal), 0xBB, 0x0D),
    ("LeftBracket", Some(K::LeftBracket), 0xDB, 0x1A), ("RightBracket", Some(K::RightBracket), 0xDD, 0x1B),
    ("Backslash", Some(K::BackSlash), 0xDC, 0x2B), ("Semicolon", Some(K::Semicolon), 0xBA, 0x27),
    ("Apostrophe", Some(K::Apostrophe), 0xDE, 0x28), ("Comma", Some(K::Comma), 0xBC, 0x33), ("Period", Some(K::Dot), 0xBE, 0x34),
    ("Slash", Some(K::Slash), 0xBF, 0x35),
    // Two keys a US keyboard does not have: the one beside the left Shift, and one more that layouts use as they like.
    ("IntlBackslash", None, 0xE2, 0x56), ("Oem8", None, 0xDF, 0),
];

/// The highest input limit, a press every 5 ms.
pub const LIMIT: u64 = 200;
/// The most notches one step can turn the mouse wheel.
pub const SCROLL: u32 = 50;

/// Left, right, middle, back, forward.
const MOUSE: [&str; 5] = ["Mouse1", "Mouse2", "Mouse3", "Mouse4", "Mouse5"];

/// Where device_query keeps each of those buttons. X11 numbers the middle button before the right one and has
/// no side buttons in its mask; a Mac reports no side buttons either. A slot that is not there reads as up.
#[cfg(not(windows))]
const MOUSE_SLOT: [usize; 5] = if cfg!(target_os = "macos") { [1, 2, 3, 99, 99] } else { [1, 3, 2, 99, 99] };

/// One key or mouse button, by its place in the lists above: a key's in KEYS, or after them in MORE.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Input {
    Key(usize),
    Mouse(usize),
}

impl Input {
    /// The name, device_query's key and Windows code of key `i`.
    fn key(i: usize) -> (&'static str, Option<K>, i32) {
        KEYS.get(i).map_or_else(|| (MORE[i - KEYS.len()].0, MORE[i - KEYS.len()].1, MORE[i - KEYS.len()].2), |k| (k.0, Some(k.1), k.2))
    }

    pub fn named(name: &str) -> Option<Input> {
        let key = (0..KEYS.len() + MORE.len()).find(|&i| Input::key(i).0.eq_ignore_ascii_case(name)).map(Input::Key);
        key.or_else(|| MOUSE.iter().position(|m| m.eq_ignore_ascii_case(name)).map(Input::Mouse))
    }

    pub fn name(self) -> &'static str {
        match self {
            Input::Key(i) => Input::key(i).0,
            Input::Mouse(i) => MOUSE[i],
        }
    }

    /// Whether Lore can press it in a step, as well as see it pressed.
    pub fn presses(self) -> bool {
        match self {
            Input::Key(i) if i >= KEYS.len() => cfg!(windows) && MORE[i - KEYS.len()].3 != 0,
            _ => true,
        }
    }

    /// What "press a key" takes at once as the key that starts a macro: every key but Escape (which cancels),
    /// and the mouse buttons that are not needed to click around the window. (Left and right click start one
    /// too, picked by holding them down: see the engine.)
    pub fn bindable() -> impl Iterator<Item = Input> {
        let keys = (0..KEYS.len() + MORE.len()).map(Input::Key).filter(|k| k.name() != "Escape");
        keys.chain((2..MOUSE.len()).map(Input::Mouse))
    }

    /// What a recording of keys takes down: those of them Lore can press.
    pub fn recordable() -> impl Iterator<Item = Input> {
        Input::bindable().filter(|input| input.presses())
    }

    /// Every key and button a step may press, the mouse buttons last.
    pub fn every() -> impl Iterator<Item = Input> {
        let keys = (0..KEYS.len() + MORE.len()).map(Input::Key).filter(|key| key.presses());
        keys.chain((0..MOUSE.len()).map(Input::Mouse))
    }

    /// Whether it is among the keys and buttons device_query found down.
    #[cfg(not(windows))]
    pub fn is_down(self, keys: &[K], buttons: &[bool]) -> bool {
        match self {
            Input::Key(i) => Input::key(i).1.is_some_and(|key| keys.contains(&key)),
            Input::Mouse(i) => buttons.get(MOUSE_SLOT[i]).copied().unwrap_or(false),
        }
    }

    /// The Windows virtual-key code, which is how Windows is asked whether it is down.
    #[cfg(windows)]
    pub fn vk(self) -> i32 {
        match self {
            Input::Key(i) => Input::key(i).2,
            Input::Mouse(i) => [0x01, 0x02, 0x04, 0x05, 0x06][i],
        }
    }

    /// The code enigo's `raw` wants on this system. Only the keys Lore presses have one.
    pub fn code(self) -> u16 {
        let Input::Key(i) = self else { return 0 };
        let (pc, mac) = KEYS.get(i).map_or_else(|| (MORE[i - KEYS.len()].3, 0), |k| (k.3, k.4));
        if cfg!(target_os = "macos") {
            mac
        } else if cfg!(windows) {
            pc
        } else {
            pc + 8 // X11 key codes are the kernel's plus 8.
        }
    }
}

#[derive(Clone, Copy, PartialEq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Mode {
    /// The steps run once each time the trigger goes down.
    #[default]
    Press,
    /// The steps repeat for as long as the trigger is held.
    Hold,
    /// The trigger starts the steps repeating, and stops them the next time.
    Toggle,
    /// Snap tap. Nothing starts it and no steps run: its two steps name two keys that oppose each other, and while
    /// both are held the one pressed last wins, the other being let go for the player.
    Snap,
    /// The steps loop continuously for as long as the macro is on.
    Loop,
}

impl Mode {
    /// Whether this mode needs a trigger key to start it.
    pub fn needs_trigger(self) -> bool {
        !matches!(self, Mode::Snap | Mode::Loop)
    }

    /// What it is called wherever it is named: on the maker's and Discovery's chips, and under a macro's name.
    pub fn name(self) -> &'static str {
        match self {
            Mode::Press => tr!("Once per press"),
            Mode::Hold => tr!("While held"),
            Mode::Toggle => tr!("Start and stop"),
            Mode::Snap => tr!("Snap tap"),
            Mode::Loop => tr!("Loop"),
        }
    }

    /// The same at more length, for when it is pointed at.
    pub fn says(self) -> &'static str {
        match self {
            Mode::Press => tr!("Runs once per press"),
            Mode::Hold => tr!("Repeats while held"),
            Mode::Toggle => tr!("Press to start, press again to stop"),
            Mode::Snap => tr!("Of its two keys, the one pressed last wins"),
            Mode::Loop => tr!("Loops continuously while on"),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Step {
    /// Press a key or button and keep it down.
    Down(String),
    /// Let it go.
    Up(String),
    /// Press and let go at once. A game that needs the key held for a moment wants down, wait, up instead.
    Tap(String),
    /// Milliseconds.
    Wait(u64),
    /// Move the mouse by this much, right and down.
    Move(i32, i32),
    /// Turn the mouse wheel by this many notches, down; below zero is up.
    Scroll(i32),
    /// Wait until this picture is on the screen, then click it.
    Image(Sight),
    /// Put the pointer on a spot of the game's window, and click there if asked.
    Point(Spot),
}

/// A spot in the game's window, taken from where the player held the pointer. `x` and `y` are pixels from the top
/// left corner of the inside of the window, which was `w` by `h` then; in a window of another size the spot keeps
/// its share of the way across and down. Both sizes are 0 until a spot is taken. The times are in milliseconds
/// and mean what a picture's do.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
pub struct Spot {
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    /// Whether the left button is clicked there, or the pointer is only put there.
    #[serde(default = "yes")]
    pub click: bool,
    #[serde(default = "glide")]
    pub glide: u32,
    #[serde(default = "rest")]
    pub rest: u32,
}

impl Spot {
    /// The widest and tallest a window is taken to be.
    pub const WIDEST: u32 = 16_384;

    pub fn at(x: i32, y: i32, w: u32, h: u32) -> Spot {
        Spot { x, y, w, h, click: true, glide: Sight::GLIDE, rest: Sight::REST }
    }

    /// Where the spot is on the screen when the inside of the game's window is at `left`, `top` and is `width` by
    /// `height`: the very pixel in a window the size it was taken in, and the same share of the way otherwise.
    pub fn on(&self, [left, top, width, height]: [i32; 4]) -> (i32, i32) {
        let share = |at: i32, of: u32, now: i32| (i64::from(at) * i64::from(now) / i64::from(of.max(1))) as i32;
        (left + share(self.x, self.w, width), top + share(self.y, self.h, height))
    }
}

fn yes() -> bool {
    true
}

/// A picture to click and how it is clicked. The picture is a PNG file as base64 text, snipped from the player's
/// own screen, and empty until one is picked. The times are in milliseconds.
#[derive(Clone, PartialEq, Debug, Serialize, Deserialize)]
#[serde(from = "Seen", into = "Seen")]
pub struct Sight {
    pub png: String,
    /// How long the pointer takes to get to it. 0 puts it there in one jump.
    pub glide: u32,
    /// How long the pointer rests on it before the click.
    pub rest: u32,
    /// How long it is looked for before the run gives up. 0 looks until the macro is stopped.
    pub timeout: u32,
}

impl Sight {
    /// The times a picture is clicked with until the player changes them, and the most each can be.
    pub const GLIDE: u32 = 100;
    pub const REST: u32 = 120;
    pub const SLOWEST: u32 = 2_000;
    pub const PATIENCE: u32 = 600_000;

    pub fn of(png: String) -> Sight {
        Sight { png, glide: Sight::GLIDE, rest: Sight::REST, timeout: 0 }
    }
}

/// How a picture step is written down: as the picture alone while its times are as they come, which is how every
/// one was written before it had times, and what older copies of Lore still read.
#[derive(Serialize, Deserialize)]
#[serde(untagged)]
enum Seen {
    Plain(String),
    Timed {
        png: String,
        #[serde(default = "glide")]
        glide: u32,
        #[serde(default = "rest")]
        rest: u32,
        #[serde(default)]
        timeout: u32,
    },
}

fn glide() -> u32 {
    Sight::GLIDE
}

fn rest() -> u32 {
    Sight::REST
}

impl From<Seen> for Sight {
    fn from(seen: Seen) -> Sight {
        match seen {
            Seen::Plain(png) => Sight::of(png),
            Seen::Timed { png, glide, rest, timeout } => Sight { png, glide, rest, timeout },
        }
    }
}

impl From<Sight> for Seen {
    fn from(sight: Sight) -> Seen {
        let Sight { png, glide, rest, timeout } = sight;
        if (glide, rest, timeout) == (Sight::GLIDE, Sight::REST, 0) { Seen::Plain(png) } else { Seen::Timed { png, glide, rest, timeout } }
    }
}

impl Step {
    pub fn says(&self) -> String {
        match self {
            Step::Down(k) => tr!("Hold {key}", key = k),
            Step::Up(k) => tr!("Release {key}", key = k),
            Step::Tap(k) => tr!("Tap {key}", key = k),
            Step::Wait(ms) => tr!("Wait {ms} ms", ms),
            Step::Move(x, y) => tr!("Move the mouse {x}, {y}", x, y),
            Step::Scroll(n) if *n < 0 => tr!("Scroll up {n}", n = n.abs()),
            Step::Scroll(n) => tr!("Scroll down {n}", n),
            Step::Image(_) => tr!("Click the image").into(),
            Step::Point(spot) if spot.click => tr!("Click at {x}, {y}", x = spot.x, y = spot.y),
            Step::Point(spot) => tr!("Move to {x}, {y}", x = spot.x, y = spot.y),
        }
    }
}

#[derive(Clone, PartialEq, Debug, Default, Serialize, Deserialize)]
pub struct Macro {
    pub name: String,
    #[serde(default)]
    pub author: String,
    #[serde(default)]
    pub description: String,
    /// The key that starts it. Empty until the player picks one: a Discovery macro comes without.
    #[serde(default)]
    pub trigger: String,
    #[serde(default)]
    pub mode: Mode,
    pub steps: Vec<Step>,
    /// The most presses (and mouse moves) it makes a second, 0 for no limit. It holds back a macro that is
    /// faster than the game can follow, and paces one that repeats with no waits of its own.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub limit: u64,
    /// The key that switches it on and off from in game. Empty for none.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub switch: String,
    /// Kept for a macro in the library; a pasted or listed one has no say in it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub enabled: bool,
    /// Set by the directory for an author it vouches for, who gets a blue tick. A pasted macro has no say in it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub verified: bool,
    /// Set by Discovery: where the author's Discord profile picture is. A pasted macro has no say in it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub avatar: String,
    /// Set by Discovery: the macro's number there and its author's Discord ID, so its author can take it down.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub id: Option<u64>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub author_id: String,
    /// Set by Discovery: how many players have added it, and when it was last published (seconds since 1970).
    #[serde(default, skip_serializing_if = "is_zero")]
    pub downloads: u64,
    #[serde(default, skip_serializing_if = "is_zero")]
    pub updated: u64,
    /// Kept for a macro in the library: whether it is pinned to the top of the list.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pinned: bool,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

impl Macro {
    /// Why this macro cannot be used, if it cannot.
    pub fn check(&self) -> Result<(), String> {
        let name = if self.name.trim().is_empty() { tr!("A macro") } else { self.name.as_str() };
        let fail = |why: String| Err(format!("{name}: {why}"));
        if self.name.trim().is_empty() || self.name.chars().count() > 60 {
            return fail(tr!("the name has to be 1 to 60 characters").into());
        }
        let trigger = Input::named(&self.trigger);
        if trigger.is_none() && !self.trigger.is_empty() {
            return fail(tr!("\"{key}\" is not a key Lore knows", key = self.trigger));
        }
        if self.steps.is_empty() || self.steps.len() > 500 {
            return fail(tr!("it needs 1 to 500 steps").into());
        }
        if self.limit > LIMIT {
            return fail(tr!("an input limit is {most} a second at most", most = LIMIT));
        }
        if !self.switch.is_empty() {
            match Input::named(&self.switch) {
                None => return fail(tr!("\"{key}\" is not a key Lore knows", key = self.switch)),
                Some(switch) if Some(switch) == trigger => {
                    return fail(tr!("its on/off key has to be another key than the one that starts it").into());
                }
                Some(_) => {}
            }
        }
        if self.mode == Mode::Snap {
            return if self.snap().is_some() {
                Ok(())
            } else {
                fail(tr!("snap tap takes two keys, one each way, and they cannot be the same").into())
            };
        }
        let mut waited = 0;
        for step in &self.steps {
            match step {
                Step::Down(k) | Step::Up(k) | Step::Tap(k) => {
                    // "@Crouch" is whichever key the player has on Crouch; `resolved` puts the key in.
                    if let Some(action) = k.strip_prefix('@') {
                        if action.trim().is_empty() || action.chars().count() > 40 {
                            return fail(tr!("\"{key}\" does not name a key bind", key = k));
                        }
                        continue;
                    }
                    let Some(input) = Input::named(k) else { return fail(tr!("\"{key}\" is not a key Lore knows", key = k)) };
                    if !input.presses() {
                        return fail(tr!("{key} can start a macro, but Lore cannot press it", key = k));
                    }
                    // Off Windows Lore reads the keyboard's state, where a key it pressed itself looks the same
                    // as yours, so a repeating macro that let go of its own key would stop itself. On Windows
                    // the two are told apart, and any key will do.
                    if !cfg!(windows) && Some(input) == trigger && self.mode != Mode::Press {
                        return fail(tr!("a macro that repeats cannot press its own trigger ({key})", key = k));
                    }
                }
                Step::Wait(ms) if *ms > 60_000 => return fail(tr!("a wait can be a minute at most").into()),
                Step::Wait(ms) => waited += ms,
                Step::Move(..) => {}
                Step::Scroll(n) if *n == 0 || n.unsigned_abs() > SCROLL => {
                    return fail(tr!("a scroll is 1 to {most} notches up or down", most = SCROLL));
                }
                Step::Scroll(_) => {}
                Step::Image(_) if !cfg!(windows) => return fail(tr!("clicking an image works on Windows only").into()),
                Step::Image(sight) if sight.png.is_empty() => return fail(tr!("pick the image to click").into()),
                Step::Image(sight) if sight.glide.max(sight.rest) > Sight::SLOWEST => {
                    return fail(tr!("the pointer can take 2 seconds at most to get to an image, and to rest on it").into());
                }
                Step::Image(sight) if sight.timeout > Sight::PATIENCE => return fail(tr!("an image is looked for for 10 minutes at most").into()),
                Step::Image(sight) => {
                    if let Err(why) = look::Picture::read(&sight.png) {
                        return fail(why);
                    }
                }
                Step::Point(spot) if spot.w == 0 || spot.h == 0 => return fail(tr!("take the point to go to").into()),
                Step::Point(spot) if spot.w.max(spot.h) > Spot::WIDEST => {
                    return fail(tr!("a point's window is {most} pixels across at most", most = Spot::WIDEST));
                }
                Step::Point(spot) if !(0..spot.w as i32).contains(&spot.x) || !(0..spot.h as i32).contains(&spot.y) => {
                    return fail(tr!("the point has to be inside its window, which is {w} by {h}", w = spot.w, h = spot.h));
                }
                Step::Point(spot) if spot.glide.max(spot.rest) > Sight::SLOWEST => {
                    return fail(tr!("the pointer can take 2 seconds at most to get to a point, and to rest on it").into());
                }
                Step::Point(_) => {}
            }
        }
        // Without a pause a repeating macro would flood the system with input. An input limit is one, for a
        // macro that has something to hold back.
        let limited = self.limit > 0 && self.steps.iter().any(|step| !matches!(step, Step::Wait(_)));
        if self.mode != Mode::Press && waited < 5 && !limited {
            return fail(tr!("a repeating macro needs waits adding up to 5 ms or more, or an input limit").into());
        }
        Ok(())
    }

    /// Whether the two press the same keys in the same order with the same waits, however they are named. Key
    /// names are matched as Lore matches them: in any case, and a bind's name without its spaces. Lore's API
    /// tells duplicates apart the same way.
    pub fn plays_like(&self, other: &Macro) -> bool {
        let plain = |m: &Macro| -> Vec<Step> {
            let key = |k: &String| k.to_lowercase().replace(' ', "");
            m.steps
                .iter()
                .map(|step| match step {
                    Step::Tap(k) => Step::Tap(key(k)),
                    Step::Down(k) => Step::Down(key(k)),
                    Step::Up(k) => Step::Up(key(k)),
                    other => other.clone(),
                })
                .collect()
        };
        self.mode == other.mode && plain(self) == plain(other)
    }

    /// This macro without what only Discovery may say of one: its tick, its author's picture, where it is listed
    /// and how often it has been added.
    pub fn unlisted(&self) -> Macro {
        Macro { verified: false, avatar: String::new(), id: None, author_id: String::new(), downloads: 0, updated: 0, pinned: false, ..self.clone() }
    }

    /// The text of a `.lore` file holding this macro: the JSON `parse` reads, without what only a library or
    /// the directory may say (whether it is on, whether its author is verified, their picture, where it is listed).
    pub fn shared(&self) -> String {
        serde_json::to_string_pretty(&Macro { enabled: false, ..self.unlisted() }).expect("a macro is plain data")
    }

    /// This macro with each "@Action" step turned into the key the player's settings have on that action, which
    /// is the form the engine runs. Why not, if a key is missing or the result breaks a rule.
    pub fn resolved(&self, binds: &[Bind]) -> Result<Macro, String> {
        let mut real = self.clone();
        for step in &mut real.steps {
            let (Step::Down(k) | Step::Up(k) | Step::Tap(k)) = step else { continue };
            let Some(action) = k.strip_prefix('@') else { continue };
            let Some(bind) = crate::settings::find(binds, action) else {
                let why = if binds.is_empty() {
                    tr!("needs your {action} key; paste your Rivals settings so Lore knows it", action)
                } else {
                    tr!("needs your {action} key; your settings have no key bind by that name", action)
                };
                return Err(format!("{}: {why}", self.name));
            };
            let Some(input) = bind.input else {
                return Err(format!("{}: {}", self.name, tr!("your {action} key is {key}, which Lore cannot press", action, key = bind.key)));
            };
            *k = input.name().into();
        }
        real.check()?;
        Ok(real)
    }
}

impl Macro {
    /// This macro as the engine would run it, which also needs a key to start it.
    /// The same macro with each of its crouch and slide steps on the player's `action` key, "Crouch" or "Slide";
    /// None when it has none. Rivals slides on the crouch key only with Easy Slide on, so which one is right depends
    /// on the player.
    pub fn sliding_on(&self, action: &str) -> Option<Macro> {
        let slide = |k: &str| k.strip_prefix('@').is_some_and(|a| a.eq_ignore_ascii_case("crouch") || a.eq_ignore_ascii_case("slide"));
        let mut m = self.clone();
        let mut found = false;
        for step in &mut m.steps {
            if let Step::Tap(k) | Step::Down(k) | Step::Up(k) = step
                && slide(k)
            {
                *k = format!("@{action}");
                found = true;
            }
        }
        found.then_some(m)
    }

    /// The two keys of a snap tap macro.
    pub fn snap(&self) -> Option<(Input, Input)> {
        let [Step::Tap(one), Step::Tap(other)] = self.steps.as_slice() else { return None };
        let pair = (Input::named(one)?, Input::named(other)?);
        (self.mode == Mode::Snap && pair.0 != pair.1 && pair.0.presses() && pair.1.presses()).then_some(pair)
    }

    pub fn runnable(&self, binds: &[Bind]) -> Result<Macro, String> {
        // Snap tap and loop run whenever they are on: there is no key to start them.
        if self.trigger.is_empty() && self.mode.needs_trigger() {
            return Err(format!("{}: {}", self.name, tr!("pick the key that starts it")));
        }
        self.resolved(binds)
    }
}

/// Steps from a recording: each press and release in order, with the time between them as waits. A key let go
/// of before anything else happened is a tap. A key that is one of the player's binds becomes that bind, so
/// the macro presses each player's own key. `events` are keys going down (true) or up, timed from the start.
pub fn recorded(events: &[(Input, bool, std::time::Duration)], binds: &[Bind]) -> Vec<Step> {
    let name = |input: Input| {
        let mut on = binds.iter().filter(|b| b.input == Some(input));
        match (on.next(), on.next()) {
            (Some(bind), None) => format!("@{}", bind.action),
            _ => input.name().to_owned(),
        }
    };
    let (mut steps, mut down, mut last, mut skip) = (Vec::new(), Vec::new(), None, None);
    for (n, &(input, pressed, at)) in events.iter().enumerate() {
        // A release already made part of a tap, or one of a key that was down before the recording began.
        if skip == Some(n) || pressed == down.contains(&input) {
            continue;
        }
        if let Some(last) = last {
            let ms = at.saturating_sub(last).as_millis().min(60_000) as u64;
            if ms > 0 {
                steps.push(Step::Wait(ms));
            }
        }
        // Timed from the press, so a tap keeps the rhythm it was played in.
        last = Some(at);
        if pressed && events.get(n + 1).is_some_and(|next| next.0 == input && !next.1) {
            skip = Some(n + 1);
            steps.push(Step::Tap(name(input)));
        } else if pressed {
            down.push(input);
            steps.push(Step::Down(name(input)));
        } else {
            down.retain(|held| *held != input);
            steps.push(Step::Up(name(input)));
        }
    }
    // Whatever was still down when it stopped is let go, so the macro never leaves a key held.
    steps.extend(down.into_iter().map(|input| Step::Up(name(input))));
    steps.truncate(500);
    steps
}

/// Reads one macro or a list of them, and checks each.
pub fn parse(text: &str) -> Result<Vec<Macro>, String> {
    // Some editors start a file with a byte-order mark, which is not part of the JSON.
    let text = text.trim_start_matches('\u{feff}').trim();
    let bad = |why: serde_json::Error| tr!("That is not a macro: {why}", why);
    let macros: Vec<Macro> =
        if text.starts_with('[') { serde_json::from_str(text).map_err(bad)? } else { vec![serde_json::from_str(text).map_err(bad)?] };
    if macros.is_empty() || macros.len() > 100 {
        return Err(tr!("Paste 1 to 100 macros at a time").into());
    }
    macros.iter().try_for_each(Macro::check)?;
    Ok(macros)
}

/// The macros that ship with the app, until the directory is online.
pub fn bundled() -> Vec<Macro> {
    parse(include_str!("../assets/directory.json")).expect("the bundled directory is checked by a test")
}

/// Discovery's list: the macros that ship with Lore, then the players'. One that ships with Lore is published
/// too, so that it is counted: it shows once, as Lore's own, with the count the list has for it.
pub fn listed(mut online: Vec<Macro>) -> Vec<Macro> {
    let mut own = bundled();
    for m in &mut own {
        if let Some(i) = online.iter().position(|other| other.plays_like(m)) {
            let other = online.remove(i);
            (m.id, m.downloads, m.updated) = (other.id, other.downloads, other.updated);
        }
    }
    own.into_iter().chain(online).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_step_is_written_as_its_picture_alone_until_its_times_are_changed() {
        let read = |text: &str| serde_json::from_str::<Step>(text).unwrap();
        // The way older copies of Lore, and Discovery before it took times, read and write one.
        let plain = Step::Image(Sight::of("abc".into()));
        assert_eq!(serde_json::to_string(&plain).unwrap(), r#"{"image":"abc"}"#);
        assert_eq!(read(r#"{"image":"abc"}"#), plain);
        let timed = Step::Image(Sight { glide: 0, timeout: 5000, ..Sight::of("abc".into()) });
        let text = serde_json::to_string(&timed).unwrap();
        assert_eq!(text, r#"{"image":{"png":"abc","glide":0,"rest":120,"timeout":5000}}"#);
        assert_eq!(read(&text), timed);
        // A time left out is the one a picture comes with.
        assert_eq!(read(r#"{"image":{"png":"abc","timeout":5000}}"#), Step::Image(Sight { timeout: 5000, ..Sight::of("abc".into()) }));
        // Times past the most each can be are turned down.
        let slow = Macro { name: "Slow".into(), steps: vec![Step::Image(Sight { glide: 2001, ..Sight::of("abc".into()) })], ..Macro::default() };
        assert!(slow.check().is_err());
    }

    #[test]
    fn a_point_keeps_its_pixel_in_the_same_window_and_its_share_in_another() {
        let spot = Spot::at(480, 270, 1920, 1080);
        let step = Step::Point(spot.clone());
        let text = serde_json::to_string(&step).unwrap();
        assert_eq!(text, r#"{"point":{"x":480,"y":270,"w":1920,"h":1080,"click":true,"glide":100,"rest":120}}"#);
        assert_eq!(serde_json::from_str::<Step>(&text).unwrap(), step);
        // Written by hand with only where it is: it clicks, with the times a picture comes with.
        assert_eq!(serde_json::from_str::<Step>(r#"{"point":{"x":480,"y":270,"w":1920,"h":1080}}"#).unwrap(), step);
        assert_eq!((step.says(), Step::Point(Spot { click: false, ..spot.clone() }).says()), ("Click at 480, 270".into(), "Move to 480, 270".into()));
        // The window where it was taken, moved; then one half the size, and one of another shape.
        assert_eq!(spot.on([100, 50, 1920, 1080]), (580, 320));
        assert_eq!(spot.on([0, 0, 960, 540]), (240, 135));
        assert_eq!(spot.on([-1280, 0, 1280, 1024]), (-960, 256));
        let with = |spot: Spot| Macro { name: "Point".into(), steps: vec![Step::Point(spot)], ..Macro::default() }.check();
        assert!(with(spot.clone()).is_ok());
        // Not taken yet, outside its own window, a window no screen has, and slower than a pointer may be.
        for bad in [Spot::at(0, 0, 0, 0), Spot::at(1920, 0, 1920, 1080), Spot::at(-1, 5, 1920, 1080), Spot::at(5, 5, 20_000, 1080)] {
            assert!(with(bad.clone()).is_err(), "{bad:?}");
        }
        assert!(with(Spot { rest: 2001, ..spot }).is_err());
    }

    #[test]
    fn a_published_copy_of_a_bundled_macro_gives_it_its_count() {
        let copy = Macro { id: Some(7), downloads: 3, author: "pirxcy".into(), name: "Renamed".into(), ..bundled().remove(1) };
        let other = Macro { id: Some(8), name: "Other".into(), steps: vec![Step::Tap("F".into())], ..Default::default() };
        let list = listed(vec![other.clone(), copy]);
        assert_eq!(list.len(), bundled().len() + 1);
        assert_eq!((list[1].id, list[1].downloads, list[1].author.as_str()), (Some(7), 3, "Lore"));
        assert_eq!((list[0].id, list.last()), (None, Some(&other)));
    }

    #[test]
    fn the_bundled_directory_is_all_usable() {
        assert!(!bundled().is_empty());
        // The player picks the key that starts each one when it is added.
        assert!(bundled().iter().all(|m| m.trigger.is_empty()));
    }

    #[test]
    fn a_slide_macro_can_be_put_on_either_key() {
        let all = bundled();
        let named = |name: &str| all.iter().find(|m| m.name == name).unwrap();
        let slid = named("Infinite Slides").sliding_on("Slide").unwrap();
        assert!(slid.steps.iter().any(|s| *s == Step::Down("@Slide".into())) && !slid.steps.iter().any(|s| *s == Step::Down("@Crouch".into())));
        assert_eq!(slid.steps.iter().filter(|s| **s == Step::Tap("@Jump".into())).count(), 2);
        assert!(named("Hyperslide: double jump").sliding_on("Slide").is_none());
    }

    #[test]
    fn a_macro_with_no_key_is_kept_but_does_not_run() {
        let m = parse(r#"{"name": "Slides", "steps": [{"tap": "@Jump"}, {"wait": 20}]}"#).unwrap().remove(0);
        let jump = [Bind { action: "Jump".into(), key: "Space".into(), input: Input::named("Space") }];
        assert_eq!(m.runnable(&jump).unwrap_err(), "Slides: pick the key that starts it");
        // Its steps still read with the player's keys, for Discovery to show.
        assert_eq!(m.resolved(&jump).unwrap().steps[0], Step::Tap("Space".into()));
        assert!(Macro { trigger: "F7".into(), ..m }.runnable(&jump).is_ok());
    }

    #[test]
    fn key_names_are_unique_and_found_in_any_case() {
        for (i, key) in KEYS.iter().enumerate() {
            assert_eq!(Input::named(&key.0.to_lowercase()), Some(Input::Key(i)), "{}", key.0);
        }
        assert_eq!(Input::named("mouse4"), Some(Input::Mouse(3)));
        assert_eq!(Input::named("Hyper"), None);
    }

    #[test]
    fn a_pasted_macro_is_read_and_checked() {
        let one = r#"{"name": "Hop", "trigger": "Mouse5", "mode": "hold", "steps": [{"tap": "Space"}, {"wait": 30}]}"#;
        let read = parse(one).unwrap();
        assert_eq!((read[0].mode, read[0].steps.len(), read[0].enabled), (Mode::Hold, 2, false));
        assert_eq!(parse(&format!("[{one}, {one}]")).unwrap().len(), 2);

        let refused = |json: &str, why: &str| {
            let error = parse(json).unwrap_err();
            assert!(error.contains(why), "{error}");
        };
        // The mouse wheel: a step turns it up to 50 notches either way, and not none.
        let wheel = |n: i32| format!(r#"{{"name": "Wheel", "trigger": "F6", "steps": [{{"scroll": {n}}}]}}"#);
        assert_eq!(parse(&wheel(-3)).unwrap()[0].steps, [Step::Scroll(-3)]);
        assert_eq!((Step::Scroll(-3).says(), Step::Scroll(2).says()), ("Scroll up 3".into(), "Scroll down 2".into()));
        refused(&wheel(0), "notches");
        refused(&wheel(51), "notches");
        // Snap tap: two different keys, and no key to start it.
        let snap = |steps: &str| format!(r#"{{"name": "Snap", "mode": "snap", "steps": [{steps}]}}"#);
        let read = parse(&snap(r#"{"tap": "A"}, {"tap": "D"}"#)).unwrap().remove(0);
        assert_eq!(read.snap().map(|(a, d)| (a.name(), d.name())), Some(("A", "D")));
        assert!(read.runnable(&[]).is_ok());
        refused(&snap(r#"{"tap": "A"}, {"tap": "a"}"#), "two keys");
        refused(&snap(r#"{"tap": "A"}, {"wait": 5}"#), "two keys");
        refused(&snap(r#"{"tap": "A"}"#), "two keys");
        refused("sens 0.4", "not a macro");
        refused(r#"{"name": "x", "trigger": "E"}"#, "steps");
        refused(r#"{"name": "x", "trigger": "Hyper", "steps": [{"tap": "E"}]}"#, "not a key");
        refused(r#"{"name": "x", "trigger": "E", "steps": [{"tap": "Hyper"}]}"#, "not a key");
        // An arrow key, the numpad and the like start a macro; none of them is pressed by one.
        assert!(parse(r#"{"name": "x", "trigger": "numpad5", "steps": [{"tap": "E"}]}"#).is_ok());
        refused(r#"{"name": "x", "trigger": "E", "steps": [{"tap": "Pause"}]}"#, "cannot press it");
        assert!(Input::bindable().all(|input| Input::named(input.name()) == Some(input)), "every name is one key's");
        assert!(Input::recordable().chain(Input::every()).all(|input| input.presses()));
        refused(r#"{"name": "x", "trigger": "E", "mode": "hold", "steps": [{"tap": "F"}]}"#, "5 ms");
        // A repeating macro may press the key that starts it only where Lore can tell its presses from the player's.
        let own = r#"{"name": "x", "trigger": "E", "mode": "toggle", "steps": [{"tap": "E"}, {"wait": 50}]}"#;
        if cfg!(windows) {
            assert!(parse(own).is_ok())
        } else {
            refused(own, "own trigger")
        }
        refused(r#"{"name": "x", "trigger": "E", "steps": [{"wait": 600000}]}"#, "a minute");
        refused("[]", "1 to 100");
        // An input limit paces a repeating macro with no waits, up to a press every 5 ms.
        assert!(parse(r#"{"name": "x", "trigger": "E", "mode": "hold", "limit": 120, "steps": [{"down": "C"}, {"up": "C"}]}"#).is_ok());
        refused(r#"{"name": "x", "trigger": "E", "mode": "hold", "limit": 120, "steps": [{"wait": 0}]}"#, "5 ms");
        refused(r#"{"name": "x", "trigger": "E", "limit": 500, "steps": [{"tap": "C"}]}"#, "200 a second");
        assert!(parse(r#"{"name": "x", "trigger": "E", "switch": "F8", "steps": [{"tap": "C"}]}"#).is_ok());
        refused(r#"{"name": "x", "trigger": "E", "switch": "e", "steps": [{"tap": "C"}]}"#, "another key");
        refused(r#"{"name": "x", "trigger": "E", "switch": "Hyper", "steps": [{"tap": "C"}]}"#, "not a key");
    }

    /// Windows turns each code Lore presses a key with back into that key, and the extended ones are among
    /// those enigo sends as extended. Nothing is pressed. The punctuation is left out: it moves with the layout.
    #[cfg(windows)]
    #[test]
    fn the_codes_of_the_wider_keyboard_are_those_keys() {
        #[link(name = "user32")]
        unsafe extern "system" {
            fn MapVirtualKeyW(code: u32, kind: u32) -> u32;
        }
        let sent_as_extended = [0xA5, 0xA3, 0x26, 0x28, 0x25, 0x27, 0x2D, 0x2E, 0x24, 0x23, 0x21, 0x22, 0x90, 0x2C, 0x6F];
        for &(name, _, vk, code) in MORE.iter().filter(|key| key.3 != 0 && !(0xBA..=0xE2).contains(&key.2)) {
            // 3 asks for the key a scancode stands for, left and right told apart.
            assert_eq!(unsafe { MapVirtualKeyW(code.into(), 3) }, vk as u32, "{name}");
            assert_eq!(code >> 8 == 0xE0, sent_as_extended.contains(&vk), "{name}");
        }
    }

    #[test]
    fn a_bind_step_becomes_the_key_in_the_players_settings() {
        let slide = &parse(r#"{"name": "Slide", "trigger": "C", "mode": "hold", "steps": [{"tap": "@crouch"}, {"wait": 40}]}"#).unwrap()[0];
        let binds = |crouch: &str| crate::settings::read(&crate::settings::tests::code(crouch)).unwrap().1;
        assert_eq!(slide.resolved(&binds("LeftControl")).unwrap().steps[0], Step::Tap("LControl".into()));
        assert_eq!(slide.resolved(&binds("Q")).unwrap().steps[0], Step::Tap("Q".into()));
        // With crouch on C the macro presses the key that starts it, which only Windows lets it.
        assert_eq!(
            slide.resolved(&binds("C")).map_err(|why| why.contains("own trigger")).map(|m| m.steps[0].clone()),
            if cfg!(windows) { Ok(Step::Tap("C".into())) } else { Err(true) }
        );
        assert!(slide.resolved(&binds("Pause")).unwrap_err().contains("cannot press"));
        assert!(slide.resolved(&[]).unwrap_err().contains("paste your Rivals settings"));
        let dash = Macro { steps: vec![Step::Tap("@Dash".into())], mode: Mode::Press, ..slide.clone() };
        assert!(dash.resolved(&binds("Q")).unwrap_err().contains("no key bind"));

        // A fuller name in the settings is found by the word, unless two binds have it.
        let fuller = |json: &str| crate::settings::read(json).unwrap().1;
        let one = fuller(r#"[["Hotkey MouseKeyboard Crouch / Slide","Q"]]"#);
        assert_eq!(slide.resolved(&one).unwrap().steps[0], Step::Tap("Q".into()));
        let two = fuller(r#"[["Hotkey MouseKeyboard Crouch / Slide","Q"],["Hotkey MouseKeyboard Toggle Crouch","E"]]"#);
        assert!(slide.resolved(&two).unwrap_err().contains("no key bind"));
    }

    #[test]
    fn a_copy_plays_like_its_original_whatever_it_is_called() {
        let slides = bundled().into_iter().find(|m| m.name == "Infinite Slides").unwrap();
        let shouted = |s: &Step| match s {
            Step::Tap(k) => Step::Tap(k.to_uppercase()),
            Step::Down(k) => Step::Down(format!("@ {}", &k[1..])),
            other => other.clone(),
        };
        let copy = Macro {
            name: "Mine".into(),
            author: "me".into(),
            trigger: "F".into(),
            steps: slides.steps.iter().map(shouted).collect(),
            ..slides.clone()
        };
        assert!(copy.plays_like(&slides));
        assert!(!Macro { mode: Mode::Toggle, ..copy.clone() }.plays_like(&slides));
        assert!(!Macro { steps: copy.steps[1..].to_vec(), ..copy }.plays_like(&slides));
    }

    #[test]
    fn a_shared_macro_reads_back_without_its_switch_or_its_tick() {
        let mine = Macro {
            enabled: true,
            verified: true,
            avatar: "https://cdn.discordapp.com/embed/avatars/0.png".into(),
            id: Some(7),
            author_id: "111".into(),
            downloads: 12,
            updated: 1_797_000_000,
            ..bundled().remove(0)
        };
        let file = format!("\u{feff}{}", mine.shared());
        let gone = ["enabled", "verified", "avatar", "\"id\"", "author_id", "downloads", "updated"];
        assert!(gone.iter().all(|field| !file.contains(field)), "{file}");
        assert_eq!(parse(&file).unwrap(), vec![Macro { enabled: false, ..mine.unlisted() }]);
    }

    #[test]
    fn a_recording_becomes_steps() {
        let ms = std::time::Duration::from_millis;
        let key = |name| Input::named(name).unwrap();
        let jump = [Bind { action: "Jump".into(), key: "Space".into(), input: Some(key("Space")) }];
        let events = [
            (key("Space"), true, ms(0)),
            (key("Space"), false, ms(80)),
            (key("C"), true, ms(300)),
            (key("W"), true, ms(350)),
            (key("C"), false, ms(900)),
            // Let go of, but pressed before the recording began.
            (key("E"), false, ms(950)),
        ];
        let tap = |k: &str| Step::Tap(k.into());
        let (down, up) = (|k: &str| Step::Down(k.into()), |k: &str| Step::Up(k.into()));
        assert_eq!(
            recorded(&events, &jump),
            [tap("@Jump"), Step::Wait(300), down("C"), Step::Wait(50), down("W"), Step::Wait(550), up("C"), up("W")]
        );
    }
}
