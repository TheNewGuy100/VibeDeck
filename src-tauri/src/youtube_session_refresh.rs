//! Renews the stored YouTube session without asking the user to sign in again.
//!
//! The session file holds cookies captured at login, and the service rotates some of them, so after
//! a while the stored copy is refused (the response says it was not signed in). The sign-in
//! WebView's profile keeps the long-lived account cookies, and loading the site there makes the
//! service issue fresh short-lived ones; capturing them again renews the stored session.
//!
//! This is the platform seam for credentials: the desktop implementation below reads the shared
//! WebView2 profile through a hidden window. Another platform provides the same function (Android:
//! its WebView cookie store; a TV without a browser has no profile to renew from and answers
//! `NeedsLogin` so the app starts its own sign-in flow).

use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tauri::webview::PageLoadEvent;
use tauri::{Manager, WebviewUrl, WebviewWindowBuilder};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RefreshOutcome {
    /// Fresh cookies were captured and stored; the caller should repeat its request.
    Renewed,
    /// The profile is not signed in (or a sign-in is already open): the user has to sign in.
    NeedsLogin,
}

/// Attempts closer together than this reuse the previous answer instead of loading the site again.
const MIN_INTERVAL: Duration = Duration::from_secs(60);
const LOAD_TIMEOUT: Duration = Duration::from_secs(20);
/// The service rotates cookies from scripts that run after the page load event.
const SETTLE: Duration = Duration::from_secs(3);
const WINDOW_LABEL: &str = "youtube-refresh";

static LAST: Mutex<Option<(Instant, bool)>> = Mutex::new(None);
static IN_FLIGHT: tokio::sync::Mutex<()> = tokio::sync::Mutex::const_new(());

/// The answer of a recent attempt, if there is one still fresh enough to reuse.
fn recent_answer(last: &Option<(Instant, bool)>, now: Instant, min: Duration) -> Option<bool> {
    last.filter(|(at, _)| now.saturating_duration_since(*at) < min).map(|(_, renewed)| renewed)
}

fn outcome(renewed: bool) -> RefreshOutcome {
    if renewed { RefreshOutcome::Renewed } else { RefreshOutcome::NeedsLogin }
}

pub async fn refresh_from_profile(app: &tauri::AppHandle) -> Result<RefreshOutcome, String> {
    let _flight = IN_FLIGHT.lock().await;
    let remembered = LAST.lock().map(|last| recent_answer(&last, Instant::now(), MIN_INTERVAL)).unwrap_or(None);
    if let Some(renewed) = remembered {
        return Ok(outcome(renewed));
    }
    if app.get_webview_window("youtube-auth").is_some() {
        // A sign-in is open: its own capture will store the session.
        return Ok(RefreshOutcome::NeedsLogin);
    }
    crate::write_native_log(app, "YouTube session refresh: loading the site in the stored profile");
    let renewed = capture_fresh(app).await?;
    if let Ok(mut last) = LAST.lock() {
        *last = Some((Instant::now(), renewed));
    }
    crate::write_native_log(app, if renewed { "YouTube session refresh: renewed and stored" } else { "YouTube session refresh: profile is not signed in" });
    Ok(outcome(renewed))
}

async fn capture_fresh(app: &tauri::AppHandle) -> Result<bool, String> {
    if let Some(stale) = app.get_webview_window(WINDOW_LABEL) {
        let _ = stale.close();
    }
    let url = "https://music.youtube.com/".parse().map_err(|_: url::ParseError| "youtube_refresh_url_invalid")?;
    let loaded = Arc::new(tokio::sync::Notify::new());
    let on_load = Arc::clone(&loaded);
    let window = WebviewWindowBuilder::new(app, WINDOW_LABEL, WebviewUrl::External(url))
        .title("VibeDeck - Renovando sessão")
        .visible(false)
        .focused(false)
        .on_page_load(move |_, payload| {
            if matches!(payload.event(), PageLoadEvent::Finished) {
                on_load.notify_one();
            }
        })
        .build()
        .map_err(|_| "youtube_refresh_build_failed".to_string())?;
    let result = async {
        tokio::time::timeout(LOAD_TIMEOUT, loaded.notified()).await.map_err(|_| "youtube_refresh_load_timeout".to_string())?;
        tokio::time::sleep(SETTLE).await;
        let session = crate::youtube_cookie_bridge::capture(&window).await?;
        let now = crate::unix_now()?;
        if !session.has_auth_cookie(now) {
            return Ok(false);
        }
        let path = app
            .path()
            .app_data_dir()
            .map_err(|_| "youtube_refresh_directory_failed".to_string())?
            .join("youtube-session.bin");
        session.save(&path)?;
        Ok(true)
    }
    .await;
    // The hidden window never outlives the attempt, whatever happened.
    let _ = window.close();
    result
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_recent_answer_is_reused_and_an_old_one_is_not() {
        let start = Instant::now();
        assert_eq!(recent_answer(&None, start, MIN_INTERVAL), None);
        let last = Some((start, true));
        assert_eq!(recent_answer(&last, start + Duration::from_secs(10), MIN_INTERVAL), Some(true));
        assert_eq!(recent_answer(&last, start + MIN_INTERVAL, MIN_INTERVAL), None);
        let failed = Some((start, false));
        assert_eq!(recent_answer(&failed, start + Duration::from_secs(1), MIN_INTERVAL), Some(false));
    }

    #[test]
    fn the_outcome_names_what_the_caller_must_do() {
        assert_eq!(outcome(true), RefreshOutcome::Renewed);
        assert_eq!(outcome(false), RefreshOutcome::NeedsLogin);
    }
}
