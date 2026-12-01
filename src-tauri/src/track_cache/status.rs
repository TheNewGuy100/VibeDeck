//! What to tell the user about the downloads as a whole (D-022): one state, from what the worker holds
//! and how many tracks are saved. The Android notification shows it; nothing here touches the worker.

use serde::Serialize;

use super::worker::{Counts, Gate, Hold};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Phase {
    /// Nothing is kept for download.
    Idle,
    Downloading,
    /// The connection (or the service) is down: the worker waits for it.
    WaitingNetwork,
    /// The disk has no room for the next track.
    WaitingSpace,
    /// The player is loading or seeking; downloads wait a few seconds.
    WaitingPlayer,
    /// The server asked for calm; the worker waits before it tries again.
    WaitingServer,
    /// "Only on Wi-Fi" is on and the network is metered.
    WaitingWifi,
    PausedByUser,
    /// The system stopped the download service (Android's time limit); the user can continue.
    PausedBySystem,
    /// The account has no subscription: nothing is downloaded.
    PausedByPlan,
    /// Everything that is kept is saved (some tracks may have failed).
    Done,
}

impl Phase {
    pub fn as_str(self) -> &'static str {
        match self {
            Phase::Idle => "idle",
            Phase::Downloading => "downloading",
            Phase::WaitingNetwork => "waiting-network",
            Phase::WaitingSpace => "waiting-space",
            Phase::WaitingPlayer => "waiting-player",
            Phase::WaitingServer => "waiting-server",
            Phase::WaitingWifi => "waiting-wifi",
            Phase::PausedByUser => "paused-user",
            Phase::PausedBySystem => "paused-system",
            Phase::PausedByPlan => "paused-plan",
            Phase::Done => "done",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Status {
    pub phase: Phase,
    pub saved: u32,
    /// Everything that is kept: saved, on its way and failed.
    pub total: u32,
    pub failed: u32,
}

/// The state of the downloads. The reason that holds the worker wins in a fixed order: the
/// system's stop, the user's pause, the Wi-Fi preference, then the network and the disk.
pub fn status(counts: Counts, gate: Gate) -> Status {
    let total = counts.saved + counts.pending + counts.failed;
    let phase = if total == 0 {
        Phase::Idle
    } else if counts.pending == 0 {
        Phase::Done
    } else if gate.held(Hold::Plan) {
        Phase::PausedByPlan
    } else if gate.held(Hold::System) {
        Phase::PausedBySystem
    } else if gate.held(Hold::User) {
        Phase::PausedByUser
    } else if gate.held(Hold::Metered) {
        Phase::WaitingWifi
    } else if gate.network_down {
        Phase::WaitingNetwork
    } else if gate.throttled {
        Phase::WaitingServer
    } else if gate.no_space {
        Phase::WaitingSpace
    } else if gate.player_busy {
        Phase::WaitingPlayer
    } else {
        Phase::Downloading
    };
    Status { phase, saved: counts.saved, total, failed: counts.failed }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_account_without_subscription_wins_over_every_other_hold() {
        let held = gate(true, true, &[Hold::Plan, Hold::System, Hold::User]);
        assert_eq!(status(counts(1, 2, 0), held).phase, Phase::PausedByPlan);
    }

    fn gate(network_down: bool, no_space: bool, holds: &[Hold]) -> Gate {
        // Built through the worker's own type so the bit layout stays private to it.
        let mut core_gate = Gate::default();
        core_gate.network_down = network_down;
        core_gate.no_space = no_space;
        for hold in holds {
            core_gate = core_gate.with(*hold);
        }
        core_gate
    }

    fn counts(saved: u32, pending: u32, failed: u32) -> Counts {
        Counts { saved, pending, failed }
    }

    #[test]
    fn nothing_kept_is_idle_and_nothing_left_is_done() {
        assert_eq!(status(counts(0, 0, 0), Gate::default()).phase, Phase::Idle);
        let done = status(counts(625, 0, 2), gate(true, false, &[Hold::User]));
        assert_eq!((done.phase, done.saved, done.total, done.failed), (Phase::Done, 625, 627, 2), "holds mean nothing when nothing is left");
    }

    #[test]
    fn work_left_and_nothing_holding_is_downloading() {
        let s = status(counts(10, 5, 0), Gate::default());
        assert_eq!((s.phase, s.saved, s.total), (Phase::Downloading, 10, 15));
    }

    #[test]
    fn the_reason_that_holds_wins_in_a_fixed_order() {
        let c = counts(1, 1, 0);
        assert_eq!(status(c, gate(true, true, &[Hold::System, Hold::User, Hold::Metered])).phase, Phase::PausedBySystem);
        assert_eq!(status(c, gate(true, true, &[Hold::User, Hold::Metered])).phase, Phase::PausedByUser);
        assert_eq!(status(c, gate(true, true, &[Hold::Metered])).phase, Phase::WaitingWifi);
        assert_eq!(status(c, gate(true, true, &[])).phase, Phase::WaitingNetwork);
        assert_eq!(status(c, gate(false, true, &[])).phase, Phase::WaitingSpace);
        let mut busy = Gate::default();
        busy.player_busy = true;
        assert_eq!(status(c, busy).phase, Phase::WaitingPlayer);
        let mut throttled = Gate::default();
        throttled.throttled = true;
        throttled.player_busy = true;
        assert_eq!(status(c, throttled).phase, Phase::WaitingServer, "the server's request wins over the player's wait");
    }

    #[test]
    fn phases_have_stable_names_for_the_platform_side() {
        assert_eq!(Phase::PausedBySystem.as_str(), "paused-system");
        assert_eq!(Phase::WaitingWifi.as_str(), "waiting-wifi");
        assert_eq!(Phase::WaitingPlayer.as_str(), "waiting-player");
        assert_eq!(Phase::WaitingServer.as_str(), "waiting-server");
        assert_eq!(Phase::Done.as_str(), "done");
    }
}
