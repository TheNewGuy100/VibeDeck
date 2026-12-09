//! The cache as the app uses it: starts the worker, keeps its master key, and exposes the commands the
//! interface calls (D-019). The interface decides *which* playlists download; the worker does the rest.
//!
//! Where the cache lives: `<app data>/track-cache/` holds the protected master key; `files/` holds the
//! index and the encrypted tracks. If the key cannot be read back (a new device profile, a lost
//! keystore entry) the files are unreadable by design, so they are wiped and the cache starts over.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use aes_gcm::aead::rand_core::RngCore;
use aes_gcm::aead::OsRng;
use serde::Serialize;
use tauri::{Emitter, Manager};

use super::index::Entry;
use super::log::{self, Level};
use super::status::{status, Status};
use super::worker::{CacheView, Command, Event, Hold, WorkerHandle};

/// The pause between chunks, on top of the source's own pacing between requests. It is only a breath
/// for the worker to take commands: the normal pace has no gap between requests, and the careful one
/// (after the server asked for calm) has its own in the source. It was 150 ms, which on a phone was
/// about a fifth of every track's time spent doing nothing.
const PACE: Duration = Duration::from_millis(20);

pub struct Service {
    handle: WorkerHandle,
    view: CacheView,
}

#[derive(Serialize, Clone)]
#[serde(rename_all = "camelCase")]
struct EventPayload {
    kind: &'static str,
    video_id: String,
    bytes: u64,
    total: u64,
}

fn payload(event: Event) -> EventPayload {
    match event {
        Event::Progress { video, bytes, total } => EventPayload { kind: "progress", video_id: video, bytes, total },
        Event::Done { video } => EventPayload { kind: "done", video_id: video, bytes: 0, total: 0 },
        Event::Failed { video } => EventPayload { kind: "failed", video_id: video, bytes: 0, total: 0 },
        Event::NoSpace { needed, free } => EventPayload { kind: "no-space", video_id: String::new(), bytes: free, total: needed },
        Event::Changed => EventPayload { kind: "changed", video_id: String::new(), bytes: 0, total: 0 },
        // Only the downloads' own state moved; the interface has nothing to read again.
        Event::Gate => EventPayload { kind: "gate", video_id: String::new(), bytes: 0, total: 0 },
    }
}

/// The downloads as a whole, for whoever shows them outside the app's window (the Android notification).
pub fn current_status(app: &tauri::AppHandle) -> Option<Status> {
    let service = app.try_state::<Service>()?;
    Some(status(service.view.counts(), service.view.gate()))
}

/// Whether the network is metered, as the platform reports it (always `false` where it cannot tell).
static METERED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// The platform says whether the network is metered. Together with the "only on Wi-Fi" preference it
/// decides whether the downloads wait.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn set_metered(app: &tauri::AppHandle, metered: bool) {
    if METERED.swap(metered, std::sync::atomic::Ordering::AcqRel) != metered {
        log::write(app, Level::Info, "network", &format!("The system reports the network as {}", if metered { "metered" } else { "not metered" }));
    }
    apply_metered_hold(app);
}

fn apply_metered_hold(app: &tauri::AppHandle) {
    if let Some(service) = app.try_state::<Service>() {
        let hold = METERED.load(std::sync::atomic::Ordering::Acquire) && service.view.wifi_only();
        service.handle.send(Command::Hold(Hold::Metered, hold));
    }
}

/// Holds the downloads back or lets them go (the notification's pause button, the system's time limit).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn hold(app: &tauri::AppHandle, hold: Hold, on: bool) {
    if let Some(service) = app.try_state::<Service>() {
        service.handle.send(Command::Hold(hold, on));
    }
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DownloadOptions {
    wifi_only: bool,
}

/// The user's download preferences.
#[tauri::command]
pub fn get_downloads_options(app: tauri::AppHandle) -> Result<DownloadOptions, String> {
    Ok(DownloadOptions { wifi_only: service(&app)?.view.wifi_only() })
}

/// "Only on Wi-Fi": downloads wait while the network is metered. Kept with the cache's own state.
#[tauri::command]
pub fn set_downloads_wifi_only(app: tauri::AppHandle, enabled: bool) -> Result<(), String> {
    let service = service(&app)?;
    service.handle.send(Command::WifiOnly(enabled));
    let hold = METERED.load(std::sync::atomic::Ordering::Acquire) && enabled;
    service.handle.send(Command::Hold(Hold::Metered, hold));
    Ok(())
}

/// The master key, protected by the platform store (DPAPI, Keystore). A new random one when there is
/// none or it cannot be opened; in that case the old files are removed, since nothing can read them.
fn load_or_create_master(root: &Path, files: &Path) -> Result<Vec<u8>, String> {
    fs::create_dir_all(root).map_err(|_| "track_cache_dir_failed")?;
    let key_file = root.join(KEY_FILE);
    if let Ok(stored) = fs::read(&key_file) {
        if let Ok(key) = crate::protect_data(stored, true) {
            if key.len() == 32 {
                return Ok(key);
            }
        }
    }
    let _ = fs::remove_dir_all(files);
    let mut key = vec![0u8; 32];
    OsRng.fill_bytes(&mut key);
    let protected = crate::protect_data(key.clone(), false).map_err(|_| "track_cache_key_protect_failed")?;
    fs::write(&key_file, protected).map_err(|_| "track_cache_key_write_failed")?;
    Ok(key)
}

const CACHE_DIR: &str = "track-cache";
const KEY_FILE: &str = "master.key";

/// Whether files can be created in `dir` (made if missing). An install under Program Files, for one,
/// is not writable for a regular user.
fn writable(dir: &Path) -> bool {
    if fs::create_dir_all(dir).is_err() {
        return false;
    }
    let probe = dir.join(".write-test");
    let ok = fs::write(&probe, b"").is_ok();
    let _ = fs::remove_file(&probe);
    ok
}

/// Where the saved tracks live. On the desktop that is next to the installed app, so the disk that
/// fills up is the one the app is on and not the system drive. The app's local data folder is used
/// when the install folder cannot be written, and also when a cache already exists there and none
/// exists beside the app yet (nothing already saved is left behind or downloaded twice).
fn choose_root(beside_app: Option<PathBuf>, local_data: PathBuf) -> PathBuf {
    if let Some(beside) = beside_app {
        let legacy_in_use = local_data.join(KEY_FILE).exists() && !beside.join(KEY_FILE).exists();
        if !legacy_in_use && writable(&beside) {
            return beside;
        }
    }
    local_data
}

fn cache_root(app: &tauri::AppHandle) -> Result<PathBuf, String> {
    let local_data = app.path().app_local_data_dir().map_err(|_| "track_cache_dir_unknown")?.join(CACHE_DIR);
    // Android: the app's own storage is the only place that can be written.
    #[cfg(target_os = "android")]
    let beside_app: Option<PathBuf> = None;
    #[cfg(not(target_os = "android"))]
    let beside_app = std::env::current_exe().ok().and_then(|exe| exe.parent().map(|dir| dir.join(CACHE_DIR)));
    Ok(choose_root(beside_app, local_data))
}

/// Starts the worker. Safe to skip: without it the commands report that the cache is unavailable.
#[cfg(feature = "native-range-playback")]
pub fn start(app: &tauri::AppHandle) -> Result<(), String> {
    use super::worker::{spawn, CacheCore};
    use super::youtube_source::YouTubeSource;

    let root = cache_root(app)?;
    let files = root.join("files");
    let master = load_or_create_master(&root, &files)?;
    let source = YouTubeSource::new(app.clone())?;
    let hub = crate::connectivity::hub().clone();
    let measured = files.clone();
    let core = CacheCore::new(files, master, source)
        .map_err(|_| "track_cache_open_failed")?
        .with_sink(log::app_sink(app.clone()))
        .with_link(Arc::new(hub.clone()))
        .with_space(move || super::space::free_bytes(&measured));
    let view = core.view();
    let emitter = app.clone();
    let logger = app.clone();
    let probe = core.view();
    {
        let c = probe.counts();
        log::write(
            &logger,
            Level::Info,
            "service",
            &format!("Downloads service started: saved={}, pending={}, failed={}, wifi_only={}", c.saved, c.pending, c.failed, probe.wifi_only()),
        );
    }
    let handle = spawn(core, PACE, move |event| {
        // Where the downloads stand whenever what holds them back (or lets them go) changes. The
        // worker reports its own events (tracks, failures, pauses) itself.
        if matches!(event, Event::Gate) {
            let gate = probe.gate();
            let phase = status(probe.counts(), gate).phase.as_str();
            log::write(
                &logger,
                Level::Info,
                "gate",
                &format!(
                    "Downloads state: phase={phase}, network_down={}, no_space={}, player_busy={}, throttled={}, holds={}",
                    gate.network_down, gate.no_space, gate.player_busy, gate.throttled, gate.holds_on()
                ),
            );
        }
        // The progress of the track in hand is reported to the platform at most once a second; every
        // other change right away.
        #[cfg(target_os = "android")]
        crate::android_download::on_event(&emitter, matches!(event, Event::Progress { .. }));
        if !matches!(event, Event::Gate) {
            let _ = emitter.emit("track-cache", payload(event));
        }
    });
    // The worker waits while the network (or the service) is down and resumes when it is back.
    handle.send(Command::Network(hub.state()));
    let follower = handle.clone();
    hub.subscribe(move |state| follower.send(Command::Network(state)));
    app.manage(Service { handle, view });
    apply_metered_hold(app);
    hold(app, Hold::Plan, crate::youtube_plan::current(app) == crate::youtube_plan::Plan::Free);
    Ok(())
}

/// A finished, saved copy of the track for the player, or `None` (not saved, still downloading, or
/// the cache is not running). The player reads; it never writes.
pub fn cached_reader(app: &tauri::AppHandle, video_id: &str) -> Option<super::cipher::BlockReader> {
    app.try_state::<Service>()?.view.open(video_id)
}

/// The loudness (dB) the player reported when the track was saved; none for tracks saved before it was kept.
pub fn cached_loudness(app: &tauri::AppHandle, video_id: &str) -> Option<f32> {
    let entry = app.try_state::<Service>()?.view.entry(video_id)?;
    entry.loudness_cdb.map(|cdb| cdb as f32 / 100.0)
}

/// Whether the track is fully saved on this device (so it plays with no connection at all).
pub fn is_saved(app: &tauri::AppHandle, video_id: &str) -> bool {
    app.try_state::<Service>().is_some_and(|service| service.view.is_saved(video_id))
}

fn service(app: &tauri::AppHandle) -> Result<tauri::State<'_, Service>, String> {
    app.try_state::<Service>().ok_or_else(|| "track_cache_unavailable".to_string())
}

fn valid_video_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Turns downloads on or off for a playlist. The track list is not sent: the cache reads it from the
/// playlist catalog, which already holds it, so there is one copy of the list and one writer for it.
#[tauri::command]
pub fn set_playlist_downloads(app: tauri::AppHandle, playlist_id: String, enabled: bool) -> Result<EnableOutcome, String> {
    if playlist_id.is_empty() || playlist_id.len() > 200 {
        return Err("track_cache_playlist_invalid".into());
    }
    let service = service(&app)?;
    if !enabled {
        service.handle.send(Command::ReleasePlaylist(playlist_id));
        return Ok(EnableOutcome::accepted());
    }
    // Only room to keep our side of it is checked: how much the user keeps is the user's call.
    if let Some((needed, free)) = shortfall(&app, &service, &playlist_id) {
        return Ok(EnableOutcome { accepted: false, needed_bytes: needed, free_bytes: free });
    }
    service.handle.send(Command::Enable(playlist_id.clone()));
    // A playlist already listed starts right away, ahead of the queue (the user just asked for it).
    // One that is not listed yet starts when its listing closes (see `playlist_listed`).
    send_listing(&app, &service, &playlist_id, true);
    Ok(EnableOutcome::accepted())
}

/// Whether the interface's request to turn downloads on was taken, and if not, what the disk lacks.
#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct EnableOutcome {
    accepted: bool,
    needed_bytes: u64,
    free_bytes: u64,
}

impl EnableOutcome {
    fn accepted() -> Self {
        Self { accepted: true, needed_bytes: 0, free_bytes: 0 }
    }
}

/// If the playlist's listing is known and what is missing of it does not fit on the disk (keeping
/// the system's margin): `(bytes needed, bytes free)`. Unknown listing or unknown space never blocks.
fn shortfall(app: &tauri::AppHandle, service: &Service, playlist_id: &str) -> Option<(u64, u64)> {
    let listing = crate::playlist_catalog::youtube_listing(app, playlist_id).ok()??;
    let missing = listing.iter().filter(|(id, _)| !service.view.is_saved(id)).map(|(_, seconds)| *seconds);
    let needed = super::space::estimate(missing);
    let free = super::space::free_bytes(service.view.dir());
    (!super::space::enough(free, needed)).then(|| (needed, free.unwrap_or(0)))
}

/// Called when the catalog saved a page of `playlist_id`. If the playlist has downloads on and its
/// listing is now complete, the cache reconciles with it: new tracks are queued, removed ones released.
pub fn playlist_listed(app: &tauri::AppHandle, playlist_id: &str) {
    let Some(service) = app.try_state::<Service>() else { return };
    if !service.view.is_enabled(playlist_id) {
        return;
    }
    if let Some((needed, free)) = shortfall(app, &service, playlist_id) {
        let _ = app.emit("track-cache", EventPayload { kind: "no-space", video_id: String::new(), bytes: free, total: needed });
        // A playlist never reconciled has saved nothing of its own, so turning it off loses nothing;
        // one that already is saved keeps what it has and only the new tracks wait.
        let never_listed = service.view.playlists().iter().any(|(id, at)| id == playlist_id && *at == 0);
        if never_listed {
            service.handle.send(Command::ReleasePlaylist(playlist_id.to_string()));
        }
        return;
    }
    send_listing(app, &service, playlist_id, false);
}

fn send_listing(app: &tauri::AppHandle, service: &Service, playlist_id: &str, front: bool) {
    if let Ok(Some(videos)) = crate::playlist_catalog::youtube_ids(app, playlist_id) {
        service.handle.send(Command::SetPlaylist { playlist: playlist_id.to_string(), videos, front });
    }
}

/// The player (started by the backend itself, not by the page) is loading a track: downloads wait a
/// few seconds, as they do when the page says so. The worker ends the spell on its own.
pub fn player_busy(app: &tauri::AppHandle) {
    if let Some(service) = app.try_state::<Service>() {
        service.handle.send(Command::Busy(true));
    }
}

/// The player is loading or seeking (`true`) or quiet again: downloads wait while it is busy.
#[tauri::command]
pub fn set_track_cache_busy(app: tauri::AppHandle, busy: bool) -> Result<(), String> {
    service(&app)?.handle.send(Command::Busy(busy));
    Ok(())
}

/// What the cache holds for a track, or nothing: its state, size and the playlists that keep it.
#[tauri::command]
pub fn get_track_cache_entry(app: tauri::AppHandle, video_id: String) -> Result<Option<Entry>, String> {
    if !valid_video_id(&video_id) {
        return Err("track_cache_videos_invalid".into());
    }
    Ok(service(&app)?.view.entry(&video_id))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistChoice {
    id: String,
    /// Unix seconds of the last reconciliation with the playlist's listing; 0 = never.
    listed_at: u64,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Snapshot {
    entries: Vec<Entry>,
    playlists: Vec<PlaylistChoice>,
}

/// Everything the cache knows, so the interface can mark saved tracks and show which playlists
/// download. Ids, states, sizes and times only.
#[tauri::command]
pub fn get_track_cache_snapshot(app: tauri::AppHandle) -> Result<Snapshot, String> {
    let view = &service(&app)?.view;
    let playlists = view.playlists().into_iter().map(|(id, listed_at)| PlaylistChoice { id, listed_at }).collect();
    Ok(Snapshot { entries: view.snapshot(), playlists })
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Usage {
    total_bytes: u64,
    by_playlist: BTreeMap<String, u64>,
}

/// Disk used by the cache, in total and per playlist (a shared track counts for each holder).
#[tauri::command]
pub fn get_track_cache_usage(app: tauri::AppHandle) -> Result<Usage, String> {
    let view = &service(&app)?.view;
    Ok(Usage { total_bytes: view.total_bytes(), by_playlist: view.bytes_by_playlist() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_plain_ids_are_accepted() {
        assert!(valid_video_id("dQw4w9WgXcQ"));
        assert!(valid_video_id("a-b_C1"));
        assert!(!valid_video_id(""));
        assert!(!valid_video_id("../etc"));
        assert!(!valid_video_id("a b"));
        assert!(!valid_video_id(&"x".repeat(65)));
    }

    #[test]
    fn events_carry_only_ids_and_numbers() {
        let p = payload(Event::Progress { video: "abc".into(), bytes: 5, total: 9 });
        assert_eq!((p.kind, p.video_id.as_str(), p.bytes, p.total), ("progress", "abc", 5, 9));
        assert_eq!(payload(Event::Done { video: "abc".into() }).kind, "done");
        assert_eq!(payload(Event::Failed { video: "abc".into() }).kind, "failed");
        assert_eq!(payload(Event::Gate).kind, "gate");
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vibedeck-root-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    #[test]
    fn the_cache_goes_beside_the_app_unless_one_already_lives_elsewhere() {
        let base = scratch("choose");
        let (beside, local) = (base.join("app").join(CACHE_DIR), base.join("data").join(CACHE_DIR));

        // Nothing saved anywhere yet: beside the app.
        assert_eq!(choose_root(Some(beside.clone()), local.clone()), beside);

        // A cache already in the local data folder is kept, not left behind.
        fs::create_dir_all(&local).unwrap();
        fs::write(local.join(KEY_FILE), b"k").unwrap();
        assert_eq!(choose_root(Some(beside.clone()), local.clone()), local);

        // Once one exists beside the app, that one wins.
        fs::write(beside.join(KEY_FILE), b"k").unwrap();
        assert_eq!(choose_root(Some(beside.clone()), local.clone()), beside);

        // No install folder to use (Android): the local data folder.
        assert_eq!(choose_root(None, local.clone()), local);
        let _ = fs::remove_dir_all(&base);
    }

    #[test]
    fn a_folder_that_cannot_be_written_falls_back_to_the_local_data_folder() {
        let base = scratch("readonly");
        fs::create_dir_all(&base).unwrap();
        // A file where a folder is needed: the folder cannot be made.
        let blocker = base.join("blocked");
        fs::write(&blocker, b"x").unwrap();
        let local = base.join("data").join(CACHE_DIR);
        assert_eq!(choose_root(Some(blocker.join(CACHE_DIR)), local.clone()), local);
        let _ = fs::remove_dir_all(&base);
    }
}
