//! The player of the app behind the link: what a controller asks goes through the same doors as the buttons of
//! the notification and of a headset (`queue_controller::media_command`, `AudioEngine::set_volume`), so a command
//! from another device cannot do what those cannot.

use super::host::Backend;
use super::protocol::{Command, PlayerState, QueueItem, Refusal, TrackInfo};
use crate::audio::{AudioEngine, PlayerSnapshot, VolumeRequest};

pub struct AppBackend {
    app: tauri::AppHandle,
}

impl AppBackend {
    pub fn new(app: tauri::AppHandle) -> Self {
        AppBackend { app }
    }
}

/// What a controller is shown, from the snapshot of the player. Pure, so it can be tested.
pub fn state_of(snapshot: &PlayerSnapshot) -> PlayerState {
    let window = PlayerState::queue_window(snapshot.queue.len(), snapshot.queue_index);
    PlayerState {
        revision: snapshot.revision,
        track: snapshot.track.as_ref().map(|track| TrackInfo {
            id: track.id.clone(),
            title: track.title.clone(),
            artist: track.artist.clone(),
            duration_seconds: track.duration_seconds.filter(|d| *d > 0.0).unwrap_or(snapshot.duration),
        }),
        is_playing: snapshot.is_playing,
        position_seconds: snapshot.position,
        volume_level: (snapshot.volume.clamp(0.0, 1.0) * 100.0).round() as u8,
        muted: snapshot.muted,
        queue_index: snapshot.queue_index,
        queue_len: u32::try_from(snapshot.queue.len()).unwrap_or(u32::MAX),
        queue: window.clone().map(|at| QueueItem { id: snapshot.queue[at].id.clone(), title: snapshot.queue[at].title.clone(), artist: snapshot.queue[at].artist.clone() }).collect(),
        queue_start: u32::try_from(window.start).unwrap_or(0),
        room_devices: 0,
    }
    .trimmed()
}

/// Whether "next" or "previous" is for the item that is playing now.
pub fn is_current(snapshot: &PlayerSnapshot, track_id: &str) -> Result<(), Refusal> {
    match &snapshot.track {
        None => Err(Refusal::NothingPlaying),
        Some(track) if track.id == track_id => Ok(()),
        Some(_) => Err(Refusal::StaleTrack),
    }
}

impl Backend for AppBackend {
    fn execute(&self, command: &Command) -> Result<(), Refusal> {
        let handled = match command {
            Command::Play => crate::queue_controller::media_command(&self.app, "play", 0),
            Command::Pause => crate::queue_controller::media_command(&self.app, "pause", 0),
            Command::Next { track_id } | Command::Previous { track_id } => {
                is_current(&AudioEngine::snapshot(), track_id)?;
                let name = if matches!(command, Command::Next { .. }) { "next" } else { "previous" };
                crate::queue_controller::media_command(&self.app, name, 0)
            }
            Command::SetVolume { level, muted } => {
                let sequence = AudioEngine::snapshot().volume_sequence + 1;
                AudioEngine::set_volume(VolumeRequest { volume: f32::from(*level) / 100.0, muted: *muted, sequence });
                crate::emit_player_event(&self.app, "stateChanged");
                true
            }
        };
        if handled { Ok(()) } else { Err(Refusal::NothingPlaying) }
    }

    fn state(&self) -> Option<PlayerState> {
        Some(state_of(&AudioEngine::snapshot()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snapshot_with(track_id: Option<&str>) -> PlayerSnapshot {
        let mut value = serde_json::json!({
            "track": null, "queue": [], "playlistId": null, "queueSource": null, "queueGeneration": 1, "queueIndex": 2,
            "shuffled": false, "repeatMode": "off", "terminalBehavior": "stop", "isPlaying": true, "position": 12.5,
            "duration": 200.0, "volume": 0.456, "muted": false, "volumeSequence": 4, "source": null, "nativeMode": true,
            "revision": 9, "activationSequence": 1, "error": null
        });
        if let Some(id) = track_id {
            value["track"] = serde_json::json!({ "id": id, "title": "Song", "artist": "Band", "album": "", "duration": "3:20", "source": "", "accent": "" });
        }
        serde_json::from_value(value).expect("a snapshot")
    }

    #[test]
    fn the_state_a_controller_sees_comes_from_the_snapshot() {
        let state = state_of(&snapshot_with(Some("abc")));
        assert_eq!((state.revision, state.volume_level, state.queue_index, state.is_playing), (9, 46, 2, true));
        let track = state.track.unwrap();
        assert_eq!((track.id.as_str(), track.title.as_str(), track.duration_seconds), ("abc", "Song", 200.0));
        assert!(state_of(&snapshot_with(None)).track.is_none());
    }

    #[test]
    fn next_and_previous_are_for_the_item_that_was_seen() {
        assert_eq!(is_current(&snapshot_with(Some("abc")), "abc"), Ok(()));
        assert_eq!(is_current(&snapshot_with(Some("abc")), "old"), Err(Refusal::StaleTrack));
        assert_eq!(is_current(&snapshot_with(None), "abc"), Err(Refusal::NothingPlaying));
    }
}
