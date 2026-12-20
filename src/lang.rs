//! The interface in the player's own language.
//!
//! Every piece of text the player reads is written in the code in English inside `tr!`, with or without values
//! in it. English is also the key: a translation is a JSON file in `assets/lang` that pairs each
//! English text with the same thing in another language, `{name}` and all. A text a file lacks stays English. A
//! test reads the code for every text it passes through here and holds each bundled language to exactly that list.
//!
//! Lore starts in the system's language when it has it, and Settings can pick another. Which languages there are
//! is decided by what the toolkit can draw: it sets letters down one after another from left to right, so Arabic,
//! Hebrew, Thai and the scripts of India, which need more than that, are not here and get English.
//!
//! `LORE_LANG` names a language to start in whatever is saved, and `LORE_LANG_FILE` a translation file to read in
//! place of the one built in for it, so a translator can look at their work without building Lore.

use std::collections::HashMap;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// One language the interface comes in.
pub struct Lang {
    /// Its tag, as systems name it: "de", "pt-BR", "zh-Hans".
    pub code: &'static str,
    /// What it calls itself, and what English calls it.
    pub name: &'static str,
    pub english: &'static str,
    /// The translation file, empty for English.
    text: &'static str,
    /// The system fonts to try for it, in order, where Lore's own font lacks its letters: each a file and which
    /// face in the file. Empty when Lore's font draws it.
    pub fonts: &'static [(&'static str, u32)],
}

macro_rules! lang {
    ($code:literal, $name:literal, $english:literal) => {
        Lang { code: $code, name: $name, english: $english, text: include_str!(concat!("../assets/lang/", $code, ".json")), fonts: &[] }
    };
    ($code:literal, $name:literal, $english:literal, $fonts:expr) => {
        Lang { code: $code, name: $name, english: $english, text: include_str!(concat!("../assets/lang/", $code, ".json")), fonts: $fonts }
    };
}

/// Heavy faces first, as Lore's own font is a heavy one. Windows, then macOS, then the Noto fonts most Linux
/// desktops have, whose one file holds a face for each of the four.
const JAPANESE: &[(&str, u32)] = &[
    ("C:/Windows/Fonts/YuGothB.ttc", 0),
    ("C:/Windows/Fonts/meiryob.ttc", 0),
    ("C:/Windows/Fonts/YuGothM.ttc", 0),
    ("C:/Windows/Fonts/msgothic.ttc", 0),
    ("/System/Library/Fonts/ヒラギノ角ゴシック W6.ttc", 0),
    ("/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc", 0),
    ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 0),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 0),
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 0),
    ("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 0),
    ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
];
const KOREAN: &[(&str, u32)] = &[
    ("C:/Windows/Fonts/malgunbd.ttf", 0),
    ("C:/Windows/Fonts/malgun.ttf", 0),
    ("/System/Library/Fonts/AppleSDGothicNeo.ttc", 0),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 1),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 1),
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 1),
    ("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 1),
    ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
];
const CHINESE: &[(&str, u32)] = &[
    ("C:/Windows/Fonts/msyhbd.ttc", 0),
    ("C:/Windows/Fonts/msyh.ttc", 0),
    ("C:/Windows/Fonts/simsun.ttc", 0),
    ("/System/Library/Fonts/PingFang.ttc", 0),
    ("/System/Library/Fonts/Hiragino Sans GB.ttc", 0),
    ("/System/Library/Fonts/STHeiti Medium.ttc", 0),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 2),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 2),
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 2),
    ("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 2),
    ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
];
const TAIWANESE: &[(&str, u32)] = &[
    ("C:/Windows/Fonts/msjhbd.ttc", 0),
    ("C:/Windows/Fonts/msjh.ttc", 0),
    ("C:/Windows/Fonts/mingliub.ttc", 0),
    ("/System/Library/Fonts/PingFang.ttc", 1),
    ("/System/Library/Fonts/STHeiti Medium.ttc", 0),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Bold.ttc", 3),
    ("/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc", 3),
    ("/usr/share/fonts/noto-cjk/NotoSansCJK-Regular.ttc", 3),
    ("/usr/share/fonts/google-noto-cjk/NotoSansCJK-Regular.ttc", 3),
    ("/System/Library/Fonts/Supplemental/Arial Unicode.ttf", 0),
];

/// English first, as it is what a text is when nothing else is asked for; the rest as a list reads best, the
/// ones in Latin letters by name and then the others.
pub const LANGS: &[Lang] = &[
    Lang { code: "en", name: "English", english: "English", text: "", fonts: &[] },
    lang!("id", "Bahasa Indonesia", "Indonesian"),
    lang!("ms", "Bahasa Melayu", "Malay"),
    lang!("cs", "Čeština", "Czech"),
    lang!("da", "Dansk", "Danish"),
    lang!("de", "Deutsch", "German"),
    lang!("es", "Español", "Spanish"),
    lang!("fil", "Filipino", "Filipino"),
    lang!("fr", "Français", "French"),
    lang!("it", "Italiano", "Italian"),
    lang!("hu", "Magyar", "Hungarian"),
    lang!("nl", "Nederlands", "Dutch"),
    lang!("nb", "Norsk bokmål", "Norwegian"),
    lang!("pl", "Polski", "Polish"),
    lang!("pt-BR", "Português (Brasil)", "Portuguese (Brazil)"),
    lang!("ro", "Română", "Romanian"),
    lang!("fi", "Suomi", "Finnish"),
    lang!("sv", "Svenska", "Swedish"),
    lang!("vi", "Tiếng Việt", "Vietnamese"),
    lang!("tr", "Türkçe", "Turkish"),
    lang!("el", "Ελληνικά", "Greek"),
    lang!("ru", "Русский", "Russian"),
    lang!("uk", "Українська", "Ukrainian"),
    lang!("ja", "日本語", "Japanese", JAPANESE),
    lang!("ko", "한국어", "Korean", KOREAN),
    lang!("zh-Hans", "简体中文", "Chinese (Simplified)", CHINESE),
    lang!("zh-Hant", "繁體中文", "Chinese (Traditional)", TAIWANESE),
];

/// Which of `LANGS` the interface is in.
static NOW: AtomicUsize = AtomicUsize::new(0);

/// The language the interface is in.
pub fn now() -> &'static Lang {
    &LANGS[NOW.load(Relaxed)]
}

/// Puts the interface in the language with this code; one Lore does not have leaves it as it is.
pub fn set(code: &str) {
    if let Some(n) = LANGS.iter().position(|lang| lang.code == code) {
        NOW.store(n, Relaxed);
    }
}

/// The translations of language `n`, read the first time one is asked for and kept for as long as Lore runs.
fn table(n: usize) -> &'static HashMap<String, String> {
    static TABLES: OnceLock<Vec<OnceLock<HashMap<String, String>>>> = OnceLock::new();
    TABLES.get_or_init(|| LANGS.iter().map(|_| OnceLock::new()).collect())[n].get_or_init(|| {
        // A translator's own file for the language picked with LORE_LANG, if both are given.
        let named = std::env::var("LORE_LANG").is_ok_and(|code| code == LANGS[n].code);
        let own = std::env::var_os("LORE_LANG_FILE").filter(|_| named).and_then(|file| std::fs::read_to_string(file).ok());
        serde_json::from_str(own.as_deref().unwrap_or(LANGS[n].text)).unwrap_or_default()
    })
}

/// `english` in the language the interface is in, or as it is where that language has no words for it.
pub fn get(english: &'static str) -> &'static str {
    match NOW.load(Relaxed) {
        0 => english,
        n => table(n).get(english).map_or(english, String::as_str),
    }
}

/// `text` with each `{name}` in it replaced by the value of that name. This is what `tr!` does with a translated
/// text, where a language is free to put the values in another order than English has them.
pub fn fill(text: &str, values: &[(&str, &dyn std::fmt::Display)]) -> String {
    let mut filled = String::with_capacity(text.len() + 16);
    let mut rest = text;
    while let Some(open) = rest.find('{') {
        let Some(close) = rest[open..].find('}') else { break };
        filled.push_str(&rest[..open]);
        let name = &rest[open + 1..open + close];
        match values.iter().find(|value| value.0 == name) {
            Some(value) => filled.push_str(&value.1.to_string()),
            // Left as it is written, so a wrong name shows in the window instead of vanishing.
            None => filled.push_str(&rest[open..=open + close]),
        }
        rest = &rest[open + close + 1..];
    }
    filled + rest
}

/// A text in the player's language. `tr!("Paste a macro")` is that text; `tr!("{on} of {n} on", on, n)` is one
/// with the values of `on` and `n` in it, and `tr!("Added {name}.", name = m.name)` gives a value a name.
macro_rules! tr {
    ($text:literal) => {
        $crate::lang::get($text)
    };
    ($text:literal, $($rest:tt)+) => {
        $crate::lang::fill($crate::lang::get($text), &$crate::lang::values!([] $($rest)+))
    };
}

macro_rules! values {
    ([$($done:tt)*]) => {
        [$($done)*]
    };
    ([$($done:tt)*] $name:ident = $value:expr $(, $($rest:tt)*)?) => {
        $crate::lang::values!([$($done)* (stringify!($name), &$value as &dyn std::fmt::Display),] $($($rest)*)?)
    };
    ([$($done:tt)*] $name:ident $(, $($rest:tt)*)?) => {
        $crate::lang::values!([$($done)* (stringify!($name), &$name as &dyn std::fmt::Display),] $($($rest)*)?)
    };
}

pub(crate) use {tr, values};

/// The language Lore has for a tag a system gives, such as "de-AT", "pt_BR.UTF-8" or "zh-Hant-TW".
pub fn of(tag: &str) -> Option<&'static str> {
    let tag = tag.split(['.', '@']).next().unwrap_or_default().replace('_', "-").to_lowercase();
    let mut parts = tag.split('-');
    let first = parts.next().unwrap_or_default();
    let code = match first {
        // Written in the old letters where the tag says so, or in the places that kept them.
        "zh" if parts.clone().any(|part| part == "hans") => "zh-Hans",
        "zh" if parts.any(|part| matches!(part, "hant" | "tw" | "hk" | "mo")) => "zh-Hant",
        "zh" => "zh-Hans",
        "pt" => "pt-BR",
        // Norwegian under any of its names, and the two that Filipino and Indonesian also go by.
        "no" | "nn" => "nb",
        "tl" => "fil",
        "in" => "id",
        other => other,
    };
    LANGS.iter().map(|lang| lang.code).find(|known| known.eq_ignore_ascii_case(code))
}

/// The language the system is in, if Lore has it.
pub fn system() -> Option<&'static str> {
    #[cfg(windows)]
    {
        #[link(name = "kernel32")]
        unsafe extern "system" {
            fn GetUserPreferredUILanguages(flags: u32, count: *mut u32, names: *mut u16, length: *mut u32) -> i32;
        }
        // 8 asks for names such as "de-DE". They come one after another, each ended by a zero.
        let (mut count, mut names, mut length) = (0, [0u16; 512], 512);
        if unsafe { GetUserPreferredUILanguages(8, &mut count, names.as_mut_ptr(), &mut length) } == 0 {
            return None;
        }
        // The first one Lore has, so someone with Thai over German gets German.
        names[..length as usize].split(|unit| *unit == 0).find_map(|name| of(&String::from_utf16_lossy(name)))
    }
    #[cfg(target_os = "macos")]
    {
        // An app started from the Finder is told nothing about language in its environment, so the system's own
        // list is asked for: it prints as ("de-DE", "en-GB").
        let said = std::process::Command::new("defaults").args(["read", "-g", "AppleLanguages"]).output().ok()?;
        String::from_utf8_lossy(&said.stdout).split(['"', ',', '(', ')', '\n', ' ']).find_map(of)
    }
    #[cfg(not(any(windows, target_os = "macos")))]
    {
        // LANGUAGE is a list of what the player would rather read, best first; the others name one.
        let listed = std::env::var("LANGUAGE").unwrap_or_default();
        let named = ["LC_ALL", "LC_MESSAGES", "LANG"].into_iter().filter_map(|name| std::env::var(name).ok());
        listed.split(':').map(str::to_owned).chain(named).filter(|tag| !tag.is_empty()).find_map(|tag| of(&tag))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_systems_tag_finds_the_language_lore_has_for_it() {
        for (locale, expected) in [
            ("de-AT", "de"),
            ("EN-gb", "en"),
            ("zh-CN", "zh-Hans"),
            ("zh-Hans-HK", "zh-Hans"),
            ("zh-TW", "zh-Hant"),
            ("zh_HK.UTF-8", "zh-Hant"),
            ("zh-Hant-CN", "zh-Hant"),
            ("ko-KR", "ko"),
            ("pt_BR.UTF-8", "pt-BR"),
            ("pt-PT", "pt-BR"),
            ("tl-PH", "fil"),
            ("nn-NO", "nb"),
            ("in", "id"),
        ] {
            assert_eq!(of(locale), Some(expected), "{locale}");
        }
        for lang in LANGS {
            assert_eq!(of(lang.code), Some(lang.code));
        }
        // Languages the toolkit cannot draw, and things that are not languages.
        assert_eq!((of("ar-SA"), of("th"), of("hi-IN"), of("C"), of("POSIX"), of("")), (None, None, None, None, None, None));
    }

    #[test]
    fn values_go_where_a_text_names_them_in_any_order() {
        assert_eq!(fill("{on} of {n} on", &[("n", &6), ("on", &4)]), "4 of 6 on");
        assert_eq!(fill("{n} 個中 {on} 個がオン", &[("on", &4), ("n", &6)]), "6 個中 4 個がオン");
        assert_eq!(fill("no values, and {one} that nobody gave, and a { left open", &[]), "no values, and {one} that nobody gave, and a { left open");
        let (name, key) = ("Bhop", "Space");
        assert_eq!(tr!("{name} starts with {key} now.", name, key = key.to_uppercase()), "Bhop starts with SPACE now.");
        assert_eq!(tr!("Paste a macro"), "Paste a macro");
    }

    /// Every text the code has inside `tr!`, read out of the source files.
    fn texts() -> Vec<String> {
        let files = [
            include_str!("api.rs"),
            include_str!("changelog.rs"),
            include_str!("discord.rs"),
            include_str!("engine.rs"),
            include_str!("gui.rs"),
            include_str!("gui/about.rs"),
            include_str!("look.rs"),
            include_str!("macros.rs"),
            include_str!("settings.rs"),
            include_str!("tray.rs"),
            include_str!("widgets.rs"),
        ];
        let mut texts = Vec::new();
        for file in files {
            // Up to its tests, which make up texts of their own.
            let code = file.split("#[cfg(test)]\nmod tests").next().unwrap_or_default();
            for (at, _) in code.match_indices("tr!(") {
                // Not the tail of a longer name, such as `include_str!(`. A text may start on the line after the
                // bracket, and what is not a text is the macro's own rules.
                if code[..at].ends_with(|before: char| before.is_alphanumeric() || before == '_') {
                    continue;
                }
                let Some(text) = code[at + 4..].trim_start().strip_prefix('"') else { continue };
                let mut letters = text.chars();
                let mut text = String::new();
                while let Some(letter) = letters.next() {
                    match letter {
                        '"' => break,
                        // The few escapes the code's texts use, and a line that carries on on the next.
                        '\\' => match letters.next() {
                            Some('n') => text.push('\n'),
                            Some('u') => {
                                let hex: String = letters.by_ref().skip(1).take_while(|c| *c != '}').collect();
                                text.push(char::from_u32(u32::from_str_radix(&hex, 16).unwrap()).unwrap());
                            }
                            Some('\n') => {
                                let mut ahead = letters.clone();
                                while ahead.next().is_some_and(char::is_whitespace) {
                                    letters.next();
                                }
                            }
                            Some(other) => text.push(other),
                            None => {}
                        },
                        other => text.push(other),
                    }
                }
                texts.push(text);
            }
        }
        texts.sort();
        texts.dedup();
        texts
    }

    /// The names a text has values under, in order.
    fn names(text: &str) -> Vec<&str> {
        let mut names: Vec<&str> = text.split('{').skip(1).filter_map(|part| part.split_once('}')).map(|(name, _)| name).collect();
        names.sort();
        names
    }

    #[test]
    fn every_language_has_every_text_and_no_other() {
        let texts = texts();
        assert!(texts.len() > 200 && texts.iter().any(|text| text == "Paste a macro"), "the texts were not read out of the code: {}", texts.len());
        for lang in &LANGS[1..] {
            let table: HashMap<String, String> = serde_json::from_str(lang.text).unwrap_or_else(|why| panic!("{}.json: {why}", lang.code));
            let missing: Vec<&String> = texts.iter().filter(|text| !table.contains_key(*text)).collect();
            assert!(missing.is_empty(), "{}.json lacks {} texts, the first being {:?}", lang.code, missing.len(), &missing[..missing.len().min(5)]);
            let extra: Vec<&String> = table.keys().filter(|key| !texts.contains(key)).collect();
            assert!(
                extra.is_empty(),
                "{}.json has {} texts the code no longer has, the first being {:?}",
                lang.code,
                extra.len(),
                &extra[..extra.len().min(5)]
            );
            for (english, theirs) in &table {
                assert!(!theirs.trim().is_empty(), "{}.json has nothing for {english:?}", lang.code);
                assert_eq!(names(english), names(theirs), "{}.json: the values in {english:?} and {theirs:?} differ", lang.code);
            }
        }
    }

    /// Writes the list of texts for translators: `cargo test -- --ignored texts_for_translators`, with LORE_TEXTS
    /// naming the file.
    #[test]
    #[ignore = "writes a file"]
    fn texts_for_translators() {
        let file = std::env::var("LORE_TEXTS").expect("name the file to write in LORE_TEXTS");
        std::fs::write(file, serde_json::to_string_pretty(&texts()).unwrap()).unwrap();
    }
}
