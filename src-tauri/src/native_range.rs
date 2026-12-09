//! Native byte-range playback: resolves a track to a signed media URL with the app's own requests
//! (page, public player script, `/player`) and the yt-dlp-ejs solver; no `pot`, no cookies on media.
//! Solver logic: yt-dlp/ejs (Unlicense) bundling meriyah (ISC) and astring (MIT); see README.

use crate::sabr::url_resolver::{assemble, parse_format, pick_audio, MediaParams};
use std::sync::{Arc, Mutex};
use vibedeck_decipher_eval::{ejs_solver, player_cache};

/// 16 characters from the URL-safe base64 alphabet; a client nonce, not a secret.
pub fn new_cpn() -> String {
    use std::hash::{BuildHasher, Hasher};
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    (0..16)
        .map(|index| {
            let mut hasher = std::collections::hash_map::RandomState::new().build_hasher();
            hasher.write_usize(index);
            ALPHABET[(hasher.finish() % 64) as usize] as char
        })
        .collect()
}

const PREPARED_LIMIT: u64 = 16 * 1024 * 1024;
const PREPARED_SLOTS: usize = 3;

#[derive(Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NativeMediaReport {
    pub stage: &'static str,
    pub error_code: Option<String>,
    pub prepared_cache_hit: bool,
    pub prepare_ms: Option<u128>,
    pub solve_ms: Option<u128>,
    /// The `/player` request, without the solver.
    pub player_ms: Option<u128>,
    pub script_cache_hit: bool,
    /// The home page came from the shared cache instead of a download.
    pub page_cache_hit: bool,
    pub script_bytes: usize,
    pub auxiliary_gets: u8,
    pub sts_declared_by_player: bool,
    pub itag_is_140: bool,
    pub format_had_cipher: bool,
    pub n_in_len: Option<usize>,
    pub n_out_len: Option<usize>,
    pub sig_in_len: Option<usize>,
    pub sig_out_len: Option<usize>,
}

/// `signatureTimestamp:<digits>` as declared by the player script itself.
fn signature_timestamp(source: &str) -> Option<u32> {
    let at = source.find("signatureTimestamp:")? + "signatureTimestamp:".len();
    let digits: String = source[at..].chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() || digits.len() > 9 {
        return None;
    }
    digits.parse().ok()
}

/// Where the caches live when the platform has no `%LOCALAPPDATA%` (Android): the app's own data
/// directory, set once at startup. Windows keeps its existing location so the caches carry over.
static BASE_DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();

#[cfg(not(windows))]
pub fn set_base_dir(dir: std::path::PathBuf) {
    let _ = BASE_DIR.set(dir);
}

fn local_dir(name: &str) -> Result<std::path::PathBuf, String> {
    if let Some(base) = BASE_DIR.get() {
        return Ok(base.join(name));
    }
    let local = std::env::var_os("LOCALAPPDATA").ok_or("native_media_localappdata_unset")?;
    Ok(std::path::PathBuf::from(local).join("VibeDeck").join(name))
}

/// The solver bundles ship inside the app (see `resources/ejs-solver/README.md`).
const EMBEDDED_SOLVER: [(&str, &[u8]); 2] = [
    ("lib.min.js", include_bytes!("../resources/ejs-solver/lib.min.js")),
    ("core.min.js", include_bytes!("../resources/ejs-solver/core.min.js")),
];

/// The solver directory with both bundles in it: files already there (a copy the user placed, or
/// an earlier run) are left alone, missing ones are written from the embedded copy.
fn solver_dir() -> Result<std::path::PathBuf, String> {
    let dir = local_dir("ejs-solver")?;
    for (name, bytes) in EMBEDDED_SOLVER {
        let file = dir.join(name);
        if !file.exists() {
            std::fs::create_dir_all(&dir).map_err(|_| "native_media_solver_dir_failed")?;
            std::fs::write(&file, bytes).map_err(|_| "native_media_solver_write_failed")?;
        }
    }
    Ok(dir)
}

/// Prepared script for this exact player source, cached on disk by content identity.
fn prepared_for(
    solver_dir: &std::path::Path,
    source: &str,
    report: &mut NativeMediaReport,
) -> Result<String, String> {
    let dir = local_dir("player-prepared")?;
    std::fs::create_dir_all(&dir).map_err(|_| "native_media_cache_dir_failed")?;
    let id = format!("{:016x}", player_cache::fnv64(source.as_bytes()));
    let path = dir.join(format!("{id}.js"));
    if let Ok(meta) = std::fs::metadata(&path) {
        if meta.len() <= PREPARED_LIMIT {
            if let Ok(text) = std::fs::read_to_string(&path) {
                report.prepared_cache_hit = true;
                return Ok(text);
            }
        }
    }
    let started = std::time::Instant::now();
    let prepared = ejs_solver::prepare_player(solver_dir, source)?;
    report.prepare_ms = Some(started.elapsed().as_millis());
    if prepared.len() as u64 > PREPARED_LIMIT {
        return Err("native_media_prepared_too_large".into());
    }
    let tmp = dir.join(format!("{id}.tmp"));
    std::fs::write(&tmp, &prepared).map_err(|_| "native_media_cache_write_failed")?;
    std::fs::rename(&tmp, &path).map_err(|_| "native_media_cache_write_failed")?;
    // Keep the newest few revisions only.
    if let Ok(read) = std::fs::read_dir(&dir) {
        let mut files: Vec<_> = read
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "js"))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, old) in files.into_iter().skip(PREPARED_SLOTS) {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(prepared)
}

/// Everything a media URL needs, resolved natively: the chosen format, the answered challenges and
/// the client version. Shared by the single-request and the playback probes.
pub struct Resolved {
    pub parts: crate::sabr::url_resolver::FormatParts,
    pub n_answer: String,
    pub sig_answer: Option<String>,
    pub cver: String,
    pub format: serde_json::Value,
}

impl Resolved {
    pub fn url(&self, range: (u64, u64), rn: u32, rbuf: u32) -> Result<reqwest::Url, &'static str> {
        let cpn = new_cpn();
        assemble(
            &self.parts,
            Some(&self.n_answer),
            self.sig_answer.as_deref(),
            &MediaParams { cver: &self.cver, cpn: &cpn, rn, range, rbuf },
        )
    }
}

const SCRIPT_LIMIT: usize = 6 * 1024 * 1024;
const SCRIPT_TTL_SECS: u64 = 7 * 24 * 60 * 60;
const SCRIPT_SLOTS: usize = 3;

/// The player script path the music page declares. Read by the strict inspector, so the path can
/// only be `/s/player/<id>/<variant>/base.js` on music.youtube.com.
fn declared_script_path(page: &[u8]) -> Result<String, String> {
    let html = std::str::from_utf8(page).map_err(|_| "native_media_page_encoding")?;
    let declaration = vibedeck_bootstrap_inspect::script_diagnostic::select_music_script(html)?;
    Ok(declaration.path().to_string())
}

/// The public player script at `path`: from the disk cache while it is fresh, otherwise one
/// cookie-less GET of the script itself.
async fn load_player_source(path: &str, report: &mut NativeMediaReport) -> Result<String, String> {
    let dir = local_dir("player-source")?;
    std::fs::create_dir_all(&dir).map_err(|_| "native_media_cache_dir_failed")?;
    let id = format!("{:016x}", player_cache::fnv64(path.as_bytes()));
    let file = dir.join(format!("{id}.js"));
    let fresh = std::fs::metadata(&file)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.elapsed().ok())
        .is_some_and(|age| age.as_secs() < SCRIPT_TTL_SECS);
    if fresh {
        if let Ok(text) = std::fs::read_to_string(&file) {
            report.script_cache_hit = true;
            report.script_bytes = text.len();
            return Ok(text);
        }
    }
    report.auxiliary_gets += 1;
    let response = crate::youtube_http::client()?
        .get(format!("https://music.youtube.com{path}"))
        .send()
        .await
        .map_err(|e| crate::youtube_http::request_error(&e))?;
    let mime = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(';').next())
        .unwrap_or("")
        .trim()
        .to_ascii_lowercase();
    if !matches!(mime.as_str(), "application/javascript" | "text/javascript") {
        return Err("native_media_script_mime".into());
    }
    let bytes = crate::youtube_http::bounded_body(response, SCRIPT_LIMIT).await?;
    let text = String::from_utf8(bytes).map_err(|_| "native_media_script_encoding")?;
    if !text.contains("signatureTimestamp:") {
        return Err("native_media_script_unexpected".into());
    }
    report.script_bytes = text.len();
    let tmp = dir.join(format!("{id}.tmp"));
    std::fs::write(&tmp, &text).map_err(|_| "native_media_cache_write_failed")?;
    std::fs::rename(&tmp, &file).map_err(|_| "native_media_cache_write_failed")?;
    if let Ok(read) = std::fs::read_dir(&dir) {
        let mut files: Vec<_> = read
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "js"))
            .filter_map(|e| Some((e.metadata().ok()?.modified().ok()?, e.path())))
            .collect();
        files.sort_by(|a, b| b.0.cmp(&a.0));
        for (_, old) in files.into_iter().skip(SCRIPT_SLOTS) {
            let _ = std::fs::remove_file(old);
        }
    }
    Ok(text)
}

/// The prepared solver script of the current player revision, kept in memory: reading the script and
/// its prepared form from disk (several MB) on every track change was pure repeated work.
struct PreparedScript {
    path: String,
    sts: Option<u32>,
    prepared: String,
}

static PREPARED_SCRIPT: Mutex<Option<Arc<PreparedScript>>> = Mutex::new(None);

async fn prepared_script(
    app: &tauri::AppHandle,
    report: &mut NativeMediaReport,
) -> Result<Arc<PreparedScript>, String> {
    let (page, page_hit) = crate::youtube_page::home_html(app).await?;
    report.page_cache_hit = page_hit;
    if !page_hit {
        report.auxiliary_gets += 1;
    }
    let path = declared_script_path(&page)?;
    let cached = PREPARED_SCRIPT
        .lock()
        .ok()
        .and_then(|slot| slot.as_ref().filter(|script| script.path == path).cloned());
    if let Some(script) = cached {
        report.script_cache_hit = true;
        report.prepared_cache_hit = true;
        return Ok(script);
    }
    let source = load_player_source(&path, report).await?;
    let sts = signature_timestamp(&source);
    let solver_dir = solver_dir()?;
    let (result, local) = tauri::async_runtime::spawn_blocking(move || {
        let mut local = NativeMediaReport::default();
        let result = prepared_for(&solver_dir, &source, &mut local);
        (result, local)
    })
    .await
    .map_err(|_| "native_media_prepare_join_failed")?;
    report.prepared_cache_hit = local.prepared_cache_hit;
    report.prepare_ms = local.prepare_ms;
    let script = Arc::new(PreparedScript { path, sts, prepared: result? });
    if let Ok(mut slot) = PREPARED_SCRIPT.lock() {
        *slot = Some(script.clone());
    }
    Ok(script)
}

/// Gets everything the first track would otherwise wait for: the shared home page, the player
/// script and its prepared form, and the persistent solver thread. Safe to call at any time.
pub async fn warm(app: &tauri::AppHandle) -> Result<(), String> {
    let started = std::time::Instant::now();
    let mut report = NativeMediaReport::default();
    let script = prepared_script(app, &mut report).await?;
    let solver_dir = solver_dir()?;
    // Starts the solver thread and evaluates the player once, so the first track does not pay for it.
    tauri::async_runtime::spawn_blocking(move || ejs_solver::prime(&solver_dir, &script.path, &script.prepared))
        .await
        .map_err(|_| "native_media_warm_join_failed")??;
    crate::write_native_log(
        app,
        &format!(
            "YouTube playback warm-up done: page_cache_hit={}, script_cache_hit={}, total_ms={}",
            report.page_cache_hit,
            report.script_cache_hit,
            started.elapsed().as_millis()
        ),
    );
    Ok(())
}

/// What the player response says about how loud the track is, as one log line (numbers and flags only).
/// Only read, never applied: it is for seeing what YouTube sends before deciding what to do with it.
fn loudness_note(payload: &serde_json::Value, format: &serde_json::Value) -> String {
    let number = |value: Option<&serde_json::Value>| match value.and_then(|v| v.as_f64()) {
        Some(db) => format!("{db:.2}"),
        None => "none".to_string(),
    };
    let per_format = payload
        .pointer("/playerConfig/audioConfig/enablePerFormatLoudness")
        .and_then(|v| v.as_bool());
    format!(
        "config_db={}, perceptual_db={}, format_db={}, per_format={}, itag={}",
        number(payload.pointer("/playerConfig/audioConfig/loudnessDb")),
        number(payload.pointer("/playerConfig/audioConfig/perceptualLoudnessDb")),
        number(format.get("loudnessDb")),
        per_format.map(|flag| flag.to_string()).unwrap_or_else(|| "none".into()),
        format.get("itag").and_then(|v| v.as_u64()).map(|itag| itag.to_string()).unwrap_or_else(|| "none".into()),
    )
}

pub async fn resolve_audio(
    app: &tauri::AppHandle,
    video: &str,
    report: &mut NativeMediaReport,
) -> Result<Resolved, String> {
    let solver_dir = solver_dir()?;
    // 1. The prepared player script (shared page, in-memory script) and its signature timestamp.
    report.stage = "prepare";
    let script = prepared_script(app, report).await?;
    let sts = script.sts;
    report.sts_declared_by_player = sts.is_some();
    // 2. The only metadata request: the app's own authenticated `/player`.
    report.stage = "player";
    let player_started = std::time::Instant::now();
    let fetch = crate::fetch_youtube_player_with_sts(app, video, sts).await?;
    report.player_ms = Some(player_started.elapsed().as_millis());
    let format = pick_audio(&fetch.payload)?.clone();
    crate::write_source_log(app, "audio-engine", "info", "loudness", &format!("loudness: video={video}, {}", loudness_note(&fetch.payload, &format)));
    report.itag_is_140 = format.get("itag").and_then(|i| i.as_u64()) == Some(140);
    let parts = parse_format(&format)?;
    report.format_had_cipher = parts.s.is_some();
    // 3. Answer the challenges from the prepared script.
    report.stage = "solve";
    let n_challenge = parts.n_challenge().ok_or("native_media_n_missing")?;
    report.n_in_len = Some(n_challenge.len());
    report.sig_in_len = parts.s.as_ref().map(|s| s.len());
    let sigs: Vec<String> = parts.s.iter().cloned().collect();
    let started = std::time::Instant::now();
    let solving = script.clone();
    let (dir, ns) = (solver_dir, vec![n_challenge.clone()]);
    let (n_out, sig_out) = tauri::async_runtime::spawn_blocking(move || {
        ejs_solver::solve_cached(&dir, &solving.path, &solving.prepared, &ns, &sigs)
    })
    .await
    .map_err(|_| "native_media_solve_join_failed")??;
    report.solve_ms = Some(started.elapsed().as_millis());
    let n_answer = n_out
        .into_iter()
        .find(|(input, _)| *input == n_challenge)
        .map(|(_, output)| output)
        .ok_or("native_media_n_unanswered")?;
    report.n_out_len = Some(n_answer.len());
    let sig_answer = match &parts.s {
        Some(s) => Some(
            sig_out
                .into_iter()
                .find(|(input, _)| input == s)
                .map(|(_, output)| output)
                .ok_or("native_media_sig_unanswered")?,
        ),
        None => None,
    };
    report.sig_out_len = sig_answer.as_ref().map(|s| s.len());
    Ok(Resolved { parts, n_answer, sig_answer, cver: fetch.client_version, format })
}


#[cfg(test)]
mod tests {
    use super::{loudness_note, signature_timestamp};

    #[test]
    fn the_loudness_note_reads_what_is_there_and_says_none_for_the_rest() {
        let payload = serde_json::json!({ "playerConfig": { "audioConfig": { "loudnessDb": 3.5, "enablePerFormatLoudness": true } } });
        let format = serde_json::json!({ "itag": 140, "loudnessDb": 3.46 });
        assert_eq!(
            loudness_note(&payload, &format),
            "config_db=3.50, perceptual_db=none, format_db=3.46, per_format=true, itag=140"
        );
        assert_eq!(
            loudness_note(&serde_json::json!({}), &serde_json::json!({})),
            "config_db=none, perceptual_db=none, format_db=none, per_format=none, itag=none"
        );
    }

    #[test]
    fn timestamp_is_read_from_the_script_and_bounded() {
        assert_eq!(signature_timestamp("x,signatureTimestamp:20759}y"), Some(20759));
        assert_eq!(signature_timestamp("signatureTimestamp:}"), None);
        assert_eq!(signature_timestamp("signatureTimestamp:12345678901"), None);
        assert_eq!(signature_timestamp("nothing here"), None);
    }
}
