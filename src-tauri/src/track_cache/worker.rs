//! The cache worker (D-019): the one place that resolves, downloads and writes cached tracks. The
//! player never writes here; it only reads finished files through a [`CacheView`].
//!
//! [`CacheCore`] is the whole behaviour as plain, synchronous steps (one chunk per step), so it is
//! tested without threads or a network. [`spawn`] runs it on its own thread with a command channel.
//! Where bytes come from is a [`Source`]; the real one resolves YouTube streams, tests use a fake.

use std::collections::{HashMap, VecDeque};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, TryRecvError};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::Duration;

use super::cipher::{derive_key, BlockReader, BlockWriter, BLOCK};
use super::log::{Level, Sink};
use super::space;
use crate::connectivity::{Hub, NetState};
use super::index::{file_stem, Entry, Index, State};

/// Bytes fetched per step: a whole number of cipher blocks, close to what a player asks for at once.
pub const CHUNK: u64 = (16 * BLOCK) as u64;
/// A track that fails this many times in a row waits until its playlist is reconciled again.
const MAX_ATTEMPTS: u32 = 3;
/// How long "the player is busy" lasts when nobody says it is over. The page used to end it with a
/// timer of its own, which never fired when the page was frozen or reloaded (the screen locked, the
/// activity destroyed) and left the downloads held for good; the worker now ends it itself.
const BUSY_TTL: Duration = Duration::from_secs(8);
/// While the worker waits for the network, it asks the watcher again this often, so a lost
/// "it is back" message cannot hold the downloads for good.
const NET_RECHECK: Duration = Duration::from_secs(30);
/// How long the worker waits after the server asked for calm, doubling at each new request for it.
const THROTTLE_BASE: Duration = Duration::from_secs(60);
const THROTTLE_MAX: Duration = Duration::from_secs(600);
/// Tracks finished without a new request for calm before the normal pace comes back.
const CLEAN_STREAK: u32 = 3;
/// How often an idle or paused worker looks again (for room on the disk).
const IDLE_RECHECK: Duration = Duration::from_secs(30);
/// How many stalls one track may have before it counts as a failure, and the pause after each.
const MAX_STALLS: u32 = 8;
const STALL_PAUSE: Duration = Duration::from_secs(3);

/// A resolved stream: which format, how many bytes, and an opaque handle the source understands.
#[derive(Clone, Debug)]
pub struct Stream {
    pub itag: u32,
    pub clen: u64,
    /// The player's `loudnessDb` for the track, when it reported one.
    pub loudness_db: Option<f32>,
    pub locator: String,
}

#[derive(Debug)]
pub enum SourceError {
    /// The address stopped working (they last a few hours); resolving again gives a fresh one.
    Expired,
    /// The server could not be reached at all (no connection, timeout). Whether that is the network
    /// or a hiccup is settled by the [`Link`].
    Unreachable,
    /// A request was given up for taking too long while the connection itself was fine.
    Stalled,
    /// The server asked for calm (too many requests): the worker backs off and goes slower for a while.
    Throttled,
    /// Not a failure of the source: the disk has no room for this track (bytes it needs).
    NoSpace(u64),
    Failed(String),
}

/// Leaves the reason a track failed in the console: only the error code, never an id or an address.
fn note_failure<'a>(stage: &str, error: &'a SourceError) -> &'a str {
    let code = match error {
        SourceError::Failed(code) => code.as_str(),
        SourceError::NoSpace(_) => "no_space",
        SourceError::Expired => "expired",
        SourceError::Unreachable => "unreachable",
        SourceError::Stalled => "stalled",
        SourceError::Throttled => "throttled",
    };
    eprintln!("VibeDeck track cache failure: stage={stage}, code={code}");
    code
}

/// What the worker asks about the network after a connection failure (D-020).
pub trait Link: Send + Sync + 'static {
    /// Settles the doubt now. May block briefly (it probes).
    fn verify(&self) -> NetState;
}

impl Link for Arc<Hub> {
    fn verify(&self) -> NetState {
        Hub::verify(self)
    }
}

pub trait Source: Send + 'static {
    fn resolve(&mut self, video_id: &str) -> Result<Stream, SourceError>;
    /// Bytes `start..end` (end exclusive) of the stream.
    fn fetch(&mut self, stream: &Stream, start: u64, end: u64) -> Result<Vec<u8>, SourceError>;
    /// The server asked for calm: go back to the careful pace (`true`), or to the normal one (`false`).
    fn set_cautious(&mut self, _on: bool) {}
    /// This track is the next one: a source may start opening it now, in the background, so that
    /// `resolve` finds it ready (or nearly). Opening is a few requests that sometimes get lost and
    /// have to be repeated; done meanwhile, that wait is not spent between two tracks.
    fn prefetch(&mut self, _video_id: &str) {}
}

/// What one step did.
#[derive(Debug, PartialEq, Eq)]
pub enum Step {
    /// Nothing to do.
    Idle,
    /// Held back because the player is busy.
    Paused,
    Progress { video: String, bytes: u64, total: u64 },
    Done { video: String },
    Failed { video: String },
    /// The next track needs `needed` bytes and the disk has `free` (less the margin kept for the system).
    NoSpace { needed: u64, free: u64 },
}

fn unix_now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn lock(index: &Mutex<Index>) -> MutexGuard<'_, Index> {
    index.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

fn final_path(dir: &Path, video: &str) -> PathBuf {
    dir.join(format!("{}.vdc", file_stem(video)))
}

fn part_path(dir: &Path, video: &str) -> PathBuf {
    dir.join(format!("{}.part", file_stem(video)))
}

/// Reasons from outside the worker for holding downloads back (its own are the network, the disk and
/// the player). Each is on or off independently; any one on holds the worker.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hold {
    /// The user paused downloads (the notification's button).
    User,
    /// The system asked the download service to stop (Android's time limit for it).
    System,
    /// The preference "only on Wi-Fi" is on and the network is metered.
    Metered,
    /// The connected account is confirmed as having no subscription.
    Plan,
}

impl Hold {
    fn bit(self) -> u8 {
        match self {
            Hold::User => 1,
            Hold::System => 2,
            Hold::Metered => 4,
            Hold::Plan => 8,
        }
    }
}

/// What is holding the worker right now, for whoever reports the downloads' state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Gate {
    pub network_down: bool,
    pub no_space: bool,
    /// The player is loading or seeking, so downloads wait a few seconds.
    pub player_busy: bool,
    /// The server asked for calm and the worker is waiting before it tries again.
    pub throttled: bool,
    holds: u8,
}

impl Gate {
    pub fn held(&self, hold: Hold) -> bool {
        self.holds & hold.bit() != 0
    }

    /// The outside holds that are on, by name, for the log ("none" when there are none).
    pub fn holds_on(&self) -> String {
        let names: Vec<&str> = [(Hold::User, "user"), (Hold::System, "system"), (Hold::Metered, "metered"), (Hold::Plan, "plan")]
            .into_iter()
            .filter(|(hold, _)| self.held(*hold))
            .map(|(_, name)| name)
            .collect();
        if names.is_empty() { "none".to_string() } else { names.join("+") }
    }

    /// The same gate with one more hold on (tests, and anything that builds a state to show).
    #[cfg(test)]
    pub fn with(mut self, hold: Hold) -> Self {
        self.holds |= hold.bit();
        self
    }
}

/// How many tracks are saved, on their way, or failed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Counts {
    pub saved: u32,
    pub pending: u32,
    pub failed: u32,
}

/// The player's side: read-only access to what is saved.
#[derive(Clone)]
pub struct CacheView {
    dir: PathBuf,
    master: Arc<Vec<u8>>,
    index: Arc<Mutex<Index>>,
    gate: Arc<Mutex<Gate>>,
}

impl CacheView {
    /// A finished track as plain audio, or `None` when it is not (completely) saved.
    pub fn open(&self, video: &str) -> Option<BlockReader> {
        let entry = lock(&self.index).get(video).cloned()?;
        if entry.state != State::Complete {
            return None;
        }
        let key = derive_key(&self.master, video, entry.itag?);
        BlockReader::open(&final_path(&self.dir, video), &key).ok()
    }

    pub fn entry(&self, video: &str) -> Option<Entry> {
        lock(&self.index).get(video).cloned()
    }

    pub fn total_bytes(&self) -> u64 {
        lock(&self.index).total_bytes()
    }

    /// The folder the cache lives in (where free space is measured).
    pub fn dir(&self) -> &Path {
        &self.dir
    }

    /// Whether the track is fully saved.
    pub fn is_saved(&self, video: &str) -> bool {
        lock(&self.index).get(video).is_some_and(|entry| entry.state == State::Complete)
    }

    pub fn is_enabled(&self, playlist: &str) -> bool {
        lock(&self.index).is_enabled(playlist)
    }

    /// The playlists with downloads on and when each was last reconciled (unix seconds, 0 = never).
    pub fn playlists(&self) -> Vec<(String, u64)> {
        lock(&self.index).enabled_playlists()
    }

    /// Every entry, for the interface to mark which tracks are saved.
    pub fn snapshot(&self) -> Vec<Entry> {
        lock(&self.index).entries().cloned().collect()
    }

    pub fn bytes_by_playlist(&self) -> std::collections::BTreeMap<String, u64> {
        lock(&self.index).bytes_by_playlist()
    }

    /// What is holding the worker right now.
    pub fn gate(&self) -> Gate {
        *self.gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Saved, on their way and failed tracks among everything the playlists with downloads keep.
    pub fn counts(&self) -> Counts {
        let mut counts = Counts::default();
        for entry in lock(&self.index).entries() {
            match entry.state {
                State::Complete => counts.saved += 1,
                State::Failed => counts.failed += 1,
                State::Queued | State::Downloading => counts.pending += 1,
            }
        }
        counts
    }

    pub fn wifi_only(&self) -> bool {
        lock(&self.index).wifi_only()
    }
}

struct Active {
    video: String,
    stream: Stream,
    writer: BlockWriter,
}

pub struct CacheCore<S: Source> {
    dir: PathBuf,
    master: Arc<Vec<u8>>,
    index: Arc<Mutex<Index>>,
    source: S,
    queue: VecDeque<String>,
    active: Option<Active>,
    /// Until when the player counts as busy (`None`: it does not).
    busy_until: Option<std::time::Instant>,
    busy_ttl: Duration,
    /// When the network was last asked about while the worker waited for it.
    net_checked: std::time::Instant,
    net_recheck: Duration,
    /// Until when the worker waits because the server asked for calm.
    throttle_until: Option<std::time::Instant>,
    /// How many times in a row the server asked for calm (the backoff doubles with it).
    throttle_strikes: u32,
    /// Tracks finished since the last request for calm.
    clean_streak: u32,
    throttle_base: Duration,
    /// The network is down (or the service is): nothing is attempted until it comes back.
    net_down: bool,
    link: Option<Arc<dyn Link>>,
    /// How much room the disk has (`None`: unknown, which never blocks).
    space: Option<Box<dyn Fn() -> Option<u64> + Send>>,
    /// Set while a track is waiting for room: how many bytes it needs.
    space_blocked: Option<u64>,
    /// The outside holds that are on (see [`Hold`]).
    holds: u8,
    /// What holds the worker, mirrored for the view.
    gate: Arc<Mutex<Gate>>,
    attempts: HashMap<String, u32>,
    /// How many times each track's requests stalled (see [`CacheCore::stalled`]).
    stalls: HashMap<String, u32>,
    stall_until: Option<std::time::Instant>,
    /// Where what happens is reported (the downloads' log source); `None` in tests.
    sink: Option<Sink>,
    /// The queue ran out and that was reported, so it is not reported again until work comes back.
    idle_reported: bool,
    /// The player-busy state last reported, to log only its changes.
    busy_reported: bool,
    /// When the track in hand started, for the time it took.
    started_at: Option<std::time::Instant>,
    /// Where the current track's time went besides the network, for the log: encrypting and writing the
    /// blocks, and getting the track ready (file, index) once its address is known.
    write_ms: u128,
    setup_ms: u128,
}

impl<S: Source> CacheCore<S> {
    /// Opens the cache in `dir`, picking up whatever an earlier run left unfinished.
    pub fn new(dir: PathBuf, master: Vec<u8>, source: S) -> std::io::Result<Self> {
        fs::create_dir_all(&dir)?;
        let index = Index::load(&dir.join("index.json"));
        let queue = index.entries().filter(|e| e.state != State::Complete).map(|e| e.video_id.clone()).collect();
        Ok(Self {
            dir,
            master: Arc::new(master),
            index: Arc::new(Mutex::new(index)),
            source,
            queue,
            active: None,
            busy_until: None,
            busy_ttl: BUSY_TTL,
            net_checked: std::time::Instant::now(),
            net_recheck: NET_RECHECK,
            throttle_until: None,
            throttle_strikes: 0,
            clean_streak: 0,
            throttle_base: THROTTLE_BASE,
            net_down: false,
            link: None,
            space: None,
            space_blocked: None,
            holds: 0,
            gate: Arc::new(Mutex::new(Gate::default())),
            attempts: HashMap::new(),
            stalls: HashMap::new(),
            stall_until: None,
            sink: None,
            idle_reported: false,
            busy_reported: false,
            started_at: None,
            write_ms: 0,
            setup_ms: 0,
        })
    }

    /// Connects the worker to a log. Without one it reports nothing.
    pub fn with_sink(mut self, sink: Sink) -> Self {
        self.sink = Some(sink);
        self
    }

    fn note(&self, level: Level, operation: &str, message: String) {
        if let Some(sink) = &self.sink {
            sink(level, operation, message);
        }
    }

    /// How long "the player is busy" lasts (tests make it short).
    #[cfg(test)]
    pub fn with_busy_ttl(mut self, ttl: Duration) -> Self {
        self.busy_ttl = ttl;
        self
    }

    /// How often the watcher is asked again while the worker waits for the network (tests make it short).
    #[cfg(test)]
    pub fn with_net_recheck(mut self, every: Duration) -> Self {
        self.net_recheck = every;
        self
    }

    /// How the worker learns the free disk space. Without it, space is never a reason to wait.
    pub fn with_space(mut self, free: impl Fn() -> Option<u64> + Send + 'static) -> Self {
        self.space = Some(Box::new(free));
        self
    }

    fn free_bytes(&self) -> Option<u64> {
        self.space.as_ref().and_then(|free| free())
    }

    /// Connects the worker to the network watcher. Without one it treats every failure as ordinary.
    pub fn with_link(mut self, link: Arc<dyn Link>) -> Self {
        self.link = Some(link);
        self
    }

    /// The network watcher's verdict. While it is not `Online` the worker waits, and what it was
    /// doing stays where it was.
    pub fn set_network(&mut self, state: NetState) {
        let was_down = self.net_down;
        self.net_down = state != NetState::Online;
        if was_down != self.net_down {
            let (level, text) = if self.net_down { (Level::Warn, "down") } else { (Level::Info, "back online") };
            self.note(level, "network", format!("Network {text}: verdict={state:?}, queued={}", self.queue.len()));
        }
        self.sync_gate();
    }

    /// Turns one outside reason for holding downloads on or off.
    pub fn set_hold(&mut self, hold: Hold, on: bool) {
        let was = self.holds & hold.bit() != 0;
        if on {
            self.holds |= hold.bit();
        } else {
            self.holds &= !hold.bit();
        }
        if was != on {
            self.note(Level::Info, "hold", format!("Hold {hold:?} {}: active_holds={}", if on { "on" } else { "off" }, self.holds.count_ones()));
        }
        self.sync_gate();
    }

    /// "Only on Wi-Fi", kept with the cache's own state.
    pub fn set_wifi_only(&mut self, on: bool) {
        if lock(&self.index).wifi_only() != on {
            self.note(Level::Info, "options", format!("Only on Wi-Fi turned {}", if on { "on" } else { "off" }));
        }
        lock(&self.index).set_wifi_only(on);
        self.save();
    }

    fn sync_gate(&self) {
        let mut gate = self.gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        *gate = Gate { network_down: self.net_down, no_space: self.space_blocked.is_some(), player_busy: self.busy_now(), throttled: self.throttled_now(), holds: self.holds };
    }

    pub fn view(&self) -> CacheView {
        CacheView { dir: self.dir.clone(), master: self.master.clone(), index: self.index.clone(), gate: self.gate.clone() }
    }

    fn save(&self) {
        let _ = lock(&self.index).save(&self.dir.join("index.json"));
    }

    fn enqueue(&mut self, video: &str, front: bool) {
        if self.active.as_ref().is_some_and(|a| a.video == video) || self.queue.iter().any(|v| v == video) {
            return;
        }
        if front {
            self.queue.push_front(video.to_string());
        } else {
            self.queue.push_back(video.to_string());
        }
    }

    /// The player is loading or seeking: hold downloads until it is quiet again.
    pub fn set_busy(&mut self, busy: bool) {
        self.busy_until = busy.then(|| std::time::Instant::now() + self.busy_ttl);
        if busy != self.busy_reported {
            self.busy_reported = busy;
            self.note(Level::Debug, "player", format!("Player {}", if busy { "busy: downloads wait" } else { "quiet again" }));
        }
        self.sync_gate();
    }

    fn busy_now(&self) -> bool {
        self.busy_until.is_some_and(|until| std::time::Instant::now() < until)
    }

    /// How long the worker may sleep when it has nothing to do: until a busy spell ends, until the
    /// network is due to be asked about again, or the usual recheck, whichever comes first.
    fn recheck_after(&self) -> Duration {
        let mut wait = IDLE_RECHECK;
        if let Some(until) = self.busy_until {
            wait = wait.min(until.saturating_duration_since(std::time::Instant::now()) + Duration::from_millis(20));
        }
        if self.net_down && self.link.is_some() {
            wait = wait.min(self.net_recheck.saturating_sub(self.net_checked.elapsed()) + Duration::from_millis(20));
        }
        if let Some(until) = self.throttle_until {
            wait = wait.min(until.saturating_duration_since(std::time::Instant::now()) + Duration::from_millis(20));
        }
        if let Some(until) = self.stall_until {
            wait = wait.min(until.saturating_duration_since(std::time::Instant::now()) + Duration::from_millis(20));
        }
        wait
    }

    fn throttled_now(&self) -> bool {
        self.throttle_until.is_some_and(|until| std::time::Instant::now() < until)
    }

    /// The server asked for calm: the track goes back to the head of the queue (no attempt spent, what
    /// is on disk stays), the worker waits, longer each time in a row, and the source goes back to the
    /// careful pace until a few tracks have finished without another request for calm.
    fn throttled(&mut self, video: &str) -> Step {
        self.active = None;
        self.queue.retain(|v| v != video);
        self.queue.push_front(video.to_string());
        self.throttle_strikes += 1;
        self.clean_streak = 0;
        let doublings = (self.throttle_strikes - 1).min(10);
        let wait = (self.throttle_base * 2u32.pow(doublings)).min(THROTTLE_MAX.max(self.throttle_base));
        self.throttle_until = Some(std::time::Instant::now() + wait);
        self.source.set_cautious(true);
        self.note(
            Level::Warn,
            "throttled",
            format!("Server asked for calm: strike={}, waiting {}s, cautious pace on, track kept at the head of the queue", self.throttle_strikes, wait.as_secs()),
        );
        self.sync_gate();
        Step::Paused
    }

    /// Builder for tests: a short wait after the server asked for calm.
    #[cfg(test)]
    pub fn with_throttle_base(mut self, base: Duration) -> Self {
        self.throttle_base = base;
        self
    }

    /// The gate as it is now (the busy spell may have ended on its own), also kept for the view.
    pub fn gate_now(&self) -> Gate {
        self.sync_gate();
        *self.gate.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Waiting for the network: ask the watcher again from time to time, since the message that says
    /// it is back may have come before the worker started waiting (or never).
    fn recheck_network(&mut self) {
        if !self.net_down || self.net_checked.elapsed() < self.net_recheck {
            return;
        }
        self.net_checked = std::time::Instant::now();
        if self.link.as_ref().is_some_and(|link| link.verify() == NetState::Online) {
            self.net_down = false;
            self.note(Level::Info, "network", "Network back online (found out by asking the watcher again)".to_string());
            self.sync_gate();
        }
    }

    /// Downloads turned on for `playlist`; its tracks come with the next [`CacheCore::set_playlist`].
    pub fn enable_playlist(&mut self, playlist: &str) {
        lock(&self.index).enable_playlist(playlist);
        self.note(Level::Info, "playlist", "Downloads turned on for a playlist".to_string());
        self.save();
    }

    /// `playlist` has downloads on and these tracks, in order. `front` puts them ahead of the queue
    /// (the playlist being played), otherwise they go behind it.
    pub fn set_playlist(&mut self, playlist: &str, videos: &[String], front: bool) {
        let result = {
            let mut index = lock(&self.index);
            index.mark_listed(playlist, unix_now());
            index.reconcile_playlist(playlist, videos)
        };
        for entry in &result.released {
            self.discard(&entry.video_id);
        }
        self.idle_reported = false;
        self.note(
            Level::Info,
            "playlist",
            format!("Playlist reconciled: listed={}, to_download={}, released={}, {}", videos.len(), result.wanted.len(), result.released.len(), if front { "started first (the user asked)" } else { "queued behind the rest" }),
        );
        if front {
            for video in result.wanted.iter().rev() {
                self.attempts.remove(video); self.stalls.remove(video);
                self.queue.retain(|v| v != video);
                self.enqueue(video, true);
            }
        } else {
            for video in &result.wanted {
                self.attempts.remove(video); self.stalls.remove(video);
                self.enqueue(video, false);
            }
        }
        self.save();
    }

    /// Downloads turned off for `playlist`: what only it kept is deleted.
    pub fn release_playlist(&mut self, playlist: &str) {
        let released = lock(&self.index).release_playlist(playlist);
        for entry in &released {
            self.discard(&entry.video_id);
        }
        self.note(Level::Info, "playlist", format!("Downloads turned off for a playlist: {} tracks deleted (no other playlist keeps them)", released.len()));
        self.save();
    }

    /// Forgets a track: stops it if it is the active one and deletes its files.
    fn discard(&mut self, video: &str) {
        if self.active.as_ref().is_some_and(|a| a.video == video) {
            self.active = None;
        }
        self.queue.retain(|v| v != video);
        self.attempts.remove(video); self.stalls.remove(video);
        let _ = fs::remove_file(final_path(&self.dir, video));
        let _ = fs::remove_file(part_path(&self.dir, video));
    }

    fn fail(&mut self, video: &str) -> Step {
        let attempt = self.attempts.get(video).copied().unwrap_or(0) + 1;
        eprintln!("VibeDeck track cache: a track failed (attempt {attempt} of {MAX_ATTEMPTS})");
        self.active = None;
        let tries = self.attempts.entry(video.to_string()).or_default();
        *tries += 1;
        let retry = *tries < MAX_ATTEMPTS;
        self.note(
            if retry { Level::Warn } else { Level::Error },
            "track-failed",
            format!("Track failed: attempt {attempt} of {MAX_ATTEMPTS}, {}", if retry { "queued to try again" } else { "given up until its playlist is reconciled again" }),
        );
        lock(&self.index).fail(video);
        if retry {
            self.enqueue(video, false);
        }
        self.save();
        Step::Failed { video: video.to_string() }
    }

    /// The server could not be reached. If the network watcher confirms the network (or the service)
    /// is down, the work is put back at the head of the queue, no attempt is counted, and the worker
    /// waits for the connection. If the watcher finds nothing wrong it was a hiccup: an ordinary failure.
    fn unreachable(&mut self, video: &str) -> Step {
        let state = self.link.as_ref().map_or(NetState::Online, |link| link.verify());
        if state == NetState::Online {
            self.note(Level::Warn, "unreachable", "Server unreachable but the network watcher says online: counted as a failure".to_string());
            return self.fail(video);
        }
        self.active = None;
        self.queue.retain(|v| v != video);
        self.queue.push_front(video.to_string());
        self.net_down = true;
        self.net_checked = std::time::Instant::now();
        self.note(Level::Warn, "unreachable", format!("Server unreachable and the network watcher says {state:?}: waiting for the connection, no attempt spent"));
        self.sync_gate();
        Step::Paused
    }

    /// A request took too long and was given up (the connection is up, only slow). No attempt is
    /// spent: the track goes to the back of the queue, the worker pauses a moment, and only a track
    /// that stalls over and over is treated as a failure.
    fn stalled(&mut self, video: &str) -> Step {
        let stalls = self.stalls.entry(video.to_string()).or_default();
        *stalls += 1;
        let count = *stalls;
        if count > MAX_STALLS {
            self.stalls.remove(video);
            self.note(Level::Error, "stalled", format!("Track stalled {count} times (limit {MAX_STALLS}): counted as a failure"));
            return self.fail(video);
        }
        self.note(Level::Warn, "stalled", format!("Request stalled and was given up: stall {count} of {MAX_STALLS} for this track, no attempt spent, track moved to the back of the queue"));
        self.active = None;
        self.queue.retain(|v| v != video);
        self.queue.push_back(video.to_string());
        self.stall_until = Some(std::time::Instant::now() + STALL_PAUSE);
        Step::Paused
    }

    /// The disk has no room for this track: it goes back to the head of the queue, no attempt is
    /// spent, and the worker waits (checking again as time passes) until the room is there.
    fn out_of_space(&mut self, video: &str, needed: u64) -> Step {
        self.active = None;
        self.queue.retain(|v| v != video);
        self.queue.push_front(video.to_string());
        self.space_blocked = Some(needed);
        let free = self.free_bytes().unwrap_or(0);
        self.note(Level::Warn, "no-space", format!("Not enough room for the next track: needed={needed}, free={free}; waiting"));
        self.sync_gate();
        Step::NoSpace { needed, free }
    }

    /// Whether the index still wants this track downloaded.
    fn wanted(&self, video: &str) -> bool {
        lock(&self.index).get(video).is_some_and(|e| e.state != State::Complete)
    }

    /// Does one unit of work: starts the next track, or fetches one chunk of the active one.
    pub fn step(&mut self) -> Step {
        self.recheck_network();
        if self.busy_now() || self.net_down || self.holds != 0 || self.throttled_now() {
            return Step::Paused;
        }
        if let Some(needed) = self.space_blocked {
            if !space::enough(self.free_bytes(), needed) {
                return Step::Paused;
            }
            self.space_blocked = None;
            self.sync_gate();
        }
        if self.active.is_none() {
            let video = loop {
                let Some(next) = self.queue.pop_front() else {
                    if !self.idle_reported {
                        self.idle_reported = true;
                        let counts = self.view().counts();
                        self.note(Level::Info, "queue", format!("Queue empty: saved={}, pending={}, failed={}", counts.saved, counts.pending, counts.failed));
                    }
                    return Step::Idle;
                };
                if self.wanted(&next) {
                    break next;
                }
            };
            return match self.start(&video) {
                Ok(()) => self.progress_step(&video),
                Err(SourceError::Unreachable) => self.unreachable(&video),
                Err(SourceError::Stalled) => self.stalled(&video),
                Err(SourceError::Throttled) => self.throttled(&video),
                Err(SourceError::NoSpace(needed)) => self.out_of_space(&video, needed),
                Err(error) => {
                    let code = note_failure("resolve", &error);
                    self.note(Level::Error, "failure", format!("Opening the track failed: stage=resolve, code={code}"));
                    self.fail(&video)
                }
            };
        }
        self.chunk()
    }

    fn progress_step(&self, video: &str) -> Step {
        let entry = lock(&self.index).get(video).cloned();
        Step::Progress {
            video: video.to_string(),
            bytes: entry.as_ref().map_or(0, |e| e.bytes),
            total: entry.and_then(|e| e.clen).unwrap_or(0),
        }
    }

    /// Resolves the track and opens its partial file (new, or resumed at the last whole block).
    fn start(&mut self, video: &str) -> Result<(), SourceError> {
        let stream = self.source.resolve(video)?;
        let setup_began = std::time::Instant::now();
        let failed = |_| SourceError::Failed("track_cache_open_failed".into());
        if !space::enough(self.free_bytes(), stream.clen) {
            lock(&self.index).resolved(video, stream.itag, stream.clen);
            return Err(SourceError::NoSpace(stream.clen));
        }
        let changed = lock(&self.index).resolved(video, stream.itag, stream.clen);
        lock(&self.index).set_loudness(video, stream.loudness_db);
        let part = part_path(&self.dir, video);
        if changed {
            let _ = fs::remove_file(&part);
            let _ = fs::remove_file(final_path(&self.dir, video));
        }
        let key = derive_key(&self.master, video, stream.itag);
        let writer = if part.exists() {
            BlockWriter::resume(&part, &key, stream.clen).or_else(|_| BlockWriter::create(&part, &key, stream.clen))
        } else {
            BlockWriter::create(&part, &key, stream.clen)
        }
        .map_err(failed)?;
        let resumed_at = writer.durable();
        lock(&self.index).progress(video, resumed_at);
        self.note(
            Level::Info,
            "track-start",
            format!(
                "Track started: itag={}, size={}, {}, queued_after={}",
                stream.itag,
                stream.clen,
                if resumed_at > 0 { format!("resumed at byte {resumed_at}") } else { "from the start".to_string() },
                self.queue.len()
            ),
        );
        self.started_at = Some(std::time::Instant::now());
        self.idle_reported = false;
        self.active = Some(Active { video: video.to_string(), stream, writer });
        self.save();
        self.write_ms = 0;
        self.setup_ms = setup_began.elapsed().as_millis();
        self.prefetch_next();
        Ok(())
    }

    /// While this track downloads, the next one that is still wanted starts opening.
    fn prefetch_next(&mut self) {
        let next = self.queue.iter().find(|video| self.wanted(video)).cloned();
        if let Some(next) = next {
            self.source.prefetch(&next);
        }
    }

    fn chunk(&mut self) -> Step {
        let Some(active) = self.active.as_mut() else { return Step::Idle };
        let video = active.video.clone();
        let from = active.writer.accepted();
        let total = active.stream.clen;
        if from < total {
            let to = (from + CHUNK).min(total);
            match self.source.fetch(&active.stream, from, to) {
                Ok(data) if data.len() as u64 == to - from => {
                    let writing = std::time::Instant::now();
                    let written = active.writer.push(&data).and_then(|_| active.writer.checkpoint());
                    self.write_ms += writing.elapsed().as_millis();
                    if written.is_err() {
                        return self.fail(&video);
                    }
                    let durable = active.writer.durable();
                    lock(&self.index).progress(&video, durable);
                }
                Ok(_) => return self.fail(&video),
                Err(SourceError::Expired) => return self.renew(&video),
                Err(SourceError::Unreachable) => return self.unreachable(&video),
                Err(SourceError::Stalled) => return self.stalled(&video),
                Err(SourceError::Throttled) => return self.throttled(&video),
                // A source never reports a full disk; only starting a track checks for room.
                Err(error @ (SourceError::Failed(_) | SourceError::NoSpace(_))) => {
                    let code = note_failure("fetch", &error);
                    self.note(Level::Error, "failure", format!("Fetching the track failed: stage=fetch, code={code}, at_byte={from} of {total}"));
                    return self.fail(&video);
                }
            }
        }
        let Some(active) = self.active.as_ref() else { return Step::Idle };
        if active.writer.accepted() < total {
            let bytes = active.writer.durable();
            return Step::Progress { video, bytes, total };
        }
        self.finish(&video)
    }

    /// The address expired: resolve again and keep going if it is the same stream.
    fn renew(&mut self, video: &str) -> Step {
        let fresh = match self.source.resolve(video) {
            Ok(fresh) => fresh,
            Err(SourceError::Unreachable) => return self.unreachable(video),
            Err(SourceError::Stalled) => return self.stalled(video),
            Err(SourceError::Throttled) => return self.throttled(video),
            Err(_) => return self.fail(video),
        };
        let same = self
            .active
            .as_ref()
            .is_some_and(|a| a.stream.itag == fresh.itag && a.stream.clen == fresh.clen);
        if !same {
            // Another stream: the partial file belongs to the old one, so start this track over.
            self.note(Level::Warn, "renew", "Stream address renewed but the stream changed (size or format): the partial file was discarded".to_string());
            let _ = fs::remove_file(part_path(&self.dir, video));
            lock(&self.index).resolved(video, fresh.itag, fresh.clen);
            return self.fail(video);
        }
        if let Some(active) = self.active.as_mut() {
            active.stream = fresh;
        }
        self.note(Level::Info, "renew", "Stream address expired and was renewed; the download goes on".to_string());
        self.progress_step(video)
    }

    fn finish(&mut self, video: &str) -> Step {
        let Some(active) = self.active.take() else { return Step::Idle };
        let finishing = std::time::Instant::now();
        if active.writer.finish().is_err() || fs::rename(part_path(&self.dir, video), final_path(&self.dir, video)).is_err() {
            return self.fail(video);
        }
        self.attempts.remove(video); self.stalls.remove(video);
        lock(&self.index).complete(video);
        self.save();
        let finish_ms = finishing.elapsed().as_millis();
        // Enough tracks without a request for calm: the normal pace comes back.
        self.clean_streak += 1;
        let took = self.started_at.take().map_or(0, |at| at.elapsed().as_millis());
        let counts = self.view().counts();
        self.note(
            Level::Info,
            "track-saved",
            format!(
                "Track saved: took_ms={took}, setup_ms={}, write_ms={}, finish_ms={finish_ms}, saved={}, pending={}, failed={}",
                self.setup_ms, self.write_ms, counts.saved, counts.pending, counts.failed
            ),
        );
        if self.throttle_strikes > 0 && self.clean_streak >= CLEAN_STREAK {
            self.throttle_strikes = 0;
            self.source.set_cautious(false);
            self.note(Level::Info, "throttled", format!("{CLEAN_STREAK} clean tracks in a row: the normal pace is back"));
        }
        Step::Done { video: video.to_string() }
    }
}

pub enum Command {
    /// Downloads on for a playlist (its tracks follow with `SetPlaylist`).
    Enable(String),
    SetPlaylist { playlist: String, videos: Vec<String>, front: bool },
    ReleasePlaylist(String),
    /// The player is busy (loading, seeking) or quiet again.
    Busy(bool),
    /// The network watcher changed its verdict.
    Network(NetState),
    /// An outside reason to hold downloads back turned on or off.
    Hold(Hold, bool),
    /// The "only on Wi-Fi" preference changed.
    WifiOnly(bool),
    Shutdown,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Event {
    Progress { video: String, bytes: u64, total: u64 },
    Done { video: String },
    Failed { video: String },
    /// The disk is too full for the next track; the worker waits for room.
    NoSpace { needed: u64, free: u64 },
    /// A command changed what the cache holds (playlists on or off, tracks released): the interface
    /// should read the state again.
    Changed,
    /// Something that holds downloads back (or lets them go on) changed; the cache's content did not.
    Gate,
}

#[derive(Clone)]
pub struct WorkerHandle {
    tx: mpsc::Sender<Command>,
}

impl WorkerHandle {
    pub fn send(&self, command: Command) {
        let _ = self.tx.send(command);
    }
}

fn apply<S: Source>(core: &mut CacheCore<S>, command: Command) -> bool {
    match command {
        Command::Enable(playlist) => core.enable_playlist(&playlist),
        // A list that arrives after downloads were turned off must not bring the playlist back.
        Command::SetPlaylist { playlist, videos, front } => {
            if lock(&core.index).is_enabled(&playlist) {
                core.set_playlist(&playlist, &videos, front);
            }
        }
        Command::ReleasePlaylist(playlist) => core.release_playlist(&playlist),
        Command::Busy(busy) => core.set_busy(busy),
        Command::Network(state) => core.set_network(state),
        Command::Hold(hold, on) => core.set_hold(hold, on),
        Command::WifiOnly(on) => core.set_wifi_only(on),
        Command::Shutdown => return false,
    }
    true
}

/// Runs the worker on its own thread. `pace` is the pause between chunks, so a download never
/// arrives as a burst; `on_event` reports progress.
/// Applies a command and tells the interface when it changed what the cache holds (not for the
/// player-busy signal, which changes nothing it shows). `false` means the worker should stop.
fn run_command<S: Source>(core: &mut CacheCore<S>, command: Command, on_event: &impl Fn(Event)) -> bool {
    let changes = !matches!(command, Command::Busy(_) | Command::Network(_) | Command::Hold(..) | Command::WifiOnly(_));
    let gates = matches!(command, Command::Network(_) | Command::Hold(..));
    if !apply(core, command) {
        return false;
    }
    if changes {
        on_event(Event::Changed);
    }
    if gates {
        on_event(Event::Gate);
    }
    true
}

pub fn spawn<S: Source>(
    mut core: CacheCore<S>,
    pace: Duration,
    on_event: impl Fn(Event) + Send + 'static,
) -> WorkerHandle {
    let (tx, rx) = mpsc::channel::<Command>();
    let sink = core.sink.clone();
    let report = move |level: Level, message: &str| {
        if let Some(sink) = &sink {
            sink(level, "worker", message.to_string());
        }
    };
    let _ = std::thread::Builder::new().name("track-cache".into()).spawn(move || {
      report(Level::Info, "Worker started");
      // A panic here used to end the worker without a trace; now it is written down.
      let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
      let mut last_gate = core.gate_now();
      loop {
        loop {
            match rx.try_recv() {
                Ok(command) => {
                    if !run_command(&mut core, command, &on_event) {
                        return;
                    }
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => return,
            }
        }
        let step = core.step();
        // Whatever holds the worker (the network, the disk, the player) may have changed without a
        // command: tell whoever shows the downloads' state.
        let gate = core.gate_now();
        if gate != last_gate {
            last_gate = gate;
            on_event(Event::Gate);
        }
        match step {
            // Paused for the network, the player or the disk: a command wakes it, and so does a
            // timer, since room on the disk appears without anyone telling us.
            Step::Idle | Step::Paused => match rx.recv_timeout(core.recheck_after()) {
                Ok(command) => {
                    if !run_command(&mut core, command, &on_event) {
                        return;
                    }
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            },
            Step::Progress { video, bytes, total } => {
                on_event(Event::Progress { video, bytes, total });
                match rx.recv_timeout(pace) {
                    Ok(command) => {
                        if !run_command(&mut core, command, &on_event) {
                        return;
                    }
                    }
                    Err(RecvTimeoutError::Timeout) => {}
                    Err(RecvTimeoutError::Disconnected) => return,
                }
            }
            Step::Done { video } => on_event(Event::Done { video }),
            Step::Failed { video } => on_event(Event::Failed { video }),
            Step::NoSpace { needed, free } => on_event(Event::NoSpace { needed, free }),
        }
      }
      }));
      match outcome {
          Ok(()) => report(Level::Info, "Worker stopped"),
          Err(_) => report(Level::Error, "Worker PANICKED and stopped: downloads will not go on until the app restarts"),
      }
    });
    WorkerHandle { tx }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Read;

    #[derive(Default)]
    struct Fake {
        tracks: HashMap<String, (u32, Vec<u8>)>,
        fetches: u32,
        fetched_bytes: u64,
        resolves: u32,
        fail_fetch_number: Option<u32>,
        expire_fetch_number: Option<u32>,
        unreachable_fetch_number: Option<u32>,
        stall_fetch_numbers: Vec<u32>,
        throttle_fetch_number: Option<u32>,
        cautious: bool,
        always_fail: bool,
        prefetched: Vec<String>,
    }

    /// A network watcher whose verdict the test sets.
    struct FakeLink(Mutex<NetState>);

    impl Link for FakeLink {
        fn verify(&self) -> NetState {
            *self.0.lock().unwrap()
        }
    }

    #[derive(Clone, Default)]
    struct FakeSource(Arc<Mutex<Fake>>);

    impl FakeSource {
        fn add(&self, video: &str, itag: u32, data: Vec<u8>) {
            self.0.lock().unwrap().tracks.insert(video.to_string(), (itag, data));
        }
    }

    impl Source for FakeSource {
        fn resolve(&mut self, video: &str) -> Result<Stream, SourceError> {
            let mut fake = self.0.lock().unwrap();
            fake.resolves += 1;
            let (itag, data) = fake.tracks.get(video).ok_or_else(|| SourceError::Failed("missing".into()))?;
            Ok(Stream { itag: *itag, clen: data.len() as u64, loudness_db: None, locator: video.to_string() })
        }

        fn fetch(&mut self, stream: &Stream, start: u64, end: u64) -> Result<Vec<u8>, SourceError> {
            let mut fake = self.0.lock().unwrap();
            fake.fetches += 1;
            let number = fake.fetches;
            if fake.always_fail || fake.fail_fetch_number == Some(number) {
                return Err(SourceError::Failed("boom".into()));
            }
            if fake.expire_fetch_number == Some(number) {
                return Err(SourceError::Expired);
            }
            if fake.unreachable_fetch_number == Some(number) {
                return Err(SourceError::Unreachable);
            }
            if fake.stall_fetch_numbers.contains(&number) {
                return Err(SourceError::Stalled);
            }
            if fake.throttle_fetch_number == Some(number) {
                return Err(SourceError::Throttled);
            }
            let slice = fake.tracks[&stream.locator].1[start as usize..end as usize].to_vec();
            fake.fetched_bytes += slice.len() as u64;
            Ok(slice)
        }

        fn set_cautious(&mut self, on: bool) {
            self.0.lock().unwrap().cautious = on;
        }

        fn prefetch(&mut self, video: &str) {
            self.0.lock().unwrap().prefetched.push(video.to_string());
        }
    }

    fn scratch(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("vibedeck-worker-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        dir
    }

    fn audio(len: usize, seed: usize) -> Vec<u8> {
        (0..len).map(|i| ((i + seed) * 13 % 251) as u8).collect()
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    fn drain(core: &mut CacheCore<FakeSource>) -> Vec<Step> {
        let mut steps = Vec::new();
        for _ in 0..10_000 {
            let step = core.step();
            if matches!(step, Step::Idle | Step::Paused) {
                return steps;
            }
            steps.push(step);
        }
        panic!("the worker never went idle");
    }

    fn read_all(view: &CacheView, video: &str) -> Vec<u8> {
        let mut out = Vec::new();
        view.open(video).expect("track is saved").read_to_end(&mut out).unwrap();
        out
    }

    fn setup(name: &str) -> (CacheCore<FakeSource>, FakeSource, PathBuf) {
        let dir = scratch(name);
        let source = FakeSource::default();
        let core = CacheCore::new(dir.clone(), b"master".to_vec(), source.clone()).unwrap();
        (core, source, dir)
    }

    #[test]
    fn a_playlist_is_downloaded_encrypted_and_read_back() {
        let (mut core, source, dir) = setup("basic");
        let (a, b) = (audio(CHUNK as usize * 2 + 777, 1), audio(5000, 2));
        source.add("a", 140, a.clone());
        source.add("b", 140, b.clone());
        core.set_playlist("p1", &ids(&["a", "b"]), false);
        let steps = drain(&mut core);
        assert!(steps.contains(&Step::Done { video: "a".into() }));
        assert!(steps.contains(&Step::Done { video: "b".into() }));
        let view = core.view();
        assert_eq!(read_all(&view, "a"), a);
        assert_eq!(read_all(&view, "b"), b);
        assert_eq!(view.entry("a").unwrap().state, State::Complete);
        // On disk it is not the audio.
        let raw = fs::read(final_path(&dir, "b")).unwrap();
        assert!(!raw.windows(64).any(|w| w == &b[..64]));
        assert!(!dir.join(format!("{}.part", file_stem("a"))).exists());
    }

    #[test]
    fn the_next_track_starts_opening_while_the_current_one_downloads() {
        let (mut core, source, _dir) = setup("prefetch");
        for (video, seed) in [("a", 1), ("b", 2), ("c", 3)] {
            source.add(video, 140, audio(CHUNK as usize + 100, seed));
        }
        core.set_playlist("p1", &ids(&["a", "b", "c"]), false);
        // The first step opens "a", and "b" is announced at once, before "a" has finished.
        assert!(matches!(core.step(), Step::Progress { .. }));
        assert_eq!(source.0.lock().unwrap().prefetched, ["b"]);
        drain(&mut core);
        // Each track announced the one after it, and the last one had no next.
        assert_eq!(source.0.lock().unwrap().prefetched, ["b", "c"]);
        assert_eq!(core.view().counts().saved, 3);
    }

    #[test]
    fn a_failed_download_resumes_instead_of_starting_over() {
        let (mut core, source, _dir) = setup("resume");
        let data = audio(CHUNK as usize * 3, 3);
        source.add("a", 140, data.clone());
        source.0.lock().unwrap().fail_fetch_number = Some(3);
        core.set_playlist("p1", &ids(&["a"]), false);
        let steps = drain(&mut core);
        assert!(steps.contains(&Step::Failed { video: "a".into() }));
        assert!(steps.contains(&Step::Done { video: "a".into() }));
        assert_eq!(read_all(&core.view(), "a"), data);
        // 2 chunks were saved before the failure; only the third was fetched again.
        assert_eq!(source.0.lock().unwrap().fetched_bytes, data.len() as u64);
    }

    #[test]
    fn a_track_that_keeps_failing_is_given_up_until_reconciled_again() {
        let (mut core, source, _dir) = setup("giveup");
        source.add("a", 140, audio(1000, 4));
        source.0.lock().unwrap().always_fail = true;
        core.set_playlist("p1", &ids(&["a"]), false);
        let failures = drain(&mut core).iter().filter(|s| matches!(s, Step::Failed { .. })).count();
        assert_eq!(failures, MAX_ATTEMPTS as usize);
        assert_eq!(core.view().entry("a").unwrap().state, State::Failed);
        source.0.lock().unwrap().always_fail = false;
        core.set_playlist("p1", &ids(&["a"]), false);
        drain(&mut core);
        assert_eq!(core.view().entry("a").unwrap().state, State::Complete);
    }

    #[test]
    fn the_worker_reports_what_it_does_without_ever_naming_a_track() {
        let (core, source, _dir) = setup("log");
        let lines: Arc<Mutex<Vec<(Level, String, String)>>> = Arc::new(Mutex::new(Vec::new()));
        let sink_lines = lines.clone();
        let mut core = core.with_sink(Arc::new(move |level, op, message| {
            sink_lines.lock().unwrap().push((level, op.to_string(), message));
        }));
        source.add("secretvideo1", 140, audio(CHUNK as usize * 2, 31));
        source.0.lock().unwrap().stall_fetch_numbers = vec![2];
        core.set_playlist("p1", &ids(&["secretvideo1", "secretvideo2"]), false);
        for _ in 0..200 {
            if core.step() == Step::Idle {
                break;
            }
        }
        core.set_network(NetState::Offline);
        core.set_hold(Hold::User, true);
        core.set_busy(true);
        let lines = lines.lock().unwrap();
        let ops: Vec<&str> = lines.iter().map(|(_, op, _)| op.as_str()).collect();
        for expected in ["playlist", "track-start", "stalled", "track-saved", "track-failed", "queue", "network", "hold", "player"] {
            assert!(ops.contains(&expected), "missing a report for {expected}: {ops:?}");
        }
        assert!(lines.iter().all(|(_, _, message)| !message.contains("secretvideo")), "no line may name a track");
        assert!(lines.iter().any(|(level, op, _)| *level == Level::Warn && op == "stalled"));
    }

    #[test]
    fn a_slow_request_spends_no_attempt_and_the_track_is_tried_again_later() {
        let (mut core, source, _dir) = setup("stalls");
        let data = audio(CHUNK as usize * 3, 19);
        source.add("a", 140, data.clone());
        // Four stalled requests in a row: far more than the three attempts a real failure allows.
        source.0.lock().unwrap().stall_fetch_numbers = vec![2, 3, 4, 5];
        core.set_playlist("p1", &ids(&["a"]), false);
        let mut paused = 0;
        for _ in 0..200 {
            match core.step() {
                Step::Paused => paused += 1,
                Step::Failed { .. } => panic!("a stall must not count as a failure"),
                Step::Idle => break,
                _ => {}
            }
            if core.view().entry("a").unwrap().state == State::Complete {
                break;
            }
        }
        assert!(paused >= 4, "each stall pauses the worker a moment");
        assert_eq!(core.view().entry("a").unwrap().state, State::Complete);
        assert_eq!(read_all(&core.view(), "a"), data);
    }

    #[test]
    fn a_dropped_network_pauses_the_download_without_using_up_attempts() {
        let (core, source, _dir) = setup("net-drop");
        let link = Arc::new(FakeLink(Mutex::new(NetState::Offline)));
        let mut core = core.with_link(link.clone());
        let data = audio(CHUNK as usize * 3, 17);
        source.add("a", 140, data.clone());
        source.0.lock().unwrap().unreachable_fetch_number = Some(2);
        core.set_playlist("p1", &ids(&["a"]), false);
        // The start and the first chunk go fine; the second chunk meets a dead network.
        assert!(matches!(core.step(), Step::Progress { .. }));
        assert!(matches!(core.step(), Step::Progress { .. }));
        assert_eq!(core.step(), Step::Paused, "the network watcher confirmed the drop");
        assert_eq!(core.step(), Step::Paused, "and the worker keeps waiting");
        assert_eq!(core.view().entry("a").unwrap().state, State::Downloading, "not marked as failed");
        // The network returns.
        core.set_network(NetState::Online);
        let steps = drain(&mut core);
        assert!(!steps.iter().any(|s| matches!(s, Step::Failed { .. })), "no attempt was spent on the drop");
        assert_eq!(read_all(&core.view(), "a"), data);
        // The finished chunk before the drop was kept: only the interrupted one was fetched again.
        assert_eq!(source.0.lock().unwrap().fetched_bytes, data.len() as u64);
    }

    #[test]
    fn an_unreachable_server_with_a_healthy_network_is_an_ordinary_failure() {
        let (core, source, _dir) = setup("net-false-alarm");
        let mut core = core.with_link(Arc::new(FakeLink(Mutex::new(NetState::Online))));
        source.add("a", 140, audio(CHUNK as usize * 2, 18));
        source.0.lock().unwrap().unreachable_fetch_number = Some(2);
        core.set_playlist("p1", &ids(&["a"]), false);
        core.step();
        core.step();
        assert_eq!(core.step(), Step::Failed { video: "a".into() }, "the watcher found nothing wrong");
        drain(&mut core);
        assert_eq!(core.view().entry("a").unwrap().state, State::Complete, "and the retry worked");
    }

    #[test]
    fn a_full_disk_holds_the_download_without_using_up_attempts_and_it_resumes_when_there_is_room() {
        let (core, source, _dir) = setup("no-space");
        let free = Arc::new(std::sync::atomic::AtomicU64::new(100));
        let reader = free.clone();
        let mut core = core.with_space(move || Some(reader.load(std::sync::atomic::Ordering::SeqCst)));
        let data = audio(CHUNK as usize * 2, 19);
        source.add("a", 140, data.clone());
        core.set_playlist("p1", &ids(&["a"]), false);
        assert!(matches!(core.step(), Step::NoSpace { needed, free: 100 } if needed == data.len() as u64));
        assert_eq!(core.step(), Step::Paused, "it waits instead of trying again");
        assert_eq!(core.step(), Step::Paused);
        assert_eq!(core.view().entry("a").unwrap().state, State::Downloading, "not failed");
        // Room appears (the user freed some disk).
        free.store(data.len() as u64 + space::MARGIN + 1, std::sync::atomic::Ordering::SeqCst);
        let steps = drain(&mut core);
        assert!(!steps.iter().any(|s| matches!(s, Step::Failed { .. })));
        assert_eq!(read_all(&core.view(), "a"), data);
    }

    #[test]
    fn an_outside_hold_pauses_downloads_without_using_up_attempts_and_lets_go_when_released() {
        let (mut core, source, _dir) = setup("hold");
        let data = audio(CHUNK as usize * 2, 21);
        source.add("a", 140, data.clone());
        core.set_playlist("p1", &ids(&["a"]), false);
        core.set_hold(Hold::User, true);
        assert_eq!(core.step(), Step::Paused);
        assert!(core.view().gate().held(Hold::User));
        assert!(!core.view().gate().held(Hold::System));
        // Two reasons at once: releasing one keeps the other holding.
        core.set_hold(Hold::System, true);
        core.set_hold(Hold::User, false);
        assert_eq!(core.step(), Step::Paused, "the system's hold still stands");
        core.set_hold(Hold::System, false);
        let steps = drain(&mut core);
        assert!(!steps.iter().any(|s| matches!(s, Step::Failed { .. })));
        assert_eq!(read_all(&core.view(), "a"), data);
        assert_eq!(core.view().gate(), Gate::default());
    }

    #[test]
    fn the_gate_tells_the_network_and_the_disk_apart() {
        let (mut core, source, _dir) = setup("gate");
        core.set_network(NetState::Offline);
        assert!(core.view().gate().network_down);
        core.set_network(NetState::Online);
        assert!(!core.view().gate().network_down);
        let free = Arc::new(std::sync::atomic::AtomicU64::new(100));
        let reader = free.clone();
        let mut core = core.with_space(move || Some(reader.load(std::sync::atomic::Ordering::SeqCst)));
        source.add("a", 140, audio(CHUNK as usize * 2, 22));
        core.set_playlist("p1", &ids(&["a"]), false);
        assert!(matches!(core.step(), Step::NoSpace { .. }));
        assert!(core.view().gate().no_space);
    }

    #[test]
    fn counts_tell_saved_pending_and_failed_apart() {
        let (mut core, source, _dir) = setup("counts");
        source.add("a", 140, audio(CHUNK as usize, 23));
        source.add("b", 140, audio(CHUNK as usize, 24));
        core.set_playlist("p1", &ids(&["a", "b", "missing"]), false);
        assert_eq!(core.view().counts(), Counts { saved: 0, pending: 3, failed: 0 });
        drain(&mut core);
        assert_eq!(core.view().counts(), Counts { saved: 2, pending: 0, failed: 1 });
    }

    #[test]
    fn the_wifi_only_preference_is_kept_with_the_cache() {
        let (mut core, _source, dir) = setup("wifi");
        assert!(!core.view().wifi_only());
        core.set_wifi_only(true);
        assert!(core.view().wifi_only());
        assert!(Index::load(&dir.join("index.json")).wifi_only(), "it survives a restart");
    }

    #[test]
    fn a_busy_player_stops_holding_the_downloads_on_its_own_when_nobody_says_it_is_over() {
        let (core, source, _dir) = setup("busy-expires");
        let mut core = core.with_busy_ttl(Duration::from_millis(60));
        source.add("a", 140, audio(CHUNK as usize, 31));
        core.set_playlist("p1", &ids(&["a"]), false);
        core.set_busy(true);
        assert_eq!(core.step(), Step::Paused, "held while the player is busy");
        assert!(core.gate_now().player_busy);
        // The page that said "busy" is frozen or gone: no "free" ever comes.
        std::thread::sleep(Duration::from_millis(100));
        assert!(!core.gate_now().player_busy, "the spell ended by itself");
        assert!(matches!(core.step(), Step::Progress { .. }), "and the downloads went on");
    }

    #[test]
    fn saying_busy_again_extends_it_and_saying_free_ends_it_at_once() {
        let (core, _source, _dir) = setup("busy-extends");
        let mut core = core.with_busy_ttl(Duration::from_millis(80));
        core.set_busy(true);
        std::thread::sleep(Duration::from_millis(50));
        core.set_busy(true);
        std::thread::sleep(Duration::from_millis(50));
        assert!(core.gate_now().player_busy, "the second call pushed the end further");
        core.set_busy(false);
        assert!(!core.gate_now().player_busy);
    }

    #[test]
    fn the_worker_asks_the_watcher_again_so_a_lost_back_online_message_cannot_hold_it_for_good() {
        let (core, source, _dir) = setup("net-recheck");
        let link = Arc::new(FakeLink(Mutex::new(NetState::Online)));
        let mut core = core.with_link(link).with_net_recheck(Duration::ZERO);
        let data = audio(CHUNK as usize, 32);
        source.add("a", 140, data.clone());
        core.set_playlist("p1", &ids(&["a"]), false);
        // The watcher said "down", and the "back" message never arrives.
        core.set_network(NetState::Offline);
        assert!(core.gate_now().network_down);
        let steps = drain(&mut core);
        assert!(!steps.is_empty());
        assert!(!core.gate_now().network_down, "it noticed the network is back by asking");
        assert_eq!(read_all(&core.view(), "a"), data);
    }

    #[test]
    fn waiting_for_the_network_it_found_out_by_itself_shows_in_the_gate() {
        let (core, source, _dir) = setup("net-gate");
        let link = Arc::new(FakeLink(Mutex::new(NetState::Offline)));
        let mut core = core.with_link(link);
        source.add("a", 140, audio(CHUNK as usize * 3, 33));
        source.0.lock().unwrap().unreachable_fetch_number = Some(2);
        core.set_playlist("p1", &ids(&["a"]), false);
        let _ = core.step();
        let _ = core.step();
        assert_eq!(core.step(), Step::Paused);
        assert!(core.gate_now().network_down, "the notification must say it is waiting for the network");
    }

    #[test]
    fn a_throttling_server_pauses_the_downloads_without_using_attempts_and_slows_the_pace() {
        let (core, source, _dir) = setup("throttle");
        let mut core = core.with_throttle_base(Duration::from_millis(60));
        let data = audio(CHUNK as usize * 2, 41);
        source.add("a", 140, data.clone());
        source.0.lock().unwrap().throttle_fetch_number = Some(1);
        core.set_playlist("p1", &ids(&["a"]), false);
        assert!(matches!(core.step(), Step::Progress { .. }));
        assert_eq!(core.step(), Step::Paused, "the server asked for calm");
        assert!(core.gate_now().throttled);
        assert!(source.0.lock().unwrap().cautious, "and the pace went back to the careful one");
        assert_eq!(core.step(), Step::Paused, "it keeps waiting");
        std::thread::sleep(Duration::from_millis(90));
        assert!(!core.gate_now().throttled, "the wait ended by itself");
        let steps = drain(&mut core);
        assert!(!steps.iter().any(|s| matches!(s, Step::Failed { .. })), "no attempt was spent on it");
        assert_eq!(read_all(&core.view(), "a"), data);
    }

    #[test]
    fn the_normal_pace_comes_back_after_a_few_clean_tracks() {
        let (core, source, _dir) = setup("throttle-clean");
        let mut core = core.with_throttle_base(Duration::from_millis(30));
        for (i, id) in ["a", "b", "c"].iter().enumerate() {
            source.add(id, 140, audio(CHUNK as usize, 50 + i));
        }
        source.0.lock().unwrap().throttle_fetch_number = Some(1);
        core.set_playlist("p1", &ids(&["a", "b", "c"]), false);
        let _ = core.step();
        assert_eq!(core.step(), Step::Paused);
        assert!(source.0.lock().unwrap().cautious);
        std::thread::sleep(Duration::from_millis(60));
        let steps = drain(&mut core);
        assert_eq!(steps.iter().filter(|s| matches!(s, Step::Done { .. })).count(), 3);
        assert!(!source.0.lock().unwrap().cautious, "three tracks without a new request for calm");
    }

    #[test]
    fn asking_for_calm_again_and_again_waits_longer_each_time() {
        let (core, source, _dir) = setup("throttle-backoff");
        let base = Duration::from_millis(40);
        let mut core = core.with_throttle_base(base);
        source.add("a", 140, audio(CHUNK as usize * 3, 60));
        core.set_playlist("p1", &ids(&["a"]), false);
        let mut waits = Vec::new();
        for round in 0..3u32 {
            // The next request the worker makes is refused.
            let next = source.0.lock().unwrap().fetches + 1;
            source.0.lock().unwrap().throttle_fetch_number = Some(next);
            let mut steps = 0;
            while core.step() != Step::Paused {
                steps += 1;
                assert!(steps < 10, "the refused request should have paused the worker");
            }
            let until = core.throttle_until.expect("a wait was set");
            waits.push(until.saturating_duration_since(std::time::Instant::now()));
            // Wait it out: the base, doubled at each round.
            std::thread::sleep(base * 2u32.pow(round) + Duration::from_millis(30));
        }
        assert!(waits[1] > waits[0] && waits[2] > waits[1], "each wait is longer: {waits:?}");
    }

    #[test]
    fn nothing_downloads_while_the_player_is_busy() {
        let (mut core, source, _dir) = setup("busy");
        source.add("a", 140, audio(1000, 5));
        core.set_playlist("p1", &ids(&["a"]), false);
        core.set_busy(true);
        assert_eq!(core.step(), Step::Paused);
        assert_eq!(source.0.lock().unwrap().resolves, 0);
        core.set_busy(false);
        drain(&mut core);
        assert_eq!(core.view().entry("a").unwrap().state, State::Complete);
    }

    #[test]
    fn turning_a_playlist_off_deletes_only_what_nobody_else_keeps() {
        let (mut core, source, dir) = setup("release");
        for (id, seed) in [("a", 6), ("b", 7)] {
            source.add(id, 140, audio(3000, seed));
        }
        core.set_playlist("p1", &ids(&["a", "b"]), false);
        core.set_playlist("p2", &ids(&["b"]), false);
        drain(&mut core);
        core.release_playlist("p1");
        let view = core.view();
        assert!(view.open("a").is_none());
        assert!(!final_path(&dir, "a").exists(), "a's file is gone");
        assert!(view.open("b").is_some(), "b is still kept by p2");
        assert!(final_path(&dir, "b").exists());
        core.release_playlist("p2");
        assert!(!final_path(&dir, "b").exists());
        assert_eq!(view.total_bytes(), 0);
    }

    #[test]
    fn releasing_the_active_track_stops_it_and_removes_its_partial_file() {
        let (mut core, source, dir) = setup("release-active");
        source.add("a", 140, audio(CHUNK as usize * 2, 8));
        core.set_playlist("p1", &ids(&["a"]), false);
        assert!(matches!(core.step(), Step::Progress { .. }));
        assert!(part_path(&dir, "a").exists());
        core.release_playlist("p1");
        assert!(!part_path(&dir, "a").exists());
        assert_eq!(core.step(), Step::Idle);
    }

    #[test]
    fn an_expired_address_is_renewed_and_the_download_goes_on() {
        let (mut core, source, _dir) = setup("expired");
        let data = audio(CHUNK as usize * 2, 9);
        source.add("a", 140, data.clone());
        source.0.lock().unwrap().expire_fetch_number = Some(2);
        core.set_playlist("p1", &ids(&["a"]), false);
        let steps = drain(&mut core);
        assert!(!steps.iter().any(|s| matches!(s, Step::Failed { .. })));
        assert_eq!(read_all(&core.view(), "a"), data);
        assert_eq!(source.0.lock().unwrap().resolves, 2);
    }

    #[test]
    fn a_stream_that_changed_size_is_downloaded_again_from_the_start() {
        let (mut core, source, _dir) = setup("changed");
        source.add("a", 140, audio(CHUNK as usize * 2, 10));
        core.set_playlist("p1", &ids(&["a"]), false);
        core.step();
        core.step();
        source.0.lock().unwrap().always_fail = true;
        drain(&mut core);
        assert_eq!(core.view().entry("a").unwrap().state, State::Failed);
        assert!(part_path(&_dir, "a").exists(), "the old partial file is still there");
        let fresh = audio(CHUNK as usize + 123, 11);
        source.add("a", 140, fresh.clone());
        source.0.lock().unwrap().always_fail = false;
        core.set_playlist("p1", &ids(&["a"]), false);
        drain(&mut core);
        assert_eq!(read_all(&core.view(), "a"), fresh);
    }

    #[test]
    fn the_playlist_being_played_goes_first() {
        let (mut core, source, _dir) = setup("front");
        for (id, seed) in [("a", 12), ("b", 13), ("c", 14)] {
            source.add(id, 140, audio(1000, seed));
        }
        core.set_playlist("slow", &ids(&["a"]), false);
        core.set_playlist("now", &ids(&["b", "c"]), true);
        let done: Vec<String> = drain(&mut core)
            .into_iter()
            .filter_map(|s| if let Step::Done { video } = s { Some(video) } else { None })
            .collect();
        assert_eq!(done, ids(&["b", "c", "a"]));
    }

    #[test]
    fn a_restart_finishes_what_was_left_unfinished() {
        let dir = scratch("restart");
        let source = FakeSource::default();
        let data = audio(CHUNK as usize * 3, 15);
        source.add("a", 140, data.clone());
        {
            let mut core = CacheCore::new(dir.clone(), b"master".to_vec(), source.clone()).unwrap();
            core.set_playlist("p1", &ids(&["a"]), false);
            core.step();
            core.step();
            core.step();
        }
        let mut core = CacheCore::new(dir, b"master".to_vec(), source.clone()).unwrap();
        drain(&mut core);
        assert_eq!(read_all(&core.view(), "a"), data);
        assert_eq!(source.0.lock().unwrap().fetched_bytes, data.len() as u64, "nothing was fetched twice");
    }

    #[test]
    fn the_worker_thread_reports_progress_and_obeys_commands() {
        let dir = scratch("thread");
        let source = FakeSource::default();
        let data = audio(CHUNK as usize + 10, 16);
        source.add("a", 140, data.clone());
        let core = CacheCore::new(dir, b"master".to_vec(), source).unwrap();
        let view = core.view();
        let (events, received) = mpsc::channel();
        let handle = spawn(core, Duration::from_millis(1), move |event| {
            let _ = events.send(event);
        });
        handle.send(Command::Enable("p1".into()));
        handle.send(Command::SetPlaylist { playlist: "p1".into(), videos: ids(&["a"]), front: false });
        handle.send(Command::SetPlaylist { playlist: "gone".into(), videos: ids(&["zzz"]), front: false });
        let mut finished = false;
        while let Ok(event) = received.recv_timeout(Duration::from_secs(10)) {
            if event == (Event::Done { video: "a".into() }) {
                finished = true;
                break;
            }
        }
        assert!(finished, "the track finished");
        assert_eq!(read_all(&view, "a"), data);
        assert!(view.entry("zzz").is_none(), "a list for a playlist that is off is ignored");
        assert!(view.is_enabled("p1") && !view.is_enabled("gone"));
        assert!(view.playlists().iter().any(|(id, at)| id == "p1" && *at > 0), "the listing time was recorded");
        handle.send(Command::ReleasePlaylist("p1".into()));
        handle.send(Command::Shutdown);
    }
}
