//! The Android media session: lock screen and notification controls, and the play, next, previous
//! and seek buttons of Bluetooth headsets (a helmet's included). The Kotlin side
//! (`MediaPlaybackService`, `MediaControlPlugin`) owns the platform objects; this is the Rust end.
//!
//! Two directions:
//! - the interface tells what is playing (`update_media_session`), which the plugin forwards;
//! - the platform reports what the user pressed (`MediaBridge.nativeCommand`, implemented below),
//!   which becomes the `media-command` event the interface acts on, since the queue lives there.

use std::sync::OnceLock;

use jni::objects::{JClass, JString};
use jni::sys::jlong;
use jni::JNIEnv;
use serde::{Deserialize, Serialize};
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{Emitter, Wry};

static PLUGIN: OnceLock<PluginHandle<Wry>> = OnceLock::new();
static APP: OnceLock<tauri::AppHandle> = OnceLock::new();

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::<Wry, ()>::new("media-control")
        .setup(|app, api| {
            let handle = api.register_android_plugin("com.vibedeck.desktop", "MediaControlPlugin")?;
            let _ = PLUGIN.set(handle);
            let _ = APP.set(app.clone());
            Ok(())
        })
        .build()
}

/// What is playing. Only text and numbers: no URL, no id.
#[derive(Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MediaUpdate {
    has_track: bool,
    title: String,
    artist: String,
    album: String,
    duration_ms: u64,
    position_ms: u64,
    playing: bool,
    /// An https address of the cover, or empty.
    #[serde(default)]
    artwork_url: String,
}

#[derive(Deserialize)]
struct Empty {}

#[tauri::command]
pub async fn update_media_session(update: MediaUpdate) -> Result<(), String> {
    let handle = PLUGIN.get().ok_or("android_media_unavailable")?;
    let payload = serde_json::to_value(update).map_err(|_| "android_media_payload_invalid")?;
    // The plugin call blocks until the platform answers, so it runs off the async workers.
    let handle = handle.clone();
    tauri::async_runtime::spawn_blocking(move || handle.run_mobile_plugin::<Empty>("update", payload))
        .await
        .map_err(|_| "android_media_join_failed".to_string())?
        .map(|_| ())
        .map_err(|_| "android_media_update_failed".to_string())
}

/// Keeps the app's language on the Android side, for the notifications. Best effort: a failure only leaves them in
/// the language they had.
pub fn set_language(language: String) {
    let Some(handle) = PLUGIN.get().cloned() else { return };
    std::thread::spawn(move || {
        let _ = handle.run_mobile_plugin::<Empty>("setLanguage", serde_json::json!({ "language": language }));
    });
}

/// Called by the platform (`MediaBridge.nativeCommand`) for every button press or focus change.
#[no_mangle]
pub extern "system" fn Java_com_vibedeck_desktop_MediaBridge_nativeCommand(
    mut env: JNIEnv,
    _class: JClass,
    command: JString,
    position_ms: jlong,
) {
    let Ok(command) = env.get_string(&command) else { return };
    let command: String = command.into();
    if let Some(app) = APP.get() {
        // Every button is answered by the backend (D-021): the page is frozen with the screen off.
        // It only gets what the backend could not handle (nothing was ever played).
        if crate::queue_controller::media_command(app, &command, position_ms) {
            return;
        }
        let _ = app.emit("media-command", serde_json::json!({ "command": command, "positionMs": position_ms }));
    }
}

/// Tells the media session what is playing, from the backend's own state, for when the interface
/// is not there to do it (a track change while the page is frozen). Best effort.
pub fn publish_current(app: &tauri::AppHandle) {
    let _ = app;
    let Some(handle) = PLUGIN.get().cloned() else { return };
    let snapshot = crate::audio::AudioEngine::snapshot();
    let update = match snapshot.track {
        Some(track) => MediaUpdate {
            has_track: true,
            title: clip(&track.title),
            artist: clip(&track.artist),
            album: clip(&track.album),
            duration_ms: (snapshot.duration.max(0.0) * 1000.0) as u64,
            position_ms: (snapshot.position.max(0.0) * 1000.0) as u64,
            playing: snapshot.is_playing,
            artwork_url: artwork_for_notification(track.cover_url.as_deref()),
        },
        None => return,
    };
    let Ok(payload) = serde_json::to_value(update) else { return };
    std::thread::spawn(move || {
        let _ = handle.run_mobile_plugin::<Empty>("update", payload);
    });
}

fn clip(value: &str) -> String {
    value.trim().chars().take(200).collect()
}

/// An https cover only, asked at a size a notification can use (the same rule as the interface).
fn artwork_for_notification(url: Option<&str>) -> String {
    let value = url.unwrap_or("").trim();
    if !value.starts_with("https://") || value.len() > 2000 {
        return String::new();
    }
    regex_replace_size(value)
}

fn regex_replace_size(url: &str) -> String {
    // `=wNNN-hNNN` and `=sNNN` thumbnails (Google's image hosts) are raised to 544 px.
    let mut out = url.to_string();
    if let Some(start) = out.find("=w") {
        let rest = &out[start + 2..];
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 && rest[digits..].starts_with("-h") {
            let after_h = &rest[digits + 2..];
            let h_digits = after_h.chars().take_while(|c| c.is_ascii_digit()).count();
            if h_digits > 0 {
                let end = start + 2 + digits + 2 + h_digits;
                out.replace_range(start..end, "=w544-h544");
                return out;
            }
        }
    }
    if let Some(start) = out.find("=s") {
        let rest = &out[start + 2..];
        let digits = rest.chars().take_while(|c| c.is_ascii_digit()).count();
        if digits > 0 {
            out.replace_range(start..start + 2 + digits, "=s544");
        }
    }
    out
}
