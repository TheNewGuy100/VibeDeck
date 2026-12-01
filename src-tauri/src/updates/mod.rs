//! App updates. [`Updater`] is the only thing that checks, downloads, installs or deletes anything:
//! one instance per process, one operation at a time, and a lock file so a second copy of the app
//! stays out of the folder. The startup check and the buttons only ask it.
//!
//! The installer is downloaded to `<app local data>/updates/` (rules in [`store`]) and verified
//! with the publisher's minisign key, whose signed comment names the file: a valid signature of
//! another version is refused. Installing is always the user's decision.

mod store;

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, TryLockError};
use std::time::{Duration, SystemTime};

use base64::Engine;
use minisign_verify::{PublicKey, Signature};
use serde::{Deserialize, Serialize};
use tauri::{Emitter, Manager};

use store::{newer, plan, Asset, Failure, Manifest, Plan, Record, Store, Verify};

const RELEASES: &str = "https://github.com/TheNewGuy100/VibeDeck/releases/download/";
/// What `tauri signer generate` writes to the `.pub` file. Empty until the key exists: updates stay off.
const PUBLIC_KEY: &str = include_str!("../../update-key.pub");
const CURRENT: &str = env!("CARGO_PKG_VERSION");
/// Lets the app finish starting first.
const FIRST_CHECK: Duration = Duration::from_secs(8);
/// While the app stays open, the channel is asked again this long after the last attempt...
const OPEN_EVERY: Duration = Duration::from_secs(6 * 60 * 60);
/// ...and when the user comes back to it, if the last attempt is at least this old.
const BACK_EVERY: Duration = Duration::from_secs(60 * 60);
/// How often the open app looks at the clock. The age is read from the system clock, which also counts the time
/// a sleeping device spent, unlike the sleep itself.
const CLOCK_TICK: Duration = Duration::from_secs(10 * 60);

/// Whether the channel is to be asked again. A clock that went backwards counts as old enough.
fn due(last: Option<SystemTime>, now: SystemTime, every: Duration) -> bool {
    last.is_none_or(|last| now.duration_since(last).map_or(true, |age| age >= every))
}
const EVENT: &str = "update-status";

#[cfg(windows)]
const PLATFORM: (&str, &str) = ("windows-x86_64", "exe");
#[cfg(target_os = "android")]
const PLATFORM: (&str, &str) = ("android", "apk");
#[cfg(not(any(windows, target_os = "android")))]
const PLATFORM: (&str, &str) = ("unsupported", "bin");

/// The name each platform's installer is published (and signed) under.
fn published_name(version: &str) -> String {
    if cfg!(target_os = "android") {
        format!("VibeDeck_{version}_android.apk")
    } else {
        format!("VibeDeck_{version}_x64-setup.exe")
    }
}

/// Betas follow the beta channel (which also announces stable releases); stable follows stable.
fn channel(version: &str) -> &'static str {
    if version.contains('-') { "beta" } else { "stable" }
}

fn decode_text(base64_text: &str) -> Option<String> {
    let bytes = base64::engine::general_purpose::STANDARD.decode(base64_text.trim()).ok()?;
    String::from_utf8(bytes).ok()
}

/// The signed comment is `timestamp:...\tfile:<name>`.
fn names_file(trusted_comment: &str, name: &str) -> bool {
    trusted_comment.split('\t').any(|field| field.strip_prefix("file:") == Some(name))
}

struct Minisign(PublicKey);

impl Minisign {
    fn from_key(text: &str) -> Option<Self> {
        PublicKey::decode(&decode_text(text)?).ok().map(Self)
    }
}

impl Verify for Minisign {
    fn verify(&self, path: &Path, signature: &str, version: &str) -> bool {
        let Some(signature) = decode_text(signature).and_then(|text| Signature::decode(&text).ok()) else { return false };
        let Ok(content) = fs::read(path) else { return false };
        // The comment is only trustworthy once the signature (which covers it) verifies.
        self.0.verify(&content, &signature, true).is_ok() && names_file(signature.trusted_comment(), &published_name(version))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    #[default]
    Idle,
    Checking,
    /// A newer version exists and was not downloaded (metered network, or automatic download off).
    Available,
    Downloading,
    Ready,
    Installing,
}

#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Status {
    /// `false` in test builds, without a published key, or while another copy of the app is open.
    enabled: bool,
    phase: Phase,
    current: String,
    /// The version being offered, downloaded or ready.
    version: Option<String>,
    notes: String,
    received: u64,
    total: u64,
    error: Option<String>,
    /// The last check reached the channel and found nothing newer.
    up_to_date: bool,
    auto_download: bool,
}

#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Preferences {
    auto_download: bool,
}

pub struct Updater {
    app: tauri::AppHandle,
    data: PathBuf,
    store: Store,
    /// `None` keeps every operation off.
    verifier: Option<Minisign>,
    status: Mutex<Status>,
    /// Held for the whole of a check, download or install.
    operation: Mutex<()>,
    /// When the channel was last asked, whatever it answered.
    last_check: Mutex<Option<SystemTime>>,
    /// Held open for the life of the process.
    _folder_lock: Option<File>,
}

impl Updater {
    fn new(app: &tauri::AppHandle, data: PathBuf) -> Self {
        let _ = fs::create_dir_all(&data);
        let folder_lock = File::create(data.join("updates.lock")).ok().filter(|file| file.try_lock().is_ok());
        // A test build must never replace itself with a published release.
        let verifier = Minisign::from_key(PUBLIC_KEY)
            .filter(|_| !cfg!(debug_assertions) && PLATFORM.0 != "unsupported" && folder_lock.is_some());
        let auto_download = fs::read(data.join("update-settings.json"))
            .ok()
            .and_then(|text| serde_json::from_slice::<Preferences>(&text).ok())
            .is_none_or(|preferences| preferences.auto_download);
        let status = Status { enabled: verifier.is_some(), current: CURRENT.into(), auto_download, ..Status::default() };
        Self {
            app: app.clone(),
            store: Store::new(data.join("updates"), PLATFORM.1),
            data,
            verifier,
            status: Mutex::new(status),
            operation: Mutex::new(()),
            last_check: Mutex::new(None),
            _folder_lock: folder_lock,
        }
    }

    fn status(&self) -> Status {
        self.status.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).clone()
    }

    fn set(&self, change: impl FnOnce(&mut Status)) {
        let snapshot = {
            let mut status = self.status.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            change(&mut status);
            status.clone()
        };
        let _ = self.app.emit(EVENT, snapshot);
    }

    /// Runs `work` on its own thread unless an operation is already under way.
    fn run(self: &Arc<Self>, work: impl FnOnce(&Updater, &Minisign) + Send + 'static) {
        let updater = Arc::clone(self);
        let _ = std::thread::Builder::new().name("updates".into()).spawn(move || {
            let _guard = match updater.operation.try_lock() {
                Ok(guard) => guard,
                Err(TryLockError::Poisoned(poisoned)) => poisoned.into_inner(),
                Err(TryLockError::WouldBlock) => return,
            };
            if let Some(verifier) = &updater.verifier {
                work(&updater, verifier);
            }
        });
    }

    fn due(&self, every: Duration) -> bool {
        due(*self.last_check.lock().unwrap_or_else(|poisoned| poisoned.into_inner()), SystemTime::now(), every)
    }

    /// A check nobody asked for, when the last one is old enough.
    fn check_if_due(self: &Arc<Self>, every: Duration) {
        if self.due(every) {
            self.run(move |updater, verifier| {
                // Asked again with the operation in hand: another check may have just ended.
                if updater.due(every) {
                    let _ = updater.refresh(verifier, false);
                }
            });
        }
    }

    /// Shows what is at rest: the verified installer, or nothing.
    fn rest(&self, pending: Option<&Record>, error: Option<&str>) {
        self.set(|status| {
            status.phase = if pending.is_some() { Phase::Ready } else { Phase::Idle };
            status.version = pending.map(|record| record.version.clone());
            status.notes = pending.map(|record| record.notes.clone()).unwrap_or_default();
            (status.received, status.total) = (0, 0);
            status.error = error.map(str::to_string);
            status.up_to_date = false;
        });
    }

    /// Asks the channel and brings the folder up to date with it. `forced` is the user asking for
    /// the download, whatever the network or the preference. `Err` means there is a newer version
    /// that could not be downloaded.
    fn refresh(&self, verifier: &Minisign, forced: bool) -> Result<(), Failure> {
        let mut pending = self.store.cleanup(CURRENT, verifier);
        *self.last_check.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(SystemTime::now());
        self.set(|status| {
            status.phase = Phase::Checking;
            status.error = None;
        });
        let manifest = match fetch_manifest(channel(CURRENT)) {
            Ok(manifest) => manifest,
            Err(code) => {
                // Without an answer nothing is deleted.
                self.rest(pending.as_ref(), Some(code));
                return Ok(());
            }
        };
        if pending.as_ref().is_some_and(|record| manifest.blocked.contains(&record.version)) {
            self.store.discard();
            pending = None;
        }
        match plan(CURRENT, pending.as_ref(), &manifest) {
            Plan::Keep => self.rest(pending.as_ref(), None),
            Plan::UpToDate => {
                self.rest(None, None);
                self.set(|status| status.up_to_date = true);
            }
            Plan::Download => {
                // A release may not carry this platform's installer.
                let Some(asset) = manifest.platforms.get(PLATFORM.0) else {
                    self.rest(pending.as_ref(), None);
                    return Ok(());
                };
                let wait = !forced && (!self.status().auto_download || platform::metered(&self.app));
                self.set(|status| {
                    status.phase = if wait { Phase::Available } else { Phase::Downloading };
                    status.version = Some(manifest.version.clone());
                    status.notes = manifest.notes.clone();
                    (status.received, status.total) = (0, asset.size);
                    status.up_to_date = false;
                });
                if wait {
                    return Ok(());
                }
                match self.fetch(verifier, &manifest, asset) {
                    Ok(record) => self.rest(Some(&record), None),
                    Err(failure) => {
                        log(&self.app, &format!("Update {} was not downloaded: {}", manifest.version, failure.code()));
                        self.rest(pending.as_ref(), Some(failure.code()));
                        return Err(failure);
                    }
                }
            }
        }
        Ok(())
    }

    fn fetch(&self, verifier: &Minisign, manifest: &Manifest, asset: &Asset) -> Result<Record, Failure> {
        if !asset.url.starts_with(RELEASES) {
            return Err(Failure::BadManifest);
        }
        let mut response = client(Duration::from_secs(30 * 60))
            .and_then(|client| client.get(&asset.url).send().and_then(|response| response.error_for_status()).ok())
            .ok_or(Failure::Interrupted)?;
        let _ = fs::create_dir_all(&self.data);
        let free = crate::track_cache::space::free_bytes(&self.data);
        let mut shown = 0u64;
        let mut progress = |received: u64| {
            // One report per percent is enough for a progress bar.
            if received - shown >= asset.size / 100 {
                shown = received;
                self.set(|status| status.received = received);
            }
        };
        self.store.download(&manifest.version, &manifest.notes, asset, &mut response as &mut dyn Read, free, verifier, &mut progress)
    }

    /// The user confirmed. A newer version announced meanwhile is downloaded and installed instead;
    /// without a network, what is ready is installed.
    fn install(&self, verifier: &Minisign) {
        if self.refresh(verifier, true).is_err() {
            return;
        }
        let Some(record) = self.store.cleanup(CURRENT, verifier).filter(|record| newer(&record.version, CURRENT)) else {
            self.rest(None, None);
            return;
        };
        self.set(|status| {
            status.phase = Phase::Installing;
            status.error = None;
        });
        log(&self.app, &format!("Installing update {}", record.version));
        // The installer stays: it is removed when the app next starts on the new version.
        if let Err(code) = platform::install(&self.app, &self.store.path(&record)) {
            log(&self.app, &format!("Update {} was not installed: {code}", record.version));
            self.rest(Some(&record), Some(&code));
        }
    }
}

fn log(app: &tauri::AppHandle, message: &str) {
    crate::track_cache::log::write(app, crate::track_cache::log::Level::Info, "updates", message);
}

fn client(timeout: Duration) -> Option<reqwest::blocking::Client> {
    reqwest::blocking::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(timeout)
        .https_only(true)
        .user_agent("VibeDeck")
        .build()
        .ok()
}

fn fetch_manifest(channel: &str) -> Result<Manifest, &'static str> {
    let client = client(Duration::from_secs(30)).ok_or("offline")?;
    let response = client.get(format!("{RELEASES}update-channels/{channel}.json")).send().map_err(|_| "offline")?;
    if !response.status().is_success() {
        return Err("channel-unavailable");
    }
    response.json::<Manifest>().map_err(|_| "bad-manifest")
}

#[cfg(windows)]
mod platform {
    use std::path::Path;

    /// Windows does not say whether the network is metered here; the preference still applies.
    pub fn metered(_: &tauri::AppHandle) -> bool {
        false
    }

    /// The NSIS installer built by Tauri: `/P` shows only progress, `/R` starts the app again and
    /// `/UPDATE` keeps shortcuts and data. The app leaves so its files can be replaced.
    pub fn install(app: &tauri::AppHandle, installer: &Path) -> Result<(), String> {
        std::process::Command::new(installer)
            .args(["/P", "/R", "/UPDATE"])
            .spawn()
            .map_err(|_| "installer-did-not-start".to_string())?;
        crate::audio::AudioEngine::stop();
        app.exit(0);
        Ok(())
    }
}

#[cfg(target_os = "android")]
mod platform {
    use std::path::Path;

    pub fn metered(_: &tauri::AppHandle) -> bool {
        crate::android_update::metered()
    }

    pub fn install(_: &tauri::AppHandle, installer: &Path) -> Result<(), String> {
        crate::android_update::install(installer)
    }
}

#[cfg(not(any(windows, target_os = "android")))]
mod platform {
    use std::path::Path;

    pub fn metered(_: &tauri::AppHandle) -> bool {
        false
    }

    pub fn install(_: &tauri::AppHandle, _: &Path) -> Result<(), String> {
        Err("unsupported".into())
    }
}

/// Creates the instance, clears the folder (no network needed) and checks the channel shortly after.
pub fn start(app: &tauri::AppHandle) {
    let Ok(data) = app.path().app_local_data_dir() else { return };
    if !app.manage(Arc::new(Updater::new(app, data))) {
        return;
    }
    let updater = Arc::clone(&app.state::<Arc<Updater>>());
    updater.run(|updater, verifier| {
        let pending = updater.store.cleanup(CURRENT, verifier);
        updater.rest(pending.as_ref(), None);
        std::thread::sleep(FIRST_CHECK);
        let _ = updater.refresh(verifier, false);
    });
    // Apart from that operation, which has to end: an app left open (or brought back, on a phone or a TV, with
    // the same process) hears of later releases too.
    let updater = Arc::clone(&app.state::<Arc<Updater>>());
    if updater.verifier.is_some() {
        let _ = std::thread::Builder::new().name("updates-clock".into()).spawn(move || loop {
            std::thread::sleep(CLOCK_TICK);
            updater.check_if_due(OPEN_EVERY);
        });
    }
}

/// The user came back to the app.
#[tauri::command]
pub fn check_for_updates_if_due(updater: tauri::State<'_, Arc<Updater>>) {
    updater.check_if_due(BACK_EVERY);
}

#[tauri::command]
pub fn get_update_status(updater: tauri::State<'_, Arc<Updater>>) -> Status {
    updater.status()
}

#[tauri::command]
pub fn check_for_updates(updater: tauri::State<'_, Arc<Updater>>) {
    updater.run(|updater, verifier| {
        let _ = updater.refresh(verifier, false);
    });
}

#[tauri::command]
pub fn download_update(updater: tauri::State<'_, Arc<Updater>>) {
    updater.run(|updater, verifier| {
        let _ = updater.refresh(verifier, true);
    });
}

#[tauri::command]
pub fn install_update(updater: tauri::State<'_, Arc<Updater>>) {
    updater.run(|updater, verifier| updater.install(verifier));
}

#[tauri::command]
pub fn set_update_auto_download(updater: tauri::State<'_, Arc<Updater>>, enabled: bool) -> Result<(), String> {
    let json = serde_json::to_vec(&Preferences { auto_download: enabled }).map_err(|error| error.to_string())?;
    fs::write(updater.data.join("update-settings.json"), json).map_err(|error| error.to_string())?;
    updater.set(|status| status.auto_download = enabled);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_signed_comment_has_to_name_this_versions_file() {
        let comment = format!("timestamp:1\tfile:{}", published_name("0.1.0-beta.3"));
        assert!(names_file(&comment, &published_name("0.1.0-beta.3")));
        assert!(!names_file(&comment, &published_name("0.1.0-beta.4")));
        assert!(!names_file("timestamp:1", &published_name("0.1.0-beta.3")));
    }

    /// Fixtures made with `tauri signer` and a key thrown away right after: what the release signs
    /// has to be what the app accepts.
    #[test]
    fn accepts_what_tauri_signer_produces_and_nothing_else() {
        let verifier = Minisign::from_key(include_str!("fixtures/test-key.pub")).expect("public key");
        let signature = if cfg!(target_os = "android") { include_str!("fixtures/android.sig") } else { include_str!("fixtures/windows.sig") };
        let path = std::env::temp_dir().join(format!("vibedeck-signed-{}", std::process::id()));
        let content: &[u8] = include_bytes!("fixtures/installer.txt");
        fs::write(&path, content).unwrap();
        assert!(verifier.verify(&path, signature.trim(), "0.1.0-beta.3"));
        // A valid signature does not make an old installer a newer version.
        assert!(!verifier.verify(&path, signature.trim(), "0.1.0-beta.4"));
        fs::write(&path, [content, b"x"].concat()).unwrap();
        assert!(!verifier.verify(&path, signature.trim(), "0.1.0-beta.3"));
        let _ = fs::remove_file(path);
    }

    /// A pasted private key or a mangled file would silently leave every release without updates.
    #[test]
    fn the_embedded_key_is_a_usable_public_key() {
        assert!(Minisign::from_key(PUBLIC_KEY).is_some(), "src-tauri/update-key.pub");
    }

    #[test]
    fn asks_again_only_when_the_last_attempt_is_old_enough() {
        let now = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
        let hour = super::BACK_EVERY;
        assert!(super::due(None, now, hour));
        assert!(!super::due(Some(now - hour / 2), now, hour));
        assert!(super::due(Some(now - hour), now, hour));
        // The clock was set back.
        assert!(super::due(Some(now + hour), now, hour));
    }

    #[test]
    fn betas_follow_the_beta_channel() {
        assert_eq!(channel("0.1.0-beta.2"), "beta");
        assert_eq!(channel("0.1.0"), "stable");
    }

    #[test]
    fn without_a_key_nothing_is_trusted() {
        assert!(Minisign::from_key("").is_none());
        assert!(Minisign::from_key("not a key").is_none());
    }
}
