//! The signed-in music.youtube.com home page, fetched once and shared. Resolving a track needs two
//! things from it (the player script it declares and the InnerTube config), and both used to download
//! the whole page on every track change. The body only lives in memory, for a few minutes, and is
//! dropped when a request that depended on it fails.

use std::sync::{Arc, Mutex, OnceLock};
use std::time::{Duration, Instant};

const TTL: Duration = Duration::from_secs(10 * 60);
const BODY_LIMIT: usize = 4 * 1024 * 1024;

struct Entry {
    at: Instant,
    body: Arc<Vec<u8>>,
}

static CACHE: Mutex<Option<Entry>> = Mutex::new(None);
static FETCH_LOCK: OnceLock<tokio::sync::Mutex<()>> = OnceLock::new();

/// Whether an entry stored at `at` may still be used at `now`.
pub(crate) fn is_fresh(at: Instant, now: Instant, ttl: Duration) -> bool {
    now.checked_duration_since(at).is_some_and(|age| age < ttl)
}

fn cached() -> Option<Arc<Vec<u8>>> {
    let slot = CACHE.lock().ok()?;
    let entry = slot.as_ref()?;
    is_fresh(entry.at, Instant::now(), TTL).then(|| entry.body.clone())
}

/// Forgets the page; the next call downloads it again.
pub(crate) fn invalidate() {
    if let Ok(mut slot) = CACHE.lock() {
        *slot = None;
    }
}

/// The home page body and whether it came from the cache. Concurrent callers share one download.
pub(crate) async fn home_html(app: &tauri::AppHandle) -> Result<(Arc<Vec<u8>>, bool), String> {
    use tauri::Manager;
    if let Some(body) = cached() {
        return Ok((body, true));
    }
    let _guard = FETCH_LOCK
        .get_or_init(|| tokio::sync::Mutex::new(()))
        .lock()
        .await;
    if let Some(body) = cached() {
        return Ok((body, true));
    }
    let session_path = app
        .path()
        .app_data_dir()
        .map_err(|_| "native_media_directory_failed")?
        .join("youtube-session.bin");
    let session = crate::youtube_session::YouTubeSession::load(&session_path)
        .map_err(|_| "native_media_session_unavailable")?;
    let now = crate::unix_now().map_err(|_| "native_media_clock_failed")?;
    let cookie = session
        .cookie_header_for("https://music.youtube.com/", now)
        .map_err(|_| "native_media_session_ineligible")?;
    let response = crate::youtube_http::client()?
        .get("https://music.youtube.com/")
        .header("Cookie", cookie)
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/131 Safari/537.36",
        )
        .send()
        .await
        .map_err(|error| crate::youtube_http::request_error(&error))?;
    let body = Arc::new(crate::youtube_http::bounded_body(response, BODY_LIMIT).await?);
    crate::youtube_plan::observe(app, &body);
    if let Ok(mut slot) = CACHE.lock() {
        *slot = Some(Entry {
            at: Instant::now(),
            body: body.clone(),
        });
    }
    Ok((body, false))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_is_fresh_until_its_ttl() {
        let start = Instant::now();
        assert!(is_fresh(start, start, TTL));
        assert!(is_fresh(start, start + Duration::from_secs(599), TTL));
        assert!(!is_fresh(start, start + TTL, TTL));
        assert!(!is_fresh(start + Duration::from_secs(5), start, TTL), "a clock that went back is not fresh");
    }

    #[test]
    fn invalidate_empties_the_cache() {
        if let Ok(mut slot) = CACHE.lock() {
            *slot = Some(Entry { at: Instant::now(), body: Arc::new(vec![1, 2, 3]) });
        }
        assert!(cached().is_some());
        invalidate();
        assert!(cached().is_none());
    }
}
