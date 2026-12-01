//! YouTube Music sign-in on Android. The Kotlin side (`YouTubeLoginPlugin`) owns what only the
//! platform can do: a sign-in `Activity` with a WebView, the WebView cookie store, and an
//! Android Keystore key. This module is the Rust end: it registers that plugin, turns the cookie
//! header it reports into the same `YouTubeSession` the desktop captures, and stores it.
//!
//! It is the Android implementation of the credential seam described in `youtube_session_refresh`:
//! first sign-in (`open_youtube_login` + `capture_youtube_session`), renewal without a visible
//! sign-in (`refresh_session`), and protection of the session file (`keystore`).

use std::sync::OnceLock;

use serde::Deserialize;
use tauri::plugin::{Builder, PluginHandle, TauriPlugin};
use tauri::{Manager, Wry};

use crate::youtube_session::{unix_now, YouTubeSession};

static PLUGIN: OnceLock<PluginHandle<Wry>> = OnceLock::new();

/// Stored sessions start with this tag once the Keystore protects them; anything else is a file
/// written before that existed and is read as it is.
const KEYSTORE_TAG: &[u8] = b"VDK1";

pub fn plugin() -> TauriPlugin<Wry> {
    Builder::<Wry, ()>::new("youtube-login")
        .setup(|_app, api| {
            let handle = api.register_android_plugin("com.vibedeck.desktop", "YouTubeLoginPlugin")?;
            let _ = PLUGIN.set(handle);
            Ok(())
        })
        .build()
}

#[derive(Deserialize)]
struct LoginStatus {
    /// The sign-in screen is still open.
    open: bool,
    /// `name=value; …` for the service's hosts; empty when there are none.
    cookies: String,
}

#[derive(Deserialize)]
struct Cookies {
    cookies: String,
}

#[derive(Deserialize)]
struct Blob {
    data: String,
}

fn call<T: serde::de::DeserializeOwned>(command: &str, payload: serde_json::Value) -> Result<T, String> {
    let handle = PLUGIN.get().ok_or("android_plugin_unavailable")?;
    handle.run_mobile_plugin(command, payload).map_err(|_| format!("android_plugin_{command}_failed"))
}

async fn call_blocking<T: serde::de::DeserializeOwned + Send + 'static>(
    command: &'static str,
    payload: serde_json::Value,
) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(move || call(command, payload))
        .await
        .map_err(|_| "android_plugin_join_failed".to_string())?
}

/// Session built from a cookie header when it carries a sign-in; `None` when it does not.
fn session_from(header: &str) -> Result<Option<YouTubeSession>, String> {
    if header.trim().is_empty() {
        return Ok(None);
    }
    let now = unix_now()?;
    let session = YouTubeSession::from_cookie_header_checked(header, now)?;
    Ok(session.has_auth_cookie(now).then_some(session))
}

fn session_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    Ok(app.path().app_data_dir().map_err(|_| "android_session_directory_failed")?.join("youtube-session.bin"))
}

#[tauri::command]
pub async fn open_youtube_login(app: tauri::AppHandle) -> Result<(), String> {
    crate::youtube_plan::forget(&app);
    crate::write_native_log(&app, "Opening the YouTube sign-in screen");
    call_blocking::<serde_json::Value>("open", serde_json::json!({})).await.map(|_| ())
}

/// Polled while the sign-in screen is open: `Ok(false)` while the user has not finished, `Ok(true)`
/// once the session was captured and stored, and an error if the screen was closed without signing in.
#[tauri::command]
pub async fn capture_youtube_session(app: tauri::AppHandle) -> Result<bool, String> {
    let status: LoginStatus = call_blocking("status", serde_json::json!({})).await?;
    match session_from(&status.cookies)? {
        Some(session) => {
            session.save(&session_path(&app)?)?;
            crate::write_native_log(&app, "YouTube sign-in session captured and stored");
            let _ = call_blocking::<serde_json::Value>("close", serde_json::json!({})).await;
            Ok(true)
        }
        None if !status.open => {
            crate::write_native_log(&app, "YouTube sign-in failed: screen closed before sign-in");
            Err("youtube_login_window_closed".to_string())
        }
        None => Ok(false),
    }
}

/// Renews the stored session without a visible sign-in: a hidden WebView loads the site with the
/// cookies the platform keeps, the service issues fresh ones, and they are captured again.
/// `Ok(false)` means the platform profile is not signed in either.
pub async fn refresh_session(app: &tauri::AppHandle) -> Result<bool, String> {
    crate::write_native_log(app, "YouTube session refresh: loading the site in a hidden WebView");
    let result: Cookies = call_blocking("refresh", serde_json::json!({})).await?;
    let Some(session) = session_from(&result.cookies)? else {
        crate::write_native_log(app, "YouTube session refresh: the profile is not signed in");
        return Ok(false);
    };
    session.save(&session_path(app)?)?;
    crate::write_native_log(app, "YouTube session refresh: renewed and stored");
    Ok(true)
}

/// Encrypts or decrypts with the Android Keystore key (AES-GCM), blocking: it is called from the
/// session file code, which is synchronous and runs off the main thread.
pub fn keystore(secret: Vec<u8>, unprotect: bool) -> Result<Vec<u8>, String> {
    use base64::Engine as _;
    let engine = base64::engine::general_purpose::STANDARD;
    if unprotect {
        let Some(blob) = secret.strip_prefix(KEYSTORE_TAG) else { return Ok(secret) };
        let out: Blob = call("unprotect", serde_json::json!({ "data": engine.encode(blob) }))?;
        engine.decode(out.data).map_err(|_| "android_keystore_decode_failed".to_string())
    } else {
        let out: Blob = call("protect", serde_json::json!({ "data": engine.encode(&secret) }))?;
        let mut bytes = KEYSTORE_TAG.to_vec();
        bytes.extend(engine.decode(out.data).map_err(|_| "android_keystore_decode_failed".to_string())?);
        Ok(bytes)
    }
}
