//! The player of the app behind the link: what a controller asks goes through the same doors as the buttons of
//! the notification and of a headset (`queue_controller::media_command`, `AudioEngine::set_volume`), so a command
//! from another device cannot do what those cannot.

use super::host::Backend;
use super::protocol::{Command, PlayerState, QueueItem, Refusal, TrackInfo};
use super::queue_ops;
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
        loading: snapshot.loading,
        queue_index: snapshot.queue_index,
        queue_len: u32::try_from(snapshot.queue.len()).unwrap_or(u32::MAX),
        queue: window.clone().map(|at| QueueItem { id: snapshot.queue[at].id.clone(), title: snapshot.queue[at].title.clone(), artist: snapshot.queue[at].artist.clone() }).collect(),
        queue_start: u32::try_from(window.start).unwrap_or(0),
        room_devices: 0,
    }
    .trimmed()
}

/// A YouTube track as the queue holds it, made from a video id: the same shape the radio puts in the queue.
pub fn youtube_track(video_id: &str, title: &str, artist: &str) -> crate::audio::NativeTrackSnapshot {
    crate::audio::NativeTrackSnapshot {
        id: format!("youtube-{video_id}"),
        title: title.trim().to_string(),
        artist: artist.trim().to_string(),
        album: "YouTube Music".into(),
        duration: "--:--".into(),
        source: "youtube".into(),
        accent: "#ff5f55".into(),
        cover_url: Some(format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg")),
        file_name: None,
        duration_seconds: None,
        youtube_id: Some(video_id.to_string()),
        entry_id: None,
        managed_path: None,
        available: None,
    }
}

/// Whether "next" or "previous" is for the item that is playing now.
pub fn is_current(snapshot: &PlayerSnapshot, track_id: &str) -> Result<(), Refusal> {
    match &snapshot.track {
        None => Err(Refusal::NothingPlaying),
        Some(track) if track.id == track_id => Ok(()),
        Some(_) => Err(Refusal::StaleTrack),
    }
}

impl AppBackend {
    /// Edits the queue inside the player, where the queue lives: the page adopts it from the snapshot, as it does
    /// for a radio that grows. Not while a track is being started, which holds a copy of the queue to put back.
    fn edit_queue(
        &self,
        change: impl FnOnce(&mut Vec<crate::audio::NativeTrackSnapshot>, &mut usize) -> Result<bool, Refusal>,
    ) -> Result<(), Refusal> {
        if crate::queue_controller::busy() {
            return Err(Refusal::Busy);
        }
        let current = AudioEngine::activation().ok_or(Refusal::NothingPlaying)?;
        let mut outcome = Err(Refusal::NothingPlaying);
        let changed = AudioEngine::edit_queue(&current.playlist_id, |activation| {
            let Ok(mut at) = usize::try_from(activation.queue_index) else { return false };
            match change(&mut activation.queue, &mut at) {
                Ok(changed) => {
                    activation.queue_index = at as i64;
                    // A new generation, like any edit of the queue the page makes. Without it the page takes the
                    // snapshot of a shorter queue for a late partial one (same generation, fewer items) and drops
                    // it, and every snapshot after it, so it stops following the player.
                    if changed {
                        activation.queue_generation += 1;
                    }
                    outcome = Ok(());
                    changed
                }
                Err(refusal) => {
                    outcome = Err(refusal);
                    false
                }
            }
        });
        if changed {
            crate::emit_player_event(&self.app, "stateChanged");
            if let Some(after) = AudioEngine::activation() {
                crate::queue_controller::prepare_following(&self.app, &after);
            }
        }
        outcome
    }
}

impl Backend for AppBackend {
    fn execute(&self, command: &Command) -> Result<(), Refusal> {
        let handled = match command {
            Command::PlayItem { position, track_id } => {
                let position = *position as usize;
                let current = AudioEngine::activation().ok_or(Refusal::NothingPlaying)?;
                queue_ops::check_item(&current.queue, position, track_id)?;
                let (app, track_id) = (self.app.clone(), track_id.clone());
                tauri::async_runtime::spawn(async move { crate::queue_controller::play_index(&app, position, &track_id).await });
                true
            }
            Command::RemoveItem { position, track_id } => {
                return self.edit_queue(|queue, at| queue_ops::remove(queue, at, *position as usize, track_id));
            }
            Command::MoveItem { position, track_id, to } => {
                return self.edit_queue(|queue, at| queue_ops::move_item(queue, at, *position as usize, track_id, *to as usize));
            }
            Command::AddItem { video_id, title, artist, place } => {
                let track = youtube_track(video_id, title, artist);
                return self.edit_queue(|queue, at| queue_ops::insert(queue, at, track, *place));
            }
            Command::AddItems { items, place } => {
                let tracks: Vec<_> = items.iter().map(|item| youtube_track(&item.video_id, &item.title, &item.artist)).collect();
                return self.edit_queue(|queue, at| queue_ops::insert_many(queue, at, tracks, *place));
            }
            Command::StartQueue { items } => {
                if AudioEngine::activation().is_some() {
                    return Err(Refusal::AlreadyPlaying);
                }
                let mut seen = std::collections::HashSet::new();
                let tracks: Vec<_> = items.iter().filter(|item| seen.insert(item.video_id.as_str())).map(|item| youtube_track(&item.video_id, &item.title, &item.artist)).collect();
                let app = self.app.clone();
                tauri::async_runtime::spawn(async move { crate::queue_controller::start_queue(&app, tracks, "Mix Room").await });
                true
            }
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
    fn a_controller_is_told_when_the_host_is_busy_starting_a_track() {
        let mut snapshot = snapshot_with(Some("abc"));
        assert!(!state_of(&snapshot).loading);
        snapshot.loading = true;
        assert!(state_of(&snapshot).loading);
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
    fn a_track_added_from_a_video_id_looks_like_one_of_the_radio() {
        let track = youtube_track("dQw4w9WgXcQ", " Song ", "Band");
        assert_eq!((track.id.as_str(), track.youtube_id.as_deref(), track.source.as_str(), track.title.as_str()), ("youtube-dQw4w9WgXcQ", Some("dQw4w9WgXcQ"), "youtube", "Song"));
    }

    #[test]
    fn next_and_previous_are_for_the_item_that_was_seen() {
        assert_eq!(is_current(&snapshot_with(Some("abc")), "abc"), Ok(()));
        assert_eq!(is_current(&snapshot_with(Some("abc")), "old"), Err(Refusal::StaleTrack));
        assert_eq!(is_current(&snapshot_with(None), "abc"), Err(Refusal::NothingPlaying));
    }
}
