//! Keeping to one window. Two copies would each watch the keys and fire every macro twice, so a second start
//! hands over to the first, as rbxcache does.
//!
//! The first copy listens on a loopback port. A later copy that finds the port taken asks whoever holds it to
//! show its window, sends the path of the `.lore` file it was started with (if any), and exits when the answer
//! is the one this app gives. Any other answer means another program has the port; the window then starts
//! anyway, without listening.
//!
//! The port follows from where Lore keeps its data, so two people on one computer, or a test copy pointed at
//! other data with `LORE_DATA`, do not shut each other out.
//!
//! What is risky: nothing checks who is connecting, so any program on the computer can make the window come
//! forward or offer it a file. A macro from a file arrives switched off, like a pasted one.
//!
//! Know before changing it: the port, the hash and the two messages have to stay the same in every version, or
//! a new copy will not find an older window still running and both will fire.

use std::io::{Read, Write};
use std::net::{Ipv4Addr, SocketAddr, TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::time::Duration;

const FIRST_PORT: u16 = 45_000;
const PORTS: u64 = 2_000;
const ASK: &[u8] = b"lore show\n";
const ANSWER: &[u8] = b"lore shown\n";

fn address() -> SocketAddr {
    let data = std::env::var_os("LORE_DATA").map(PathBuf::from).or_else(|| eframe::storage_dir("Lore")).unwrap_or_default();
    // FNV-1a: the same place has to give the same port in every copy and every version.
    let hash = data.to_string_lossy().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| (hash ^ byte as u64).wrapping_mul(0x0000_0100_0000_01b3));
    SocketAddr::from((Ipv4Addr::LOCALHOST, FIRST_PORT + (hash % PORTS) as u16))
}

pub enum Claim {
    /// This is the only copy. The listener goes to [`listen`].
    First(TcpListener),
    /// Another copy is running and has been asked to show its window.
    Second,
    /// Something else holds the port, so copies cannot be told apart.
    Unknown,
}

/// Finds out whether another copy is running, asking it to come forward (and open `file`, if given) if so.
pub fn claim(file: Option<&Path>) -> Claim {
    match TcpListener::bind(address()) {
        Ok(listener) => Claim::First(listener),
        Err(_) => match ask(file) {
            Some(()) => Claim::Second,
            None => Claim::Unknown,
        },
    }
}

fn ask(file: Option<&Path>) -> Option<()> {
    let mut stream = TcpStream::connect_timeout(&address(), Duration::from_secs(1)).ok()?;
    stream.set_read_timeout(Some(Duration::from_secs(2))).ok()?;
    stream.write_all(ASK).ok()?;
    let mut answer = [0u8; ANSWER.len()];
    stream.read_exact(&mut answer).ok()?;
    if let (true, Some(file)) = (answer == ANSWER, file) {
        // The stream closing after it marks its end.
        let _ = stream.write_all(file.to_string_lossy().as_bytes());
    }
    (answer == ANSWER).then_some(())
}

/// Answers later copies for as long as the app runs. Each one that asks sends a message on `shown`, with the
/// file it was started to open if any, after which `wake` is called.
pub fn listen(listener: TcpListener, shown: Sender<Option<PathBuf>>, wake: impl Fn() + Send + 'static) {
    std::thread::spawn(move || {
        for mut stream in listener.incoming().flatten() {
            let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
            let mut asked = [0u8; ASK.len()];
            if stream.read_exact(&mut asked).is_ok() && asked == ASK {
                let _ = stream.write_all(ANSWER);
                let mut file = String::new();
                let _ = stream.take(32 * 1024).read_to_string(&mut file);
                if shown.send(Some(PathBuf::from(file)).filter(|f| !f.as_os_str().is_empty())).is_err() {
                    return;
                }
                wake();
            }
        }
    });
}
