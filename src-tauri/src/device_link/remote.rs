//! The controller side that lives in the app (the phone): one session with a host, run until it ends.
//!
//! `run_session` owns a connected `Client` on one thread: it sends the commands that are queued, the heartbeat,
//! and hands whatever the host says to `emit`. It returns why it ended, so whoever called it can reconnect.

use super::client::Client;
use super::protocol::{Command, Outgoing, PlayerState, Refusal};
use super::session::LinkError;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, TryRecvError};
use std::time::{Duration, Instant};

/// A third of what the host waits in silence before it drops a connection (docs/device-link.md).
pub const HEARTBEAT: Duration = Duration::from_secs(3);
/// How long a read waits before the loop looks at the queue of commands again.
const LOOK: Duration = Duration::from_millis(100);

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    State(PlayerState),
    /// The host's answer to a request, by the id it was sent under.
    Response { id: u64, accepted: bool, refusal: Option<Refusal> },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// Whoever asked for it ended it.
    Stopped,
    /// The connection ended or failed; trying again is the caller's call.
    Lost(LinkError),
}

pub fn run_session(
    client: &mut Client,
    commands: &Receiver<(u64, Command)>,
    stop: &AtomicBool,
    heartbeat: Duration,
    emit: &mut dyn FnMut(Event),
) -> Exit {
    let mut next_beat = Instant::now() + heartbeat;
    loop {
        if stop.load(Ordering::Acquire) {
            return Exit::Stopped;
        }
        loop {
            match commands.try_recv() {
                Ok((id, command)) => {
                    if let Err(error) = client.send_request(id, &command) {
                        return Exit::Lost(error);
                    }
                }
                Err(TryRecvError::Empty) => break,
                // Nobody can send any more: the session has no one to serve.
                Err(TryRecvError::Disconnected) => return Exit::Stopped,
            }
        }
        if Instant::now() >= next_beat {
            if let Err(error) = client.send_ping() {
                return Exit::Lost(error);
            }
            next_beat = Instant::now() + heartbeat;
        }
        match client.poll(LOOK) {
            Ok(Some(Outgoing::State { state })) => emit(Event::State(state)),
            Ok(Some(Outgoing::Response { id, accepted, refusal })) => emit(Event::Response { id, accepted, refusal }),
            Ok(Some(Outgoing::Pong { .. })) | Ok(None) => {}
            Err(error) => return Exit::Lost(error),
        }
    }
}
