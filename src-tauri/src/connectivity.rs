//! Connection health (D-020): one place that knows whether the network is up, so the parts that need
//! it can wait for it instead of failing, and the interface can say so.
//!
//! Three states, because "no network" and "YouTube is unreachable" call for different behaviour:
//! - `Online`: requests work.
//! - `ServiceDown`: a reference host answers but the service we use does not.
//! - `Offline`: neither answers.
//!
//! How it learns, in order of trust:
//! 1. **Real traffic.** The HTTP layer reports connection failures and any response at all (even an
//!    error status proves the path works). Two connection failures within a short window raise a doubt.
//! 2. **A probe, only when in doubt or already down.** A request to a reference host and to the service
//!    host, no cookies, any HTTP answer counts as "reachable". While down it repeats with a growing
//!    wait, so a drop costs a few small requests and being online costs none.
//! 3. **Hints** (the system's own network events, the page's online/offline) only ask for a probe.
//!
//! Members wait with [`Hub::wait_online`] or react with [`Hub::subscribe`]; they report with
//! [`report_failure`] and [`report_success`].

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::time::{Duration, Instant};

use serde::Serialize;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum NetState {
    Online,
    /// The network works (a reference host answers) but the service does not.
    ServiceDown,
    Offline,
}

/// Connection failures inside this window count together.
const FAILURE_WINDOW: Duration = Duration::from_secs(30);
/// Failures that raise a doubt. One alone is too often a hiccup.
const FAILURES_TO_DOUBT: usize = 2;

/// The decision logic, with no clock of its own and no I/O.
#[derive(Debug)]
pub struct Tracker {
    state: NetState,
    failures: Vec<Instant>,
}

impl Tracker {
    pub fn new() -> Self {
        Self { state: NetState::Online, failures: Vec::new() }
    }

    pub fn state(&self) -> NetState {
        self.state
    }

    /// A connection failure at `now`. `true` means enough of them piled up to be worth a probe.
    pub fn on_failure(&mut self, now: Instant) -> bool {
        if self.state != NetState::Online {
            return false;
        }
        self.failures.retain(|at| now.saturating_duration_since(*at) <= FAILURE_WINDOW);
        self.failures.push(now);
        self.failures.len() >= FAILURES_TO_DOUBT
    }

    /// A real response arrived: the path works. Returns the new state if it changed.
    pub fn on_success(&mut self) -> Option<NetState> {
        self.failures.clear();
        self.set(NetState::Online)
    }

    /// The outcome of a probe round. The service answering means online, whatever the reference says;
    /// otherwise the reference tells a dead network from a dead service.
    pub fn on_probe(&mut self, reference_ok: bool, service_ok: bool) -> Option<NetState> {
        let next = match (reference_ok, service_ok) {
            (_, true) => NetState::Online,
            (true, false) => NetState::ServiceDown,
            (false, false) => NetState::Offline,
        };
        if next == NetState::Online {
            self.failures.clear();
        }
        self.set(next)
    }

    fn set(&mut self, next: NetState) -> Option<NetState> {
        if next == self.state {
            return None;
        }
        self.state = next;
        Some(next)
    }
}

/// Reaching the two hosts. Real probes make requests; tests answer from memory.
pub trait Probe: Send + Sync + 'static {
    /// An independent host that is up whenever the internet is.
    fn reference(&self) -> bool;
    /// The host the app depends on.
    fn service(&self) -> bool;
}

/// Any HTTP answer counts as reachable: the point is the path, not the status. No cookies, no
/// redirects, short timeout.
pub struct HttpProbe {
    /// Built on first use, always on a probing thread: a blocking client must not be created or
    /// dropped inside the async runtime.
    client: OnceLock<Option<reqwest::blocking::Client>>,
}

const REFERENCE_URL: &str = "https://connectivitycheck.gstatic.com/generate_204";
const SERVICE_URL: &str = "https://music.youtube.com/";

impl HttpProbe {
    pub fn new() -> Self {
        Self { client: OnceLock::new() }
    }

    fn reachable(&self, url: &str) -> bool {
        let client = self.client.get_or_init(|| {
            reqwest::blocking::Client::builder()
                .redirect(reqwest::redirect::Policy::none())
                .timeout(Duration::from_secs(5))
                .user_agent("VibeDeck")
                .build()
                .ok()
        });
        // Without a client there is no way to tell, and a doubt must not become a false alarm.
        client.as_ref().is_none_or(|client| client.head(url).send().is_ok())
    }
}

impl Probe for HttpProbe {
    fn reference(&self) -> bool {
        self.reachable(REFERENCE_URL)
    }
    fn service(&self) -> bool {
        self.reachable(SERVICE_URL)
    }
}

type Listener = Arc<dyn Fn(NetState) + Send + Sync>;

pub struct Hub {
    tracker: Mutex<Tracker>,
    changed: Condvar,
    /// `true` while online with no failure on record: the common case skips the lock entirely.
    calm: AtomicBool,
    listeners: Mutex<Vec<Listener>>,
    probe: Arc<dyn Probe>,
    backoff: Vec<Duration>,
    prober_running: AtomicBool,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

/// The waits between probes while down: quick at first, then every half minute.
pub fn default_backoff() -> Vec<Duration> {
    [2, 4, 8, 16, 30].into_iter().map(Duration::from_secs).collect()
}

impl Hub {
    pub fn new(probe: Arc<dyn Probe>, backoff: Vec<Duration>) -> Arc<Self> {
        Arc::new(Self {
            tracker: Mutex::new(Tracker::new()),
            changed: Condvar::new(),
            calm: AtomicBool::new(true),
            listeners: Mutex::new(Vec::new()),
            probe,
            backoff: if backoff.is_empty() { default_backoff() } else { backoff },
            prober_running: AtomicBool::new(false),
        })
    }

    pub fn state(&self) -> NetState {
        lock(&self.tracker).state()
    }

    /// `listener` is called, on whichever thread noticed, every time the state changes.
    pub fn subscribe(&self, listener: impl Fn(NetState) + Send + Sync + 'static) {
        lock(&self.listeners).push(Arc::new(listener));
    }

    fn announce(&self, state: NetState) {
        self.changed.notify_all();
        let listeners: Vec<Listener> = lock(&self.listeners).clone();
        for listener in listeners {
            listener(state);
        }
    }

    /// A request could not connect (or timed out). Doubt builds up; a probe settles it.
    pub fn report_failure(self: &Arc<Self>) {
        let doubt = {
            let mut tracker = lock(&self.tracker);
            let doubt = tracker.on_failure(Instant::now());
            self.calm.store(false, Ordering::Release);
            doubt
        };
        if doubt {
            self.start_prober(Duration::ZERO);
        }
    }

    /// A response arrived (any status): the path works.
    pub fn report_success(&self) {
        if self.calm.load(Ordering::Acquire) {
            return;
        }
        let changed = {
            let mut tracker = lock(&self.tracker);
            let changed = tracker.on_success();
            self.calm.store(true, Ordering::Release);
            changed
        };
        if let Some(state) = changed {
            self.announce(state);
        }
    }

    /// Probes now and returns the verdict. Blocks for up to the probe timeouts.
    pub fn verify(self: &Arc<Self>) -> NetState {
        let state = self.probe_round();
        if state != NetState::Online {
            self.start_prober(self.backoff[0]);
        }
        state
    }

    /// Waits until the state is `Online` (immediately if it is). `None` waits as long as it takes.
    /// Returns whether it is online when the wait ends.
    pub fn wait_online(&self, timeout: Option<Duration>) -> bool {
        let deadline = timeout.map(|limit| Instant::now() + limit);
        let mut tracker = lock(&self.tracker);
        while tracker.state() != NetState::Online {
            match deadline {
                None => tracker = self.changed.wait(tracker).unwrap_or_else(|p| p.into_inner()),
                Some(deadline) => {
                    let Some(left) = deadline.checked_duration_since(Instant::now()).filter(|d| !d.is_zero()) else {
                        return false;
                    };
                    tracker = self.changed.wait_timeout(tracker, left).unwrap_or_else(|p| p.into_inner()).0;
                }
            }
        }
        true
    }

    fn probe_round(self: &Arc<Self>) -> NetState {
        let (reference, service) = (self.probe.reference(), self.probe.service());
        let (changed, state) = {
            let mut tracker = lock(&self.tracker);
            let changed = tracker.on_probe(reference, service);
            self.calm.store(tracker.state() == NetState::Online, Ordering::Release);
            (changed, tracker.state())
        };
        if let Some(state) = changed {
            self.announce(state);
        }
        state
    }

    /// One prober at a time: it probes after `first`, then keeps going with a growing wait until online.
    fn start_prober(self: &Arc<Self>, first: Duration) {
        if self.prober_running.swap(true, Ordering::AcqRel) {
            return;
        }
        let hub = Arc::clone(self);
        let spawned = std::thread::Builder::new().name("connectivity".into()).spawn(move || {
            let mut wait = first;
            let mut step = 0usize;
            loop {
                if !wait.is_zero() {
                    std::thread::sleep(wait);
                }
                if hub.probe_round() == NetState::Online {
                    break;
                }
                wait = hub.backoff[step.min(hub.backoff.len() - 1)];
                step += 1;
            }
            hub.prober_running.store(false, Ordering::Release);
        });
        if spawned.is_err() {
            self.prober_running.store(false, Ordering::Release);
        }
    }
}

static HUB: OnceLock<Arc<Hub>> = OnceLock::new();

/// The app's one hub, created on first use.
pub fn hub() -> &'static Arc<Hub> {
    HUB.get_or_init(|| {
        Hub::new(Arc::new(HttpProbe::new()), default_backoff())
    })
}

/// For the HTTP layer: a request failed to connect or timed out.
pub fn report_failure() {
    hub().report_failure();
}

/// For the HTTP layer: a response came back, whatever its status.
pub fn report_success() {
    hub().report_success();
}

#[derive(Serialize, Clone)]
struct StatePayload {
    state: NetState,
}

/// Tells the interface about every change, and logs it (state names only, never addresses).
pub fn start(app: &tauri::AppHandle) {
    use tauri::Emitter;
    let emitter = app.clone();
    hub().subscribe(move |state| {
        let _ = emitter.emit("connectivity", StatePayload { state });
        crate::write_native_log(&emitter, &format!("Connectivity changed: {state:?}"));
    });
}

#[tauri::command]
pub fn get_connectivity() -> NetState {
    hub().state()
}

/// A hint from the page (the browser saw the network go or come back): settle it with a probe.
#[tauri::command]
pub async fn check_connectivity() -> Result<NetState, String> {
    tauri::async_runtime::spawn_blocking(|| hub().verify()).await.map_err(|_| "connectivity_check_failed".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicUsize;

    #[derive(Default)]
    struct Fake {
        reference: AtomicBool,
        service: AtomicBool,
        rounds: AtomicUsize,
    }

    impl Fake {
        fn set(&self, reference: bool, service: bool) {
            self.reference.store(reference, Ordering::SeqCst);
            self.service.store(service, Ordering::SeqCst);
        }
    }

    impl Probe for Fake {
        fn reference(&self) -> bool {
            self.rounds.fetch_add(1, Ordering::SeqCst);
            self.reference.load(Ordering::SeqCst)
        }
        fn service(&self) -> bool {
            self.service.load(Ordering::SeqCst)
        }
    }

    fn hub_with(reference: bool, service: bool) -> (Arc<Hub>, Arc<Fake>) {
        let fake = Arc::new(Fake::default());
        fake.set(reference, service);
        let hub = Hub::new(fake.clone(), vec![Duration::from_millis(5)]);
        (hub, fake)
    }

    fn eventually(mut condition: impl FnMut() -> bool) -> bool {
        for _ in 0..400 {
            if condition() {
                return true;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        false
    }

    #[test]
    fn one_failure_is_a_hiccup_two_are_a_doubt() {
        let mut tracker = Tracker::new();
        let start = Instant::now();
        assert!(!tracker.on_failure(start));
        assert!(tracker.on_failure(start + Duration::from_secs(5)));
        // Failures far apart do not add up.
        let mut spaced = Tracker::new();
        assert!(!spaced.on_failure(start));
        assert!(!spaced.on_failure(start + Duration::from_secs(120)));
    }

    #[test]
    fn a_response_clears_the_doubt_and_brings_the_state_back() {
        let mut tracker = Tracker::new();
        let start = Instant::now();
        tracker.on_failure(start);
        assert_eq!(tracker.on_success(), None, "still online");
        assert!(!tracker.on_failure(start + Duration::from_secs(1)), "the earlier failure was forgotten");
        tracker.on_probe(false, false);
        assert_eq!(tracker.state(), NetState::Offline);
        assert_eq!(tracker.on_success(), Some(NetState::Online));
    }

    #[test]
    fn the_probe_tells_a_dead_network_from_a_dead_service() {
        let mut tracker = Tracker::new();
        assert_eq!(tracker.on_probe(true, false), Some(NetState::ServiceDown));
        assert_eq!(tracker.on_probe(false, false), Some(NetState::Offline));
        assert_eq!(tracker.on_probe(false, false), None, "no change, no news");
        assert_eq!(tracker.on_probe(true, true), Some(NetState::Online));
        // The service answering is enough, whatever the reference says.
        assert_eq!(tracker.on_probe(false, true), None);
    }

    #[test]
    fn two_failures_lead_to_offline_and_waiters_resume_on_return() {
        let (hub, fake) = hub_with(false, false);
        let seen = Arc::new(Mutex::new(Vec::new()));
        let sink = seen.clone();
        hub.subscribe(move |state| lock(&sink).push(state));

        hub.report_failure();
        assert_eq!(hub.state(), NetState::Online, "one failure changes nothing");
        hub.report_failure();
        assert!(eventually(|| hub.state() == NetState::Offline));
        assert!(!hub.wait_online(Some(Duration::from_millis(20))), "still down: the wait times out");

        let waiter = {
            let hub = hub.clone();
            std::thread::spawn(move || hub.wait_online(Some(Duration::from_secs(5))))
        };
        std::thread::sleep(Duration::from_millis(20));
        fake.set(true, true);
        assert!(waiter.join().unwrap(), "the waiter was released when the network came back");
        assert_eq!(hub.state(), NetState::Online);
        assert_eq!(*lock(&seen), vec![NetState::Offline, NetState::Online]);
    }

    #[test]
    fn a_service_that_fails_while_the_network_works_is_not_called_offline() {
        let (hub, _fake) = hub_with(true, false);
        hub.report_failure();
        hub.report_failure();
        assert!(eventually(|| hub.state() == NetState::ServiceDown));
    }

    #[test]
    fn verify_settles_a_doubt_and_a_false_alarm_stays_online() {
        let (hub, fake) = hub_with(true, true);
        assert_eq!(hub.verify(), NetState::Online);
        fake.set(false, false);
        assert_eq!(hub.verify(), NetState::Offline);
        fake.set(true, true);
        assert!(eventually(|| hub.state() == NetState::Online), "the background prober noticed the return");
    }

    #[test]
    fn a_real_response_while_down_is_proof_enough() {
        let (hub, _fake) = hub_with(false, false);
        assert_eq!(hub.verify(), NetState::Offline);
        hub.report_success();
        assert_eq!(hub.state(), NetState::Online);
        assert!(hub.wait_online(Some(Duration::from_millis(1))));
    }

    #[test]
    fn being_online_costs_no_probe() {
        let (hub, fake) = hub_with(true, true);
        for _ in 0..100 {
            hub.report_success();
        }
        assert_eq!(fake.rounds.load(Ordering::SeqCst), 0);
    }
}
