//! A player's Rivals settings, as the code the game's settings menu copies out, and the key binds in them.
//!
//! The code is a JSON list of `[name, value]` pairs, written backwards with every character moved up by one.
//! The keyboard binds are the settings named `Hotkey MouseKeyboard<Action><slot>`: each action has two slots,
//! `Hotkey MouseKeyboardCrouch1` and `Hotkey MouseKeyboardCrouch2`, and an empty one is `"nil"`. Their values
//! are Roblox's names for keys ("LeftControl", "MouseButton2", "One"); one Lore does not know is listed as a key
//! it cannot press.

use crate::lang::tr;
use crate::macros::Input;

const HOTKEY: &str = "Hotkey MouseKeyboard";

pub struct Bind {
    /// What the key does, as Rivals names it: the setting's name after "Hotkey MouseKeyboard".
    pub action: String,
    // shortcut: of an action's two slots only one is kept, the first Lore can press; keep both if a macro ever
    // needs the second.
    /// The key as the settings give it.
    pub key: String,
    /// The same key as Lore knows it, when it is one Lore can press.
    pub input: Option<Input>,
}

/// Reads a settings code, or the plain JSON inside one: how many settings it holds, the keyboard binds, and
/// whether Easy Slide is on (with it, the crouch key slides too), when the code says.
pub fn read(text: &str) -> Result<(usize, Vec<Bind>, Option<bool>), String> {
    let text = text.trim();
    // A code starts with "^", which is the list's closing bracket moved up by one.
    let plain: String =
        if text.starts_with('[') { text.into() } else { text.chars().rev().filter_map(|c| char::from_u32((c as u32).wrapping_sub(1))).collect() };
    let settings: Vec<(String, serde_json::Value)> =
        serde_json::from_str(&plain).map_err(|_| tr!("That is not a Rivals settings code. Copy it again from the game's settings."))?;
    let mut binds: Vec<Bind> = Vec::new();
    let easy_slide = settings.iter().find(|(name, _)| name == "Easy Slide").and_then(|(_, on)| on.as_bool());
    for (name, value) in &settings {
        let Some(action) = name.strip_prefix(HOTKEY).map(str::trim) else { continue };
        // "Crouch1" is the first slot of Crouch; "UseEmote11" the first of UseEmote1.
        let action = words(action.strip_suffix(['1', '2']).unwrap_or(action));
        let key = value.as_str().map_or_else(|| value.to_string(), str::to_owned);
        let bind = Bind { action, input: input(&key), key };
        match binds.iter_mut().find(|b| b.action == bind.action) {
            // The second slot stands in for a first that is empty, or holds a key Lore cannot press.
            Some(first) if first.input.is_none() && (bind.input.is_some() || first.key == "nil") => *first = bind,
            Some(_) => {}
            None => binds.push(bind),
        }
    }
    Ok((settings.len(), binds, easy_slide))
}

/// The bind a macro means by `@action`: the one of that name, spaces and case aside ("QuickMelee" is "Quick
/// Melee"). Failing that, the one bind with the word in its name; two with it in would be a guess, which is not made.
pub fn find<'a>(binds: &'a [Bind], action: &str) -> Option<&'a Bind> {
    let plain = |name: &str| name.replace(' ', "").to_lowercase();
    let wanted = plain(action);
    let mut holding = binds.iter().filter(|b| plain(&b.action).contains(&wanted));
    let near = holding.next().filter(|_| holding.next().is_none());
    binds.iter().find(|b| plain(&b.action) == wanted).or(near)
}

/// A setting's name as words: "QuickMelee" is "Quick Melee", "SwitchCameraPOV" is "Switch Camera POV",
/// "UseEmote1" is "Use Emote 1".
fn words(name: &str) -> String {
    let letters: Vec<char> = name.chars().collect();
    let mut out = String::new();
    for (i, &c) in letters.iter().enumerate() {
        if let Some(&before) = i.checked_sub(1).and_then(|i| letters.get(i)) {
            let after = letters.get(i + 1);
            let capital = c.is_uppercase()
                && (before.is_lowercase() || before.is_ascii_digit() || (before.is_uppercase() && after.is_some_and(|a| a.is_lowercase())));
            if capital || (c.is_ascii_digit() && before.is_alphabetic()) {
                out.push(' ');
            }
        }
        out.push(c);
    }
    out
}

/// Roblox's name for a key, as Lore's.
fn input(key: &str) -> Option<Input> {
    #[rustfmt::skip]
    const NAMES: &[(&str, &str)] = &[
        ("LeftControl", "LControl"), ("LeftShift", "LShift"), ("RightShift", "RShift"), ("LeftAlt", "LAlt"), ("Return", "Enter"),
        ("Zero", "0"), ("One", "1"), ("Two", "2"), ("Three", "3"), ("Four", "4"), ("Five", "5"), ("Six", "6"), ("Seven", "7"),
        ("Eight", "8"), ("Nine", "9"), ("MouseButton1", "Mouse1"), ("MouseButton2", "Mouse2"), ("MouseButton3", "Mouse3"),
        ("RightControl", "RControl"), ("RightAlt", "RAlt"), ("Backquote", "Grave"), ("Quote", "Apostrophe"), ("Print", "PrintScreen"),
        ("KeypadMultiply", "NumpadMultiply"), ("KeypadPlus", "NumpadAdd"), ("KeypadMinus", "NumpadSubtract"),
        ("KeypadDivide", "NumpadDivide"),
    ];
    // "Enum.KeyCode.LeftControl" and "LeftControl" are the same key.
    let key = key.rsplit('.').next().unwrap_or(key);
    Input::named(NAMES.iter().find(|n| n.0.eq_ignore_ascii_case(key)).map_or(key, |n| n.1)).filter(|input| input.presses())
}

#[cfg(test)]
pub mod tests {
    use super::*;

    /// A code as the game writes it, with crouch on `crouch`: two slots for each action, the same names and
    /// key names as a real one.
    pub fn code(crouch: &str) -> String {
        let plain = format!(
            r#"[["Camera FOV",120],["Keybinds Interface","Disabled"],["Easy Slide",true],["Hotkey GamepadCrouch1","ButtonB"],["Hotkey MouseKeyboardCrouch1","{crouch}"],["Hotkey MouseKeyboardCrouch2","nil"],["Hotkey MouseKeyboardJump1","Space"],["Hotkey MouseKeyboardJump2","nil"],["Hotkey MouseKeyboardSlide1","Pause"],["Hotkey MouseKeyboardSlide2","nil"],["Hotkey MouseKeyboardInspect1","NumLock"],["Hotkey MouseKeyboardInspect2","V"],["Hotkey MouseKeyboardQuickMelee1","F"],["Hotkey MouseKeyboardQuickMelee2","nil"],["Hotkey MouseKeyboardUseEmote11","LeftAlt"],["Hotkey MouseKeyboardEquipNext1","nil"],["Hotkey MouseKeyboardEquipNext2","nil"]]"#
        );
        plain.chars().rev().map(|c| char::from_u32(c as u32 + 1).unwrap()).collect()
    }

    #[test]
    fn a_code_gives_up_its_keyboard_binds() {
        let (count, binds, easy_slide) = read(&code("Enum.KeyCode.LeftControl")).unwrap();
        assert_eq!(easy_slide, Some(true));
        let found: Vec<_> = binds.iter().map(|b| (b.action.as_str(), b.key.as_str(), b.input.map(Input::name))).collect();
        let wanted = vec![
            ("Crouch", "Enum.KeyCode.LeftControl", Some("LControl")),
            ("Jump", "Space", Some("Space")),
            // Pause starts a macro, but is not a key Lore can press.
            ("Slide", "Pause", None),
            // The second slot stands in for a first Lore cannot press.
            ("Inspect", "V", Some("V")),
            ("Quick Melee", "F", Some("F")),
            ("Use Emote 1", "LeftAlt", Some("LAlt")),
            ("Equip Next", "nil", None),
        ];
        assert_eq!((count, found), (17, wanted));
        // The plain JSON inside a code reads the same.
        let plain = read(r#"[["Hotkey MouseKeyboardCrouch1","C"]]"#).unwrap();
        assert_eq!((plain.1[0].input, plain.2), (Input::named("C"), None));
        assert!(read("sens 0.4").is_err() && read("").is_err());
        // Right Ctrl and the arrows are keys Lore presses on Windows, under Roblox's names for them.
        let wider = read(r#"[["Hotkey MouseKeyboardCrouch1","RightControl"],["Hotkey MouseKeyboardJump1","Up"]]"#).unwrap().1;
        let wanted = if cfg!(windows) { [Some("RControl"), Some("Up")] } else { [None, None] };
        assert_eq!([wider[0].input.map(Input::name), wider[1].input.map(Input::name)], wanted);
    }

    #[test]
    fn a_bind_is_found_by_its_name_with_or_without_spaces() {
        let binds = read(&code("C")).unwrap().1;
        let key = |action| find(&binds, action).map(|b| b.key.as_str());
        assert_eq!([key("Crouch"), key("crouch"), key("QuickMelee"), key("Quick Melee")], [Some("C"), Some("C"), Some("F"), Some("F")]);
        assert_eq!(key("Melee"), Some("F"));
        assert_eq!(key("Dash"), None);
        assert_eq!(words("SwitchCameraPOV"), "Switch Camera POV");
        assert_eq!(words("HideHUD"), "Hide HUD");
    }
}
