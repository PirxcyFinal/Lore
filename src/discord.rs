//! Shows Lore on the player's Discord profile. The Discord app listens on a local pipe; Lore says who it is and
//! then what to show. Nothing goes over the network from here, and with Discord closed nothing happens at all.

use crate::lang::tr;
use serde_json::{Value, json};
use std::io::{self, Read, Write};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The application Lore is registered as with Discord. It is public: it only names the app.
const APP: &str = "1583461748097286289";

#[cfg(windows)]
type Pipe = std::fs::File;
#[cfg(unix)]
type Pipe = std::os::unix::net::UnixStream;

/// How many macros are on, and how many there are.
type Count = (usize, usize);

pub struct Discord(mpsc::Sender<Option<Count>>);

impl Discord {
    /// Starts the thread that talks to Discord. It does nothing until it is given something to show.
    pub fn start() -> Discord {
        let (said, heard) = mpsc::channel();
        std::thread::spawn(move || run(&heard));
        Discord(said)
    }

    /// What the profile shows: how many of the macros are on, or nothing.
    pub fn show(&self, count: Option<Count>) {
        let _ = self.0.send(count);
    }
}

fn run(heard: &mpsc::Receiver<Option<Count>>) {
    let since = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_secs());
    let (mut want, mut pipe) = (None, None);
    loop {
        // A change wakes it. So does the clock: Discord may have been opened, or closed and opened, since.
        match heard.recv_timeout(Duration::from_secs(15)) {
            Ok(next) => want = next,
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        // Only the latest of several quick changes is worth sending.
        want = heard.try_iter().last().unwrap_or(want);
        let Some(count) = want else {
            // Letting go of the pipe takes the status down.
            pipe = None;
            continue;
        };
        if pipe.is_none() {
            pipe = connect();
        }
        let Some(open) = &mut pipe else { continue };
        if send(open, 1, &activity(count, since)).is_err() {
            pipe = None;
        }
        // Discord takes five updates in twenty seconds and drops the rest.
        std::thread::sleep(Duration::from_secs(4));
    }
}

/// Finds Discord's pipe and tells it which application this is.
fn connect() -> Option<Pipe> {
    #[cfg(windows)]
    let open = |n: u8| std::fs::OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\discord-ipc-{n}")).ok();
    #[cfg(unix)]
    let open = |n: u8| {
        let given = ["XDG_RUNTIME_DIR", "TMPDIR", "TMP", "TEMP"].into_iter().filter_map(std::env::var_os);
        let folders: Vec<std::path::PathBuf> = given.chain(["/tmp".into()]).map(Into::into).collect();
        // Discord from Flatpak or Snap keeps its pipe one folder down.
        let places = ["", "app/com.discordapp.Discord", "snap.discord"];
        let files = folders.iter().flat_map(|folder| places.map(|place| folder.join(place).join(format!("discord-ipc-{n}"))));
        files.into_iter().find_map(|file| Pipe::connect(file).ok())
    };
    let mut pipe = (0..10).find_map(open)?;
    send(&mut pipe, 0, &json!({ "v": 1, "client_id": APP })).ok()?;
    Some(pipe)
}

/// Sends one message and reads Discord's answer to it, which is an error when Discord turned it down.
// shortcut: waits for the answer with no time limit, so something else holding the pipe would stall this thread
// (never the window); give the pipe a timeout if that is ever seen.
fn send(pipe: &mut Pipe, kind: u32, body: &Value) -> io::Result<Value> {
    let body = body.to_string();
    let mut frame = Vec::with_capacity(8 + body.len());
    frame.extend(kind.to_le_bytes());
    frame.extend((body.len() as u32).to_le_bytes());
    frame.extend(body.as_bytes());
    pipe.write_all(&frame)?;

    let mut head = [0; 8];
    pipe.read_exact(&mut head)?;
    let (kind, length) = (u32::from_le_bytes([head[0], head[1], head[2], head[3]]), u32::from_le_bytes([head[4], head[5], head[6], head[7]]));
    if length > 1 << 20 {
        return Err(io::Error::other("Discord's answer is too long to be one"));
    }
    let mut answer = vec![0; length as usize];
    pipe.read_exact(&mut answer)?;
    let answer: Value = serde_json::from_slice(&answer)?;
    // Kind 2 is Discord closing the pipe, as it does for an application it does not know.
    if kind == 2 || answer["evt"] == "ERROR" { Err(io::Error::other(answer.to_string())) } else { Ok(answer) }
}

fn activity((on, all): Count, since: u64) -> Value {
    const HOME: &str = "https://github.com/PirxcyFinal/Lore";
    let details = match (on, all) {
        (0, _) => tr!("No macros on").to_owned(),
        (1, 1) => tr!("1 macro on").to_owned(),
        _ => tr!("{on} of {all} macros on", on, all),
    };
    json!({
        "cmd": "SET_ACTIVITY",
        // Discord answers with the same mark, and only asks that each message has one.
        "nonce": SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |time| time.as_nanos()).to_string(),
        "args": { "pid": std::process::id(), "activity": {
            "details": details,
            "state": "made by pirxcy",
            "timestamps": { "start": since },
            // The picture and both lines are links, as Discord does not show a person their own button.
            "details_url": HOME,
            "state_url": "https://github.com/PirxcyFinal",
            // Discord leaves out a picture the application has no upload for, so the tick shows once there is one.
            "assets": { "large_image": "lore", "large_text": "Lore", "large_url": HOME, "small_image": "tick", "small_text": "made by pirxcy" },
            "buttons": [{ "label": "Lore", "url": HOME }],
        }},
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_status_counts_the_macros_that_are_on() {
        let said = |on, all| activity((on, all), 7)["args"]["activity"]["details"].as_str().unwrap().to_owned();
        assert_eq!([said(0, 3), said(1, 1), said(1, 3), said(3, 3)], ["No macros on", "1 macro on", "1 of 3 macros on", "3 of 3 macros on"]);
        assert_eq!(activity((2, 2), 7)["args"]["activity"]["timestamps"]["start"], 7);
    }

    /// Puts the status on the Discord profile of whoever runs it, for the eight seconds it takes to look.
    #[test]
    #[ignore = "needs Discord open, and shows on the profile"]
    fn discord_takes_the_status() {
        let mut pipe = connect().expect("Discord is not open, or does not know the application");
        let answer = send(&mut pipe, 1, &activity((2, 5), 1_800_000_000)).expect("Discord turned the status down");
        println!("{answer}");
        assert_eq!(answer["data"]["details"], "2 of 5 macros on");
        assert_eq!(answer["data"]["state_url"], "https://github.com/PirxcyFinal");
        std::thread::sleep(Duration::from_secs(8));
    }
}
