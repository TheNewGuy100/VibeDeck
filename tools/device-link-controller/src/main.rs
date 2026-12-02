//! A controller of the device link on the command line.
//!
//!   pair "<code>" [--name <device name>]   pair with the host whose QR text this is
//!   watch                                  follow what the host plays, with a heartbeat
//!   play | pause
//!   next | previous                        for the item that is playing now
//!   volume <0-100> [--muted]
//!   queue                                  show the part of the queue the host sends
//!   play-item <n> | remove <n> | move <n> <to>   items of the queue, by the numbers `queue` shows
//!   forget                                 delete this controller's keys
//!
//! The host is found by mDNS (`_vibedeck-link._tcp`), by the key it showed at pairing. State is kept in
//! `controller-state.json` in the current folder: a test tool, its keys are not protected.
#![allow(dead_code)]

mod device_link {
    #[path = "../../../../src-tauri/src/device_link/client.rs"]
    pub mod client;
    #[path = "../../../../src-tauri/src/device_link/pairing.rs"]
    pub mod pairing;
    #[path = "../../../../src-tauri/src/device_link/protocol.rs"]
    pub mod protocol;
    #[path = "../../../../src-tauri/src/device_link/session.rs"]
    pub mod session;
    #[path = "../../../../src-tauri/src/device_link/wire.rs"]
    pub mod wire;
}

use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use device_link::client::Client;
use device_link::pairing::Offer;
use device_link::protocol::{Command, Outgoing, PlayerState};
use device_link::session::{Identity, PublicKey};
use mdns_sd::{ServiceDaemon, ServiceEvent};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, SocketAddr};
use std::time::{Duration, Instant};

const SERVICE: &str = "_vibedeck-link._tcp.local.";
const STATE_FILE: &str = "controller-state.json";
const TIMEOUT: Duration = Duration::from_secs(5);
/// A little under the host's nine seconds of silence, three beats.
const HEARTBEAT: Duration = Duration::from_secs(3);

#[derive(Serialize, Deserialize)]
struct Saved {
    private_key: String,
    host_key: String,
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match run(&args) {
        Ok(()) => 0,
        Err(message) => {
            eprintln!("{message}");
            1
        }
    };
    std::process::exit(code);
}

fn run(args: &[String]) -> Result<(), String> {
    let word = args.first().map(String::as_str).unwrap_or("");
    match word {
        "pair" => pair(args),
        "forget" => {
            let _ = std::fs::remove_file(STATE_FILE);
            println!("forgotten");
            Ok(())
        }
        "watch" => watch(),
        "play" => command(Command::Play),
        "pause" => command(Command::Pause),
        "next" | "previous" => {
            let (mut client, _) = connect()?;
            let track_id = current_track(&mut client)?;
            let command = if word == "next" { Command::Next { track_id } } else { Command::Previous { track_id } };
            answer(client.request(&command))
        }
        "queue" => {
            let (mut client, _) = connect()?;
            let state = next_state(&mut client)?;
            show(&state);
            for (offset, item) in state.queue.iter().enumerate() {
                let position = state.queue_start as usize + offset;
                let mark = if position as i64 == state.queue_index { ">" } else { " " };
                println!("{mark} {:>3}. {} - {}", position + 1, item.artist, item.title);
            }
            Ok(())
        }
        "play-item" | "remove" | "move" => {
            let number = |at: usize| args.get(at).and_then(|v| v.parse::<u32>().ok()).filter(|n| *n >= 1).map(|n| n - 1);
            let position = number(1).ok_or("give the number of the item, as `queue` shows it")?;
            let (mut client, _) = connect()?;
            let state = next_state(&mut client)?;
            let track_id = state
                .queue
                .get((position as usize).wrapping_sub(state.queue_start as usize))
                .map(|item| item.id.clone())
                .ok_or("that item is not in the part of the queue the host sends")?;
            let command = match word {
                "play-item" => Command::PlayItem { position, track_id },
                "remove" => Command::RemoveItem { position, track_id },
                _ => Command::MoveItem { position, track_id, to: number(2).ok_or("move wants the place to go to")? },
            };
            answer(client.request(&command))
        }
        "volume" => {
            let level: u8 = args.get(1).and_then(|v| v.parse().ok()).filter(|v| *v <= 100).ok_or("volume wants a number from 0 to 100")?;
            command(Command::SetVolume { level, muted: args.iter().any(|a| a == "--muted") })
        }
        _ => Err("pair \"<code>\" | watch | play | pause | next | previous | volume <0-100> [--muted] | queue | play-item <n> | remove <n> | move <n> <to> | forget".into()),
    }
}

fn device_name(args: &[String]) -> String {
    args.windows(2)
        .find(|w| w[0] == "--name")
        .map(|w| w[1].clone())
        .or_else(|| std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).ok())
        .unwrap_or_else(|| "controller".into())
}

fn pair(args: &[String]) -> Result<(), String> {
    let offer = args.get(1).and_then(|text| Offer::decode(text)).ok_or("that is not a code of this version")?;
    let identity = Identity::generate().map_err(|_| "could not make keys")?;
    let mut last = String::from("no address answered");
    for ip in &offer.addresses {
        let addr = SocketAddr::new(*ip, offer.port);
        println!("pairing with {addr}; confirm on the host's screen...");
        // The owner has a minute to say yes.
        match Client::pair(addr, &identity, &offer.secret, &device_name(args), Duration::from_secs(70)) {
            Ok((_, host_key)) => {
                let saved = Saved { private_key: URL_SAFE_NO_PAD.encode(identity.private_bytes()), host_key: URL_SAFE_NO_PAD.encode(host_key) };
                std::fs::write(STATE_FILE, serde_json::to_string_pretty(&saved).unwrap_or_default()).map_err(|e| e.to_string())?;
                println!("paired, host key {}", &saved.host_key[..8]);
                return Ok(());
            }
            Err(error) => last = format!("{addr}: {error:?}"),
        }
    }
    Err(format!("pairing failed ({last})"))
}

fn load() -> Result<(Identity, PublicKey), String> {
    let text = std::fs::read_to_string(STATE_FILE).map_err(|_| "not paired: run pair first")?;
    let saved: Saved = serde_json::from_str(&text).map_err(|_| "controller-state.json is broken")?;
    let private = URL_SAFE_NO_PAD.decode(saved.private_key).map_err(|_| "bad key")?;
    let host: PublicKey = URL_SAFE_NO_PAD.decode(saved.host_key).ok().and_then(|k| k.try_into().ok()).ok_or("bad host key")?;
    Ok((Identity::from_private(&private).map_err(|_| "bad key")?, host))
}

/// Finds the host that shows `host_key` in its announcement.
fn discover(host_key: &PublicKey) -> Result<SocketAddr, String> {
    let wanted = URL_SAFE_NO_PAD.encode(host_key);
    let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
    let receiver = daemon.browse(SERVICE).map_err(|e| e.to_string())?;
    let started = Instant::now();
    let found = loop {
        let Some(left) = Duration::from_secs(8).checked_sub(started.elapsed()) else { break None };
        match receiver.recv_timeout(left) {
            Ok(ServiceEvent::ServiceResolved(info)) if info.get_property_val_str("k") == Some(wanted.as_str()) => {
                let ip = info.get_addresses().iter().map(|a| a.to_ip_addr()).find(IpAddr::is_ipv4);
                break ip.map(|ip| SocketAddr::new(ip, info.get_port()));
            }
            Ok(_) => {}
            Err(_) => break None,
        }
    };
    let _ = daemon.shutdown();
    found.ok_or_else(|| "the host was not found on the network (is it on, with the link started?)".to_string())
}

fn connect() -> Result<(Client, PublicKey), String> {
    let (identity, host_key) = load()?;
    let addr = discover(&host_key)?;
    let (client, seen) = Client::reconnect(addr, &identity, TIMEOUT).map_err(|e| format!("could not connect to {addr}: {e:?}"))?;
    if seen != host_key {
        return Err("the host at that address is not the one that was paired: refusing".into());
    }
    Ok((client, seen))
}

fn show(state: &PlayerState) {
    let song = state.track.as_ref().map(|t| format!("{} - {}", t.artist, t.title)).unwrap_or_else(|| "nothing".into());
    println!(
        "[rev {}] {} {} at {:.0}s, volume {}%{}, item {} of {}",
        state.revision,
        if state.is_playing { "playing" } else { "paused" },
        song,
        state.position_seconds,
        state.volume_level,
        if state.muted { " (muted)" } else { "" },
        state.queue_index + 1,
        state.queue_len
    );
}

fn next_state(client: &mut Client) -> Result<PlayerState, String> {
    loop {
        if let Outgoing::State { state } = client.next_message().map_err(|e| format!("{e:?}"))? {
            return Ok(state);
        }
    }
}

fn current_track(client: &mut Client) -> Result<String, String> {
    loop {
        match client.next_message().map_err(|e| format!("{e:?}"))? {
            Outgoing::State { state } => {
                show(&state);
                return state.track.map(|t| t.id).ok_or_else(|| "nothing is playing".to_string());
            }
            _ => {}
        }
    }
}

fn answer(result: Result<Outgoing, device_link::session::LinkError>) -> Result<(), String> {
    match result.map_err(|e| format!("{e:?}"))? {
        Outgoing::Response { accepted: true, .. } => {
            println!("accepted");
            Ok(())
        }
        Outgoing::Response { refusal, .. } => Err(format!("refused: {refusal:?}")),
        other => Err(format!("unexpected {other:?}")),
    }
}

fn command(command: Command) -> Result<(), String> {
    let (mut client, _) = connect()?;
    answer(client.request(&command))
}

fn watch() -> Result<(), String> {
    let (mut client, _) = connect()?;
    println!("connected; Ctrl+C to leave");
    let mut next_beat = Instant::now() + HEARTBEAT;
    loop {
        // Reads wait at most the timeout of the connection; the beat goes out between messages.
        if Instant::now() >= next_beat {
            client.ping().map_err(|e| format!("the host stopped answering ({e:?})"))?;
            next_beat = Instant::now() + HEARTBEAT;
        }
        match client.next_message() {
            Ok(Outgoing::State { state }) => show(&state),
            Ok(_) => {}
            Err(device_link::session::LinkError::Io) => {} // quiet: time for a beat
            Err(error) => return Err(format!("the connection ended ({error:?})")),
        }
    }
}
