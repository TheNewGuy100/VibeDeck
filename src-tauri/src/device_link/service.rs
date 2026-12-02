//! The host of the link inside the app (desktop): the keys and the paired list kept in the app's folder, a
//! listener on the network interface of the LAN only, the announcement on mDNS, and the owner's yes to a pairing.
//!
//! It is off until asked (`start`); nothing listens, and nothing is announced, while it is off.

use super::app_backend::AppBackend;
use super::host::{Approver, Ended, Host, Timing};
use super::pairing::Offer;
use super::session::{short, Identity, PublicKey};
use super::trust::TrustStore;
use base64::{engine::general_purpose::URL_SAFE_NO_PAD, Engine};
use mdns_sd::{IfKind, ServiceDaemon, ServiceInfo};
use serde::Serialize;
use std::net::{IpAddr, TcpListener, UdpSocket};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, MutexGuard};
use std::thread;
use std::time::Duration;
use tauri::Emitter;

const SERVICE_TYPE: &str = "_vibedeck-link._tcp.local.";
const IDENTITY_FILE: &str = "identity.bin";
const TRUST_FILE: &str = "trusted.json";
const PORT_FILE: &str = "port.txt";
/// How long the owner has to answer "pair with this device?".
const ANSWER_WAIT: Duration = Duration::from_secs(60);

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The owner's yes: the app is told (event `device-link-pairing-request`), and the answer comes back by `answer`.
pub struct AskOwner {
    app: tauri::AppHandle,
    waiting: Mutex<Option<mpsc::Sender<bool>>>,
}

impl AskOwner {
    pub fn answer(&self, approve: bool) -> bool {
        match locked(&self.waiting).take() {
            Some(sender) => sender.send(approve).is_ok(),
            None => false,
        }
    }
}

impl Approver for AskOwner {
    fn approve(&self, key: &PublicKey, name: &str) -> bool {
        let (sender, receiver) = mpsc::channel();
        *locked(&self.waiting) = Some(sender);
        let _ = self.app.emit("device-link-pairing-request", serde_json::json!({ "name": name, "key": short(key) }));
        let approved = receiver.recv_timeout(ANSWER_WAIT).unwrap_or(false);
        *locked(&self.waiting) = None;
        approved
    }
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    pub address: String,
    pub port: u16,
    /// The host's public key, which controllers pin.
    pub key: String,
}

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceRow {
    pub key: String,
    pub name: String,
}

pub struct LinkService {
    host: Arc<Host>,
    asker: Arc<AskOwner>,
    daemon: ServiceDaemon,
    fullname: String,
    stop: Arc<AtomicBool>,
    status: Status,
    ip: IpAddr,
}

/// The address this machine uses to reach beyond itself: the interface of the local network. Connecting a UDP
/// socket sends nothing; it only makes the system choose the route (and so the interface).
pub fn route_address() -> Option<IpAddr> {
    let socket = UdpSocket::bind(("0.0.0.0", 0)).ok()?;
    socket.connect(("192.0.2.1", 9)).ok()?;
    socket.local_addr().ok().map(|a| a.ip()).filter(|ip| !ip.is_loopback() && !ip.is_unspecified())
}

fn computer_name() -> String {
    let raw = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "vibedeck".into());
    raw.chars().map(|c| if c.is_ascii_alphanumeric() || c == '-' { c } else { '-' }).collect()
}

fn load_identity(dir: &PathBuf) -> Result<Identity, String> {
    let path = dir.join(IDENTITY_FILE);
    if let Ok(stored) = std::fs::read(&path) {
        let private = crate::protect_data(stored, true)?;
        if let Ok(identity) = Identity::from_private(&private) {
            return Ok(identity);
        }
    }
    let identity = Identity::generate().map_err(|_| "could not make the keys".to_string())?;
    std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
    std::fs::write(&path, crate::protect_data(identity.private_bytes().to_vec(), false)?).map_err(|e| e.to_string())?;
    Ok(identity)
}

fn save_trust(dir: &PathBuf, host: &Host) {
    let _ = std::fs::create_dir_all(dir);
    if std::fs::write(dir.join(TRUST_FILE), host.trust_json()).is_err() {
        eprintln!("VibeDeck device link: the list of paired devices was not saved");
    }
}

impl LinkService {
    pub fn start(app: tauri::AppHandle, dir: PathBuf) -> Result<LinkService, String> {
        let ip = route_address().ok_or_else(|| "no local network".to_string())?;
        let identity = load_identity(&dir)?;
        let trust = std::fs::read_to_string(dir.join(TRUST_FILE)).map(|t| TrustStore::from_json(&t)).unwrap_or_default();
        let asker = Arc::new(AskOwner { app: app.clone(), waiting: Mutex::new(None) });
        let host = Arc::new(Host::new(identity, trust, Arc::new(AppBackend::new(app)), asker.clone(), Timing::default()));

        // The same port as last time when it is free: a controller that paired keeps the address it was given, and
        // finds the host again after the app restarts.
        let kept = std::fs::read_to_string(dir.join(PORT_FILE)).ok().and_then(|t| t.trim().parse::<u16>().ok()).filter(|p| *p != 0);
        let listener = kept
            .and_then(|port| TcpListener::bind((ip, port)).ok())
            .map_or_else(|| TcpListener::bind((ip, 0)), Ok)
            .map_err(|e| e.to_string())?;
        let port = listener.local_addr().map_err(|e| e.to_string())?.port();
        if kept != Some(port) {
            let _ = std::fs::create_dir_all(&dir);
            let _ = std::fs::write(dir.join(PORT_FILE), port.to_string());
        }
        let stop = Arc::new(AtomicBool::new(false));
        {
            let (host, stop, dir) = (host.clone(), stop.clone(), dir.clone());
            thread::spawn(move || {
                for stream in listener.incoming() {
                    if stop.load(Ordering::Acquire) {
                        break;
                    }
                    let Ok(stream) = stream else { continue };
                    let (host, dir) = (host.clone(), dir.clone());
                    thread::spawn(move || {
                        if let Ended::Paired(_) = host.serve(stream) {
                            save_trust(&dir, &host);
                        }
                    });
                }
            });
        }

        let daemon = ServiceDaemon::new().map_err(|e| e.to_string())?;
        let _ = daemon.disable_interface(IfKind::All);
        let _ = daemon.enable_interface(IfKind::Addr(ip));
        let _ = daemon.disable_interface(IfKind::IPv6);
        let key = URL_SAFE_NO_PAD.encode(host.public_key());
        let instance = format!("VibeDeck-{}", short(&host.public_key()));
        let properties = [("v", "1"), ("k", key.as_str())];
        let info = ServiceInfo::new(SERVICE_TYPE, &instance, &format!("{}.local.", computer_name()), "", port, &properties[..])
            .map_err(|e| e.to_string())?
            .enable_addr_auto();
        let fullname = info.get_fullname().to_string();
        daemon.register(info).map_err(|e| e.to_string())?;

        let status = Status { address: ip.to_string(), port, key };
        Ok(LinkService { host, asker, daemon, fullname, stop, status, ip })
    }

    pub fn status(&self) -> Status {
        self.status.clone()
    }

    /// The owner asked to add a device: the text the QR code carries.
    pub fn open_pairing(&self) -> Result<String, String> {
        let secret = self.host.open_pairing().map_err(|_| "could not make a secret".to_string())?;
        Ok(Offer { addresses: vec![self.ip], port: self.status.port, secret }.encode())
    }

    pub fn answer(&self, approve: bool) -> bool {
        self.asker.answer(approve)
    }

    pub fn devices(&self) -> Vec<DeviceRow> {
        let json = self.host.trust_json();
        TrustStore::from_json(&json)
            .active()
            .map(|device| DeviceRow { key: TrustStore::key_text(device).to_string(), name: device.name.clone() })
            .collect()
    }

    pub fn revoke(&self, key_text: &str, dir: &PathBuf) -> bool {
        let Some(key) = TrustStore::decode_key(key_text) else { return false };
        let revoked = self.host.revoke(&key);
        if revoked {
            save_trust(dir, &self.host);
        }
        revoked
    }

    pub fn stop(self) {
        self.stop.store(true, Ordering::Release);
        self.host.close_all();
        let _ = self.daemon.unregister(&self.fullname);
        let _ = self.daemon.shutdown();
        // Wakes the accept loop so it sees the flag.
        let _ = std::net::TcpStream::connect_timeout(&(self.ip, self.status.port).into(), Duration::from_millis(500));
    }
}

static SERVICE: Mutex<Option<LinkService>> = Mutex::new(None);

fn folder(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    use tauri::Manager;
    app.path().app_data_dir().map(|d| d.join("device-link")).map_err(|e| e.to_string())
}

#[tauri::command]
pub fn device_link_start(app: tauri::AppHandle) -> Result<Status, String> {
    let mut service = locked(&SERVICE);
    if let Some(running) = service.as_ref() {
        return Ok(running.status());
    }
    let started = LinkService::start(app.clone(), folder(&app)?)?;
    let status = started.status();
    *service = Some(started);
    Ok(status)
}

#[tauri::command]
pub fn device_link_stop() {
    if let Some(service) = locked(&SERVICE).take() {
        service.stop();
    }
}

#[tauri::command]
pub fn device_link_open_pairing() -> Result<String, String> {
    locked(&SERVICE).as_ref().ok_or_else(|| "the link is off".to_string())?.open_pairing()
}

#[tauri::command]
pub fn device_link_answer(approve: bool) -> bool {
    locked(&SERVICE).as_ref().is_some_and(|service| service.answer(approve))
}

#[tauri::command]
pub fn device_link_devices() -> Vec<DeviceRow> {
    locked(&SERVICE).as_ref().map(|service| service.devices()).unwrap_or_default()
}

#[tauri::command]
pub fn device_link_revoke(app: tauri::AppHandle, key: String) -> bool {
    let Ok(dir) = folder(&app) else { return false };
    locked(&SERVICE).as_ref().is_some_and(|service| service.revoke(&key, &dir))
}
