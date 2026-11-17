//! The downloads outside the app's window on Android (D-022): a foreground service of type `dataSync`
//! keeps the process alive while the cache worker has work, and shows a notification with the progress.
//! The Kotlin side (`DownloadService`, `DownloadControlPlugin`) owns the platform objects; this is the
//! Rust end.
//!
//! Two directions, like the media session:
//! - the backend tells the downloads' state (`on_event`): a phase and three counters, nothing else;
//! - the platform reports what happened (`DownloadBridge.nativeCommand`, implemented below): the
//!   notification's pause and continue buttons, the system's time limit for the service, and whether the
//!   network is metered (for the "only on Wi-Fi" preference).

use std::sync::mpsc::{self, Sender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use jni::objects::{JClass, JString};
use jni::sys::jlong;
use jni::JNIEnv;
use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::Wry;

use crate::track_cache::service;
use crate::track_cache::status::Status;
use crate::track_cache::worker::Hold;

static PLUGIN: OnceLock<PluginHandle<Wry>> = OnceLock::new();
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();
static SENDER: OnceLock<Sender<Status>> = OnceLock::new();
static LAST_PROGRESS: Mutex<Option<Instant>> = Mutex::new(None);
static LAST_SENT: Mutex<Option<Status>> = Mutex::new(None);

/// The progress of a track is reported at most this often; every other change goes right away.
const PROGRESS_EVERY: Duration = Duration::from_secs(1);

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::<Wry, ()>::new("download-control")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.vibedeck.desktop", "DownloadControlPlugin")?;
            let _ = PLUGIN.set(handle.clone());
            let _ = APP.set(app.clone());
            start_sender(handle);
            Ok(())
        })
        .build()
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct Update {
    phase: &'static str,
    saved: u32,
    total: u32,
    failed: u32,
}

#[derive(Deserialize)]
struct Empty {}

/// One thread talks to the platform, in order, and only ever sends the latest state: a burst of
/// changes costs one call.
fn start_sender(handle: PluginHandle<Wry>) {
    let (tx, rx) = mpsc::channel::<Status>();
    let _ = SENDER.set(tx);
    let _ = std::thread::Builder::new().name("download-notification".into()).spawn(move || {
        while let Ok(mut latest) = rx.recv() {
            while let Ok(newer) = rx.try_recv() {
                latest = newer;
            }
            let update = Update { phase: latest.phase.as_str(), saved: latest.saved, total: latest.total, failed: latest.failed };
            if let Ok(payload) = serde_json::to_value(update) {
                let _ = handle.run_mobile_plugin::<Empty>("update", payload);
            }
        }
    });
}

/// The cache worker reported something. `progress` is the track in hand moving along (frequent), as
/// opposed to a change of state; the former is held back to one report a second.
pub fn on_event(app: &tauri::AppHandle, progress: bool) {
    if progress {
        let Ok(mut last) = LAST_PROGRESS.lock() else { return };
        if last.is_some_and(|at| at.elapsed() < PROGRESS_EVERY) {
            return;
        }
        *last = Some(Instant::now());
    }
    let Some(status) = service::current_status(app) else { return };
    let Ok(mut sent) = LAST_SENT.lock() else { return };
    if *sent == Some(status) {
        return;
    }
    let phase_changed = sent.map(|before| before.phase) != Some(status.phase);
    *sent = Some(status);
    if phase_changed {
        crate::track_cache::log::write(
            app,
            crate::track_cache::log::Level::Debug,
            "notification",
            &format!("Notification phase: {} ({} of {}, failed {})", status.phase.as_str(), status.saved, status.total, status.failed),
        );
    }
    if let Some(sender) = SENDER.get() {
        let _ = sender.send(status);
    }
}

/// Called by the platform (`DownloadBridge.nativeCommand`): a notification button, the system's
/// time limit for the service, or a change of the network's metered state.
#[no_mangle]
pub extern "system" fn Java_com_vibedeck_desktop_DownloadBridge_nativeCommand(
    mut env: JNIEnv,
    _class: JClass,
    command: JString,
    value: jlong,
) {
    let Ok(command) = env.get_string(&command) else { return };
    let command: String = command.into();
    let Some(app) = APP.get() else { return };
    if matches!(command.as_str(), "pause" | "resume" | "timeout" | "metered" | "wifi-lock-on" | "wifi-lock-off") {
        crate::track_cache::log::write(
            app,
            crate::track_cache::log::Level::Info,
            "platform",
            &format!("Platform command: {command}{}", if command == "metered" { format!(" ({})", value != 0) } else { String::new() }),
        );
    }
    match command.as_str() {
        "pause" => service::hold(app, Hold::User, true),
        // Continuing lifts both the user's pause and the system's stop.
        "resume" => {
            service::hold(app, Hold::User, false);
            service::hold(app, Hold::System, false);
        }
        "timeout" => service::hold(app, Hold::System, true),
        "metered" => service::set_metered(app, value != 0),
        _ => {}
    }
}
