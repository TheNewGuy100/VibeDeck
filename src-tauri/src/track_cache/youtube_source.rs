//! The worker's real source: YouTube Music streams, resolved and fetched the way the player does it
//! (same format choice, same signed URLs, same UMP responses, same pacing), so the cache never behaves
//! like a different client. Runs on the worker's own thread, which blocks on the async calls; it must
//! never be called from the async runtime itself.
//!
//! Errors carry only codes: no URL, cookie or id ever ends up in a message.

use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

use crate::native_range::{resolve_audio, NativeMediaReport, Resolved};
use crate::native_range_session::{fetch_body_patient, BODY_STALLED};
use crate::sabr::range_plan::ump_media_bytes;

use super::log::Level;
use super::worker::{Source, SourceError, Stream};

/// Bytes per request: what the player asks for, so the traffic looks the same.
const REQUEST_BYTES: u64 = 192 * 1024;
/// The pause between requests in the careful pace (as in the player). The normal pace has none: the
/// requests of one track go out back to back, a few at a time, which a player that seeks and buffers
/// ahead does as well.
const MIN_GAP: Duration = Duration::from_millis(350);
/// How many requests of the same track are in flight at once in the normal pace. Never more than one
/// track is downloaded at a time (the worker is a singleton).
const PARALLEL: usize = 2;
/// Streams kept resolved at once; the worker handles one track at a time.
const KEPT_STREAMS: usize = 2;

/// Longest one request may take before it is given up and tried once more. The phone showed stalls of
/// ~15 s that a second try gets past at once, so waiting out the client's 20 s is wasted time.
const FETCH_LIMITS: [Duration; 3] = [Duration::from_secs(6); 3];
/// Opening a track takes about 1 s when it goes well, and on the phone more than half of the tries are
/// lost without an answer. So the first tries are short (a lost one costs 2.5 s, not 12) and the last
/// one is long: the very first open prepares the player's script and can take ~4 s, which short tries
/// would cut off every time.
const RESOLVE_LIMITS: [Duration; 5] = [
    Duration::from_millis(2500),
    Duration::from_millis(2500),
    Duration::from_millis(2500),
    Duration::from_millis(2500),
    Duration::from_secs(8),
];
/// A block whose body goes quiet this long is given up and asked again on a new connection. A healthy
/// answer never pauses that long (the pieces arrive some milliseconds apart), while the phone on Wi-Fi
/// showed bodies that stop for good after a few pieces and that a second connection gets past at once.
const BODY_SILENCE: Duration = Duration::from_millis(1500);
/// A block still unanswered after this long gets a second request for the same bytes on another
/// connection, and whichever finishes first is used. A healthy block takes ~0.1 to 0.3 s, and the
/// connections that go quiet never recover, so the wait for the quiet one is cut from the silence limit
/// (1.5 s) to this. At most one extra block of traffic per slow request.
const HEDGE_AFTER: Duration = Duration::from_millis(700);
/// The code a request that ran out of time gives; the source tells it apart from a lost connection.
const STALLED: &str = BODY_STALLED;

type Fetched = Result<Vec<u8>, String>;

fn is_stall(result: &Fetched) -> bool {
    matches!(result, Err(code) if code == STALLED)
}

/// Runs `first`; if it has not finished after `after`, runs `make_second()` beside it. Gives back the
/// first answer that is not a stall (a stall is only given back when nothing else is still running),
/// whether the second one was started, and whether it was the one that answered.
async fn hedged<A, B>(first: A, after: Duration, make_second: impl FnOnce() -> B) -> (Fetched, bool, bool)
where
    A: std::future::Future<Output = Fetched>,
    B: std::future::Future<Output = Fetched>,
{
    use std::future::Future;
    use std::task::Poll;
    let mut first = Box::pin(first);
    let mut delay = Box::pin(tokio::time::sleep(after));
    let mut make_second = Some(make_second);
    let mut second: Option<std::pin::Pin<Box<B>>> = None;
    let (mut first_result, mut second_result): (Option<Fetched>, Option<Fetched>) = (None, None);
    std::future::poll_fn(move |cx| {
        if first_result.is_none() {
            if let Poll::Ready(result) = first.as_mut().poll(cx) {
                first_result = Some(result);
            }
        }
        if first_result.as_ref().is_some_and(|r| !is_stall(r)) {
            return Poll::Ready((first_result.take().expect("checked"), second.is_some(), false));
        }
        if second.is_none() && first_result.is_none() && delay.as_mut().poll(cx).is_ready() {
            if let Some(make) = make_second.take() {
                second = Some(Box::pin(make()));
            }
        }
        if let Some(running) = second.as_mut() {
            if second_result.is_none() {
                if let Poll::Ready(result) = running.as_mut().poll(cx) {
                    second_result = Some(result);
                }
            }
        }
        if second_result.as_ref().is_some_and(|r| !is_stall(r)) {
            return Poll::Ready((second_result.take().expect("checked"), true, true));
        }
        // Nothing usable yet: done only when everything that was started has stalled.
        match (first_result.is_some(), second.is_some(), second_result.is_some()) {
            (true, false, _) | (true, true, true) => {
                Poll::Ready((first_result.take().expect("checked"), second.is_some(), false))
            }
            _ => Poll::Pending,
        }
    })
    .await
}

/// The download's own client: the player's settings plus what a phone needs. It goes out over IPv4
/// (a half-working IPv6 route costs a long wait before the fallback), gives up a connection that does
/// not open quickly, keeps its connections alive and does not reuse ones that sat idle (the router
/// drops them while the phone sleeps, and a request on a dead one just hangs).
fn download_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .timeout(Duration::from_secs(20))
        .connect_timeout(Duration::from_secs(3))
        .local_address(std::net::IpAddr::V4(std::net::Ipv4Addr::UNSPECIFIED))
        .tcp_keepalive(Duration::from_secs(15))
        .pool_idle_timeout(Duration::from_secs(5))
        .build()
        .map_err(|_| "youtube_http_client_failed".into())
}

/// Runs the async call with a deadline per try (`limits`, one entry each), and again if the deadline
/// passes or the call itself says it stalled. Each try opens a new connection, which is what gets past
/// a path that goes quiet: the phone on Wi-Fi had connections that never answered and others that did.
/// Only that is retried: any real answer (including a refusal) is returned as it is.
fn with_retry<T, F: std::future::Future<Output = Result<T, String>>>(
    limits: &[Duration],
    mut make: impl FnMut() -> F,
) -> Result<T, String> {
    for &limit in limits {
        match tauri::async_runtime::block_on(async { tokio::time::timeout(limit, make()).await }) {
            Ok(Err(code)) if code == STALLED => {}
            Ok(result) => return result,
            Err(_) => {}
        }
    }
    Err(STALLED.to_string())
}

struct Live {
    resolved: Resolved,
    rn: u32,
}

/// What opening a track returned, and how long it took in all.
type Opened = (Result<(Resolved, NativeMediaReport), String>, u128);

/// A track being opened in the background while the one before it downloads.
struct Prefetch {
    video: String,
    started: Instant,
    handle: std::thread::JoinHandle<Opened>,
}

/// An opened address that waited longer than this is not trusted (the signed address lasts for hours,
/// but the downloads may have been held for a long time): the track is opened again instead.
const PREFETCH_FRESH: Duration = Duration::from_secs(600);

pub struct YouTubeSource {
    app: tauri::AppHandle,
    http: reqwest::Client,
    streams: HashMap<String, Live>,
    order: Vec<String>,
    last: Instant,
    /// The server asked for calm: one request at a time, with the player's pause between them.
    cautious: bool,
    pending: Option<Prefetch>,
}

/// Opens a track (its stream address and format), trying again on a new connection when a try goes quiet.
fn open_track(app: &tauri::AppHandle, video_id: &str) -> Result<(Resolved, NativeMediaReport), String> {
    with_retry(&RESOLVE_LIMITS, || async move {
        let mut attempt = NativeMediaReport::default();
        let resolved = resolve_audio(app, video_id, &mut attempt).await?;
        Ok((resolved, attempt))
    })
}

impl YouTubeSource {
    pub fn new(app: tauri::AppHandle) -> Result<Self, String> {
        Ok(Self {
            app,
            http: download_client()?,
            streams: HashMap::new(),
            order: Vec::new(),
            last: Instant::now() - MIN_GAP,
            cautious: false,
            pending: None,
        })
    }
}

/// The stream's size and format as the player's own resolve reports them.
fn describe(resolved: &Resolved) -> Result<(u32, u64), SourceError> {
    let itag = resolved
        .format
        .get("itag")
        .and_then(|v| v.as_u64())
        .and_then(|v| u32::try_from(v).ok())
        .ok_or_else(|| SourceError::Failed("track_cache_itag_missing".into()))?;
    let clen = resolved
        .format
        .get("contentLength")
        .and_then(|v| v.as_str())
        .and_then(|v| v.parse::<u64>().ok())
        .filter(|v| *v > 0)
        .ok_or_else(|| SourceError::Failed("track_cache_length_missing".into()))?;
    Ok((itag, clen))
}

fn classify(code: String) -> SourceError {
    match code.as_str() {
        // The signed address stops working after a few hours; the worker then resolves again.
        "native_range_access_denied" => SourceError::Expired,
        // No connection at all: the worker asks the network watcher what to do.
        "youtube_http_connect_failed" | "youtube_http_timeout" => SourceError::Unreachable,
        "native_range_throttled" => SourceError::Throttled,
        STALLED => SourceError::Stalled,
        _ => SourceError::Failed(code),
    }
}

/// Runs `work` over `jobs` with at most `concurrency` at once and returns the results in the order of
/// the jobs. The threads only live for this call.
fn run_ordered<T: Send, R: Send>(jobs: Vec<T>, concurrency: usize, work: impl Fn(T) -> R + Sync) -> Vec<R> {
    let total = jobs.len();
    let queue = std::sync::Mutex::new(jobs.into_iter().enumerate().collect::<std::collections::VecDeque<_>>());
    let results: std::sync::Mutex<Vec<Option<R>>> = std::sync::Mutex::new((0..total).map(|_| None).collect());
    std::thread::scope(|scope| {
        for _ in 0..concurrency.clamp(1, total.max(1)) {
            scope.spawn(|| loop {
                let next = queue.lock().unwrap_or_else(|p| p.into_inner()).pop_front();
                let Some((index, job)) = next else { break };
                let result = work(job);
                results.lock().unwrap_or_else(|p| p.into_inner())[index] = Some(result);
            });
        }
    });
    results.into_inner().unwrap_or_else(|p| p.into_inner()).into_iter().map(|r| r.expect("every job ran")).collect()
}

impl Source for YouTubeSource {
    fn resolve(&mut self, video_id: &str) -> Result<Stream, SourceError> {
        let started = Instant::now();
        // The one opened in the background, when this is it and it is not stale; any other is left alone.
        let ready = match self.pending.take() {
            Some(p) if p.video == video_id && p.started.elapsed() < PREFETCH_FRESH => Some(p),
            Some(p) if p.video != video_id => {
                self.pending = Some(p);
                None
            }
            _ => None,
        };
        let (opened, took_ms, prefetched) = match ready.map(|p| p.handle.join()) {
            Some(Ok((opened, took_ms))) => (opened, took_ms, true),
            // Nothing opened ahead (or its thread died): open it now.
            _ => (open_track(&self.app, video_id), started.elapsed().as_millis(), false),
        };
        let waited_ms = started.elapsed().as_millis();
        let (resolved, report) = opened.map_err(|code| {
            super::log::write(
                &self.app,
                Level::Warn,
                "resolve",
                &format!("Opening the track failed: code={code}, after_ms={took_ms}, waited_ms={waited_ms}, prefetched={prefetched}"),
            );
            classify(code)
        })?;
        super::log::write(
            &self.app,
            if took_ms > 5000 { Level::Warn } else { Level::Debug },
            "resolve",
            &format!("Track opened: resolve_ms={took_ms}, waited_ms={waited_ms}, prefetched={prefetched}, player_ms={}", report.player_ms.unwrap_or(0)),
        );
        let (itag, clen) = describe(&resolved)?;
        let loudness_db = resolved.format.get("loudnessDb").and_then(|v| v.as_f64()).map(|db| db as f32);
        self.order.retain(|v| v != video_id);
        self.order.push(video_id.to_string());
        self.streams.insert(video_id.to_string(), Live { resolved, rn: 0 });
        while self.order.len() > KEPT_STREAMS {
            let oldest = self.order.remove(0);
            self.streams.remove(&oldest);
        }
        Ok(Stream { itag, clen, loudness_db, locator: video_id.to_string() })
    }

    fn prefetch(&mut self, video_id: &str) {
        // After a request for calm the server gets one request at a time, so nothing runs ahead.
        if self.cautious || self.streams.contains_key(video_id) || self.pending.as_ref().is_some_and(|p| p.video == video_id) {
            return;
        }
        let app = self.app.clone();
        let video = video_id.to_string();
        let spawned = std::thread::Builder::new().name("track-prefetch".into()).spawn(move || {
            let started = Instant::now();
            let opened = open_track(&app, &video);
            (opened, started.elapsed().as_millis())
        });
        // An older one still pending is let go: its thread finishes by itself and the result is dropped.
        if let Ok(handle) = spawned {
            self.pending = Some(Prefetch { video: video_id.to_string(), started: Instant::now(), handle });
        }
    }

    fn fetch(&mut self, stream: &Stream, start: u64, end: u64) -> Result<Vec<u8>, SourceError> {
        let live = self
            .streams
            .get_mut(&stream.locator)
            .ok_or_else(|| SourceError::Failed("track_cache_stream_unknown".into()))?;
        // The requests of the range, each with its own request number (as the player counts them).
        let mut slices: Vec<(u64, u64, reqwest::Url)> = Vec::new();
        let mut position = start;
        while position < end {
            let to = (position + REQUEST_BYTES).min(end);
            live.rn += 1;
            // The range is inclusive on the wire.
            let url = live.resolved.url((position, to - 1), live.rn, 0).map_err(|e| SourceError::Failed(e.into()))?;
            slices.push((position, to, url));
            position = to;
        }
        let http = &self.http;
        let fetch_started = Instant::now();
        let requests = slices.len();
        let (concurrency, gap) = if self.cautious { (1, MIN_GAP) } else { (PARALLEL, Duration::ZERO) };
        let last = self.last;
        let (hedge_started, hedge_won) = (AtomicU32::new(0), AtomicU32::new(0));
        let results = run_ordered(slices, concurrency, |(from, to, url)| {
            if !gap.is_zero() {
                let wait = gap.saturating_sub(last.elapsed());
                if !wait.is_zero() {
                    std::thread::sleep(wait);
                }
            }
            let body = with_retry(&FETCH_LIMITS, || {
                let url = url.clone();
                async {
                    let first = fetch_body_patient(http, url.clone(), Some(BODY_SILENCE));
                    let (body, started, won) = hedged(first, HEDGE_AFTER, || fetch_body_patient(http, url, Some(BODY_SILENCE))).await;
                    if started {
                        hedge_started.fetch_add(1, Ordering::Relaxed);
                    }
                    if won {
                        hedge_won.fetch_add(1, Ordering::Relaxed);
                    }
                    body
                }
            });
            (from, to, body)
        });
        self.last = Instant::now();
        let fetch_ms = fetch_started.elapsed().as_millis();
        super::log::write(
            &self.app,
            if fetch_ms > 3000 { Level::Warn } else { Level::Debug },
            "fetch",
            &format!(
                "Chunk fetched: fetch_ms={fetch_ms}, requests={requests}, parallel={concurrency}, bytes={}, hedged={}, hedge_won={}",
                end - start,
                hedge_started.load(Ordering::Relaxed),
                hedge_won.load(Ordering::Relaxed)
            ),
        );
        // In order: a refused request tells more than the ones after it; the server's request for calm
        // outranks every other failure.
        let mut bytes = Vec::with_capacity((end - start) as usize);
        let mut failure: Option<SourceError> = None;
        for (from, to, body) in results {
            match body.map_err(classify) {
                Err(SourceError::Throttled) => return Err(SourceError::Throttled),
                Err(error) => {
                    failure.get_or_insert(error);
                }
                Ok(raw) => {
                    let media = ump_media_bytes(&raw);
                    if media.len() as u64 != to - from {
                        failure.get_or_insert(SourceError::Failed("track_cache_range_mismatch".into()));
                    } else if failure.is_none() {
                        bytes.extend_from_slice(&media);
                    }
                }
            }
        }
        if let Some(error) = failure {
            return Err(error);
        }
        Ok(bytes)
    }

    fn set_cautious(&mut self, on: bool) {
        self.cautious = on;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_denied_address_counts_as_expired() {
        assert!(matches!(classify("native_range_access_denied".into()), SourceError::Expired));
        assert!(matches!(classify("native_range_http_status".into()), SourceError::Failed(_)));
        assert!(matches!(classify("youtube_http_connect_failed".into()), SourceError::Unreachable));
        assert!(matches!(classify("youtube_http_timeout".into()), SourceError::Unreachable));
        assert!(matches!(classify("native_range_throttled".into()), SourceError::Throttled));
        assert!(matches!(classify("youtube_http_server_status".into()), SourceError::Failed(_)));
        assert!(matches!(classify("native_range_not_ump".into()), SourceError::Failed(_)));
    }

    #[test]
    fn a_call_that_stalls_is_given_up_and_tried_once_more_from_a_plain_thread() {
        let mut calls = 0;
        let out: Result<u32, String> = with_retry(&[Duration::from_millis(50); 2], || {
            calls += 1;
            let stall = calls == 1;
            async move {
                if stall {
                    tokio::time::sleep(Duration::from_secs(5)).await;
                }
                Ok(7)
            }
        });
        assert_eq!(out, Ok(7));
        assert_eq!(calls, 2);
        let never: Result<u32, String> = with_retry(&[Duration::from_millis(20); 2], || async {
            tokio::time::sleep(Duration::from_secs(5)).await;
            Ok(1)
        });
        assert_eq!(never, Err(STALLED.to_string()));
        assert!(matches!(classify(STALLED.into()), SourceError::Stalled));
    }

    fn after(ms: u64, result: Fetched) -> impl std::future::Future<Output = Fetched> {
        async move {
            tokio::time::sleep(Duration::from_millis(ms)).await;
            result
        }
    }

    #[test]
    fn a_second_request_is_started_only_for_a_slow_first_one_and_the_faster_answer_is_used() {
        let run = |first: (u64, Fetched), second: (u64, Fetched)| {
            tauri::async_runtime::block_on(async {
                hedged(after(first.0, first.1), Duration::from_millis(100), move || after(second.0, second.1)).await
            })
        };
        // A quick first one: no second request at all.
        assert_eq!(run((10, Ok(vec![1])), (10, Ok(vec![2]))), (Ok(vec![1]), false, false));
        // A first one that never answers: the second one answers, in about its own time.
        let started = Instant::now();
        assert_eq!(run((5_000, Ok(vec![1])), (20, Ok(vec![2]))), (Ok(vec![2]), true, true));
        assert!(started.elapsed() < Duration::from_secs(2), "the stuck one was not waited for");
        // Both running and the first one wins the race.
        assert_eq!(run((150, Ok(vec![1])), (500, Ok(vec![2]))), (Ok(vec![1]), true, false));
    }

    #[test]
    fn a_stall_never_hides_an_answer_that_is_still_coming() {
        let stall = || Err(STALLED.to_string());
        let run = |first: (u64, Fetched), second: (u64, Fetched)| {
            tauri::async_runtime::block_on(async {
                hedged(after(first.0, first.1), Duration::from_millis(100), move || after(second.0, second.1)).await
            })
        };
        // The first gives up on its silence while the second is on its way to a good answer.
        assert_eq!(run((150, stall()), (200, Ok(vec![2]))), (Ok(vec![2]), true, true));
        // The second stalls first and the first then answers.
        assert_eq!(run((300, Ok(vec![1])), (20, stall())), (Ok(vec![1]), true, false));
        // Nothing else running: the stall is given back so the caller can try again.
        assert_eq!(run((20, stall()), (20, Ok(vec![2]))), (stall(), false, false));
        // Everything that was started stalled.
        assert_eq!(run((150, stall()), (30, stall())), (stall(), true, false));
        // A refusal is an answer like any other and is not retried here.
        let refused: Fetched = Err("native_range_access_denied".into());
        assert_eq!(run((10, refused.clone()), (10, Ok(vec![2]))), (refused, false, false));
    }

    #[test]
    fn a_call_that_reports_a_stall_is_asked_again_but_a_refusal_is_not() {
        let mut calls = 0;
        let out: Result<u32, String> = with_retry(&[Duration::from_secs(5); 2], || {
            calls += 1;
            let stall = calls == 1;
            async move { if stall { Err(STALLED.to_string()) } else { Ok(9) } }
        });
        assert_eq!((out, calls), (Ok(9), 2));

        let mut refused = 0;
        let out: Result<u32, String> = with_retry(&[Duration::from_secs(5); 2], || {
            refused += 1;
            async { Err("native_range_access_denied".to_string()) }
        });
        assert_eq!((out, refused), (Err("native_range_access_denied".to_string()), 1));
    }

    #[test]
    fn the_runner_keeps_the_order_of_the_jobs_whatever_the_order_they_finish_in() {
        let jobs: Vec<u64> = (0..12).collect();
        // Early jobs take longer, so with more than one thread they finish after the later ones.
        let out = run_ordered(jobs, 4, |n| {
            std::thread::sleep(Duration::from_millis(40u64.saturating_sub(n * 3)));
            n * 10
        });
        assert_eq!(out, (0..12).map(|n| n * 10).collect::<Vec<_>>());
    }

    #[test]
    fn the_runner_never_has_more_jobs_running_than_it_was_allowed() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let running = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let out = run_ordered((0..10).collect::<Vec<u32>>(), 2, |n| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(15));
            running.fetch_sub(1, Ordering::SeqCst);
            n
        });
        assert_eq!(out.len(), 10);
        assert!(peak.load(Ordering::SeqCst) <= 2, "at most two at once");
        assert!(peak.load(Ordering::SeqCst) == 2, "and it did use both");
    }

    #[test]
    fn the_runner_with_one_thread_runs_one_at_a_time_and_with_nothing_returns_nothing() {
        use std::sync::atomic::{AtomicUsize, Ordering};
        let running = AtomicUsize::new(0);
        let peak = AtomicUsize::new(0);
        let _ = run_ordered((0..5).collect::<Vec<u32>>(), 1, |n| {
            let now = running.fetch_add(1, Ordering::SeqCst) + 1;
            peak.fetch_max(now, Ordering::SeqCst);
            std::thread::sleep(Duration::from_millis(5));
            running.fetch_sub(1, Ordering::SeqCst);
            n
        });
        assert_eq!(peak.load(Ordering::SeqCst), 1);
        assert!(run_ordered(Vec::<u32>::new(), 3, |n| n).is_empty());
    }
}
