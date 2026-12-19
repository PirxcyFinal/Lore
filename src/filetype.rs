//! Making the system open `.lore` files with Lore, for this user only (no administrator needed). It is the way
//! rbxcache does it for its own files. Run at each start, so a new or moved copy takes them over. Whatever the
//! platform, opening one runs `lore open <file>`, which hands the file to a window already open or opens one.
//!
//! `main` calls `register` on a thread of its own and waits for it before exiting. A copy pointed at other data
//! with `LORE_DATA` (a test copy) leaves the file type with the real one. A failure is printed and the app
//! carries on.
//!
//! Windows: four keys under HKEY_CURRENT_USER\Software\Classes: `.lore` (pointing at `Lore.macro`),
//! `Lore.macro` itself, its `DefaultIcon`, and its `shell\open\command`, which runs this exe with `open "%1"`.
//! When they already hold this copy's values nothing is written; otherwise they are, and `SHChangeNotify` tells
//! Explorer. The exe carries no icon of its own, so the files' icon is `lore.ico` beside the saved library.
//!
//! Linux: a MIME type `application/x-lore` for `*.lore`, a desktop entry hidden from menus, and the icon, all
//! under `$XDG_DATA_HOME`. `update-mime-database` must succeed; the other tools are tried and only reported.
//!
//! macOS: Finder hands an opened file to an app as an Apple event, which the window cannot take (winit gets no
//! open-file events), so a small AppleScript app, `~/Applications/Lore opener.app`, owns `.lore` and passes each
//! file on. Its Info.plist is edited with `plutil` and it is signed again ad hoc, because a changed Info.plist
//! breaks the signature and Apple silicon runs nothing whose signature does not hold.
//!
//! On Linux and macOS the system tools take a second or so, so the work is done again only when the exe path
//! differs from the one kept in `file-type.txt`, or what was made has gone. Neither has been tried on a real
//! machine yet; their tests build in a scratch folder and register nothing.

use std::path::{Path, PathBuf};

type Result<T> = std::result::Result<T, String>;

fn data_dir() -> Result<PathBuf> {
    eframe::storage_dir("Lore").ok_or_else(|| "there is no data folder".to_owned())
}

fn says(error: impl std::fmt::Display) -> String {
    error.to_string()
}

/// The app's icon as a PNG of `size` pixels square, for `.lore` files.
fn icon_png(size: u32) -> Result<Vec<u8>> {
    let pixels = image::RgbaImage::from_raw(size, size, crate::logo::icon(size)).ok_or("the icon has the wrong size")?;
    let mut png = std::io::Cursor::new(Vec::new());
    pixels.write_to(&mut png, image::ImageFormat::Png).map_err(says)?;
    Ok(png.into_inner())
}

/// The app's icon as a Windows `.ico` holding several sizes, each a PNG.
#[cfg(windows)]
fn icon_ico() -> Result<Vec<u8>> {
    const SIZES: [u32; 6] = [16, 24, 32, 48, 64, 256];
    let pngs = SIZES.iter().map(|&size| icon_png(size)).collect::<Result<Vec<_>>>()?;
    let mut ico = vec![0, 0, 1, 0];
    ico.extend_from_slice(&(SIZES.len() as u16).to_le_bytes());
    let mut at = 6 + 16 * SIZES.len();
    for (size, png) in SIZES.iter().zip(&pngs) {
        // 0 stands for 256.
        let side = (*size % 256) as u8;
        ico.extend_from_slice(&[side, side, 0, 0]);
        ico.extend_from_slice(&1u16.to_le_bytes()); // planes
        ico.extend_from_slice(&32u16.to_le_bytes()); // bits per pixel
        ico.extend_from_slice(&(png.len() as u32).to_le_bytes());
        ico.extend_from_slice(&(at as u32).to_le_bytes());
        at += png.len();
    }
    for png in pngs {
        ico.extend_from_slice(&png);
    }
    Ok(ico)
}

/// Makes `.lore` files open with this copy of Lore.
pub fn register() -> Result<()> {
    register_for(&std::env::current_exe().map_err(says)?)
}

#[cfg(windows)]
fn register_for(exe: &Path) -> Result<()> {
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn RegSetKeyValueW(key: isize, subkey: *const u16, value: *const u16, kind: u32, data: *const u16, size: u32) -> i32;
        fn RegGetValueW(key: isize, subkey: *const u16, value: *const u16, flags: u32, kind: *mut u32, data: *mut u16, size: *mut u32) -> i32;
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHChangeNotify(event: i32, flags: u32, one: *const u8, two: *const u8);
    }
    // HKEY_CURRENT_USER, sign-extended as Windows defines it.
    const CURRENT_USER: isize = 0x8000_0001_u32 as i32 as isize;
    const REG_SZ: u32 = 1;
    const RRF_RT_REG_SZ: u32 = 2;
    const SHCNE_ASSOCCHANGED: i32 = 0x0800_0000;
    let command = format!("\"{}\" open \"%1\"", exe.display());
    let icon = data_dir()?.join("lore.ico");
    let ico = icon_ico()?;
    if std::fs::read(&icon).ok().as_deref() != Some(&ico[..]) {
        std::fs::create_dir_all(icon.parent().unwrap_or(&icon)).map_err(says)?;
        std::fs::write(&icon, &ico).map_err(says)?;
    }
    let icon = icon.display().to_string();
    let keys = [
        (r"Software\Classes\.lore", "Lore.macro"),
        (r"Software\Classes\Lore.macro", "Lore macro"),
        (r"Software\Classes\Lore.macro\DefaultIcon", icon.as_str()),
        (r"Software\Classes\Lore.macro\shell\open\command", command.as_str()),
    ];
    let wide = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let read = |key: &str| {
        let mut data = [0u16; 2048];
        let mut size = (data.len() * 2) as u32;
        let key = wide(key);
        let status =
            unsafe { RegGetValueW(CURRENT_USER, key.as_ptr(), std::ptr::null(), RRF_RT_REG_SZ, std::ptr::null_mut(), data.as_mut_ptr(), &mut size) };
        // The size includes the closing nul.
        (status == 0).then(|| String::from_utf16_lossy(&data[..(size as usize / 2).saturating_sub(1)]))
    };
    // Already this copy's: nothing is written, and Explorer is not made to look again.
    if keys.iter().all(|(key, value)| read(key).as_deref() == Some(*value)) {
        return Ok(());
    }
    for (key, value) in keys {
        let (key, value) = (wide(key), wide(value));
        // Creates the key if it is not there yet.
        let status = unsafe { RegSetKeyValueW(CURRENT_USER, key.as_ptr(), std::ptr::null(), REG_SZ, value.as_ptr(), (value.len() * 2) as u32) };
        if status != 0 {
            return Err(format!("could not register .lore files with Windows (error {status})"));
        }
    }
    unsafe { SHChangeNotify(SHCNE_ASSOCCHANGED, 0, std::ptr::null(), std::ptr::null()) };
    Ok(())
}

#[cfg(unix)]
fn register_for(exe: &Path) -> Result<()> {
    let marker = data_dir()?.join("file-type.txt");
    let wanted = exe.to_string_lossy();
    if std::fs::read_to_string(&marker).is_ok_and(|was| was == wanted) && platform::made()?.exists() {
        return Ok(());
    }
    platform::register(exe)?;
    std::fs::create_dir_all(marker.parent().ok_or("no data folder")?).map_err(says)?;
    std::fs::write(&marker, wanted.as_bytes()).map_err(|e| format!("writing {}: {e}", marker.display()))
}

/// Runs a system tool, failing with what it said if it fails.
#[cfg(unix)]
fn run(program: &str, args: &[&std::ffi::OsStr]) -> Result<()> {
    let out = std::process::Command::new(program).args(args).output().map_err(|e| format!("running {program}: {e}"))?;
    if !out.status.success() {
        return Err(format!("{program} failed: {}", String::from_utf8_lossy(&out.stderr).trim()));
    }
    Ok(())
}

#[cfg(target_os = "macos")]
mod platform {
    use super::{Path, PathBuf, Result, run, says};

    const LSREGISTER: &str = "/System/Library/Frameworks/CoreServices.framework/Frameworks/LaunchServices.framework/Support/lsregister";

    /// The app that owns `.lore` files.
    pub fn made() -> Result<PathBuf> {
        let home = std::env::var_os("HOME").ok_or("HOME is not set")?;
        Ok(Path::new(&home).join("Applications").join("Lore opener.app"))
    }

    pub fn register(exe: &Path) -> Result<()> {
        let app = made()?;
        std::fs::create_dir_all(app.parent().ok_or("no Applications folder")?).map_err(says)?;
        build(&app, exe)?;
        run(LSREGISTER, &["-f".as_ref(), app.as_os_str()])
    }

    /// Builds the AppleScript app at `app`: opened with files, it runs `lore open` on each; opened on its own,
    /// it starts Lore. It stays out of the Dock while it works.
    pub fn build(app: &Path, exe: &Path) -> Result<()> {
        let _ = std::fs::remove_dir_all(app);
        // An AppleScript string: a backslash or a quote in the path is escaped.
        let exe = format!("\"{}\"", exe.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\""));
        let script = [
            "on open theFiles".to_string(),
            "repeat with f in theFiles".into(),
            format!("do shell script (quoted form of {exe}) & \" open \" & (quoted form of POSIX path of f) & \" > /dev/null 2>&1 &\""),
            "end repeat".into(),
            "end open".into(),
            "on run".into(),
            format!("do shell script (quoted form of {exe}) & \" > /dev/null 2>&1 &\""),
            "end run".into(),
        ];
        let mut args: Vec<&std::ffi::OsStr> = vec!["-o".as_ref(), app.as_os_str()];
        for line in &script {
            args.extend([std::ffi::OsStr::new("-e"), std::ffi::OsStr::new(line)]);
        }
        run("osacompile", &args)?;
        let plist = app.join("Contents/Info.plist");
        // The icon, as the opener's own (in place of the AppleScript one) and as the files'. Without it they
        // show the plain icons, which is no reason to stop.
        let icns = app.join("Contents/Resources/applet.icns");
        let png = app.join("Contents/Resources/lore.png");
        let iconned = super::icon_png(512)
            .and_then(|data| std::fs::write(&png, data).map_err(says))
            .and_then(|()| run("sips", &["-s".as_ref(), "format".as_ref(), "icns".as_ref(), png.as_os_str(), "--out".as_ref(), icns.as_os_str()]));
        let _ = std::fs::remove_file(&png);
        let document = if iconned.is_ok() {
            r#"[{"CFBundleTypeName":"Lore macro","CFBundleTypeRole":"Viewer","LSHandlerRank":"Owner","CFBundleTypeIconFile":"applet","LSItemContentTypes":["dev.pirxcy.lore.macro"]}]"#
        } else {
            r#"[{"CFBundleTypeName":"Lore macro","CFBundleTypeRole":"Viewer","LSHandlerRank":"Owner","LSItemContentTypes":["dev.pirxcy.lore.macro"]}]"#
        };
        for (key, kind, value) in [
            ("CFBundleIdentifier", "-string", "dev.pirxcy.lore.opener"),
            ("LSUIElement", "-bool", "YES"),
            (
                "UTExportedTypeDeclarations",
                "-json",
                r#"[{"UTTypeIdentifier":"dev.pirxcy.lore.macro","UTTypeDescription":"Lore macro","UTTypeConformsTo":["public.data","public.json"],"UTTypeTagSpecification":{"public.filename-extension":["lore"]}}]"#,
            ),
            ("CFBundleDocumentTypes", "-json", document),
        ] {
            run("plutil", &["-replace".as_ref(), key.as_ref(), kind.as_ref(), value.as_ref(), plist.as_os_str()])?;
        }
        // A changed Info.plist breaks the bundle's signature, so it is signed again, ad hoc like Lore itself.
        run("codesign", &["--force".as_ref(), "--deep".as_ref(), "--sign".as_ref(), "-".as_ref(), app.as_os_str()])
    }
}

#[cfg(all(unix, not(target_os = "macos")))]
mod platform {
    use super::{Path, PathBuf, Result, run, says};

    const MIME: &str = "application/x-lore";
    const DESKTOP: &str = "lore-macro.desktop";

    /// The XDG data folder, which holds Lore's own.
    fn base() -> Result<PathBuf> {
        Ok(super::data_dir()?.parent().ok_or("no data folder")?.to_path_buf())
    }

    /// The desktop entry that opens `.lore` files.
    pub fn made() -> Result<PathBuf> {
        Ok(base()?.join("applications").join(DESKTOP))
    }

    pub fn register(exe: &Path) -> Result<()> {
        let base = base()?;
        write(&base, exe)?;
        // The files' icon, by the MIME type's name, which desktops look for.
        let icon = base.join("icons/hicolor/256x256/mimetypes/application-x-lore.png");
        std::fs::create_dir_all(icon.parent().ok_or("no icon folder")?).map_err(says)?;
        std::fs::write(&icon, super::icon_png(256)?).map_err(|e| format!("writing {}: {e}", icon.display()))?;
        run("update-mime-database", &[base.join("mime").as_os_str()])?;
        // Without these the entry is still found when the desktop next reads its folder, and as the only one
        // for the type it is the default; the icon shows once the theme's cache is rebuilt.
        for (program, args) in [
            ("update-desktop-database", vec![base.join("applications").into_os_string()]),
            ("xdg-mime", vec!["default".into(), DESKTOP.into(), MIME.into()]),
            ("gtk-update-icon-cache", vec!["-f".into(), "-t".into(), base.join("icons/hicolor").into_os_string()]),
        ] {
            let args: Vec<&std::ffi::OsStr> = args.iter().map(|a| a.as_os_str()).collect();
            if let Err(e) = run(program, &args) {
                eprintln!("{e}");
            }
        }
        Ok(())
    }

    /// Writes the MIME type and the desktop entry under `base`. The entry is hidden from menus: it is only
    /// there to open files.
    pub fn write(base: &Path, exe: &Path) -> Result<()> {
        let mime = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <mime-info xmlns=\"http://www.freedesktop.org/standards/shared-mime-info\">\n  \
             <mime-type type=\"{MIME}\">\n    <comment>Lore macro</comment>\n    <sub-class-of type=\"application/json\"/>\n    \
             <glob pattern=\"*.lore\"/>\n  </mime-type>\n</mime-info>\n"
        );
        let desktop = format!(
            "[Desktop Entry]\nType=Application\nName=Lore\nComment=Adds a .lore macro to Lore\nExec={} open %f\nMimeType={MIME};\n\
             NoDisplay=true\nTerminal=false\n",
            exec_quote(exe)
        );
        for (path, text) in [(base.join("mime/packages/lore-macro.xml"), mime), (base.join("applications").join(DESKTOP), desktop)] {
            std::fs::create_dir_all(path.parent().ok_or("no folder")?).map_err(says)?;
            std::fs::write(&path, text).map_err(|e| format!("writing {}: {e}", path.display()))?;
        }
        Ok(())
    }

    /// The program in a desktop entry's Exec line: quoted, with `"`, `` ` ``, `$` and `\` escaped and `%`
    /// doubled, then every backslash doubled again, as the desktop file's own escaping wants.
    pub fn exec_quote(exe: &Path) -> String {
        let mut arg = String::from("\"");
        for c in exe.to_string_lossy().chars() {
            match c {
                '"' | '`' | '$' | '\\' => arg.extend(['\\', c]),
                '%' => arg.push_str("%%"),
                _ => arg.push(c),
            }
        }
        arg.push('"');
        arg.replace('\\', "\\\\")
    }
}

#[cfg(test)]
mod tests {
    /// The .ico holds each size as a PNG, where its directory says.
    #[cfg(windows)]
    #[test]
    fn the_file_icon_is_an_ico_of_pngs() {
        let ico = super::icon_ico().unwrap();
        assert_eq!(&ico[..4], &[0, 0, 1, 0]);
        let count = u16::from_le_bytes([ico[4], ico[5]]) as usize;
        assert_eq!(count, 6);
        for k in 0..count {
            let entry = &ico[6 + (16 * k)..22 + (16 * k)];
            let size = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
            let at = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
            assert_eq!(&ico[at..at + 8], b"\x89PNG\r\n\x1a\n");
            assert!(at + size <= ico.len());
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    #[test]
    fn linux_gets_a_mime_type_and_a_desktop_entry() {
        use super::platform::{exec_quote, write};
        use std::path::Path;
        assert_eq!(exec_quote(Path::new("/home/a b/lore")), "\"/home/a b/lore\"");
        assert_eq!(exec_quote(Path::new("/x/$100%\\y")), "\"/x/\\\\$100%%\\\\\\\\y\"");
        let base = std::env::temp_dir().join(format!("lore-filetype-{}", std::process::id()));
        write(&base, Path::new("/opt/lo re/lore")).unwrap();
        let mime = std::fs::read_to_string(base.join("mime/packages/lore-macro.xml")).unwrap();
        assert!(mime.contains("<glob pattern=\"*.lore\"/>") && mime.contains("type=\"application/x-lore\""));
        let desktop = std::fs::read_to_string(base.join("applications/lore-macro.desktop")).unwrap();
        assert!(desktop.contains("Exec=\"/opt/lo re/lore\" open %f\n"));
        assert!(desktop.contains("MimeType=application/x-lore;\n"));
        let _ = std::fs::remove_dir_all(&base);
    }

    /// The opener app builds, says it owns .lore files, and its signature holds. It is built in a scratch
    /// folder and not registered, so this leaves the Mac as it was.
    #[cfg(target_os = "macos")]
    #[test]
    fn macos_gets_an_opener_app() {
        let dir = std::env::temp_dir().join(format!("lore-filetype-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let app = dir.join("Lore opener.app");
        super::platform::build(&app, std::path::Path::new("/Applications/Lo \"re\".app/Contents/MacOS/lore")).unwrap();
        let plist = app.join("Contents/Info.plist");
        let read = |key: &str| {
            let out = std::process::Command::new("plutil").args(["-extract", key, "json", "-o", "-"]).arg(&plist).output().unwrap();
            String::from_utf8_lossy(&out.stdout).into_owned()
        };
        assert!(read("CFBundleDocumentTypes").contains("dev.pirxcy.lore.macro"));
        assert!(read("UTExportedTypeDeclarations").contains("lore"));
        // plutil writes JSON only for a list or a dictionary, so the plain string is read raw.
        let id = std::process::Command::new("plutil").args(["-extract", "CFBundleIdentifier", "raw", "-o", "-"]).arg(&plist).output().unwrap();
        assert!(String::from_utf8_lossy(&id.stdout).contains("dev.pirxcy.lore.opener"));
        let verify = std::process::Command::new("codesign").args(["--verify", "--deep", "--strict"]).arg(&app).output().unwrap();
        assert!(verify.status.success(), "{}", String::from_utf8_lossy(&verify.stderr));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
