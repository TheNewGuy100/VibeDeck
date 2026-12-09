//! Native byte-range playback session: header + `sidx`, paced chunks, pause/seek/renewal/end, driven by
//! a background task while the audio engine plays the UMP bodies it receives. Needs no `pot` and sends no
//! cookies on media requests; see `native_range` for how the signed URL is produced.

use crate::audio::{AudioEngine, PlayerActivation, SeekRequest};
use crate::native_range::{resolve_audio, NativeMediaReport, Resolved};
use crate::sabr::range_plan::{parse_sidx, plan_ranges, segment_at, ump_media_bytes, SegmentIndex};
use crate::sabr::range_policy::{decide, secs_to_expiry, Action, Inputs};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

const CHUNK_BYTES: u64 = 192 * 1024;
const AHEAD_MS: u64 = 30_000;
const MIN_GAP: Duration = Duration::from_millis(350);
const TICK: Duration = Duration::from_millis(250);
/// How long a seek waits for further targets (slider drag) before the stream is restarted.
const SEEK_SETTLE: Duration = Duration::from_millis(300);
const BODY_LIMIT: usize = 2 * 1024 * 1024;
const MAX_CONSECUTIVE_FAILURES: u8 = 3;
const MAX_RENEWAL_FAILURES: u8 = 2;
/// Chunks fetched before the engine starts. One (~12 s of 128 kbps audio) is enough: the driver keeps
/// filling ahead, and a seek restart already starts from a single chunk.
const START_CHUNKS: usize = 1;
/// Requests at the start of a track that go out back to back (the header and the first chunk).
const START_BURST: u8 = 2;
/// How long a prepared next track stays usable (its media URL lives for hours).
const PREPARED_TTL: Duration = Duration::from_secs(8 * 60);
/// Tracks kept prepared at once: the next two and the previous one (or the track itself on repeat).
const PREPARED_SLOTS: usize = 3;

type Body = Result<Vec<u8>, String>;

enum Command {
    /// Target in seconds, plus where to report when the stream was restarted (or why not).
    Seek(f64, mpsc::Sender<Result<(), String>>),
}

struct Handle {
    cancel: Arc<AtomicBool>,
    commands: mpsc::Sender<Command>,
    activation_sequence: u64,
}

static SESSION: Mutex<Option<Handle>> = Mutex::new(None);

/// One byte-range POST with the 2-byte body; only 2xx with a UMP content type succeeds.
pub async fn fetch_body(http: &reqwest::Client, url: reqwest::Url) -> Result<Vec<u8>, String> {
    fetch_body_patient(http, url, None).await
}

/// The code of a body that went quiet for longer than the caller allows.
pub const BODY_STALLED: &str = "track_cache_stalled";

/// As [`fetch_body`], and with `silence` set, a body that stops arriving for that long is given up on
/// (the caller tries again on a new connection) instead of waiting for the whole request's deadline.
/// Playback does not set it: a slow song in the player must keep waiting rather than fail.
pub async fn fetch_body_patient(http: &reqwest::Client, url: reqwest::Url, silence: Option<Duration>) -> Result<Vec<u8>, String> {
    let watch = SlowWatch {
        started: Instant::now(),
        stage: std::sync::atomic::AtomicU8::new(0),
        headers_ms: std::sync::atomic::AtomicU64::new(0),
        last_byte_ms: std::sync::atomic::AtomicU64::new(0),
        expected: std::sync::atomic::AtomicU64::new(0),
        received: std::sync::atomic::AtomicU64::new(0),
        chunks: std::sync::atomic::AtomicU32::new(0),
        peer: Mutex::new(String::new()),
    };
    let result = fetch_body_inner(http, url, &watch, silence).await;
    watch.stage.store(3, std::sync::atomic::Ordering::Relaxed);
    result
}

/// Says where a slow request spent its time (waiting for the first answer, or for the body), also
/// when the request is dropped because a deadline passed. No address and no id.
struct SlowWatch {
    started: Instant,
    /// 0 = waiting for the first answer, 1 = reading the body, 3 = finished.
    stage: std::sync::atomic::AtomicU8,
    /// When the answer's headers arrived, and when the last piece of the body did (ms since the start).
    headers_ms: std::sync::atomic::AtomicU64,
    last_byte_ms: std::sync::atomic::AtomicU64,
    /// The size the server announced (0 = not announced) and what has arrived so far.
    expected: std::sync::atomic::AtomicU64,
    received: std::sync::atomic::AtomicU64,
    chunks: std::sync::atomic::AtomicU32,
    /// Who answered: the HTTP version, the server's address and its `server` header. Never a path or a query.
    peer: Mutex<String>,
}

impl SlowWatch {
    fn detail(&self) -> String {
        use std::sync::atomic::Ordering::Relaxed;
        let now = self.started.elapsed().as_millis() as u64;
        let last = self.last_byte_ms.load(Relaxed).max(self.headers_ms.load(Relaxed));
        let peer = self.peer.lock().map(|peer| peer.clone()).unwrap_or_default();
        format!(
            "{peer}, headers_ms={}, body={} of {} bytes in {} pieces, silent_ms={}",
            self.headers_ms.load(Relaxed),
            self.received.load(Relaxed),
            self.expected.load(Relaxed),
            self.chunks.load(Relaxed),
            now.saturating_sub(last),
        )
    }
}

impl Drop for SlowWatch {
    fn drop(&mut self) {
        let stage = self.stage.load(std::sync::atomic::Ordering::Relaxed);
        let ms = self.started.elapsed().as_millis();
        if stage != 3 {
            eprintln!(
                "VibeDeck slow request: dropped while {}, after_ms={ms}, {}",
                if stage == 0 { "waiting_first_answer" } else { "reading_body" },
                self.detail()
            );
        } else if ms > 2000 {
            eprintln!("VibeDeck slow request: finished, total_ms={ms}, {}", self.detail());
        }
    }
}

async fn fetch_body_inner(http: &reqwest::Client, url: reqwest::Url, watch: &SlowWatch, silence: Option<Duration>) -> Result<Vec<u8>, String> {
    let response = http
        .post(url)
        .header("Origin", "https://music.youtube.com")
        .header("Referer", "https://music.youtube.com/")
        .header("Accept", "*/*")
        .header(
            "User-Agent",
            "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36",
        )
        .body(vec![0x78u8, 0x00])
        .send()
        .await
        .map_err(|e| crate::youtube_http::request_error(&e).to_string())?;
    let status = response.status();
    watch.stage.store(1, std::sync::atomic::Ordering::Relaxed);
    watch.headers_ms.store(watch.started.elapsed().as_millis() as u64, std::sync::atomic::Ordering::Relaxed);
    watch.expected.store(response.content_length().unwrap_or(0), std::sync::atomic::Ordering::Relaxed);
    if let Ok(mut peer) = watch.peer.lock() {
        let server = response
            .headers()
            .get(reqwest::header::SERVER)
            .and_then(|v| v.to_str().ok())
            .map(|v| v.chars().take(40).collect::<String>())
            .unwrap_or_default();
        *peer = format!(
            "version={:?}, remote={}, server={server}",
            response.version(),
            response.remote_addr().map(|addr| addr.ip().to_string()).unwrap_or_default(),
        );
    }
    if matches!(status.as_u16(), 401 | 403) {
        return Err("native_range_access_denied".into());
    }
    // The server asking for calm (too many requests, or temporarily unavailable): told apart from an
    // ordinary failure, so the cache worker can slow down instead of insisting.
    if matches!(status.as_u16(), 429 | 503) {
        return Err("native_range_throttled".into());
    }
    if !status.is_success() {
        return Err("native_range_http_status".into());
    }
    let ump = response
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.starts_with("application/vnd.yt-ump"));
    if !ump {
        return Err("native_range_not_ump".into());
    }
    // The body is read here, piece by piece, so a stalled one says how far it got.
    use std::sync::atomic::Ordering::Relaxed;
    if response.content_length().is_some_and(|length| length > BODY_LIMIT as u64) {
        return Err("youtube_http_body_too_large".into());
    }
    let mut response = response;
    let mut bytes = Vec::new();
    loop {
        let next = match silence {
            Some(limit) => match tokio::time::timeout(limit, response.chunk()).await {
                Ok(next) => next,
                Err(_) => {
                    eprintln!("VibeDeck slow request: gave up after silence, after_ms={}, {}", watch.started.elapsed().as_millis(), watch.detail());
                    return Err(BODY_STALLED.into());
                }
            },
            None => response.chunk().await,
        };
        let Some(chunk) = next.map_err(|error| crate::youtube_http::request_error(&error).to_string())? else { break };
        if chunk.len() > BODY_LIMIT.saturating_sub(bytes.len()) {
            return Err("youtube_http_body_too_large".into());
        }
        bytes.extend_from_slice(&chunk);
        watch.received.store(bytes.len() as u64, Relaxed);
        watch.chunks.fetch_add(1, Relaxed);
        watch.last_byte_ms.store(watch.started.elapsed().as_millis() as u64, Relaxed);
    }
    Ok(bytes)
}

struct Feeder {
    video: String,
    /// `None` when the track is served from the cache and there is no stream address (D-019).
    resolved: Option<Resolved>,
    /// A saved copy of the track: ranges are answered from it, without any request.
    cache: Option<crate::track_cache::cipher::BlockReader>,
    http: reqwest::Client,
    rn: u32,
    last: Instant,
    denied: bool,
    /// Requests left that skip the pacing gap (the start of a track).
    burst: u8,
}

/// The pause before the next request: none while the start burst lasts, then `MIN_GAP` since the last.
fn gap_wait(burst: &mut u8, since_last: Duration) -> Duration {
    if *burst > 0 {
        *burst -= 1;
        return Duration::ZERO;
    }
    MIN_GAP.saturating_sub(since_last)
}

impl Feeder {
    /// Whether bodies come from the local cache, as plain media bytes rather than UMP responses.
    fn is_cached(&self) -> bool {
        self.cache.is_some()
    }

    /// The media bytes of one body, whichever way it came.
    fn media_of(&self, body: &[u8]) -> Vec<u8> {
        if self.is_cached() { body.to_vec() } else { ump_media_bytes(body) }
    }

    async fn get(&mut self, range: (u64, u64), rbuf: u32) -> Result<Vec<u8>, String> {
        if let Some(cache) = self.cache.as_mut() {
            // Plain media bytes, not a UMP response: the engine is told so (see `is_cached`).
            return crate::track_cache::offline::read_range(cache, range.0, range.1)
                .map_err(|_| "native_range_cache_read_failed".to_string());
        }
        let wait = gap_wait(&mut self.burst, self.last.elapsed());
        if !wait.is_zero() {
            tokio::time::sleep(wait).await;
        }
        self.rn += 1;
        let url = self.resolved.as_ref().ok_or("native_range_not_resolved")?.url(range, self.rn, rbuf)?;
        let body = fetch_body(&self.http, url).await;
        self.last = Instant::now();
        body
    }
}

struct Stream {
    tx: Option<mpsc::Sender<Body>>,
    plan: Vec<(u64, u64)>,
    next: usize,
    /// Media time (ms) covered by what was requested so far.
    sent_ms: u64,
    /// Media time (ms) that the engine's position 0 corresponds to.
    base_ms: u64,
}

fn end_time(index: &SegmentIndex, byte_end: u64) -> u64 {
    index
        .segments
        .iter()
        .rposition(|s| s.start <= byte_end)
        .map_or(0, |i| index.segments[i].start_ms + index.segments[i].dur_ms)
}

fn engine_position_ms() -> u64 {
    (AudioEngine::position() * 1000.0).max(0.0) as u64
}

fn range_u64(format: &serde_json::Value, key: &str, field: &str) -> Option<u64> {
    format.get(key)?.get(field)?.as_str()?.parse().ok()
}

fn current_sequence() -> u64 {
    AudioEngine::snapshot().activation_sequence
}

/// A track resolved up to its first chunk: everything `play` needs before the engine starts.
struct Opened {
    feeder: Feeder,
    header: Vec<u8>,
    index: SegmentIndex,
    first_chunk: Option<((u64, u64), Vec<u8>)>,
}

#[derive(Default)]
struct Timings {
    resolve_ms: u128,
    header_ms: u128,
}

/// Resolves the media URL, then fetches the header and parses the index.
async fn open(
    app: &tauri::AppHandle,
    video_id: &str,
    report: &mut NativeMediaReport,
) -> Result<(Opened, Timings), String> {
    let started = Instant::now();
    // A track saved by the cache plays from it: no resolve, no request (D-019).
    if let Some(reader) = crate::track_cache::service::cached_reader(app, video_id) {
        if let Ok(opened) = open_cached(video_id, reader).await {
            return Ok((opened, Timings::default()));
        }
    }
    let resolved = resolve_audio(app, video_id, report).await?;
    let resolve_ms = started.elapsed().as_millis();
    let init_end = range_u64(&resolved.format, "initRange", "end").ok_or("native_range_init_missing")?;
    let index_start =
        range_u64(&resolved.format, "indexRange", "start").ok_or("native_range_index_missing")?;
    let index_end =
        range_u64(&resolved.format, "indexRange", "end").ok_or("native_range_index_missing")?;
    if index_start <= init_end || index_end <= index_start || index_end > 4 * 1024 * 1024 {
        return Err("native_range_ranges_rejected".into());
    }
    let feeder = Feeder {
        video: video_id.to_string(),
        resolved: Some(resolved),
        cache: None,
        http: crate::youtube_http::client()?,
        rn: 0,
        last: Instant::now() - MIN_GAP,
        denied: false,
        burst: START_BURST,
    };
    let header_started = Instant::now();
    let opened = read_header(feeder, index_start, index_end).await?;
    let header_ms = header_started.elapsed().as_millis();
    Ok((opened, Timings { resolve_ms, header_ms }))
}

/// Fetches the header (init + index) and parses the segment index.
async fn read_header(mut feeder: Feeder, index_start: u64, index_end: u64) -> Result<Opened, String> {
    let header = feeder.get((0, index_end), 0).await?;
    let media = feeder.media_of(&header);
    if media.len() as u64 != index_end + 1 {
        return Err("native_range_header_incomplete".into());
    }
    let mut index = parse_sidx(&media[index_start as usize..], index_start)?;
    index.header_end = index_end;
    Ok(Opened { feeder, header, index, first_chunk: None })
}

/// Opens a track from its saved copy. The index sits where the file says it does, instead of where
/// the stream description would have said.
async fn open_cached(video_id: &str, mut reader: crate::track_cache::cipher::BlockReader) -> Result<Opened, String> {
    let total = reader.len();
    let (index_start, index_end) = crate::track_cache::offline::locate_index(&mut reader, total)
        .map_err(|_| "native_range_cache_layout".to_string())?;
    let feeder = Feeder {
        video: video_id.to_string(),
        resolved: None,
        cache: Some(reader),
        http: crate::youtube_http::client()?,
        rn: 0,
        last: Instant::now(),
        denied: false,
        burst: 0,
    };
    read_header(feeder, index_start, index_end).await
}

/// A prepared slot is only handed out for the track it was made for, while it is still fresh.
struct PreparedSlot<T> {
    video: String,
    at: Instant,
    value: T,
}

/// Takes the prepared value for `video` if it is still fresh. Stale entries are dropped on the way;
/// entries for other tracks stay.
fn take_if_fresh<T>(slots: &mut Vec<PreparedSlot<T>>, video: &str, now: Instant, ttl: Duration) -> Option<T> {
    slots.retain(|held| crate::youtube_page::is_fresh(held.at, now, ttl));
    let position = slots.iter().position(|held| held.video == video)?;
    Some(slots.remove(position).value)
}

/// Adds a prepared track, replacing one for the same video and dropping the oldest beyond `capacity`.
fn store_prepared<T>(slots: &mut Vec<PreparedSlot<T>>, entry: PreparedSlot<T>, capacity: usize) {
    slots.retain(|held| held.video != entry.video);
    slots.push(entry);
    while slots.len() > capacity {
        slots.remove(0);
    }
}

static PREPARED: Mutex<Vec<PreparedSlot<Opened>>> = Mutex::new(Vec::new());
static PREPARING: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn take_prepared(video_id: &str) -> Option<Opened> {
    let mut slots = PREPARED.lock().ok()?;
    take_if_fresh(&mut slots, video_id, Instant::now(), PREPARED_TTL)
}

/// Resolves the next track ahead of time (media URL, header, index and the first chunk) so that
/// `play` can start it without any request. Reads only; nothing starts playing. One slot, one
/// preparation at a time, and a failure just means the track is resolved when it is played.
pub async fn prepare(app: &tauri::AppHandle, video_id: &str) -> Result<(), String> {
    let already = PREPARED.lock().ok().is_some_and(|slots| {
        slots.iter().any(|held| held.video == video_id && crate::youtube_page::is_fresh(held.at, Instant::now(), PREPARED_TTL))
    });
    if already {
        return Ok(());
    }
    {
        let mut preparing = PREPARING.lock().map_err(|_| "native_range_state_poisoned")?;
        if preparing.iter().any(|video| video == video_id) {
            return Ok(());
        }
        preparing.push(video_id.to_string());
    }
    let result = prepare_track(app, video_id).await;
    if let Ok(mut preparing) = PREPARING.lock() {
        preparing.retain(|video| video != video_id);
    }
    result
}

async fn prepare_track(app: &tauri::AppHandle, video_id: &str) -> Result<(), String> {
    let started = Instant::now();
    let mut report = NativeMediaReport::default();
    let (mut opened, timings) = match open(app, video_id, &mut report).await {
        Ok(value) => value,
        Err(code) => {
            crate::youtube_page::invalidate();
            return Err(code);
        }
    };
    let plan = plan_ranges(&opened.index, 0, false, CHUNK_BYTES, 4000);
    if let Some(&range) = plan.first() {
        let body = opened.feeder.get(range, 0).await?;
        opened.first_chunk = Some((range, body));
    }
    if let Ok(mut slots) = PREPARED.lock() {
        store_prepared(&mut slots, PreparedSlot { video: video_id.to_string(), at: Instant::now(), value: opened }, PREPARED_SLOTS);
    }
    crate::write_native_log(
        app,
        &format!(
            "YouTube next-track preparation ready: page_cache_hit={}, script_cache_hit={}, player_ms={}, solve_ms={}, resolve_ms={}, header_ms={}, total_ms={}",
            report.page_cache_hit,
            report.script_cache_hit,
            report.player_ms.unwrap_or(0),
            report.solve_ms.unwrap_or(0),
            timings.resolve_ms,
            timings.header_ms,
            started.elapsed().as_millis()
        ),
    );
    Ok(())
}

/// Starts native playback of `video_id`. Returns once the engine is playing; a background task keeps
/// feeding it. Any failure before that point is returned so the caller can fall back to another path.
/// A track prepared by `prepare` starts without a single request.
pub async fn play(
    app: &tauri::AppHandle,
    video_id: &str,
    activation: PlayerActivation,
) -> Result<serde_json::Value, String> {
    cancel();
    let started = Instant::now();
    let sequence = activation.activation_sequence;
    let mut report = NativeMediaReport::default();
    let (opened, timings, prepared_hit) = match take_prepared(video_id) {
        Some(opened) => (opened, Timings::default(), true),
        None => match open(app, video_id, &mut report).await {
            Ok((opened, timings)) => (opened, timings, false),
            Err(code) => {
                // A request that depended on the cached page failed: do not reuse it for the retry.
                crate::youtube_page::invalidate();
                return Err(code);
            }
        },
    };
    let Opened { mut feeder, header, index, mut first_chunk } = opened;

    let (tx, rx) = mpsc::channel::<Body>();
    tx.send(Ok(header.clone())).map_err(|_| "native_range_channel_closed")?;
    let mut stream = Stream {
        tx: Some(tx),
        plan: plan_ranges(&index, 0, false, CHUNK_BYTES, 4000),
        next: 0,
        sent_ms: 0,
        base_ms: 0,
    };
    let chunk_started = Instant::now();
    match first_chunk.take() {
        Some((range, body)) if stream.plan.first() == Some(&range) => {
            stream
                .tx
                .as_ref()
                .ok_or("native_range_channel_closed")?
                .send(Ok(body))
                .map_err(|_| "native_range_channel_closed")?;
            stream.sent_ms = end_time(&index, range.1);
            stream.next = 1;
        }
        _ => prefetch(&mut feeder, &mut stream, &index, START_CHUNKS).await?,
    }
    let first_chunk_ms = chunk_started.elapsed().as_millis();
    let engine_started = Instant::now();
    let engine_activation = activation.clone();
    let cached = feeder.is_cached();
    // How loud YouTube says this track is: the engine takes it when the track starts (a saved track has none here).
    let loudness_db = match feeder.resolved.as_ref() {
        Some(resolved) => resolved.format.get("loudnessDb").and_then(|value| value.as_f64()).map(|db| db as f32),
        None => crate::track_cache::service::cached_loudness(app, video_id),
    };
    AudioEngine::set_pending_loudness(loudness_db);
    let started_engine = tauri::async_runtime::spawn_blocking(move || {
        if cached {
            AudioEngine::play_media_receiver(rx, engine_activation)
        } else {
            AudioEngine::play_ump_receiver(rx, engine_activation)
        }
    })
    .await
    .map_err(|_| "native_range_engine_join_failed".to_string())
    .and_then(|result| result);
    if let Err(code) = started_engine {
        // The track never started: its loudness must not be left for whichever track starts next.
        AudioEngine::set_pending_loudness(None);
        return Err(code);
    }
    crate::write_source_log(
        app,
        "audio-engine",
        "info",
        "loudness",
        &format!(
            "normalization: video={video_id}, loudness_db={}, gain_db={:.2}, enabled={}",
            loudness_db.map(|db| format!("{db:.2}")).unwrap_or_else(|| "none".into()),
            crate::audio::normalization_gain_db(loudness_db),
            crate::audio::normalization_enabled(),
        ),
    );
    crate::write_native_log(
        app,
        &format!(
            "YouTube playback start timings: prepared={prepared_hit}, page_cache_hit={}, script_cache_hit={}, player_ms={}, solve_ms={}, resolve_ms={}, header_ms={}, first_chunk_ms={first_chunk_ms}, engine_ms={}, total_ms={}",
            report.page_cache_hit,
            report.script_cache_hit,
            report.player_ms.unwrap_or(0),
            report.solve_ms.unwrap_or(0),
            timings.resolve_ms,
            timings.header_ms,
            engine_started.elapsed().as_millis(),
            started.elapsed().as_millis()
        ),
    );

    let cancel_flag = Arc::new(AtomicBool::new(false));
    let (commands, command_rx) = mpsc::channel::<Command>();
    if let Ok(mut slot) = SESSION.lock() {
        *slot = Some(Handle {
            cancel: cancel_flag.clone(),
            commands,
            activation_sequence: sequence,
        });
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        drive(app, feeder, index, header, stream, sequence, cancel_flag, command_rx).await;
    });
    Ok(serde_json::json!({
        "scope": "native_byte_range",
        "audioEngineStarted": true,
        "continuation": true,
        "seek": true
    }))
}

async fn prefetch(
    feeder: &mut Feeder,
    stream: &mut Stream,
    index: &SegmentIndex,
    count: usize,
) -> Result<(), String> {
    for _ in 0..count {
        let Some(&(a, b)) = stream.plan.get(stream.next) else { break };
        let body = feeder.get((a, b), 0).await?;
        stream
            .tx
            .as_ref()
            .ok_or("native_range_channel_closed")?
            .send(Ok(body))
            .map_err(|_| "native_range_channel_closed")?;
        stream.sent_ms = end_time(index, b);
        stream.next += 1;
    }
    Ok(())
}

/// Stops the running session, if any. The engine is stopped by the caller.
pub fn cancel() {
    if let Ok(mut slot) = SESSION.lock() {
        if let Some(handle) = slot.take() {
            handle.cancel.store(true, Ordering::Release);
        }
    }
}

/// Routes a UI seek to the running native session and waits (bounded) until the stream was
/// restarted, so the snapshot the UI gets back already carries the new revision. `Ok(false)` means
/// there is no session (the caller keeps its own path); the engine validates track, queue
/// generation and revision.
pub async fn seek(request: &SeekRequest) -> Result<bool, String> {
    let sequence = current_sequence();
    let started = Instant::now();
    let (ack_tx, ack_rx) = mpsc::channel::<Result<(), String>>();
    {
        let slot = SESSION.lock().map_err(|_| "native_range_state_poisoned")?;
        let Some(handle) = slot.as_ref() else {
            eprintln!("VibeDeck native range seek ignored: no session");
            return Ok(false);
        };
        if handle.activation_sequence != sequence || handle.cancel.load(Ordering::Acquire) {
            eprintln!("VibeDeck native range seek ignored: session is stale or cancelled");
            return Ok(false);
        }
        if let Err(code) = AudioEngine::validate_seek(request) {
            eprintln!("VibeDeck native range seek rejected: {code}");
            return Err(code);
        }
        handle
            .commands
            .send(Command::Seek(request.seconds, ack_tx))
            .map_err(|_| {
                eprintln!("VibeDeck native range seek not delivered: session gone");
                "native_range_session_gone".to_string()
            })?;
    }
    let outcome = tauri::async_runtime::spawn_blocking(move || ack_rx.recv_timeout(Duration::from_secs(12)))
        .await
        .map_err(|_| "native_range_seek_join_failed".to_string())?;
    match outcome {
        Ok(Ok(())) => {
            eprintln!("VibeDeck native range seek done: elapsed_ms={}", started.elapsed().as_millis());
            Ok(true)
        }
        Ok(Err(code)) => Err(code),
        Err(error) => {
            // Disconnected: the session ended without answering. Timeout: it never got to it.
            eprintln!("VibeDeck native range seek unanswered: reason={error:?}, elapsed_ms={}", started.elapsed().as_millis());
            Err("native_range_seek_timeout".to_string())
        }
    }
}

fn finish_session(sequence: u64) {
    if let Ok(mut slot) = SESSION.lock() {
        if slot.as_ref().is_some_and(|h| h.activation_sequence == sequence) {
            *slot = None;
        }
    }
}

/// Tells the engine the stream failed (it reports the track as errored) and closes the channel.
fn fail(stream: &mut Stream, code: &str) {
    if let Some(tx) = stream.tx.take() {
        let _ = tx.send(Err(code.to_string()));
    }
}

#[allow(clippy::too_many_arguments)]
async fn drive(
    app: tauri::AppHandle,
    mut feeder: Feeder,
    index: SegmentIndex,
    header: Vec<u8>,
    mut stream: Stream,
    sequence: u64,
    cancel: Arc<AtomicBool>,
    commands: mpsc::Receiver<Command>,
) {
    let (mut failures, mut renewal_failures) = (0u8, 0u8);
    // A command read while waiting for the end of the track; handled on the next turn, never dropped.
    let mut carried: Option<Command> = None;
    loop {
        if cancel.load(Ordering::Acquire) || current_sequence() != sequence {
            break;
        }
        if !AudioEngine::is_active() {
            break;
        }
        if let Some(Command::Seek(first, first_ack)) = carried.take().or_else(|| commands.try_recv().ok()) {
            // Dragging the slider sends many targets in a row: wait until they settle and restart
            // the stream once, at the last one. Earlier requests are answered together with it.
            let (mut seconds, mut acks) = (first, vec![first_ack]);
            let settle = Instant::now();
            loop {
                tokio::time::sleep(SEEK_SETTLE).await;
                let mut more = false;
                while let Ok(Command::Seek(next, ack)) = commands.try_recv() {
                    seconds = next;
                    acks.push(ack);
                    more = true;
                }
                if !more || settle.elapsed() > Duration::from_secs(2) {
                    break;
                }
            }
            eprintln!("VibeDeck native range seek: target={seconds:.1}s merged_requests={}", acks.len());
            match do_seek(&mut feeder, &index, &header, seconds, sequence).await {
                Ok(new_stream) => {
                    stream = new_stream;
                    failures = 0;
                    for ack in acks {
                        let _ = ack.send(Ok(()));
                    }
                    crate::emit_player_event(&app, "stateChanged");
                }
                Err(code) => {
                    eprintln!("VibeDeck native range seek failed: {code}");
                    for ack in acks {
                        let _ = ack.send(Err(code.clone()));
                    }
                    fail(&mut stream, "native_range_seek_failed");
                    break;
                }
            }
            continue;
        }
        let now = crate::unix_now().unwrap_or(0);
        let inputs = Inputs {
            paused: AudioEngine::is_paused(),
            buffered_until_ms: stream.sent_ms,
            position_ms: stream.base_ms + engine_position_ms(),
            ahead_ms: AHEAD_MS,
            plan_left: stream.next < stream.plan.len(),
            // A saved copy has no address to expire.
            secs_to_expiry: feeder.resolved.as_ref().and_then(|resolved| secs_to_expiry(&resolved.parts.url, now)),
            last_denied: feeder.denied,
            force_renew: false,
        };
        match decide(&inputs) {
            Action::Wait => tokio::time::sleep(TICK).await,
            Action::Finish => {
                // Closing the channel lets the engine end the track by itself.
                stream.tx = None;
                while AudioEngine::is_active() && !cancel.load(Ordering::Acquire) && current_sequence() == sequence {
                    if let Ok(command) = commands.try_recv() {
                        // A seek near the end used to be swallowed here, ending the session unanswered.
                        eprintln!("VibeDeck native range seek during the final stretch: handled after the stream was closed");
                        carried = Some(command);
                        break;
                    }
                    tokio::time::sleep(TICK).await;
                }
                if carried.is_some() {
                    continue;
                }
                break;
            }
            Action::Renew => {
                match resolve_audio(&app, &feeder.video, &mut NativeMediaReport::default()).await {
                    Ok(fresh) => {
                        feeder.resolved = Some(fresh);
                        feeder.denied = false;
                        renewal_failures = 0;
                    }
                    Err(code) => {
                        renewal_failures += 1;
                        eprintln!("VibeDeck native range renewal failed: {code}");
                        if renewal_failures >= MAX_RENEWAL_FAILURES {
                            fail(&mut stream, "native_range_renewal_failed");
                            break;
                        }
                        feeder.denied = false;
                        tokio::time::sleep(Duration::from_secs(2)).await;
                    }
                }
            }
            Action::Fetch => {
                let (a, b) = stream.plan[stream.next];
                let rbuf = stream
                    .sent_ms
                    .saturating_sub(inputs.position_ms)
                    .min(u64::from(u32::MAX)) as u32;
                match feeder.get((a, b), rbuf).await {
                    Ok(body) => {
                        failures = 0;
                        feeder.denied = false;
                        if let Some(tx) = &stream.tx {
                            if tx.send(Ok(body)).is_err() {
                                break;
                            }
                        }
                        stream.sent_ms = end_time(&index, b);
                        stream.next += 1;
                    }
                    Err(code) if code == "native_range_access_denied" => feeder.denied = true,
                    Err(code) => {
                        failures += 1;
                        eprintln!("VibeDeck native range request failed: {code}");
                        if failures >= MAX_CONSECUTIVE_FAILURES {
                            fail(&mut stream, "native_range_stalled");
                            break;
                        }
                        tokio::time::sleep(Duration::from_secs(1)).await;
                    }
                }
            }
        }
    }
    finish_session(sequence);
}

async fn do_seek(
    feeder: &mut Feeder,
    index: &SegmentIndex,
    header: &[u8],
    seconds: f64,
    sequence: u64,
) -> Result<Stream, String> {
    let duration_ms = index.segments.last().map_or(0, |s| s.start_ms + s.dur_ms);
    let target_ms = ((seconds.max(0.0) * 1000.0) as u64).min(duration_ms.saturating_sub(1));
    let segment = segment_at(index, target_ms);
    let (tx, rx) = mpsc::channel::<Body>();
    tx.send(Ok(header.to_vec())).map_err(|_| "native_range_channel_closed")?;
    let start_ms = index.segments[segment].start_ms;
    let mut stream = Stream {
        tx: Some(tx),
        plan: plan_ranges(index, segment, false, CHUNK_BYTES, 4000),
        next: 0,
        sent_ms: start_ms,
        // The engine position becomes the absolute media time of the wanted point.
        base_ms: 0,
    };
    prefetch(feeder, &mut stream, index, 1).await?;
    if current_sequence() != sequence {
        return Err("native_range_superseded".into());
    }
    let cached = feeder.is_cached();
    tauri::async_runtime::spawn_blocking(move || {
        let (start, skip) = (target_ms as f64 / 1000.0, (target_ms - start_ms) as f64 / 1000.0);
        if cached {
            AudioEngine::restart_media_receiver(rx, start, skip)
        } else {
            AudioEngine::restart_ump_receiver(rx, start, skip)
        }
    })
    .await
    .map_err(|_| "native_range_engine_join_failed".to_string())??;
    Ok(stream)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn end_time_maps_a_byte_to_the_end_of_its_segment() {
        let index = SegmentIndex {
            segments: vec![
                crate::sabr::range_plan::Segment { start: 100, size: 100, start_ms: 0, dur_ms: 5000 },
                crate::sabr::range_plan::Segment { start: 200, size: 100, start_ms: 5000, dur_ms: 4000 },
            ],
            header_end: 99,
            total: 300,
        };
        assert_eq!(end_time(&index, 150), 5000);
        assert_eq!(end_time(&index, 200), 9000);
        assert_eq!(end_time(&index, 299), 9000);
    }

    #[test]
    fn range_values_are_read_as_strings_from_the_format() {
        let format = serde_json::json!({"initRange": {"start": "0", "end": "631"}});
        assert_eq!(range_u64(&format, "initRange", "end"), Some(631));
        assert_eq!(range_u64(&format, "indexRange", "end"), None);
    }

    fn mp4_box(kind: &[u8; 4], payload: Vec<u8>) -> Vec<u8> {
        let mut b = ((payload.len() + 8) as u32).to_be_bytes().to_vec();
        b.extend_from_slice(kind);
        b.extend(payload);
        b
    }

    /// A small fragmented-MP4 shaped file: ftyp, moov, a v0 `sidx` with two segments, then the segments.
    fn sample_track() -> Vec<u8> {
        let mut sidx = vec![0, 0, 0, 0];
        sidx.extend_from_slice(&1u32.to_be_bytes());
        sidx.extend_from_slice(&1000u32.to_be_bytes());
        sidx.extend_from_slice(&0u32.to_be_bytes());
        sidx.extend_from_slice(&0u32.to_be_bytes());
        sidx.extend_from_slice(&0u16.to_be_bytes());
        sidx.extend_from_slice(&2u16.to_be_bytes());
        for (size, duration) in [(1000u32, 5000u32), (2000, 4000)] {
            sidx.extend_from_slice(&size.to_be_bytes());
            sidx.extend_from_slice(&duration.to_be_bytes());
            sidx.extend_from_slice(&0x9000_0000u32.to_be_bytes());
        }
        let mut file = mp4_box(b"ftyp", vec![1; 24]);
        file.extend(mp4_box(b"moov", vec![2; 300]));
        file.extend(mp4_box(b"sidx", sidx));
        file.extend((0..3000).map(|i| (i % 251) as u8));
        file
    }

    #[test]
    fn a_saved_track_opens_and_serves_its_ranges_without_the_network() {
        use crate::track_cache::cipher::{derive_key, BlockReader, BlockWriter};
        let file = sample_track();
        let path = std::env::temp_dir().join(format!("vibedeck-offline-{}.vdc", std::process::id()));
        let key = derive_key(b"master", "abc", 140);
        let mut writer = BlockWriter::create(&path, &key, file.len() as u64).unwrap();
        writer.push(&file).unwrap();
        writer.finish().unwrap();

        let reader = BlockReader::open(&path, &key).unwrap();
        let mut opened = tauri::async_runtime::block_on(open_cached("abc", reader)).unwrap();
        assert_eq!(opened.index.segments.len(), 2);
        assert_eq!(opened.index.total, file.len() as u64);
        assert!(opened.feeder.is_cached());
        assert_eq!(opened.header, file[..=opened.index.header_end as usize], "plain media bytes, no UMP envelope");
        let (start, end) = (opened.index.segments[1].start, opened.index.segments[1].start + 500);
        let body = tauri::async_runtime::block_on(opened.feeder.get((start, end), 0)).unwrap();
        assert_eq!(body, file[start as usize..=end as usize]);
        assert!(opened.feeder.resolved.is_none(), "no stream address was needed");
        let _ = std::fs::remove_file(&path);
    }

    #[test]
    fn the_start_burst_skips_the_gap_and_then_pacing_resumes() {
        let mut burst = START_BURST;
        assert_eq!(gap_wait(&mut burst, Duration::ZERO), Duration::ZERO);
        assert_eq!(gap_wait(&mut burst, Duration::ZERO), Duration::ZERO);
        assert_eq!(gap_wait(&mut burst, Duration::from_millis(100)), MIN_GAP - Duration::from_millis(100));
        assert_eq!(gap_wait(&mut burst, MIN_GAP * 2), Duration::ZERO);
    }

    #[test]
    fn prepared_slots_are_taken_by_track_while_fresh_and_capped() {
        let start = Instant::now();
        let ttl = Duration::from_secs(60);
        let entry = |video: &str, at, value: u8| PreparedSlot { video: video.to_string(), at, value };
        let mut slots = Vec::new();
        store_prepared(&mut slots, entry("a", start, 1), 2);
        store_prepared(&mut slots, entry("b", start, 2), 2);
        store_prepared(&mut slots, entry("c", start, 3), 2);
        assert_eq!(slots.iter().map(|s| s.video.as_str()).collect::<Vec<_>>(), ["b", "c"], "the oldest is dropped beyond the capacity");
        store_prepared(&mut slots, entry("b", start, 9), 2);
        assert_eq!(slots.len(), 2, "preparing a track again replaces it");
        assert_eq!(take_if_fresh(&mut slots, "other", start, ttl), None);
        assert_eq!(slots.len(), 2, "another track does not discard what was prepared");
        assert_eq!(take_if_fresh(&mut slots, "b", start + Duration::from_secs(30), ttl), Some(9));
        assert_eq!(slots.len(), 1, "taking one leaves the other");
        assert_eq!(take_if_fresh(&mut slots, "c", start + ttl, ttl), None);
        assert!(slots.is_empty(), "stale entries are dropped");
    }

    #[test]
    fn seek_without_a_session_is_not_handled() {
        cancel();
        let request = SeekRequest {
            track_id: "x".into(),
            queue_generation: 1,
            seconds: 10.0,
            revision: 1,
        };
        let result = tauri::async_runtime::block_on(seek(&request));
        assert_eq!(result, Ok(false));
    }
}
