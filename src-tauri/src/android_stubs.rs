//! Commands the interface calls that only exist on Windows so far (YouTube Music login, library and
//! playback, DPAPI secrets, the WebView window list). Off Windows they answer "unsupported" instead
//! of being missing, so the screens that call them degrade instead of failing on an unknown command.
//! Each one is replaced by a real implementation as its phase of the Android work lands.

use serde_json::Value;

const UNSUPPORTED: &str = "youtube_unsupported_platform";

fn unsupported<T>() -> Result<T, String> {
    Err(UNSUPPORTED.to_string())
}

#[tauri::command]
pub fn get_app_webviews() -> Vec<Value> {
    Vec::new()
}

#[tauri::command]
pub fn set_app_webview_visible() -> Result<(), String> {
    unsupported()
}

#[tauri::command]
pub fn get_youtube_playlist_debug_state() -> Result<Value, String> {
    unsupported()
}

/// Signing out clears what is stored locally for the account: the session and the cached catalog.
#[tauri::command]
pub fn logout_youtube_music(app: tauri::AppHandle) -> Result<(), String> {
    crate::youtube_plan::forget(&app);
    use tauri::Manager;
    let dir = app.path().app_data_dir().map_err(|error| error.to_string())?;
    for name in ["youtube-session.bin", "secure-record.bin"] {
        match std::fs::remove_file(dir.join(name)) {
            Ok(()) => {}
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => {}
            Err(error) => return Err(error.to_string()),
        }
    }
    crate::playlist_catalog::clear_for_logout(&app).map(|_| ())
}

/// Android has its own (`android_login`); command names must be unique in the crate.
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub fn open_youtube_login() -> Result<(), String> {
    unsupported()
}

/// Android has its own (`android_login`); command names must be unique in the crate.
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub fn capture_youtube_session() -> Result<bool, String> {
    unsupported()
}

#[tauri::command]
pub fn youtube_music_healthcheck() -> Result<Value, String> {
    unsupported()
}

#[tauri::command]
pub fn resolve_youtube_audio() -> Result<Value, String> {
    unsupported()
}

#[tauri::command]
pub fn resolve_youtube_audio_bridge() -> Result<Value, String> {
    unsupported()
}

#[cfg(not(feature = "native-range-playback"))]
#[tauri::command]
pub fn play_youtube_audio_native_range() -> Result<Value, String> {
    unsupported()
}

#[cfg(not(feature = "native-range-playback"))]
#[tauri::command]
pub fn prepare_youtube_audio_native_range() -> Result<(), String> {
    unsupported()
}

#[cfg(not(feature = "native-range-playback"))]
#[tauri::command]
pub fn warm_youtube_playback_native_range() -> Result<(), String> {
    unsupported()
}

#[tauri::command]
pub fn play_youtube_audio_ump_first_response() -> Result<Value, String> {
    unsupported()
}

#[tauri::command]
pub fn play_youtube_audio_ump_stream() -> Result<Value, String> {
    unsupported()
}

#[tauri::command]
pub fn protect_secret() -> Result<Vec<u8>, String> {
    unsupported()
}

#[tauri::command]
pub fn unprotect_secret() -> Result<Vec<u8>, String> {
    unsupported()
}

#[tauri::command]
pub fn load_secure_record() -> Result<Option<String>, String> {
    Ok(None)
}

#[tauri::command]
pub fn save_secure_record() -> Result<(), String> {
    unsupported()
}

#[tauri::command]
pub fn start_oauth_listener() -> Result<u16, String> {
    unsupported()
}

#[tauri::command]
pub fn take_oauth_callback() -> Option<String> {
    None
}

#[tauri::command]
pub fn open_external_url() -> Result<(), String> {
    unsupported()
}

#[tauri::command]
pub fn exchange_google_code() -> Result<Value, String> {
    unsupported()
}

#[tauri::command]
pub fn refresh_google_token() -> Result<Value, String> {
    unsupported()
}

/// Media session updates only mean something on Android (`android_media`).
#[cfg(not(target_os = "android"))]
#[tauri::command]
pub fn update_media_session() -> Result<(), String> {
    Ok(())
}

