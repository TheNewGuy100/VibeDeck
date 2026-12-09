//! The controller inside the app (the phone, or any VibeDeck that controls another): the keys and the hosts it
//! paired with kept in the app's folder, pairing with a code, and a session that is kept up while it is wanted.
//!
//! The page asks through the `mix_*` commands and hears through the event `mix-remote`:
//!   {kind:"link", status:"connecting"|"connected"|"reconnecting"|"stopped"}
//!   {kind:"state", state:{...}}
//!   {kind:"response", id, accepted, refusal}

use super::client::Client;
use super::pairing::Offer;
use super::protocol::Command;
use super::remote::{run_session, Event, Exit, HEARTBEAT};
use super::session::{short, Identity, LinkError, PublicKey};
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use serde::{Deserialize, Serialize};
use std::net::{IpAddr, SocketAddr};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{Emitter, Manager};

const FILE: &str = "controller.json";
const MAX_HOSTS: usize = 8;
/// To reach an address of a host; an address that does not answer must not hold the others back.
const REACH: Duration = Duration::from_secs(3);
/// The host's owner has a minute to say yes (the host waits as long).
const OWNER_ANSWER: Duration = Duration::from_secs(70);
const BACKOFF: [u64; 5] = [1, 2, 4, 8, 15];
/// Connections in a row that the host closed without a word before the controller takes it as refused.
const GIVE_UP_AFTER: usize = 3;

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SavedHost {
    /// Base64url of the host's public key: what a connection must show.
    pub key: String,
    pub name: String,
    pub addresses: Vec<IpAddr>,
    pub port: u16,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Saved {
    /// The private key of this device, protected by the platform's store, in base64.
    pub identity: Option<String>,
    pub hosts: Vec<SavedHost>,
}

impl Saved {
    /// A host paired again replaces its old record (its address and port may have changed).
    pub fn add_host(&mut self, host: SavedHost) -> bool {
        self.hosts.retain(|known| known.key != host.key);
        if self.hosts.len() >= MAX_HOSTS {
            return false;
        }
        self.hosts.push(host);
        true
    }

    pub fn forget(&mut self, key: &str) -> bool {
        let before = self.hosts.len();
        self.hosts.retain(|known| known.key != key);
        self.hosts.len() != before
    }

    pub fn from_json(text: &str) -> Self {
        serde_json::from_str(text).unwrap_or_default()
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HostRow {
    pub key: String,
    pub name: String,
}

impl From<&SavedHost> for HostRow {
    fn from(host: &SavedHost) -> Self {
        HostRow { key: host.key.clone(), name: host.name.clone() }
    }
}

fn folder(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    app.path().app_data_dir().map(|d| d.join("device-link-remote")).map_err(|e| e.to_string())
}

fn load(dir: &PathBuf) -> Saved {
    std::fs::read_to_string(dir.join(FILE)).map(|t| Saved::from_json(&t)).unwrap_or_default()
}

fn save(dir: &PathBuf, saved: &Saved) -> Result<(), String> {
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(dir.join(FILE), serde_json::to_string(saved).unwrap_or_default()).map_err(|e| e.to_string())
}

/// The key of this device: read from the file, or made and kept on the first use.
fn identity_of(saved: &mut Saved) -> Result<(Identity, bool), String> {
    if let Some(stored) = &saved.identity {
        let bytes = base64::engine::general_purpose::STANDARD.decode(stored).map_err(|e| e.to_string())?;
        let private = crate::protect_data(bytes, true)?;
        if let Ok(identity) = Identity::from_private(&private) {
            return Ok((identity, false));
        }
    }
    let identity = Identity::generate().map_err(|_| "could not make the keys".to_string())?;
    let protected = crate::protect_data(identity.private_bytes().to_vec(), false)?;
    saved.identity = Some(base64::engine::general_purpose::STANDARD.encode(protected));
    Ok((identity, true))
}

fn emit(app: &tauri::AppHandle, payload: serde_json::Value) {
    let _ = app.emit("mix-remote", payload);
}

fn link(app: &tauri::AppHandle, status: &str) {
    emit(app, serde_json::json!({ "kind": "link", "status": status }));
}

// ---- pairing ---------------------------------------------------------------------------------

fn pair_blocking(app: &tauri::AppHandle, code: &str, device_name: &str) -> Result<HostRow, String> {
    let offer = Offer::decode(code.trim()).ok_or_else(|| "bad code".to_string())?;
    let dir = folder(app)?;
    let mut saved = load(&dir);
    let (identity, _) = identity_of(&mut saved)?;
    let mut last = "no address answered".to_string();
    for ip in &offer.addresses {
        let addr = SocketAddr::new(*ip, offer.port);
        match Client::pair_waiting(addr, &identity, &offer.secret, device_name, REACH, OWNER_ANSWER) {
            Ok((_, host_key)) => {
                let key = URL_SAFE_NO_PAD.encode(host_key);
                let host = SavedHost { name: format!("Mix Room {}", short(&host_key)), key, addresses: offer.addresses.clone(), port: offer.port };
                let row = HostRow::from(&host);
                if !saved.add_host(host) {
                    return Err("too many hosts".into());
                }
                save(&dir, &saved)?;
                return Ok(row);
            }
            // The host was reached and the code was right: no other address will change its owner's answer.
            Err(LinkError::Declined) => return Err("declined".into()),
            Err(error) => last = format!("{addr}: {error:?}"),
        }
    }
    Err(format!("pairing failed ({last})"))
}

#[tauri::command]
pub async fn mix_pair(app: tauri::AppHandle, code: String, name: String) -> Result<HostRow, String> {
    tauri::async_runtime::spawn_blocking(move || pair_blocking(&app, &code, &name)).await.map_err(|e| e.to_string())?
}

#[tauri::command]
pub fn mix_hosts(app: tauri::AppHandle) -> Vec<HostRow> {
    folder(&app).map(|dir| load(&dir).hosts.iter().map(HostRow::from).collect()).unwrap_or_default()
}

#[tauri::command]
pub fn mix_forget(app: tauri::AppHandle, key: String) -> bool {
    let Ok(dir) = folder(&app) else { return false };
    let mut saved = load(&dir);
    saved.forget(&key) && save(&dir, &saved).is_ok()
}

// ---- the session -----------------------------------------------------------------------------

struct Active {
    sender: Sender<(u64, Command)>,
    stop: Arc<AtomicBool>,
    connected: Arc<AtomicBool>,
    next_id: AtomicU64,
}

static ACTIVE: Mutex<Option<Active>> = Mutex::new(None);

fn stop_active() {
    if let Some(active) = locked(&ACTIVE).take() {
        active.stop.store(true, Ordering::Release);
    }
}

fn host_key_of(host: &SavedHost) -> Option<PublicKey> {
    URL_SAFE_NO_PAD.decode(&host.key).ok()?.try_into().ok()
}

/// Sleeps in small steps so that a stop is heard.
fn wait(stop: &AtomicBool, seconds: u64) {
    let until = Instant::now() + Duration::from_secs(seconds);
    while Instant::now() < until && !stop.load(Ordering::Acquire) {
        thread::sleep(Duration::from_millis(100));
    }
}

fn connect_to(host: &SavedHost, identity: &Identity) -> Option<Client> {
    let expected = host_key_of(host)?;
    for ip in &host.addresses {
        if let Ok((client, seen)) = Client::reconnect(SocketAddr::new(*ip, host.port), identity, REACH) {
            // Whatever answers at that address must be the host that was paired.
            if seen == expected {
                return Some(client);
            }
        }
    }
    None
}

/// How long to listen for the announcement of the host.
const LISTEN: Duration = Duration::from_secs(3);

/// Looks for the host on the local network and keeps its new address. True when there is a different one to try.
fn rediscover(app: &tauri::AppHandle, host: &mut SavedHost) -> bool {
    let Some((addresses, port)) = super::discovery::find(&host.key, LISTEN) else { return false };
    if addresses == host.addresses && port == host.port {
        return false;
    }
    host.addresses = addresses;
    host.port = port;
    if let Ok(dir) = folder(app) {
        let mut saved = load(&dir);
        if let Some(known) = saved.hosts.iter_mut().find(|known| known.key == host.key) {
            known.addresses = host.addresses.clone();
            known.port = host.port;
            let _ = save(&dir, &saved);
        }
    }
    true
}

fn keep_up(app: tauri::AppHandle, mut host: SavedHost, identity: Identity, receiver: mpsc::Receiver<(u64, Command)>, stop: Arc<AtomicBool>, connected: Arc<AtomicBool>) {
    let mut failures = 0usize;
    let mut unheard = 0usize;
    link(&app, "connecting");
    while !stop.load(Ordering::Acquire) {
        match connect_to(&host, &identity) {
            Some(mut client) => {
                // What was asked while there was no connection is not carried out later.
                while receiver.try_recv().is_ok() {}
                connected.store(true, Ordering::Release);
                link(&app, "connected");
                let mut heard = false;
                let exit = run_session(&mut client, &receiver, &stop, HEARTBEAT, &mut |event| {
                    heard = true;
                    match event {
                        Event::State(state) => emit(&app, serde_json::json!({ "kind": "state", "state": state })),
                        Event::Response { id, accepted, refusal } => emit(&app, serde_json::json!({ "kind": "response", "id": id, "accepted": accepted, "refusal": refusal })),
                    }
                });
                connected.store(false, Ordering::Release);
                if exit == Exit::Stopped {
                    break;
                }
                if !heard {
                    // The host closed right after the handshake without saying a word: it does not admit this device
                    // (it was removed there). Trying forever would only loop, so it backs off and then gives up.
                    failures += 1;
                    unheard += 1;
                    if unheard >= GIVE_UP_AFTER {
                        link(&app, "refused");
                        locked(&ACTIVE).take_if(|active| Arc::ptr_eq(&active.stop, &stop));
                        return;
                    }
                    link(&app, "reconnecting");
                    wait(&stop, BACKOFF[failures.min(BACKOFF.len() - 1)]);
                    continue;
                }
                unheard = 0;
                failures = 0;
                link(&app, "reconnecting");
            }
            None => {
                link(&app, "reconnecting");
                // The address that was saved may be an old one: the host announces itself on the network.
                if !stop.load(Ordering::Acquire) && rediscover(&app, &mut host) {
                    continue;
                }
                wait(&stop, BACKOFF[failures.min(BACKOFF.len() - 1)]);
                failures += 1;
            }
        }
    }
    // A session that was replaced by a newer one must not announce a stop over the new link.
    if locked(&ACTIVE).as_ref().is_none_or(|active| Arc::ptr_eq(&active.stop, &stop)) {
        link(&app, "stopped");
    }
}

#[tauri::command]
pub fn mix_connect(app: tauri::AppHandle, key: String) -> Result<(), String> {
    let dir = folder(&app)?;
    let mut saved = load(&dir);
    let host = saved.hosts.iter().find(|h| h.key == key).cloned().ok_or_else(|| "unknown host".to_string())?;
    let (identity, made) = identity_of(&mut saved)?;
    if made {
        save(&dir, &saved)?;
    }
    stop_active();
    let (sender, receiver) = mpsc::channel();
    let stop = Arc::new(AtomicBool::new(false));
    let connected = Arc::new(AtomicBool::new(false));
    *locked(&ACTIVE) = Some(Active { sender, stop: stop.clone(), connected: connected.clone(), next_id: AtomicU64::new(1) });
    thread::Builder::new()
        .name("mix-remote".into())
        .spawn(move || keep_up(app, host, identity, receiver, stop, connected))
        .map_err(|e| e.to_string())?;
    Ok(())
}

#[tauri::command]
pub fn mix_disconnect() {
    stop_active();
}

/// Sends a command to the host and returns the id its answer will carry. Refused while there is no connection,
/// so that nothing waits to be carried out at a moment nobody chose.
#[tauri::command]
pub fn mix_send(command: Command) -> Result<u64, String> {
    command.check().map_err(|_| "invalid command".to_string())?;
    let guard = locked(&ACTIVE);
    let active = guard.as_ref().ok_or_else(|| "not connected".to_string())?;
    if !active.connected.load(Ordering::Acquire) {
        return Err("not connected".into());
    }
    let id = active.next_id.fetch_add(1, Ordering::AcqRel);
    active.sender.send((id, command)).map_err(|_| "not connected".to_string())?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn host(key: &str, port: u16) -> SavedHost {
        SavedHost { key: key.into(), name: "Mix Room".into(), addresses: vec!["192.168.0.5".parse().unwrap()], port }
    }

    #[test]
    fn a_host_paired_again_replaces_its_record() {
        let mut saved = Saved::default();
        assert!(saved.add_host(host("a", 1000)));
        assert!(saved.add_host(host("b", 1001)));
        assert!(saved.add_host(host("a", 2000)));
        assert_eq!(saved.hosts.len(), 2);
        assert_eq!(saved.hosts.iter().find(|h| h.key == "a").unwrap().port, 2000);
    }

    #[test]
    fn the_list_of_hosts_is_bounded_and_can_be_cleared_one_by_one() {
        let mut saved = Saved::default();
        for n in 0..MAX_HOSTS {
            assert!(saved.add_host(host(&format!("h{n}"), 1)));
        }
        assert!(!saved.add_host(host("one more", 1)));
        assert!(saved.forget("h3"));
        assert!(!saved.forget("h3"));
        assert!(saved.add_host(host("one more", 1)));
    }

    #[test]
    fn what_is_saved_survives_and_a_broken_file_is_empty() {
        let mut saved = Saved { identity: Some("abc".into()), hosts: vec![] };
        saved.add_host(host("a", 1));
        let text = serde_json::to_string(&saved).unwrap();
        assert_eq!(Saved::from_json(&text), saved);
        for broken in ["", "{", "[]", r#"{"hosts":[{"key":1}]}"#] {
            assert_eq!(Saved::from_json(broken), Saved::default());
        }
    }

    #[test]
    fn commands_cannot_be_sent_with_no_connection() {
        stop_active();
        assert_eq!(mix_send(Command::Play), Err("not connected".to_string()));
        // Even a command that is not valid is refused first, by its values.
        assert_eq!(mix_send(Command::SetVolume { level: 200, muted: false }), Err("invalid command".to_string()));
    }
}
