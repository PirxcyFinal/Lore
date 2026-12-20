//! Lore's API (lore-api, at lore.pirxcy.dev): client status, Discovery, logging in with Discord, and publishing.
//!
//! Logging in goes through the player's browser: Lore listens on a free port on 127.0.0.1, opens the API's login
//! page, and Discord sends the browser back to that port with a one-time code, which Lore swaps for a token.
//! Every call here blocks, so the window makes them on threads of their own.

use crate::lang::tr;
use crate::macros::Macro;
use serde::{Deserialize, Serialize};
use std::io::{BufRead, BufReader, Write};
use std::net::TcpListener;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

/// Who is logged in: their token for the API, and the name and Discord profile picture Discovery shows for them.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Login {
    pub token: String,
    pub name: String,
    #[serde(default)]
    pub avatar: String,
    /// Their Discord ID, which is how Lore knows which macros in Discovery are theirs.
    #[serde(default)]
    pub id: String,
    /// Whether the API counts them as an admin, who can change or take down anyone's macro in Discovery.
    #[serde(default)]
    pub admin: bool,
}

/// Where Discord keeps profile pictures: the only place Lore fetches one from, so a macro can't send it elsewhere.
const PICTURES: &str = "https://cdn.discordapp.com/";

/// Why a call came to nothing.
#[derive(Debug, PartialEq)]
pub enum Failed {
    /// The token is no longer any good: the player has to log in again.
    LoggedOut,
    Said(String),
}

/// How long a login waits for the player to finish in the browser.
const LOGIN_WAIT: Duration = Duration::from_secs(300);

/// LORE_API points a test copy at another server. Its unversioned routes are kept for Lore 1.0.
fn base() -> String {
    let server = std::env::var("LORE_API").unwrap_or_else(|_| "https://lore.pirxcy.dev".into());
    format!("{}/v1", server.trim_end_matches('/'))
}

fn agent() -> ureq::Agent {
    // Statuses come back as they are, so the API's own explanation can be shown.
    ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(10))).http_status_as_error(false).build().into()
}

/// The body of an answer, or what went wrong: the API says why in `message`.
fn answer(sent: Result<ureq::http::Response<ureq::Body>, ureq::Error>) -> Result<String, Failed> {
    let mut got = sent.map_err(|why| Failed::Said(tr!("Could not reach Lore's API: {why}", why)))?;
    let status = got.status().as_u16();
    let body = got.body_mut().read_to_string().map_err(|why| Failed::Said(tr!("Lore's API sent something unreadable: {why}", why)))?;
    match status {
        200..=299 => Ok(body),
        401 => Err(Failed::LoggedOut),
        _ => {
            let said = serde_json::from_str::<serde_json::Value>(&body).ok().and_then(|v| v["message"].as_str().map(str::to_owned));
            Err(Failed::Said(said.unwrap_or_else(|| tr!("Lore's API answered {status}", status))))
        }
    }
}

fn read<T: serde::de::DeserializeOwned>(body: &str) -> Result<T, Failed> {
    serde_json::from_str(body).map_err(|why| Failed::Said(tr!("Lore's API sent something unreadable: {why}", why)))
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq)]
pub struct ClientStatus {
    latest_version: Option<String>,
    pub announcement: Option<String>,
    pub macros_disabled: bool,
}

impl ClientStatus {
    /// Only stable releases are listed. The API gives us a version, not a URL to trust.
    pub fn update_for(&self, installed: &str) -> Option<&str> {
        let latest = self.latest_version.as_deref()?;
        (release_version(latest)? > release_version(installed)?).then_some(latest)
    }
}

pub(crate) fn release_version(version: &str) -> Option<[u32; 3]> {
    let mut parts = version.splitn(3, '.');
    let number = |part: &str| {
        if part.bytes().all(|b| b.is_ascii_digit()) && (!part.starts_with('0') || part == "0") { part.parse().ok() } else { None }
    };
    Some([number(parts.next()?)?, number(parts.next()?)?, number(parts.next()?)?])
}

pub const RELEASES: &str = "https://github.com/PirxcyFinal/Lore/releases";

/// A failed check is not an all-clear. Keep the last status until the API gives us another.
pub fn client_status() -> Option<ClientStatus> {
    read_client_status(&base())
}

fn read_client_status(base: &str) -> Option<ClientStatus> {
    let agent: ureq::Agent = ureq::Agent::config_builder().timeout_global(Some(Duration::from_secs(5))).max_redirects(0).build().into();
    let mut reply = agent.get(format!("{base}/client-status")).call().ok()?;
    if reply.status() != 200 {
        return None;
    }
    serde_json::from_slice(&reply.body_mut().with_config().limit(8192).read_to_vec().ok()?).ok()
}

/// Discovery's online list. One that breaks Lore's rules (an older server, say), or that this copy of Lore cannot
/// read (a kind of step added since), is left out rather than losing the rest.
pub fn list() -> Result<Vec<Macro>, Failed> {
    let all: Vec<serde_json::Value> = read(&answer(agent().get(format!("{}/macros", base())).call())?)?;
    let read = all.into_iter().filter_map(|m| serde_json::from_value::<Macro>(m).ok());
    Ok(read.filter(|m| m.check().is_ok() && m.trigger.is_empty()).collect())
}

/// Tells Discovery a macro was added to someone's library, and gives its count, which goes up once per address.
pub fn downloaded(id: u64) -> Result<u64, Failed> {
    let said: serde_json::Value = read(&answer(agent().post(format!("{}/macros/{id}/download", base())).send_empty())?)?;
    said["downloads"].as_u64().ok_or_else(|| Failed::Said(tr!("Lore's API did not give a count").into()))
}

/// Puts a macro in Discovery under the logged-in player's name; one of theirs with the same name is replaced.
pub fn publish(token: &str, m: &Macro) -> Result<Macro, Failed> {
    let sent = agent().post(format!("{}/macros", base())).header("authorization", format!("Bearer {token}")).content_type("application/json");
    read(&answer(sent.send(m.shared()))?)
}

/// Who the token's owner is now, as they may have changed their name or picture on Discord. The token isn't in it.
pub fn me(token: &str) -> Result<Login, Failed> {
    let me: serde_json::Value = read(&answer(agent().get(format!("{}/me", base())).header("authorization", format!("Bearer {token}")).call())?)?;
    who(String::new(), &me)
}

/// A login from the user the API describes.
fn who(token: String, user: &serde_json::Value) -> Result<Login, Failed> {
    let (Some(name), Some(id)) = (user["name"].as_str(), user["id"].as_str()) else {
        return Err(Failed::Said(tr!("Lore's API did not say who you are").into()));
    };
    let (avatar, admin) = (user["avatar"].as_str().unwrap_or_default().into(), user["admin"].as_bool().unwrap_or_default());
    Ok(Login { token, name: name.into(), avatar, id: id.into(), admin })
}

/// Changes a macro in Discovery in place: one of the player's own, or anyone's for an admin. Its author stays.
pub fn change(token: &str, id: u64, m: &Macro) -> Result<Macro, Failed> {
    let sent = agent().put(format!("{}/macros/{id}", base())).header("authorization", format!("Bearer {token}")).content_type("application/json");
    read(&answer(sent.send(m.shared()))?)
}

/// Takes a macro out of Discovery: one of the player's own, or anyone's for an admin.
pub fn remove(token: &str, id: u64) -> Result<(), Failed> {
    answer(agent().delete(format!("{}/macros/{id}", base())).header("authorization", format!("Bearer {token}")).call()).map(drop)
}

/// A profile picture, as RGBA pixels `size` across and cut to a circle. None if it isn't Discord's, or can't be had.
pub fn picture(url: &str, size: u32) -> Option<Vec<u8>> {
    if !url.starts_with(PICTURES) {
        return None;
    }
    let bytes = agent().get(url).call().ok().filter(|got| got.status() == 200)?.body_mut().read_to_vec().ok()?;
    let image = image::load_from_memory(&bytes).ok()?.resize_exact(size, size, image::imageops::FilterType::Triangle).to_rgba8();
    Some(round(image.into_raw(), size))
}

/// Cuts a square picture to a circle, with an edge a pixel soft so it isn't jagged.
pub fn round(mut rgba: Vec<u8>, size: u32) -> Vec<u8> {
    let r = size as f32 / 2.0;
    for (i, pixel) in rgba.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let (x, y) = ((i as u32 % size) as f32 + 0.5 - r, (i as u32 / size) as f32 + 0.5 - r);
        let inside = (r - (x * x + y * y).sqrt()).clamp(0.0, 1.0);
        pixel[3] = (pixel[3] as f32 * inside) as u8;
    }
    rgba
}

/// Ends the session on the server too, so the token is no use to anyone who finds it later.
pub fn log_out(token: &str) {
    let _ = agent().post(format!("{}/auth/logout", base())).header("authorization", format!("Bearer {token}")).send_empty();
}

/// Logs in through the browser, which `open` is handed the address to show. Gives up when `cancel` is set or
/// after five minutes.
pub fn log_in(open: impl FnOnce(&str) -> std::io::Result<()>, cancel: &AtomicBool) -> Result<Login, Failed> {
    let fail = |what: &str, e: std::io::Error| Failed::Said(format!("{what}: {e}"));
    let wait = tr!("Could not wait for the browser");
    let listener = TcpListener::bind("127.0.0.1:0").map_err(|e| fail(wait, e))?;
    let port = listener.local_addr().map_err(|e| fail(wait, e))?.port();
    // Polled, so a cancel or the time running out is noticed.
    listener.set_nonblocking(true).map_err(|e| fail(wait, e))?;
    open(&format!("{}/auth/login?port={port}", base())).map_err(|e| fail(tr!("Could not open the browser"), e))?;
    let until = Instant::now() + LOGIN_WAIT;
    let code = loop {
        if cancel.load(Ordering::Relaxed) {
            return Err(Failed::Said(tr!("Login cancelled.").into()));
        }
        match listener.accept() {
            Ok((mut stream, _)) => {
                // On Windows the connection takes the listener's non-blocking from it.
                let _ = stream.set_nonblocking(false);
                let _ = stream.set_read_timeout(Some(Duration::from_secs(5)));
                let mut line = String::new();
                let _ = BufReader::new(&stream).read_line(&mut line);
                // Anything else (the browser asking for an icon, say) gets told off and the wait goes on.
                let code = code_in(&line);
                let said = if code.is_some() { tr!("Logged in. You can close this tab and go back to Lore.") } else { tr!("Nothing here.") };
                let page = format!(
                    "<!doctype html><meta charset=utf-8><title>Lore</title><body style=\"background:#000;color:#fff;font:18px system-ui;\
                     display:grid;place-items:center;height:90vh\">{said}</body>"
                );
                let status = if code.is_some() { "200 OK" } else { "404 Not Found" };
                let _ = write!(
                    stream,
                    "HTTP/1.1 {status}\r\ncontent-type: text/html\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{page}",
                    page.len()
                );
                if let Some(code) = code {
                    break code;
                }
            }
            Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                if Instant::now() > until {
                    return Err(Failed::Said(tr!("The login took too long. Try again.").into()));
                }
                std::thread::sleep(Duration::from_millis(100));
            }
            Err(e) => return Err(fail(wait, e)),
        }
    };
    let swapped =
        agent().post(format!("{}/auth/token", base())).content_type("application/json").send(serde_json::json!({ "code": code }).to_string());
    let given: serde_json::Value = read(&answer(swapped)?)?;
    let token = given["token"].as_str().ok_or_else(|| Failed::Said(tr!("Lore's API did not hand over a login").into()))?;
    who(token.into(), &given["user"])
}

/// The one-time code in the request the browser makes when Discord sends it back: `GET /login?code=... HTTP/1.1`.
fn code_in(request: &str) -> Option<String> {
    let target = request.strip_prefix("GET /login?")?.split(' ').next()?;
    let code = target.split('&').find_map(|pair| pair.strip_prefix("code="))?;
    // The API's codes are URL-safe base64; anything else did not come from it.
    (!code.is_empty() && code.len() <= 100 && code.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')).then(|| code.into())
}

/// Opens an address in the player's own browser.
pub fn open_in_browser(url: &str) -> std::io::Result<()> {
    #[cfg(windows)]
    let mut command = {
        // Not `cmd /c start`, which would read the address as more of the command.
        let mut c = std::process::Command::new("rundll32");
        c.args(["url.dll,FileProtocolHandler", url]);
        c
    };
    #[cfg(target_os = "macos")]
    let mut command = {
        let mut c = std::process::Command::new("open");
        c.arg(url);
        c
    };
    #[cfg(all(unix, not(target_os = "macos")))]
    let mut command = {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(url);
        c
    };
    command.spawn().map(drop)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn update_links_are_for_newer_numeric_releases_only() {
        for (latest, installed, expected) in [
            ("1.10.0", "1.9.9", Some("1.10.0")),
            ("1.10.0", "1.10.0", None),
            ("1.9.9", "1.10.0", None),
            ("2.0.0-rc.1", "1.0.0", None),
            ("2.0.0/elsewhere", "1.0.0", None),
            ("2.00.0", "1.0.0", None),
            ("2.+0.0", "1.0.0", None),
        ] {
            let status = ClientStatus { latest_version: Some(latest.into()), ..Default::default() };
            assert_eq!(status.update_for(installed), expected);
        }
    }

    #[test]
    fn client_status_requires_a_valid_success_response() {
        let get = |status: &str, body: &str| {
            let listener = TcpListener::bind("127.0.0.1:0").unwrap();
            let addr = listener.local_addr().unwrap();
            std::thread::scope(|scope| {
                let server = scope.spawn(move || {
                    let (mut stream, _) = listener.accept().unwrap();
                    let mut request = BufReader::new(&mut stream);
                    let mut line = String::new();
                    request.read_line(&mut line).unwrap();
                    assert_eq!(line.trim_end(), "GET /client-status HTTP/1.1");
                    while request.read_line(&mut String::new()).unwrap() > 2 {}
                    write!(request.get_mut(), "HTTP/1.1 {status}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}", body.len()).unwrap();
                });
                let read = read_client_status(&format!("http://{addr}"));
                server.join().unwrap();
                read
            })
        };
        let paused = r#"{"latest_version":"2.0.0","announcement":"Maintenance","macros_disabled":true}"#;
        let status = get("200 OK", paused).unwrap();
        assert!(status.macros_disabled);
        assert_eq!(status.announcement.as_deref(), Some("Maintenance"));
        assert_eq!(status.update_for("1.0.0"), Some("2.0.0"));
        assert!(get("404 Not Found", paused).is_none());
        assert!(get("200 OK", r#"{"announcement":null}"#).is_none());
        assert!(get("200 OK", &format!("{paused}{}", " ".repeat(8192))).is_none());
        assert_eq!(get("200 OK", r#"{"macros_disabled":false}"#), Some(ClientStatus::default()));
    }

    #[test]
    fn a_picture_comes_only_from_discord_and_is_cut_round() {
        assert_eq!(picture("https://example.com/me.png", 32), None);
        assert_eq!(picture("https://cdn.discordapp.com.example.com/me.png", 32), None);
        let rgba = round(vec![255; 8 * 8 * 4], 8);
        // A corner is gone, the middle stays.
        assert_eq!((rgba[3], rgba[(4 * 8 + 4) * 4 + 3]), (0, 255));
    }

    #[test]
    fn only_the_apis_code_is_taken_from_the_browser() {
        assert_eq!(code_in("GET /login?code=Ab-_9 HTTP/1.1\r\n").as_deref(), Some("Ab-_9"));
        assert_eq!(code_in("GET /login?x=1&code=abc HTTP/1.1").as_deref(), Some("abc"));
        assert_eq!(code_in("GET /favicon.ico HTTP/1.1"), None);
        assert_eq!(code_in("GET /login?code=<script> HTTP/1.1"), None);
        assert_eq!(code_in("POST /login?code=abc HTTP/1.1"), None);
        assert_eq!(code_in("GET /login?code= HTTP/1.1"), None);
    }

    #[test]
    #[ignore = "reaches lore.pirxcy.dev"]
    fn the_live_list_is_read() {
        list().unwrap();
    }

    /// Against a lore-api running at LORE_API, with LORE_CODE a login code put in its database by hand (as
    /// Discord can't be clicked through in a test), and its Discord ID in LORE_ADMINS. Logs in, publishes, changes, lists,
    /// and logs out.
    #[test]
    #[ignore = "needs a lore-api running at LORE_API and a login code in LORE_CODE"]
    fn logs_in_publishes_and_lists_against_a_running_api() {
        let code = std::env::var("LORE_CODE").unwrap();
        // In place of the browser: the API's login page would end up sending it here.
        let browser = |url: &str| {
            let port = url.rsplit_once("port=").unwrap().1.to_owned();
            std::thread::spawn(move || ureq::get(format!("http://127.0.0.1:{port}/login?code={code}")).call().map(drop));
            Ok(())
        };
        let login = log_in(browser, &AtomicBool::new(false)).unwrap();
        assert_eq!(me(&login.token).unwrap(), Login { token: String::new(), ..login.clone() });
        assert!(login.avatar.starts_with(PICTURES));
        let mine = Macro { author: login.name.clone(), ..crate::macros::bundled().remove(0) };
        let published = publish(&login.token, &Macro { name: "Test hop".into(), ..mine }).unwrap();
        assert_eq!((published.name.as_str(), published.author.as_str()), ("Test hop", login.name.as_str()));
        assert!(list().unwrap().iter().any(|m| m.name == "Test hop" && m.author == login.name && m.avatar == login.avatar));
        // Discord's own default picture, which every account without one gets.
        assert_eq!(picture(&login.avatar, 32).map(|rgba| rgba.len()), Some(32 * 32 * 4));
        // The same steps under another name are turned down as a duplicate.
        let copy = Macro { name: "Test hop again".into(), ..published.clone() };
        assert!(
            matches!(publish(&login.token, &copy), Err(Failed::Said(why)) if why.contains("already in Discovery")),
            "{:?}",
            publish(&login.token, &copy)
        );
        let bad = Macro { steps: vec![], ..published.clone() };
        // Adding it counts once from here, however often.
        assert_eq!((downloaded(published.id.unwrap()), downloaded(published.id.unwrap())), (Ok(1), Ok(1)));
        assert!(list().unwrap().iter().any(|m| m.name == "Test hop" && m.downloads == 1 && m.updated > 0));
        // The test server counts this login as an admin. Changed in place, a macro keeps its number and downloads.
        assert!(login.admin);
        let changed = change(&login.token, published.id.unwrap(), &Macro { description: "Changed".into(), ..published.clone() }).unwrap();
        assert_eq!((changed.id, changed.downloads, changed.description.as_str()), (published.id, 1, "Changed"));
        assert!(matches!(change(&login.token, 999_999, &published), Err(Failed::Said(_))));
        // Its author can take it down, and then it's gone from the list.
        assert_eq!(published.author_id, login.id);
        remove(&login.token, published.id.unwrap()).unwrap();
        assert!(!list().unwrap().iter().any(|m| m.name == "Test hop"));
        assert!(matches!(remove(&login.token, published.id.unwrap()), Err(Failed::Said(_))));
        assert!(matches!(publish(&login.token, &bad), Err(Failed::Said(why)) if why.contains("steps")));
        log_out(&login.token);
        assert_eq!(me(&login.token), Err(Failed::LoggedOut));
        assert_eq!(publish(&login.token, &published).unwrap_err(), Failed::LoggedOut);
    }
}
