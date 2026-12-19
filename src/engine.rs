//! Watches the keyboard and mouse, and plays a macro's steps when its trigger goes down.
//!
//! One thread looks every `TICK` at the keys that matter; nothing is swallowed, so the game still sees the
//! trigger. Each run of a macro is a short-lived thread of its own, so a long wait in one never delays another,
//! and any number run at once: one held while another is pressed. On Windows the keys are the player's own: the
//! keys Lore presses are left out, so a macro that taps C does not make C, the trigger of another, look let go. The window talks to this through `Engine`: it hands over the enabled macros, flips the master
//! switch, and asks for the next key pressed when a trigger is being rebound.

use crate::look;
use crate::macros::{Input, Macro, Mode, Step};
#[cfg(not(windows))]
use device_query::{DeviceQuery, DeviceState};
use enigo::{Axis, Button, Coordinate, Direction, Enigo, Keyboard, Mouse, Settings};
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::{Duration, Instant};

const TICK: Duration = Duration::from_millis(2);
const BUTTONS: [Button; 5] = [Button::Left, Button::Right, Button::Middle, Button::Back, Button::Forward];
/// How long a left or right click is held before it is taken as the key that starts a macro.
const HELD: Duration = Duration::from_millis(600);
/// Whether macros run only while Roblox is the window in front.
// shortcut: on Windows only; on macOS and Linux a macro runs whatever is in front, as it always did. Ask those
// systems which app is in front when someone plays there.
pub const ONLY_IN_ROBLOX: bool = cfg!(windows);

/// A key or button going down (true) or up, and when.
pub type Event = (Input, bool, Instant);

/// Where a recording of keys stands, as the window sees it.
pub enum Recording {
    Off,
    /// Going, with this many presses and releases so far.
    On(usize),
    /// Ended, by Escape or by the window; handed over once.
    Done(Vec<Event>),
}

enum Record {
    Off,
    On(Vec<Event>),
    Done(Vec<Event>),
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Capture {
    Idle,
    Waiting,
    Got(Input),
}

struct Shared {
    on: AtomicBool,
    quit: AtomicBool,
    blocked: AtomicBool,
    capture: Mutex<Capture>,
    record: Mutex<Record>,
    /// Macros switched on or off with their on/off key since the window last asked: where each is in the list
    /// it handed over, and whether it is on now.
    switched: Mutex<Vec<(usize, bool)>>,
    /// How many runs have been started, for the tests to count.
    #[cfg(test)]
    fired: std::sync::atomic::AtomicUsize,
}

pub struct Engine {
    macros: mpsc::Sender<Vec<Macro>>,
    shared: Arc<Shared>,
}

impl Engine {
    pub fn start() -> Engine {
        let (macros, incoming) = mpsc::channel();
        let shared = Arc::new(Shared {
            on: AtomicBool::new(false),
            quit: AtomicBool::new(false),
            blocked: AtomicBool::new(false),
            capture: Mutex::new(Capture::Idle),
            record: Mutex::new(Record::Off),
            switched: Mutex::default(),
            #[cfg(test)]
            fired: Default::default(),
        });
        let theirs = shared.clone();
        thread::spawn(move || watch(incoming, theirs));
        Engine { macros, shared }
    }

    /// The macros switched on or off with their on/off keys since this was last asked, by their place in the
    /// list last handed to `set_macros`.
    pub fn switched(&self) -> Vec<(usize, bool)> {
        std::mem::take(&mut *self.shared.switched.lock().unwrap())
    }

    /// Replaces the macros being watched: those on, and those off that have an on/off key, to watch that key.
    /// Anything running is stopped first.
    pub fn set_macros(&self, enabled: Vec<Macro>) {
        let _ = self.macros.send(enabled);
    }

    pub fn set_on(&self, on: bool) {
        self.shared.on.store(on, Relaxed);
    }

    /// True when the system will not let Lore read input: no Accessibility permission on a Mac, no X display on Linux.
    pub fn blocked(&self) -> bool {
        self.shared.blocked.load(Relaxed)
    }

    /// Asks for the next key pressed. No macro fires while it is awaited.
    pub fn capture(&self) {
        *self.shared.capture.lock().unwrap() = Capture::Waiting;
    }

    /// Where that request stands. Idle after Waiting means Escape was pressed.
    pub fn captured(&self) -> Capture {
        *self.shared.capture.lock().unwrap()
    }

    pub fn end_capture(&self) {
        *self.shared.capture.lock().unwrap() = Capture::Idle;
    }

    /// Starts writing down every key pressed and let go, anywhere, until Escape or `recording(true)`. No macro
    /// fires meanwhile.
    pub fn record(&self) {
        *self.shared.record.lock().unwrap() = Record::On(Vec::new());
    }

    /// Where the recording stands. With `stop`, one that is going ends now.
    pub fn recording(&self, stop: bool) -> Recording {
        let mut record = self.shared.record.lock().unwrap();
        match std::mem::replace(&mut *record, Record::Off) {
            Record::On(events) if !stop => {
                let count = events.len();
                *record = Record::On(events);
                Recording::On(count)
            }
            Record::On(events) | Record::Done(events) => Recording::Done(events),
            Record::Off => Recording::Off,
        }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.shared.quit.store(true, Relaxed);
        // Long enough for a run to notice and let go of whatever it holds down.
        thread::sleep(TICK * 10);
    }
}

/// Which keys and buttons are down.
///
/// On Windows a hook on the keyboard and mouse keeps a table of what the player holds, leaving out what Lore
/// sends; if the hook cannot be set, Windows is asked about one key at a time, Lore's own presses and all.
/// Reading every key, as device_query does, was measured at 0.14 ms, which every 2 ms is 7% of a processor core
/// taken from the game. Elsewhere device_query is all there is, so `refresh` reads everything once a tick.
// shortcut: the cost of that read on macOS and Linux is not measured; if it shows, read single keys there too.
// shortcut: on macOS and Linux the keys Lore presses count as the player's, so a macro whose keys include
// another's trigger can stop or restart it there; leave them out as Windows does if that is reported.
struct Reader {
    #[cfg(windows)]
    hooked: bool,
    #[cfg(not(windows))]
    device: DeviceState,
    #[cfg(not(windows))]
    down: (Vec<device_query::Keycode>, Vec<bool>),
}

#[cfg(windows)]
#[link(name = "user32")]
unsafe extern "system" {
    fn GetAsyncKeyState(key: i32) -> i16;
}

impl Reader {
    fn new() -> Option<Reader> {
        #[cfg(windows)]
        return Some(Reader { hooked: hook::start() });
        // On a Mac this is also what asks for the Accessibility permission, once.
        #[cfg(not(windows))]
        DeviceState::checked_new().map(|device| Reader { device, down: Default::default() })
    }

    fn refresh(&mut self) {
        #[cfg(not(windows))]
        {
            self.down = (self.device.get_keys(), self.device.get_mouse().button_pressed);
        }
    }

    fn is_down(&self, input: Input) -> bool {
        // The top bit is set while the key is down, which makes the number negative.
        #[cfg(windows)]
        return if self.hooked { hook::DOWN[input.vk() as usize & 0xFF].load(Relaxed) } else { (unsafe { GetAsyncKeyState(input.vk()) }) < 0 };
        #[cfg(not(windows))]
        input.is_down(&self.down.0, &self.down.1)
    }

    /// Down by the hook's account or by Windows' own. While a window that reads raw input (Lore's own, as winit
    /// asks for it, or Roblox) is in front, Windows passes keys by the hook, and Ctrl pressed in Lore's key picker
    /// was never taken; Windows still marks the key down. Lore's own presses show here too, so this is only for
    /// keys no running macro presses.
    fn is_held(&self, input: Input) -> bool {
        #[cfg(windows)]
        return self.is_down(input) || (unsafe { GetAsyncKeyState(input.vk()) }) < 0;
        #[cfg(not(windows))]
        self.is_down(input)
    }
}

/// The player's keys and buttons, as Windows tells low-level hooks about them: each event comes with whether it
/// was sent by a program, and by which, so Lore's own (marked by enigo) can be told from the player's. Presses
/// sent by other programs, such as a mouse's own software, count as the player's.
#[cfg(windows)]
mod hook {
    use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
    use std::sync::{OnceLock, mpsc};

    /// What is held, by Windows key code.
    // shortcut: a release Windows never shows the hook (the lock screen taking the keyboard) leaves its key down
    // here until it is pressed again; clear the table when the session is unlocked if that is reported.
    pub static DOWN: [AtomicBool; 256] = [const { AtomicBool::new(false) }; 256];
    /// What enigo writes on every event it sends.
    const OURS: usize = enigo::EVENT_MARKER as usize;

    #[repr(C)]
    struct Key {
        vk: u32,
        scan: u32,
        flags: u32,
        time: u32,
        extra: usize,
    }

    #[repr(C)]
    struct Pointer {
        x: i32,
        y: i32,
        data: u32,
        flags: u32,
        time: u32,
        extra: usize,
    }

    type Proc = unsafe extern "system" fn(i32, usize, isize) -> isize;

    #[link(name = "user32")]
    unsafe extern "system" {
        fn SetWindowsHookExW(kind: i32, hook: Proc, module: isize, thread: u32) -> isize;
        fn CallNextHookEx(hook: isize, code: i32, w: usize, l: isize) -> isize;
        // The message is never read: room for one (48 bytes on 64-bit Windows) is all it needs.
        fn GetMessageW(message: *mut [usize; 8], window: isize, first: u32, last: u32) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    unsafe extern "system" fn key(code: i32, w: usize, l: isize) -> isize {
        // Only an event to act on (code 0 or more) is sure to come with one.
        let event = (code >= 0).then(|| unsafe { &*(l as *const Key) });
        if let Some(event) = event.filter(|e| e.extra != OURS) {
            // Bit 7 of the flags is set when the key is going up.
            DOWN[event.vk as usize & 0xFF].store(event.flags & 0x80 == 0, Relaxed);
        }
        unsafe { CallNextHookEx(0, code, w, l) }
    }

    unsafe extern "system" fn pointer(code: i32, w: usize, l: isize) -> isize {
        let Some(event) = (code >= 0).then(|| unsafe { &*(l as *const Pointer) }) else { return unsafe { CallNextHookEx(0, code, w, l) } };
        // The button messages, as (down, up, key code); the side buttons share one pair and say which in `data`.
        let side = if event.data >> 16 == 2 { 0x06 } else { 0x05 };
        let button =
            [(0x201, 0x202, 0x01), (0x204, 0x205, 0x02), (0x207, 0x208, 0x04), (0x20B, 0x20C, side)].into_iter().find(|b| w == b.0 || w == b.1);
        if let Some((down, _, vk)) = button
            && event.extra != OURS
        {
            DOWN[vk].store(w == down, Relaxed);
        }
        unsafe { CallNextHookEx(0, code, w, l) }
    }

    /// Sets the hooks, once, on a thread of their own that does nothing else: Windows calls them from that
    /// thread's message loop and drops a hook that keeps it waiting. Whether they are in place.
    pub fn start() -> bool {
        static HOOKED: OnceLock<bool> = OnceLock::new();
        *HOOKED.get_or_init(|| {
            let (tell, told) = mpsc::channel();
            std::thread::spawn(move || {
                let module = unsafe { GetModuleHandleW(std::ptr::null()) };
                // 13 is the keyboard's low-level hook, 14 the mouse's.
                let set = unsafe { SetWindowsHookExW(13, key, module, 0) != 0 && SetWindowsHookExW(14, pointer, module, 0) != 0 };
                let _ = tell.send(set);
                let mut message = [0usize; 8];
                while set && unsafe { GetMessageW(&mut message, 0, 0, 0) } > 0 {}
            });
            told.recv().unwrap_or(false)
        })
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        /// The tests here share the table of what is held, so they take turns.
        static TURN: std::sync::Mutex<()> = std::sync::Mutex::new(());

        /// An arrow key, which Lore only reads, is taken as the key that starts a macro, and so is a left click
        /// once it has been held. Handed to the hooks as Windows would; nothing is pressed.
        #[test]
        fn any_key_and_a_held_click_can_start_a_macro() {
            use crate::engine::{Capture, Engine, HELD};
            use crate::macros::Input;
            let _turn = TURN.lock();
            let nap = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
            let arrow = |up: bool| unsafe {
                key(0, 0x100, &Key { vk: 0x26, scan: 0, flags: if up { 0x80 } else { 0 }, time: 0, extra: 0 } as *const Key as isize)
            };
            let click = |w| unsafe { pointer(0, w, &Pointer { x: 0, y: 0, data: 0, flags: 0, time: 0, extra: 0 } as *const Pointer as isize) };
            let engine = Engine::start();
            let (up, left) = (Input::named("Up").unwrap(), Input::named("Mouse1").unwrap());
            // The hooks are real, so a key pressed by someone at the keyboard meanwhile is taken like any other:
            // each pick is asked for again until nothing else got in first.
            let picked = (0..40).any(|_| {
                engine.capture();
                nap(60);
                arrow(false);
                nap(60);
                arrow(true);
                engine.captured() == Capture::Got(up)
            });
            assert!(picked, "the arrow key was never taken");
            let picked = (0..40).any(|_| {
                engine.capture();
                nap(60);
                click(0x201);
                nap(100);
                let early = engine.captured();
                assert_ne!(early, Capture::Got(left), "a click that is not held is a click on the window");
                nap(HELD.as_millis() as u64);
                click(0x202);
                early == Capture::Waiting && engine.captured() == Capture::Got(left)
            });
            assert!(picked, "the held click was never taken");
        }

        /// A macro's on/off key switches it off and on again, and the window is told each time. Handed to the
        /// hooks as Windows would; the macro only waits, so nothing is pressed.
        #[test]
        fn the_on_off_key_switches_a_macro() {
            use crate::engine::Engine;
            use crate::macros::{Macro, Step};
            let _turn = TURN.lock();
            let nap = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
            // F8 for the on/off key, the first side button to start it.
            let f8 = |up: bool| unsafe {
                key(0, 0x100, &Key { vk: 0x77, scan: 0, flags: if up { 0x80 } else { 0 }, time: 0, extra: 0 } as *const Key as isize)
            };
            let side = |w| unsafe { pointer(0, w, &Pointer { x: 0, y: 0, data: 1 << 16, flags: 0, time: 0, extra: 0 } as *const Pointer as isize) };
            let press = |tell: &dyn Fn(bool) -> isize| {
                tell(false);
                nap(40);
                tell(true);
                nap(40);
            };
            let engine = Engine::start();
            let m = Macro {
                name: "m".into(),
                trigger: "Mouse4".into(),
                switch: "F8".into(),
                enabled: true,
                steps: vec![Step::Wait(5)],
                ..Macro::default()
            };
            engine.set_macros(vec![m]);
            engine.set_on(true);
            nap(60);
            let fired = || engine.shared.fired.load(Relaxed);
            press(&|up| side(if up { 0x20C } else { 0x20B }));
            let first = fired();
            press(&f8);
            press(&|up| side(if up { 0x20C } else { 0x20B }));
            let while_off = fired();
            press(&f8);
            press(&|up| side(if up { 0x20C } else { 0x20B }));
            // Someone at the keyboard could press F8 meanwhile; the two switches asked for come first.
            let switched = engine.switched();
            assert_eq!(&switched[..2.min(switched.len())], &[(0, false), (0, true)]);
            assert_eq!((first >= 1, while_off, fired() > while_off), (true, first, true));
        }

        /// Left and right Ctrl are taken as the key that starts a macro, and a macro on each fires: one held, one
        /// pressed. Handed to the hooks as Windows tells them (each Ctrl has its own code, and the right one is an
        /// extended key); the macros only wait, so nothing is pressed.
        #[test]
        fn either_ctrl_picks_and_fires_a_macro() {
            use crate::engine::{Capture, Engine};
            use crate::macros::{Input, Macro, Mode, Step};
            let _turn = TURN.lock();
            let nap = |ms| std::thread::sleep(std::time::Duration::from_millis(ms));
            // Bit 0 of the flags marks an extended key, as the right Ctrl is.
            let ctrl = |vk: u32, up: bool| unsafe {
                let flags = if up { 0x80 } else { 0 } | if vk == 0xA3 { 1 } else { 0 };
                key(0, if up { 0x101 } else { 0x100 }, &Key { vk, scan: 0x1D, flags, time: 0, extra: 0 } as *const Key as isize)
            };
            let engine = Engine::start();
            for (vk, name) in [(0xA2, "LControl"), (0xA3, "RControl")] {
                let picked = (0..40).any(|_| {
                    engine.capture();
                    nap(60);
                    ctrl(vk, false);
                    nap(60);
                    ctrl(vk, true);
                    engine.captured() == Capture::Got(Input::named(name).unwrap())
                });
                assert!(picked, "{name} was never taken");
            }
            engine.end_capture();
            let make = |name: &str, trigger: &str, mode| Macro {
                name: name.into(),
                trigger: trigger.into(),
                mode,
                steps: vec![Step::Wait(30)],
                ..Macro::default()
            };
            engine.set_macros(vec![make("held", "LControl", Mode::Hold), make("pressed", "RControl", Mode::Press)]);
            engine.set_on(true);
            nap(60);
            let fired = || engine.shared.fired.load(Relaxed);
            // Held, the held one starts once and goes round until let go; held again, it starts again.
            let before = fired();
            for _ in 0..2 {
                ctrl(0xA2, false);
                nap(200);
                ctrl(0xA2, true);
                nap(80);
            }
            assert_eq!(fired() - before, 2, "the macro on left Ctrl starts each time it is held");
            let before = fired();
            for _ in 0..3 {
                ctrl(0xA3, false);
                nap(60);
                ctrl(0xA3, true);
                nap(60);
            }
            assert_eq!(fired() - before, 3, "the macro on right Ctrl runs once a press");
        }

        /// Hands the hooks made-up events, as Windows would; nothing is pressed.
        #[test]
        fn the_players_presses_count_and_lores_own_do_not() {
            let _turn = TURN.lock();
            let tell = |vk, up: bool, extra| unsafe {
                key(0, 0x100, &Key { vk, scan: 0, flags: if up { 0x80 } else { 0 }, time: 0, extra } as *const Key as isize)
            };
            tell(0x43, false, 0);
            assert!(DOWN[0x43].load(Relaxed), "the player's C is down");
            tell(0x43, true, OURS);
            assert!(DOWN[0x43].load(Relaxed), "Lore letting go of C does not let go of the player's");
            tell(0x43, true, 0);
            assert!(!DOWN[0x43].load(Relaxed));
            let click = |w, data| unsafe { pointer(0, w, &Pointer { x: 0, y: 0, data, flags: 0, time: 0, extra: 0 } as *const Pointer as isize) };
            click(0x20B, 2 << 16);
            assert!(DOWN[0x06].load(Relaxed), "the second side button is its own");
            click(0x20C, 2 << 16);
            assert!(!DOWN[0x06].load(Relaxed));
        }

        /// A held macro and pressed ones on the same side button, pressed three times through the hook as Windows
        /// would tell it. The macros only wait, so nothing is pressed.
        #[test]
        fn every_press_of_a_shared_key_starts_its_macros_again() {
            use crate::engine::Engine;
            use crate::macros::{Macro, Mode, Step};
            let _turn = TURN.lock();
            let engine = Engine::start();
            let make =
                |name: &str, mode| Macro { name: name.into(), trigger: "Mouse4".into(), mode, steps: vec![Step::Wait(30)], ..Macro::default() };
            // A long one, still running at the next two presses, which start nothing more of it.
            let long = Macro { steps: vec![Step::Wait(600)], ..make("long", Mode::Press) };
            engine.set_macros(vec![make("press", Mode::Press), make("hold", Mode::Hold), long]);
            engine.set_on(true);
            std::thread::sleep(std::time::Duration::from_millis(100));
            let click = |w| unsafe { pointer(0, w, &Pointer { x: 0, y: 0, data: 1 << 16, flags: 0, time: 0, extra: 0 } as *const Pointer as isize) };
            for _ in 0..3 {
                click(0x20B);
                std::thread::sleep(std::time::Duration::from_millis(80));
                click(0x20C);
                std::thread::sleep(std::time::Duration::from_millis(80));
            }
            assert_eq!(engine.shared.fired.load(Relaxed), 3 + 3 + 1, "each press starts both short macros, and the long one once");
        }
    }
}

/// Which program's window is in front, on Windows.
#[cfg(windows)]
mod front {
    #[link(name = "user32")]
    unsafe extern "system" {
        fn GetForegroundWindow() -> isize;
        fn GetWindowThreadProcessId(window: isize, process: *mut u32) -> u32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn OpenProcess(access: u32, inherit: i32, id: u32) -> isize;
        fn QueryFullProcessImageNameW(process: isize, flags: u32, name: *mut u16, size: *mut u32) -> i32;
        fn CloseHandle(handle: isize) -> i32;
    }

    /// The window in front, and whether it was Roblox's when it came there.
    #[derive(Default)]
    pub struct Front(isize, bool);

    impl Front {
        /// Whether Roblox is in front. The program is looked up only when another window comes to the front,
        /// as this is asked every tick.
        pub fn roblox(&mut self) -> bool {
            let window = unsafe { GetForegroundWindow() };
            if window != self.0 {
                let mut id = 0;
                unsafe { GetWindowThreadProcessId(window, &mut id) };
                *self = Front(window, is_roblox(&program(id)));
            }
            self.1
        }
    }

    /// The path of the program running as process `id`; empty if Windows will not say.
    pub fn program(id: u32) -> String {
        // 0x1000 asks for no more than the right to read the path.
        let process = unsafe { OpenProcess(0x1000, 0, id) };
        if process == 0 {
            return String::new();
        }
        let (mut name, mut size) = ([0u16; 1024], 1024);
        let read = unsafe { QueryFullProcessImageNameW(process, 0, name.as_mut_ptr(), &mut size) };
        unsafe { CloseHandle(process) };
        if read == 0 { String::new() } else { String::from_utf16_lossy(&name[..size as usize]) }
    }

    /// Roblox from its own installer or a launcher such as Bloxstrap, or the one from the Microsoft Store.
    pub fn is_roblox(program: &str) -> bool {
        let program = program.to_lowercase();
        let file = program.rsplit(['\\', '/']).next().unwrap_or_default();
        file == "robloxplayerbeta.exe" || (file == "windows10universal.exe" && program.contains("roblox"))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn roblox_is_told_from_other_programs() {
            assert!(is_roblox(r"C:\Users\me\AppData\Local\Roblox\Versions\version-1a2b\RobloxPlayerBeta.exe"));
            assert!(is_roblox(r"C:\Program Files\WindowsApps\ROBLOXCORPORATION.ROBLOX_2.6\Windows10Universal.exe"));
            assert!(!is_roblox(r"C:\Program Files\WindowsApps\Some.Other_1.0\Windows10Universal.exe"));
            assert!(!is_roblox(r"C:\Users\me\Roblox\notepad.exe") && !is_roblox(r"C:\RobloxStudioBeta.exe") && !is_roblox(""));
            // Windows gives a running program's path: this one's own.
            let own = std::env::current_exe().unwrap();
            assert!(program(std::process::id()).eq_ignore_ascii_case(&own.to_string_lossy()), "{}", program(std::process::id()));
            assert_eq!(program(0), "");
        }

        /// Says whether Roblox is in front right now, to compare with what is on the screen.
        #[test]
        #[ignore = "its answer depends on which window is in front"]
        fn the_window_in_front_is_looked_up() {
            let mut id = 0;
            unsafe { GetWindowThreadProcessId(GetForegroundWindow(), &mut id) };
            let file = program(id).rsplit('\\').next().unwrap_or_default().to_owned();
            println!("in front: {file}; Roblox: {}", Front::default().roblox());
            assert_eq!(Front::default().roblox(), is_roblox(&program(id)));
        }
    }
}

enum Act {
    Send(Input, Direction),
    Wait(Duration),
    Move(i32, i32),
    Scroll(i32),
    /// Wait for this picture to be on the screen, then click it.
    Find(look::Picture),
}

/// How long between two looks at the screen for a picture, and how long the pointer rests on one before and
/// during its click, for the game to take it in.
const LOOK: Duration = Duration::from_millis(100);
const SETTLE: Duration = Duration::from_millis(30);

/// One watched macro.
struct Slot {
    trigger: Input,
    mode: Mode,
    acts: Arc<[Act]>,
    /// The least time between two of its presses, from its input limit.
    gap: Option<Duration>,
    /// Its on/off key, whether that was down a tick ago, and whether the macro is on.
    switch: Option<Input>,
    switch_was_down: bool,
    on: bool,
    was_down: bool,
    stop: Arc<AtomicBool>,
    busy: Arc<AtomicBool>,
}

impl Slot {
    fn new(m: &Macro) -> Option<Slot> {
        let key = |name: &String, direction| Input::named(name).map(|input| Act::Send(input, direction));
        let acts = m.steps.iter().map(|step| match step {
            Step::Down(k) => key(k, Direction::Press),
            Step::Up(k) => key(k, Direction::Release),
            Step::Tap(k) => key(k, Direction::Click),
            Step::Wait(ms) => Some(Act::Wait(Duration::from_millis(*ms))),
            Step::Move(x, y) => Some(Act::Move(*x, *y)),
            Step::Scroll(n) => Some(Act::Scroll(*n)),
            Step::Image(png) => look::Picture::read(png).ok().map(Act::Find),
        });
        let switch = if m.switch.is_empty() { None } else { Some(Input::named(&m.switch)?) };
        Some(Slot {
            trigger: Input::named(&m.trigger)?,
            mode: m.mode,
            acts: acts.collect::<Option<_>>()?,
            gap: (m.limit > 0).then(|| Duration::from_secs(1) / m.limit as u32),
            switch,
            switch_was_down: false,
            // Only one with an on/off key is handed over switched off.
            on: m.enabled || switch.is_none(),
            was_down: false,
            stop: Arc::default(),
            busy: Arc::default(),
        })
    }

    fn start(&mut self, _shared: &Shared) {
        #[cfg(test)]
        _shared.fired.fetch_add(1, Relaxed);
        self.stop = Arc::default();
        self.busy.store(true, Relaxed);
        let (acts, repeat, stop, busy, gap) = (self.acts.clone(), self.mode != Mode::Press, self.stop.clone(), self.busy.clone(), self.gap);
        thread::spawn(move || {
            run(&acts, repeat, gap, &stop);
            busy.store(false, Relaxed);
        });
    }
}

fn watch(incoming: mpsc::Receiver<Vec<Macro>>, shared: Arc<Shared>) {
    let Some(mut reader) = Reader::new() else {
        shared.blocked.store(true, Relaxed);
        return;
    };
    let escape = Input::named("Escape").expect("Escape is in the key list");
    let mut slots: Vec<Slot> = Vec::new();
    // Every key and button some macro presses. Only the hook can tell those from the player's, as it sees Lore's
    // mark; any other key is also asked of Windows, as the hook is passed by while a window that reads raw input,
    // such as Roblox, is in front.
    let mut pressed: Vec<Input> = Vec::new();
    // While a key is awaited, or keys are recorded: which of the bindable ones were down a tick ago.
    let mut seen: Option<Vec<bool>> = None;
    // While a key is awaited: the left or right click being held, and since when.
    let mut clicking: Option<(Input, Instant)> = None;
    #[cfg(windows)]
    let mut front = front::Front::default();
    while !shared.quit.load(Relaxed) {
        thread::sleep(TICK);
        if let Some(macros) = incoming.try_iter().last() {
            slots.iter().for_each(|s| s.stop.store(true, Relaxed));
            slots = macros.iter().filter_map(Slot::new).collect();
            let presses = |act: &Act| match act {
                Act::Send(input, _) => Some(*input),
                Act::Find(_) => Some(Input::Mouse(0)),
                _ => None,
            };
            pressed = slots.iter().flat_map(|s| s.acts.iter()).filter_map(presses).collect();
        }
        let capturing = *shared.capture.lock().unwrap() == Capture::Waiting;
        let recording = matches!(*shared.record.lock().unwrap(), Record::On(_));
        // The tests press nothing, and have no Roblox to be in front of.
        #[cfg(windows)]
        let playing = cfg!(test) || front.roblox();
        #[cfg(not(windows))]
        let playing = true;
        if capturing || recording || !playing || !shared.on.load(Relaxed) {
            slots.iter().for_each(|s| s.stop.store(true, Relaxed));
        }
        if recording && !capturing {
            reader.refresh();
            // The mouse buttons that click around the window are left out, along with Escape, which ends it.
            let now: Vec<bool> = Input::recordable().map(|input| reader.is_held(input)).collect();
            // A key already down when the recording starts is not part of it.
            let before = seen.take().unwrap_or_else(|| now.clone());
            let mut record = shared.record.lock().unwrap();
            if let Record::On(events) = &mut *record {
                let at = Instant::now();
                let changed = Input::recordable().zip(now.iter().zip(&before)).filter(|(_, (now, before))| now != before);
                events.extend(changed.map(|(input, (down, _))| (input, *down, at)));
                if reader.is_held(escape) || events.len() >= 2000 {
                    let events = std::mem::take(events);
                    *record = Record::Done(events);
                }
            }
            seen = Some(now);
            continue;
        }
        if capturing {
            reader.refresh();
            let now: Vec<bool> = Input::bindable().map(|input| reader.is_held(input)).collect();
            let fresh = seen.as_ref().and_then(|before| (0..now.len()).find(|&i| now[i] && !before[i]));
            // Left and right click are needed to click around the window, so one counts only once it has been
            // held down a while.
            let click = [Input::Mouse(0), Input::Mouse(1)].into_iter().find(|&button| reader.is_held(button));
            if clicking.map(|(button, _)| button) != click {
                clicking = click.map(|button| (button, Instant::now()));
            }
            let held = clicking.filter(|(_, since)| since.elapsed() >= HELD).map(|(button, _)| button);
            if let Some(input) = fresh.and_then(|i| Input::bindable().nth(i)).or(held) {
                *shared.capture.lock().unwrap() = Capture::Got(input);
            } else if reader.is_held(escape) {
                *shared.capture.lock().unwrap() = Capture::Idle;
            }
            seen = Some(now);
            continue;
        }
        (seen, clicking) = (None, None);
        if slots.is_empty() || !playing || !shared.on.load(Relaxed) {
            continue;
        }
        reader.refresh();
        let is_down = |input: Input| if pressed.contains(&input) { reader.is_down(input) } else { reader.is_held(input) };
        for (n, slot) in slots.iter_mut().enumerate() {
            if let Some(switch) = slot.switch {
                let down = is_down(switch);
                if down && !std::mem::replace(&mut slot.switch_was_down, down) {
                    slot.on = !slot.on;
                    slot.stop.store(true, Relaxed);
                    shared.switched.lock().unwrap().push((n, slot.on));
                } else {
                    slot.switch_was_down = down;
                }
            }
            if !slot.on {
                slot.was_down = is_down(slot.trigger);
                continue;
            }
            let down = is_down(slot.trigger);
            // Not folded into one `&&`: that would skip noting the key's release, and it would never be pressed again.
            let was_down = std::mem::replace(&mut slot.was_down, down);
            let pressed = down && !was_down;
            let busy = slot.busy.load(Relaxed);
            match slot.mode {
                Mode::Press if pressed && !busy => slot.start(&shared),
                Mode::Hold if down && !busy => slot.start(&shared),
                Mode::Hold if !down => slot.stop.store(true, Relaxed),
                Mode::Toggle if pressed && busy => slot.stop.store(true, Relaxed),
                Mode::Toggle if pressed => slot.start(&shared),
                _ => {}
            }
        }
    }
    slots.iter().for_each(|s| s.stop.store(true, Relaxed));
}

fn send(enigo: &mut Enigo, input: Input, direction: Direction) {
    let _ = match input {
        Input::Key(_) => enigo.raw(input.code(), direction),
        Input::Mouse(i) => enigo.button(BUTTONS[i], direction),
    };
}

/// Waits until `until`, in short naps, so that `stop` is noticed at once. False if it was.
fn rest(until: Instant, stop: &AtomicBool) -> bool {
    while let Some(left) = until.checked_duration_since(Instant::now()).filter(|left| !left.is_zero() && !stop.load(Relaxed)) {
        thread::sleep(left.min(TICK));
    }
    !stop.load(Relaxed)
}

/// Plays the steps until they end or `stop` is set, then lets go of anything still held down. With a `gap`, two
/// presses (or mouse moves) are at least that far apart, the steps' own waits counting towards it.
fn run(acts: &[Act], repeat: bool, gap: Option<Duration>, stop: &AtomicBool) {
    // Made here, on the run's own thread: on some systems the connection cannot move between threads.
    // A mouse move is sent as the mouse itself would send one, by how far. Left as it is, enigo on Windows turns
    // it into a jump to a place on screen, which a game that holds the pointer still takes once and then ignores.
    let settings = Settings { windows_subject_to_mouse_speed_and_acceleration_level: true, ..Settings::default() };
    let Ok(mut enigo) = Enigo::new(&settings) else { return };
    let mut held: Vec<Input> = Vec::new();
    let mut last: Option<Instant> = None;
    'run: loop {
        for act in acts {
            if stop.load(Relaxed) {
                break 'run;
            }
            if let (Some(gap), Some(at), false) = (gap, last, matches!(act, Act::Wait(_)))
                && !rest(at + gap, stop)
            {
                break 'run;
            }
            if !matches!(act, Act::Wait(_)) {
                last = Some(Instant::now());
            }
            match act {
                &Act::Send(input, direction) => {
                    send(&mut enigo, input, direction);
                    match direction {
                        Direction::Press => held.push(input),
                        Direction::Release => held.retain(|h| *h != input),
                        Direction::Click => {}
                    }
                }
                &Act::Wait(time) => {
                    rest(Instant::now() + time, stop);
                }
                &Act::Move(x, y) => {
                    let _ = enigo.move_mouse(x, y, Coordinate::Rel);
                }
                &Act::Scroll(notches) => {
                    // A notch at a time, as a wheel turns: a game may count each turn once, however far it says it went.
                    for _ in 0..notches.abs() {
                        let _ = enigo.scroll(notches.signum(), Axis::Vertical);
                    }
                }
                Act::Find(picture) => {
                    // It looks again every so often, until the picture is there or the macro is stopped.
                    let (x, y) = loop {
                        if let Some(at) = look::screen().and_then(|screen| picture.find(&screen)) {
                            break at;
                        }
                        if !rest(Instant::now() + LOOK, stop) {
                            break 'run;
                        }
                    };
                    let _ = enigo.move_mouse(x as i32, y as i32, Coordinate::Abs);
                    // Roblox goes on taking a pointer that jumped to be where it was until it moves.
                    let _ = enigo.move_mouse(1, 0, Coordinate::Rel);
                    thread::sleep(SETTLE);
                    send(&mut enigo, Input::Mouse(0), Direction::Press);
                    thread::sleep(SETTLE);
                    send(&mut enigo, Input::Mouse(0), Direction::Release);
                }
            }
        }
        if !repeat {
            break;
        }
    }
    for input in held {
        send(&mut enigo, input, Direction::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The whole loop against the real system: `cargo test -- --ignored`.
    #[test]
    #[ignore = "presses real keys: right Shift, and left Ctrl for a moment"]
    fn a_macro_fires_when_its_trigger_goes_down_and_lets_go_after() {
        let (trigger, held) = (Input::named("RShift").unwrap(), Input::named("LControl").unwrap());
        let steps = vec![Step::Down("LControl".into()), Step::Wait(300), Step::Up("LControl".into())];
        let engine = Engine::start();
        engine.set_macros(vec![Macro { name: "test".into(), trigger: "RShift".into(), mode: Mode::Press, steps, enabled: true, ..Macro::default() }]);
        engine.set_on(true);
        thread::sleep(Duration::from_millis(100));

        let mut reader = Reader::new().expect("no access to the keyboard");
        let mut is_down = |input| {
            reader.refresh();
            reader.is_down(input)
        };
        // Sent as another program would, since Lore leaves out its own presses.
        let mut enigo = Enigo::new(&Settings { windows_dw_extra_info: Some(0), ..Settings::default() }).unwrap();
        send(&mut enigo, trigger, Direction::Press);
        thread::sleep(Duration::from_millis(100));
        let fired = is_down(held);
        send(&mut enigo, trigger, Direction::Release);
        thread::sleep(Duration::from_millis(500));
        assert!(fired, "the macro did not press its key");
        assert!(!is_down(held), "the macro left its key down");
    }
}
