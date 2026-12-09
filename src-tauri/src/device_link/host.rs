//! The host side of a connection: handshake, who is let in, and the loop that answers.
//!
//! `Host::serve` takes one accepted TCP stream and runs it to its end (the caller gives it a thread). The player
//! is behind `Backend`, so what is tested here is the link, not the audio engine. A connection that does anything
//! unexpected is closed without a word: the peer learns nothing from the way it fails.

use super::pairing::PairingWindow;
use super::protocol::{allows, decode, encode, Incoming, Outgoing, PlayerState, Refusal, Role, Command};
use super::session::{Channel, Handshake, Identity, LinkError, PublicKey, Secret, MAX_FRAME_BYTES};
use super::trust::{Admission, TrustStore};
use super::wire::{read_frame, write_frame, WireError, MODE_PAIR, MODE_RECONNECT};
use std::io::Read;
use std::net::TcpStream;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{Duration, Instant};

/// Connections at once. A home has a few controllers, not a crowd.
pub const MAX_CONNECTIONS: usize = 4;

/// What the host needs from the player.
pub trait Backend: Send + Sync {
    /// Carries a command out, or says why not (`StaleTrack`, `NothingPlaying`...).
    fn execute(&self, command: &Command) -> Result<(), Refusal>;
    /// What the controllers are shown. `revision` changes when something other than the position does.
    fn state(&self) -> Option<PlayerState>;
}

/// The host's owner: the one who says yes to a pairing, looking at the screen.
pub trait Approver: Send + Sync {
    fn approve(&self, key: &PublicKey, name: &str) -> bool;
}

#[derive(Debug, Clone, Copy)]
pub struct Timing {
    /// To finish the handshake, once connected.
    pub handshake: Duration,
    /// How often the loop looks at the state and at the trust list when nobody speaks.
    pub tick: Duration,
    /// Silence that ends a connection: three heartbeats of the controller (docs/device-link.md).
    pub silence: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Timing { handshake: Duration::from_secs(5), tick: Duration::from_millis(250), silence: Duration::from_secs(9) }
    }
}

/// How a connection ended. For logs and tests; the peer is told none of it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Ended {
    Paired(PublicKey),
    PairingRefused,
    NotAdmitted,
    Busy,
    Failed(LinkError),
    /// The peer left, fell silent, or did something it should not have.
    Dropped,
    Revoked,
}

pub struct Host {
    identity: Identity,
    trust: Mutex<TrustStore>,
    window: Mutex<Option<PairingWindow>>,
    backend: Arc<dyn Backend>,
    approver: Arc<dyn Approver>,
    timing: Timing,
    connections: AtomicUsize,
    closed: AtomicBool,
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

struct Slot<'a>(&'a AtomicUsize);

impl Drop for Slot<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::AcqRel);
    }
}

impl Host {
    pub fn new(identity: Identity, trust: TrustStore, backend: Arc<dyn Backend>, approver: Arc<dyn Approver>, timing: Timing) -> Self {
        Host { identity, trust: Mutex::new(trust), window: Mutex::new(None), backend, approver, timing, connections: AtomicUsize::new(0), closed: AtomicBool::new(false) }
    }

    /// The owner asked to add a device: a new window, and the secret for the QR code. A window still open is replaced.
    pub fn open_pairing(&self) -> Result<Secret, LinkError> {
        let window = PairingWindow::open(Instant::now())?;
        let secret = *window.secret();
        *locked(&self.window) = Some(window);
        Ok(secret)
    }

    /// The host stops: connections end at their next look and no new one is served.
    pub fn close_all(&self) {
        self.closed.store(true, Ordering::Release);
        self.close_pairing();
    }

    pub fn close_pairing(&self) {
        *locked(&self.window) = None;
    }

    pub fn revoke(&self, key: &PublicKey) -> bool {
        locked(&self.trust).revoke(key)
    }

    /// For the caller to keep: the list as it stands.
    pub fn trust_json(&self) -> String {
        locked(&self.trust).to_json()
    }

    pub fn public_key(&self) -> PublicKey {
        self.identity.public
    }

    pub fn serve(&self, mut stream: TcpStream) -> Ended {
        if self.closed.load(Ordering::Acquire) {
            return Ended::Dropped;
        }
        if self.connections.fetch_add(1, Ordering::AcqRel) >= MAX_CONNECTIONS {
            self.connections.fetch_sub(1, Ordering::AcqRel);
            return Ended::Busy;
        }
        let _slot = Slot(&self.connections);
        let _ = stream.set_nodelay(true);
        if stream.set_read_timeout(Some(self.timing.handshake)).and_then(|_| stream.set_write_timeout(Some(self.timing.handshake))).is_err() {
            return Ended::Failed(LinkError::Io);
        }
        let mut mode = [0u8; 1];
        if stream.read_exact(&mut mode).is_err() {
            return Ended::Dropped;
        }
        match mode[0] {
            MODE_PAIR => self.serve_pairing(stream),
            MODE_RECONNECT => self.serve_reconnect(stream),
            _ => Ended::Dropped,
        }
    }

    fn handshake(&self, stream: &mut TcpStream, mut handshake: Handshake) -> Result<(Channel, PublicKey), LinkError> {
        let first = read_frame(stream, 512).map_err(|_| LinkError::Handshake)?;
        handshake.read(&first)?;
        write_frame(stream, &handshake.write()?).map_err(|_| LinkError::Io)?;
        let last = read_frame(stream, 512).map_err(|_| LinkError::Handshake)?;
        handshake.read(&last)?;
        handshake.finish()
    }

    fn serve_pairing(&self, mut stream: TcpStream) -> Ended {
        let secret = match locked(&self.window).as_mut().map(|w| w.begin_attempt(Instant::now())) {
            Some(Ok(secret)) => secret,
            _ => return Ended::PairingRefused,
        };
        let handshake = match Handshake::pairing(&self.identity, &secret, false) {
            Ok(h) => h,
            Err(e) => return Ended::Failed(e),
        };
        let (mut channel, key) = match self.handshake(&mut stream, handshake) {
            Ok(done) => done,
            Err(e) => return Ended::Failed(e),
        };
        // The secret was right; whether this device gets in is the owner's call, and the window is spent either way.
        // The first thing a device says is its name, which is only shown: "<its name> VibeDeck".
        let hello = match read_frame(&mut stream, MAX_FRAME_BYTES).ok().and_then(|f| channel.open(&f).ok()).map(|m| decode(&m)) {
            Some(Ok(Incoming::Hello { name })) => name,
            _ => return Ended::PairingRefused,
        };
        let name = TrustStore::device_label(&hello);
        let approved = self.approver.approve(&key, &name);
        if let Some(window) = locked(&self.window).as_mut() {
            window.succeeded();
        }
        self.close_pairing();
        if !approved || locked(&self.trust).pair(&key, &name, Role::Controller).is_err() {
            return Ended::PairingRefused;
        }
        if send(&mut channel, &mut stream, &Outgoing::accepted(0)).is_err() {
            return Ended::Dropped;
        }
        Ended::Paired(key)
    }

    fn serve_reconnect(&self, mut stream: TcpStream) -> Ended {
        let handshake = match Handshake::reconnect(&self.identity, false) {
            Ok(h) => h,
            Err(e) => return Ended::Failed(e),
        };
        let (channel, key) = match self.handshake(&mut stream, handshake) {
            Ok(done) => done,
            Err(e) => return Ended::Failed(e),
        };
        let role = match locked(&self.trust).admit(&key) {
            Admission::Allowed(role) => role,
            Admission::Refused => return Ended::NotAdmitted,
        };
        self.talk(stream, channel, key, role)
    }

    fn talk(&self, mut stream: TcpStream, mut channel: Channel, key: PublicKey, role: Role) -> Ended {
        if stream.set_read_timeout(Some(self.timing.tick)).is_err() {
            return Ended::Failed(LinkError::Io);
        }
        let mut last_heard = Instant::now();
        let mut shown_revision = None;
        loop {
            match read_frame(&mut stream, MAX_FRAME_BYTES) {
                Ok(frame) => {
                    last_heard = Instant::now();
                    let Ok(message) = channel.open(&frame) else { return Ended::Dropped };
                    let answer = match decode(&message) {
                        Ok(Incoming::Ping { seq }) => Outgoing::Pong { seq },
                        Ok(Incoming::Request { id, command }) => match command {
                            Err(refusal) => Outgoing::refused(id, refusal),
                            Ok(command) if !allows(role, &command) => Outgoing::refused(id, Refusal::NotAllowed),
                            Ok(command) => match self.backend.execute(&command) {
                                Ok(()) => Outgoing::accepted(id),
                                Err(refusal) => Outgoing::refused(id, refusal),
                            },
                        },
                        // A hello belongs to a pairing only.
                        Ok(Incoming::Hello { .. }) | Err(_) => return Ended::Dropped,
                    };
                    if send(&mut channel, &mut stream, &answer).is_err() {
                        return Ended::Dropped;
                    }
                }
                Err(WireError::Timeout) => {
                    if last_heard.elapsed() >= self.timing.silence {
                        return Ended::Dropped;
                    }
                }
                Err(_) => return Ended::Dropped,
            }
            if self.closed.load(Ordering::Acquire) {
                return Ended::Dropped;
            }
            // Revoked while connected: out, at the next look.
            if locked(&self.trust).admit(&key) != Admission::Allowed(role) {
                return Ended::Revoked;
            }
            if let Some(mut state) = self.backend.state() {
                state.room_devices = u32::try_from(locked(&self.trust).active().count()).unwrap_or(u32::MAX);
                if shown_revision != Some((state.revision, state.room_devices)) {
                    shown_revision = Some((state.revision, state.room_devices));
                    if send(&mut channel, &mut stream, &Outgoing::State { state: state.trimmed() }).is_err() {
                        return Ended::Dropped;
                    }
                }
            }
        }
    }
}

fn send(channel: &mut Channel, stream: &mut TcpStream, message: &Outgoing) -> Result<(), LinkError> {
    let bytes = encode(message).map_err(|_| LinkError::Frame)?;
    let frame = channel.seal(&bytes)?;
    write_frame(stream, &frame).map_err(|_| LinkError::Io)
}

#[cfg(test)]
mod tests {
    use super::super::client::Client;
    use super::super::protocol::TrackInfo;
    use super::*;
    use std::net::{SocketAddr, TcpListener};
    use std::thread::{self, JoinHandle};

    const WAIT: Duration = Duration::from_secs(3);

    struct Fake {
        commands: Mutex<Vec<Command>>,
        result: Mutex<Result<(), Refusal>>,
        revision: Mutex<u64>,
    }

    impl Backend for Fake {
        fn execute(&self, command: &Command) -> Result<(), Refusal> {
            locked(&self.commands).push(command.clone());
            *locked(&self.result)
        }

        fn state(&self) -> Option<PlayerState> {
            Some(PlayerState {
                revision: *locked(&self.revision),
                track: Some(TrackInfo { id: "t1".into(), title: "Song".into(), artist: "Band".into(), duration_seconds: 100.0 }),
                is_playing: true,
                position_seconds: 1.0,
                volume_level: 50,
                muted: false,
                queue_index: 0,
                queue_len: 1,
                ..Default::default()
            })
        }
    }

    struct Answer(bool);

    impl Approver for Answer {
        fn approve(&self, _key: &PublicKey, _name: &str) -> bool {
            self.0
        }
    }

    struct Rig {
        host: Arc<Host>,
        backend: Arc<Fake>,
        addr: SocketAddr,
        ended: Arc<Mutex<Vec<Ended>>>,
        _accept: JoinHandle<()>,
    }

    fn rig(approve: bool, timing: Timing) -> Rig {
        let backend = Arc::new(Fake { commands: Mutex::new(vec![]), result: Mutex::new(Ok(())), revision: Mutex::new(1) });
        let host = Arc::new(Host::new(Identity::generate().unwrap(), TrustStore::new(), backend.clone(), Arc::new(Answer(approve)), timing));
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let ended = Arc::new(Mutex::new(vec![]));
        let (h, e) = (host.clone(), ended.clone());
        let accept = thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let (h, e) = (h.clone(), e.clone());
                thread::spawn(move || {
                    let outcome = h.serve(stream);
                    locked(&e).push(outcome);
                });
            }
        });
        Rig { host, backend, addr, ended, _accept: accept }
    }

    fn quick() -> Timing {
        Timing { handshake: Duration::from_secs(2), tick: Duration::from_millis(30), silence: Duration::from_millis(400) }
    }

    fn pair(rig: &Rig, identity: &Identity) -> Client {
        let secret = rig.host.open_pairing().unwrap();
        Client::pair(rig.addr, identity, &secret, "Test phone", WAIT).unwrap().0
    }

    fn wait_for(rig: &Rig, wanted: impl Fn(&Ended) -> bool) -> bool {
        for _ in 0..100 {
            if locked(&rig.ended).iter().any(&wanted) {
                return true;
            }
            thread::sleep(Duration::from_millis(30));
        }
        false
    }

    #[test]
    fn a_device_pairs_then_reconnects_and_commands_reach_the_player() {
        let rig = rig(true, quick());
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        assert!(wait_for(&rig, |e| *e == Ended::Paired(me.public)));
        assert!(rig.host.trust_json().contains("Test phone VibeDeck"));

        let (mut client, host_key) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        assert_eq!(host_key, rig.host.public_key());
        client.ping().unwrap();
        assert_eq!(client.request(&Command::Play).unwrap(), Outgoing::accepted(1));
        assert_eq!(client.request(&Command::SetVolume { level: 30, muted: false }).unwrap(), Outgoing::accepted(2));
        assert_eq!(*locked(&rig.backend.commands), vec![Command::Play, Command::SetVolume { level: 30, muted: false }]);
    }

    #[test]
    fn the_player_can_refuse_and_the_controller_is_told_why() {
        let rig = rig(true, quick());
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        *locked(&rig.backend.result) = Err(Refusal::StaleTrack);
        let (mut client, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        assert_eq!(client.request(&Command::Next { track_id: "old".into() }).unwrap(), Outgoing::refused(1, Refusal::StaleTrack));
    }

    #[test]
    fn a_controller_sees_the_state_when_it_changes() {
        let rig = rig(true, quick());
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        let (mut client, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        let revision_of = |m: Outgoing| match m {
            Outgoing::State { state } => state.revision,
            other => panic!("{other:?}"),
        };
        match client.next_message().unwrap() {
            Outgoing::State { state } => {
                assert_eq!((state.revision, state.room_devices), (1, 1), "one device is paired");
            }
            other => panic!("{other:?}"),
        }
        *locked(&rig.backend.revision) = 2;
        assert_eq!(revision_of(client.next_message().unwrap()), 2);
    }

    #[test]
    fn an_unknown_key_gets_nothing() {
        let rig = rig(true, quick());
        let stranger = Identity::generate().unwrap();
        // The handshake is the same for everyone; what follows is a closed connection.
        let (mut client, _) = Client::reconnect(rig.addr, &stranger, WAIT).unwrap();
        assert!(client.request(&Command::Play).is_err());
        assert!(locked(&rig.backend.commands).is_empty());
        assert!(wait_for(&rig, |e| *e == Ended::NotAdmitted));
    }

    #[test]
    fn pairing_needs_an_open_window_and_the_right_secret() {
        let rig = rig(true, quick());
        let me = Identity::generate().unwrap();
        assert!(Client::pair(rig.addr, &me, &[1u8; 32], "Test phone", WAIT).is_err(), "no window open");
        let _secret = rig.host.open_pairing().unwrap();
        assert!(Client::pair(rig.addr, &me, &[1u8; 32], "Test phone", WAIT).is_err(), "wrong secret");
        assert_eq!(rig.host.trust_json().matches("\"key\"").count(), 0);
    }

    #[test]
    fn a_secret_pairs_once() {
        let rig = rig(true, quick());
        let secret = rig.host.open_pairing().unwrap();
        assert!(Client::pair(rig.addr, &Identity::generate().unwrap(), &secret, "Test phone", WAIT).is_ok());
        assert!(Client::pair(rig.addr, &Identity::generate().unwrap(), &secret, "Test phone", WAIT).is_err());
    }

    #[test]
    fn the_wrong_secret_three_times_closes_the_window() {
        let rig = rig(true, quick());
        let secret = rig.host.open_pairing().unwrap();
        for _ in 0..3 {
            assert!(Client::pair(rig.addr, &Identity::generate().unwrap(), &[9u8; 32], "Test phone", WAIT).is_err());
        }
        assert!(Client::pair(rig.addr, &Identity::generate().unwrap(), &secret, "Test phone", WAIT).is_err(), "the right secret is too late");
    }

    #[test]
    fn the_owner_can_say_no() {
        let rig = rig(false, quick());
        let me = Identity::generate().unwrap();
        let secret = rig.host.open_pairing().unwrap();
        assert!(Client::pair(rig.addr, &me, &secret, "Test phone", WAIT).is_err());
        assert!(wait_for(&rig, |e| *e == Ended::PairingRefused));
        let (mut client, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        assert!(client.request(&Command::Play).is_err());
    }

    #[test]
    fn a_revoked_device_is_dropped_while_connected_and_stays_out() {
        let rig = rig(true, quick());
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        let (mut client, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        client.ping().unwrap();
        assert!(rig.host.revoke(&me.public));
        assert!(wait_for(&rig, |e| *e == Ended::Revoked));
        assert!(client.request(&Command::Play).is_err());
        let (mut again, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        assert!(again.request(&Command::Play).is_err());
        assert!(locked(&rig.backend.commands).is_empty());
    }

    #[test]
    fn silence_ends_a_connection_and_a_heartbeat_keeps_it() {
        let rig = rig(true, quick());
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        let (mut kept, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        for _ in 0..6 {
            thread::sleep(Duration::from_millis(150));
            kept.ping().unwrap();
        }
        let (mut silent, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        for _ in 0..6 {
            thread::sleep(Duration::from_millis(150));
            kept.ping().unwrap();
        }
        assert!(silent.ping().is_err());
        assert!(kept.ping().is_ok());
    }

    #[test]
    fn what_a_controller_should_not_send_drops_it_and_never_reaches_the_player() {
        let rig = rig(true, quick());
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        for junk in [&b"not json"[..], &b"{\"type\":\"fly\"}"[..], &vec![b' '; super::super::protocol::MAX_MESSAGE_BYTES][..]] {
            let (mut client, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
            let _ = client.send_raw(junk);
            assert!(client.ping().is_err());
        }
        // An unknown command is refused with a code, and the connection stays.
        let (mut client, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        client.send_raw(br#"{"type":"request","id":7,"command":{"name":"format_disk"}}"#).unwrap();
        loop {
            if let Outgoing::Response { id: 7, accepted: false, refusal } = client.next_message().unwrap() {
                assert_eq!(refusal, Some(Refusal::UnknownCommand));
                break;
            }
        }
        assert!(locked(&rig.backend.commands).is_empty());
    }

    #[test]
    fn a_guest_may_look_and_not_command() {
        let rig = rig(true, quick());
        let guest = Identity::generate().unwrap();
        locked(&rig.host.trust).add(&guest.public, "Guest", Role::Guest).unwrap();
        let (mut client, _) = Client::reconnect(rig.addr, &guest, WAIT).unwrap();
        assert_eq!(client.request(&Command::Pause).unwrap(), Outgoing::refused(1, Refusal::NotAllowed));
        assert!(locked(&rig.backend.commands).is_empty());
    }

    #[test]
    fn garbage_instead_of_a_handshake_costs_the_host_nothing() {
        use std::io::Write;
        let rig = rig(true, quick());
        for bytes in [&[9u8][..], &[MODE_RECONNECT][..], &[MODE_RECONNECT, 0xff, 0xff, 0xff, 0xff][..], &[MODE_PAIR, 0, 0, 0, 2, 1, 2][..]] {
            let mut stream = TcpStream::connect(rig.addr).unwrap();
            stream.write_all(bytes).unwrap();
        }
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        assert!(Client::reconnect(rig.addr, &me, WAIT).is_ok());
    }

    #[test]
    fn closing_the_host_ends_its_connections_and_refuses_new_ones() {
        let rig = rig(true, Timing { silence: Duration::from_secs(30), ..quick() });
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        let (mut client, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        client.ping().unwrap();
        rig.host.close_all();
        thread::sleep(Duration::from_millis(150));
        assert!(client.ping().is_err());
        let again = Client::reconnect(rig.addr, &me, WAIT);
        assert!(again.is_err() || again.unwrap().0.ping().is_err());
        assert!(rig.host.open_pairing().is_ok(), "a window can be opened, but nobody is served");
    }

    #[test]
    fn a_remote_session_follows_the_state_carries_commands_and_ends_when_asked() {
        use super::super::remote::{run_session, Event, Exit};
        use std::sync::atomic::AtomicBool;
        use std::sync::mpsc;
        let rig = rig(true, quick());
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        let (mut client, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        let (sender, receiver) = mpsc::channel();
        let stop = Arc::new(AtomicBool::new(false));
        let events = Arc::new(Mutex::new(Vec::new()));
        let (stop_in, events_in) = (stop.clone(), events.clone());
        let session = thread::spawn(move || run_session(&mut client, &receiver, &stop_in, Duration::from_millis(100), &mut |e| locked(&events_in).push(e)));
        sender.send((41, Command::Pause)).unwrap();
        sender.send((42, Command::Next { track_id: "t1".into() })).unwrap();
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(30));
            if locked(&events).iter().any(|e| matches!(e, Event::State(_))) {
                break;
            }
        }
        *locked(&rig.backend.revision) = 2;
        for _ in 0..100 {
            thread::sleep(Duration::from_millis(30));
            if locked(&events).len() >= 4 {
                break;
            }
        }
        // The heartbeat went on for longer than the host would wait in silence.
        thread::sleep(Duration::from_millis(600));
        assert!(!session.is_finished());
        stop.store(true, Ordering::Release);
        assert_eq!(session.join().unwrap(), Exit::Stopped);
        let seen = locked(&events).clone();
        assert!(seen.contains(&Event::Response { id: 41, accepted: true, refusal: None }));
        assert!(seen.contains(&Event::Response { id: 42, accepted: true, refusal: None }));
        let revisions: Vec<u64> = seen.iter().filter_map(|e| if let Event::State(s) = e { Some(s.revision) } else { None }).collect();
        assert_eq!(revisions, vec![1, 2]);
        assert_eq!(*locked(&rig.backend.commands), vec![Command::Pause, Command::Next { track_id: "t1".into() }]);
    }

    #[test]
    fn a_remote_session_says_when_the_host_is_gone() {
        use super::super::remote::{run_session, Exit};
        use std::sync::atomic::AtomicBool;
        use std::sync::mpsc;
        let rig = rig(true, quick());
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        let (mut client, _) = Client::reconnect(rig.addr, &me, WAIT).unwrap();
        let (_keep, receiver) = mpsc::channel();
        let stop = AtomicBool::new(false);
        rig.host.close_all();
        let exit = run_session(&mut client, &receiver, &stop, Duration::from_millis(100), &mut |_| {});
        assert!(matches!(exit, Exit::Lost(_)), "{exit:?}");
    }

    #[test]
    fn only_a_few_connections_at_once() {
        let rig = rig(true, Timing { silence: Duration::from_secs(30), ..quick() });
        let me = Identity::generate().unwrap();
        drop(pair(&rig, &me));
        let mut held: Vec<Client> = (0..MAX_CONNECTIONS).map(|_| Client::reconnect(rig.addr, &me, WAIT).unwrap().0).collect();
        for client in &mut held {
            client.ping().unwrap();
        }
        let mut extra = Client::reconnect(rig.addr, &me, WAIT);
        if let Ok((client, _)) = extra.as_mut() {
            assert!(client.ping().is_err());
        }
        assert!(wait_for(&rig, |e| *e == Ended::Busy));
    }
}
