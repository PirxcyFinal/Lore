//! Closing to the system tray, on Windows: the window goes out of sight, an icon in the tray brings it back, and
//! macros go on running, as the engine has threads of its own.
//!
//! The window is minimised and cloaked rather than hidden, and its button is taken off the taskbar: it is not
//! drawn, but to eframe it is a window like any other. One that is truly hidden never gets the redraw eframe is
//! waiting for, and eframe then polls for it without rest, which keeps a processor core busy. The icon is looked
//! after on a thread of its own, so it answers whatever the window is doing.
//! shortcut: Windows only, other systems close as before; give them a tray when someone asks for it there.

#[cfg(not(windows))]
mod system {
    pub const AVAILABLE: bool = false;
    pub fn start<W>(_window: &W, _wake: impl Fn() + Send + Sync + 'static) {}
    pub fn hide() -> bool {
        false
    }
    pub fn show() {}
    pub fn quitting() -> bool {
        false
    }
    pub fn hidden() -> bool {
        false
    }
    pub fn leave() {}
}

#[cfg(windows)]
mod system {
    use crate::lang::tr;
    use raw_window_handle::{HasWindowHandle, RawWindowHandle};
    use std::ffi::c_void;
    use std::ptr::{null, null_mut};
    use std::sync::OnceLock;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};

    pub const AVAILABLE: bool = true;

    /// Lore's window, and the unseen one the tray icon reports to.
    static MAIN: AtomicIsize = AtomicIsize::new(0);
    static OWN: AtomicIsize = AtomicIsize::new(0);
    static HIDDEN: AtomicBool = AtomicBool::new(false);
    static QUITTING: AtomicBool = AtomicBool::new(false);
    static WAKE: OnceLock<Box<dyn Fn() + Send + Sync>> = OnceLock::new();

    // Messages to the unseen window: from the icon, and from Lore's other threads.
    const FROM_ICON: u32 = 0x8001;
    const HIDE: u32 = 0x8002;
    const SHOW: u32 = 0x8003;
    const QUIT: u32 = 0x8004;

    type Proc = unsafe extern "system" fn(isize, u32, usize, isize) -> isize;

    /// WNDCLASSW.
    #[repr(C)]
    struct Class {
        style: u32,
        procedure: Proc,
        class_extra: i32,
        window_extra: i32,
        instance: isize,
        icon: isize,
        cursor: isize,
        background: isize,
        menu: *const u16,
        name: *const u16,
    }

    /// NOTIFYICONDATAW.
    #[repr(C)]
    struct Icon {
        size: u32,
        window: isize,
        id: u32,
        flags: u32,
        message: u32,
        icon: isize,
        tip: [u16; 128],
        state: u32,
        state_mask: u32,
        info: [u16; 256],
        version: u32,
        info_title: [u16; 64],
        info_flags: u32,
        guid: [u32; 4],
        balloon_icon: isize,
    }
    // The size Windows expects on 64-bit; a slip in the fields above would not compile.
    #[cfg(target_pointer_width = "64")]
    const _: () = assert!(size_of::<Icon>() == 976);

    #[link(name = "user32")]
    unsafe extern "system" {
        fn RegisterClassW(class: *const Class) -> u16;
        #[allow(clippy::too_many_arguments)]
        fn CreateWindowExW(
            ex: u32,
            class: *const u16,
            name: *const u16,
            style: u32,
            x: i32,
            y: i32,
            w: i32,
            h: i32,
            parent: isize,
            menu: isize,
            instance: isize,
            param: *const c_void,
        ) -> isize;
        fn DefWindowProcW(window: isize, message: u32, w: usize, l: isize) -> isize;
        // The message is only handed on: room for one (48 bytes on 64-bit Windows) is all it needs.
        fn GetMessageW(message: *mut [usize; 8], window: isize, first: u32, last: u32) -> i32;
        fn DispatchMessageW(message: *const [usize; 8]) -> isize;
        fn PostMessageW(window: isize, message: u32, w: usize, l: isize) -> i32;
        fn SendMessageW(window: isize, message: u32, w: usize, l: isize) -> isize;
        fn ShowWindow(window: isize, how: i32) -> i32;
        fn SetForegroundWindow(window: isize) -> i32;
        fn LoadIconW(instance: isize, name: *const u16) -> isize;
        fn CreatePopupMenu() -> isize;
        fn AppendMenuW(menu: isize, flags: u32, id: usize, text: *const u16) -> i32;
        fn TrackPopupMenu(menu: isize, flags: u32, x: i32, y: i32, reserved: i32, window: isize, rect: *const c_void) -> i32;
        fn DestroyMenu(menu: isize) -> i32;
        fn GetCursorPos(point: *mut [i32; 2]) -> i32;
    }

    #[link(name = "dwmapi")]
    unsafe extern "system" {
        fn DwmSetWindowAttribute(window: isize, attribute: u32, value: *const c_void, size: u32) -> i32;
    }

    /// Cloaks the window or uncloaks it: cloaked, Windows does not draw it.
    fn cloak(window: isize, on: bool) {
        let on = i32::from(on);
        unsafe { DwmSetWindowAttribute(window, 13, (&raw const on).cast(), 4) };
    }

    #[repr(C)]
    struct Guid(u32, u16, u16, [u8; 8]);

    /// The start of the taskbar's list of buttons, as COM lays it out.
    #[repr(C)]
    struct Buttons {
        query: usize,
        add_ref: usize,
        release: unsafe extern "system" fn(*mut *const Buttons) -> u32,
        init: unsafe extern "system" fn(*mut *const Buttons) -> i32,
        add: unsafe extern "system" fn(*mut *const Buttons, isize) -> i32,
        delete: unsafe extern "system" fn(*mut *const Buttons, isize) -> i32,
    }

    #[link(name = "ole32")]
    unsafe extern "system" {
        fn CoInitializeEx(reserved: *const c_void, model: u32) -> i32;
        fn CoCreateInstance(class: &Guid, outer: *const c_void, context: u32, interface: &Guid, made: &mut *mut *const Buttons) -> i32;
    }

    /// Puts the window's button on the taskbar or takes it off: a cloaked window would keep it.
    fn button(window: isize, on: bool) {
        const LIST: Guid = Guid(0x56FD_F344, 0xFD6D, 0x11D0, [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90]);
        const ITS: Guid = Guid(0x56FD_F342, 0xFD6D, 0x11D0, [0x95, 0x8A, 0x00, 0x60, 0x97, 0xC9, 0xA0, 0x90]);
        let mut list = null_mut();
        unsafe {
            if CoCreateInstance(&LIST, null(), 1, &ITS, &mut list) < 0 || list.is_null() {
                return;
            }
            let calls = &**list;
            if (calls.init)(list) >= 0 {
                if on {
                    (calls.add)(list, window)
                } else {
                    (calls.delete)(list, window)
                };
            }
            (calls.release)(list);
        }
    }

    #[link(name = "shell32")]
    unsafe extern "system" {
        fn Shell_NotifyIconW(what: u32, icon: *const Icon) -> i32;
    }

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetModuleHandleW(name: *const u16) -> isize;
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain([0]).collect()
    }

    /// Copies text into one of the icon's fixed fields, cut to fit with its closing zero.
    fn put<const N: usize>(text: &str) -> [u16; N] {
        let mut field = [0; N];
        for (to, from) in field.iter_mut().take(N - 1).zip(text.encode_utf16()) {
            *to = from;
        }
        field
    }

    /// The tray icon as Windows is told of it; `telling` adds the notification that Lore is still running.
    fn icon(own: isize, telling: bool) -> Icon {
        const WM_GETICON: u32 = 0x7F;
        let main = MAIN.load(Relaxed);
        // The window's own icon, small then large; failing both, the system's plain one.
        let mut picture = unsafe { SendMessageW(main, WM_GETICON, 0, 0) };
        if picture == 0 {
            picture = unsafe { SendMessageW(main, WM_GETICON, 1, 0) };
        }
        if picture == 0 {
            picture = unsafe { LoadIconW(0, 32512 as *const u16) };
        }
        Icon {
            size: size_of::<Icon>() as u32,
            window: own,
            id: 1,
            // A message for clicks, the icon, the tip; and the notification, with the icon as its picture.
            flags: 0x1 | 0x2 | 0x4 | if telling { 0x10 } else { 0 },
            message: FROM_ICON,
            icon: picture,
            tip: put(tr!("Lore: macros are still on")),
            state: 0,
            state_mask: 0,
            info: put(tr!("Your macros stay on. Click the Lore icon in the system tray to open it again, or right-click it to quit.")),
            version: 0,
            info_title: put(tr!("Lore is still running")),
            info_flags: 0x4,
            guid: [0; 4],
            balloon_icon: 0,
        }
    }

    /// Puts Lore's window out of sight and its icon in the tray, with a notification saying so.
    fn hide_now(own: isize) {
        if HIDDEN.swap(true, Relaxed) {
            return;
        }
        let main = MAIN.load(Relaxed);
        cloak(main, true);
        // Minimised, so the keyboard goes to the window behind it instead of staying with one nobody can see.
        unsafe { ShowWindow(main, 6) };
        button(main, false);
        // With no icon there would be no way back to the window, so it stays.
        if unsafe { Shell_NotifyIconW(0, &icon(own, true)) } == 0 {
            show_now(own);
        }
    }

    fn show_now(own: isize) {
        if !HIDDEN.swap(false, Relaxed) {
            return;
        }
        let main = MAIN.load(Relaxed);
        cloak(main, false);
        button(main, true);
        unsafe {
            Shell_NotifyIconW(2, &icon(own, false));
            // Back to the size it had, full screen or not.
            ShowWindow(main, 9);
            SetForegroundWindow(main);
        }
        if let Some(wake) = WAKE.get() {
            wake();
        }
    }

    /// Brings the window back and closes it the ordinary way, so everything is saved as on any other close.
    fn quit_now(own: isize) {
        const WM_CLOSE: u32 = 0x10;
        QUITTING.store(true, Relaxed);
        show_now(own);
        unsafe { PostMessageW(MAIN.load(Relaxed), WM_CLOSE, 0, 0) };
    }

    /// The menu a right-click on the icon opens.
    fn menu(own: isize) {
        let (open, quit) = (wide(tr!("Open Lore")), wide(tr!("Quit Lore")));
        let mut at = [0; 2];
        let picked = unsafe {
            let menu = CreatePopupMenu();
            AppendMenuW(menu, 0, 1, open.as_ptr());
            AppendMenuW(menu, 0, 2, quit.as_ptr());
            GetCursorPos(&mut at);
            // Without this the menu would not close on a click elsewhere.
            SetForegroundWindow(own);
            // Returns the item picked, instead of sending a message about it.
            let picked = TrackPopupMenu(menu, 0x100 | 0x2, at[0], at[1], 0, own, null());
            DestroyMenu(menu);
            picked
        };
        match picked {
            1 => show_now(own),
            2 => quit_now(own),
            _ => {}
        }
    }

    unsafe extern "system" fn procedure(window: isize, message: u32, w: usize, l: isize) -> isize {
        match message {
            HIDE => hide_now(window),
            SHOW => show_now(window),
            QUIT => quit_now(window),
            // What was done to the icon: a click or a double click, a click on the notification, a right-click.
            FROM_ICON => match l as u32 & 0xFFFF {
                0x202 | 0x203 | 0x405 => show_now(window),
                0x205 => menu(window),
                _ => {}
            },
            _ => return unsafe { DefWindowProcW(window, message, w, l) },
        }
        0
    }

    /// Gets ready to hide `window` in the tray. `wake` is called when it has been brought back.
    pub fn start(window: &impl HasWindowHandle, wake: impl Fn() + Send + Sync + 'static) {
        let Ok(handle) = window.window_handle() else { return };
        let RawWindowHandle::Win32(handle) = handle.as_raw() else { return };
        MAIN.store(handle.hwnd.get(), Relaxed);
        let _ = WAKE.set(Box::new(wake));
        std::thread::spawn(|| unsafe {
            // For the taskbar's list of buttons, which is asked for on this thread.
            CoInitializeEx(null(), 2);
            let name = wide("LoreTray");
            let instance = GetModuleHandleW(null());
            let class = Class {
                style: 0,
                procedure,
                class_extra: 0,
                window_extra: 0,
                instance,
                icon: 0,
                cursor: 0,
                background: 0,
                menu: null(),
                name: name.as_ptr(),
            };
            RegisterClassW(&class);
            // Never shown: it is only somewhere for the icon's messages to go.
            let own = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), 0, 0, 0, 0, 0, 0, 0, instance, null());
            OWN.store(own, Relaxed);
            let mut message = [0usize; 8];
            while GetMessageW(&mut message, 0, 0, 0) > 0 {
                DispatchMessageW(&message);
            }
        });
    }

    fn tell(message: u32) -> bool {
        let own = OWN.load(Relaxed);
        own != 0 && unsafe { PostMessageW(own, message, 0, 0) } != 0
    }

    /// Hides the window in the tray. False if that cannot be done, and the window should close as usual.
    pub fn hide() -> bool {
        tell(HIDE)
    }

    /// Brings the window back if it is in the tray.
    pub fn show() {
        tell(SHOW);
    }

    /// Whether the window is in the tray, where there is nothing to draw.
    pub fn hidden() -> bool {
        HIDDEN.load(Relaxed)
    }

    /// Takes the icon out of the tray as Lore closes from there: Windows would leave it behind, doing nothing.
    pub fn leave() {
        if hidden() {
            unsafe { Shell_NotifyIconW(2, &icon(OWN.load(Relaxed), false)) };
        }
    }

    /// Whether Quit was picked from the icon's menu, so the close that follows is a real one.
    pub fn quitting() -> bool {
        QUITTING.load(Relaxed)
    }
}

pub use system::*;
