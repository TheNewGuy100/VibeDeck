//! The queue controller (D-021): the backend moves the queue on its own.
//!
//! The interface used to decide what plays next: it polled the position and, near the end, picked the
//! following track. On Android the page is frozen once the app is in the background or the screen is
//! off, so the music stopped at the end of every track until the app was opened again. Now the
//! backend, which already holds the whole queue of the active playback, does it:
//!
//! - a watcher notices the end of the track (the same criterion the interface used) and starts the next
//!   one, skipping what cannot play (unavailable, or an unsaved YouTube track while offline);
//! - the notification and headset buttons (play, pause, next, previous) are answered here, without a
//!   round trip to the page.
//!
//! The interface keeps owning the *edition* of the queue (what is in it, in which order, shuffle); it
//! only stopped deciding the advance. It follows the player through the `player-state` event.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::Emitter;

use crate::audio::{AudioEngine, NativeTrackSnapshot, PlayerActivation};
use crate::connectivity::{self, NetState};

/// How close to the duration the position must be for the track to count as ended (as in the interface).
const END_MARGIN_SECONDS: f64 = 0.05;
/// A track whose position is further than this from the end is playing again: the end can fire again.
const REARM_SECONDS: f64 = 1.0;
const POLL: Duration = Duration::from_millis(250);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(not(target_os = "android"), allow(dead_code))] // built by the Android media buttons
pub enum Step {
    Forward,
    Back,
}

/// What the controller decided to do.
#[derive(Debug, PartialEq, Eq)]
pub enum Choice {
    /// Start the track at this queue index.
    Play(usize),
    /// The queue is over (or there is no previous track): nothing to start.
    End,
    /// There is a next track, but none that can play right now.
    AllBlocked,
}

fn wraps(terminal: &str) -> bool {
    terminal == "wrapToStart"
}

/// The index after a track that ended by itself.
pub fn auto_index(len: usize, index: usize, terminal: &str) -> Option<usize> {
    if len == 0 || index >= len {
        return None;
    }
    if terminal == "restartCurrent" {
        return Some(index);
    }
    if index + 1 < len {
        return Some(index + 1);
    }
    wraps(terminal).then_some(0)
}

/// The index for the next/previous button.
pub fn manual_index(len: usize, index: usize, step: Step, terminal: &str) -> Option<usize> {
    if len == 0 || index >= len {
        return None;
    }
    match step {
        Step::Forward if index + 1 < len => Some(index + 1),
        Step::Forward => wraps(terminal).then_some(0),
        Step::Back if index > 0 => Some(index - 1),
        Step::Back => wraps(terminal).then(|| len - 1),
    }
}

/// Walks the queue with `step` from `start` and returns the first index `allowed` accepts. It never
/// goes more than once around, and ends when the queue does.
fn first_allowed(start: usize, len: usize, step: impl Fn(usize) -> Option<usize>, allowed: impl Fn(usize) -> bool) -> Option<usize> {
    let mut cursor = start;
    for _ in 0..len {
        let next = step(cursor)?;
        if allowed(next) {
            return Some(next);
        }
        cursor = next;
    }
    None
}

/// A track that cannot play now: marked unavailable (signed out, file missing) or, without a
/// connection, a YouTube track that is not saved on this device.
pub fn is_blocked(track: &NativeTrackSnapshot, offline: bool, saved: &dyn Fn(&str) -> bool) -> bool {
    if track.available == Some(false) {
        return true;
    }
    offline && track.source == "youtube" && !track.youtube_id.as_deref().is_some_and(|id| saved(id))
}

/// What to play after the track at `index`. `step` is `None` for a track that ended by itself.
/// `skip` holds the indexes that already failed to start in this advance (a track that was removed
/// from the catalog, say): they are passed over like blocked ones.
pub fn choose(queue: &[NativeTrackSnapshot], index: usize, terminal: &str, step: Option<Step>, offline: bool, saved: &dyn Fn(&str) -> bool, skip: &[usize]) -> Choice {
    let len = queue.len();
    let walk = |cursor: usize| match step {
        None => auto_index(len, cursor, terminal),
        Some(direction) => manual_index(len, cursor, direction, terminal),
    };
    let plain = walk(index);
    match first_allowed(index, len, walk, |candidate| !skip.contains(&candidate) && !is_blocked(&queue[candidate], offline, saved)) {
        Some(found) => Choice::Play(found),
        None if plain.is_some() => Choice::AllBlocked,
        None => Choice::End,
    }
}

fn activation_for(current: &PlayerActivation, index: usize) -> PlayerActivation {
    let mut next = current.clone();
    next.track = next.queue[index].clone();
    next.queue_index = index as i64;
    // Every start is a newer intent than the one that is playing (the engine ignores older ones).
    next.activation_sequence = current.activation_sequence + 1;
    next
}

// ---- running ---------------------------------------------------------------------------------

static BUSY: AtomicBool = AtomicBool::new(false);
/// The activation whose end was already handled: (sequence, generation, index, track id).
static HANDLED: Mutex<Option<(u64, u64, i64, String)>> = Mutex::new(None);

/// Starts the watcher that moves the queue when a track ends.
pub fn start(app: &tauri::AppHandle) {
    let app = app.clone();
    let _ = std::thread::Builder::new().name("queue-controller".into()).spawn(move || {
        let mut polls = 0u32;
        loop {
            std::thread::sleep(POLL);
            watch_once(&app);
            // A radio grows while it plays; there is no hurry, so it is looked at every two seconds.
            polls = polls.wrapping_add(1);
            if polls % 8 == 0 && !busy() {
                if let Some(current) = AudioEngine::activation() {
                    crate::youtube_radio::tick(&app, &current);
                }
            }
        }
    });
}

/// Held while the controller starts a track: it keeps a second start out and tells the page the backend is busy.
struct Working(crate::LoadingGuard);

impl Working {
    fn take(app: &tauri::AppHandle) -> Option<Self> {
        if BUSY.swap(true, Ordering::AcqRel) {
            return None;
        }
        Some(Self(crate::LoadingGuard::new(app)))
    }
}

impl Drop for Working {
    fn drop(&mut self) {
        // Free first, then the guard (a field, dropped after this) tells the page it is over.
        BUSY.store(false, Ordering::Release);
    }
}

/// A track is being started: the queue about to be put back is a copy taken before it.
pub fn busy() -> bool {
    BUSY.load(Ordering::Acquire)
}

fn watch_once(app: &tauri::AppHandle) {
    // The engine marks itself inactive when the decoder reaches the end of the stream, so "active" is
    // not required here: the position at the end of the duration is what says the track is over.
    if BUSY.load(Ordering::Acquire) || AudioEngine::is_paused() {
        return;
    }
    let (position, duration) = (AudioEngine::position(), AudioEngine::duration());
    if duration <= 0.0 {
        return;
    }
    let Ok(mut handled) = HANDLED.lock() else { return };
    if position < duration - REARM_SECONDS {
        *handled = None;
        return;
    }
    if position < duration - END_MARGIN_SECONDS {
        return;
    }
    let Some(current) = AudioEngine::activation() else { return };
    let key = (current.activation_sequence, current.queue_generation, current.queue_index, current.track.id.clone());
    if handled.as_ref() == Some(&key) {
        return;
    }
    *handled = Some(key);
    drop(handled);
    let app = app.clone();
    tauri::async_runtime::spawn(async move { advance(&app, None).await });
}

/// Moves the queue: `None` after a track ended by itself, a direction for the next/previous buttons.
pub async fn advance(app: &tauri::AppHandle, step: Option<Step>) {
    let Some(working) = Working::take(app) else { return };
    let outcome = advance_inner(app, step).await;
    drop(working);
    if let Err(reason) = outcome {
        let _ = app.emit("queue-notice", serde_json::json!({ "kind": "advance-failed", "reason": reason }));
    }
}

async fn advance_inner(app: &tauri::AppHandle, step: Option<Step>) -> Result<(), String> {
    let Some(current) = AudioEngine::activation() else { return Ok(()) };
    let Ok(index) = usize::try_from(current.queue_index) else { return Ok(()) };
    let offline = connectivity::hub().state() != NetState::Online;
    let saved = |id: &str| crate::track_cache::service::is_saved(app, id);
    // Loading a track is the moment downloads step aside (the page used to say so when it started one).
    crate::track_cache::service::player_busy(app);
    // A track that cannot start (taken off the catalog, for example) must not stop the music: the
    // next one is tried, and only when every one fails is the failure reported.
    let mut failed: Vec<usize> = Vec::new();
    let mut last_error = String::new();
    loop {
        match choose(&current.queue, index, &current.terminal_behavior, step, offline, &saved, &failed) {
            Choice::Play(next) => {
                let mut activation = activation_for(&current, next);
                activation.activation_sequence += failed.len() as u64;
                match start_track(app, activation.clone()).await {
                    Ok(()) => {
                        if !failed.is_empty() {
                            let _ = app.emit("queue-notice", serde_json::json!({ "kind": "skipped-unplayable", "count": failed.len() }));
                        }
                        publish_media(app);
                        prepare_following(app, &activation);
                        return Ok(());
                    }
                    Err(error) => {
                        // To the app log (the file and the logs drawer), not only the terminal: a run of skipped tracks
                        // is otherwise invisible once the terminal is gone.
                        let message = format!(
                            "queue controller: a track could not start, trying the next: reason={}, track={}, index={next}, skipped={}",
                            reason_code(&error),
                            activation.track.id,
                            failed.len() + 1
                        );
                        crate::write_source_log(app, "audio-engine", "warn", "queue", &message);
                        eprintln!("VibeDeck {message}");
                        last_error = error;
                        failed.push(next);
                    }
                }
            }
            Choice::AllBlocked => {
                let _ = app.emit("queue-notice", serde_json::json!({ "kind": "all-blocked" }));
                if step.is_none() {
                    pause_at_end(app);
                }
                return Ok(());
            }
            Choice::End => {
                if step.is_none() {
                    pause_at_end(app);
                }
                // Something was tried and nothing played: that is a failure, not a quiet end.
                return if failed.is_empty() { Ok(()) } else { Err(last_error) };
            }
        }
    }
}

/// Starts the current track of the queue again, from its beginning (a play button with nothing loaded).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
async fn restart_current(app: &tauri::AppHandle) {
    let Some(working) = Working::take(app) else { return };
    let outcome = async {
        let Some(current) = AudioEngine::activation() else { return Ok(()) };
        let Ok(index) = usize::try_from(current.queue_index) else { return Ok(()) };
        if index >= current.queue.len() {
            return Ok(());
        }
        crate::track_cache::service::player_busy(app);
        let activation = activation_for(&current, index);
        start_track(app, activation.clone()).await?;
        AudioEngine::set_paused(false);
        crate::emit_player_event(app, "stateChanged");
        publish_media(app);
        prepare_following(app, &activation);
        Ok::<(), String>(())
    }
    .await;
    drop(working);
    if let Err(reason) = outcome {
        let _ = app.emit("queue-notice", serde_json::json!({ "kind": "advance-failed", "reason": reason }));
    }
}

/// Plays the item of the queue at `position`, if it is still `track_id` (the queue may have moved since whoever
/// asked looked at it). Used by the device link; the page picks an item by its own path.
pub async fn play_index(app: &tauri::AppHandle, position: usize, track_id: &str) {
    let Some(working) = Working::take(app) else { return };
    let outcome = async {
        let Some(current) = AudioEngine::activation() else { return Ok(()) };
        if current.queue.get(position).map(|track| track.id.as_str()) != Some(track_id) {
            return Ok(());
        }
        crate::track_cache::service::player_busy(app);
        let activation = activation_for(&current, position);
        start_track(app, activation.clone()).await?;
        AudioEngine::set_paused(false);
        crate::emit_player_event(app, "stateChanged");
        publish_media(app);
        prepare_following(app, &activation);
        Ok::<(), String>(())
    }
    .await;
    drop(working);
    if let Err(reason) = outcome {
        let _ = app.emit("queue-notice", serde_json::json!({ "kind": "advance-failed", "reason": reason }));
    }
}

/// Starts a queue that nobody has started: the first track plays and the rest follow it. Used by the device link,
/// only when nothing is playing.
pub async fn start_queue(app: &tauri::AppHandle, tracks: Vec<crate::audio::NativeTrackSnapshot>, name: &str) {
    if tracks.is_empty() {
        return;
    }
    let Some(working) = Working::take(app) else { return };
    let outcome = async {
        let snapshot = AudioEngine::snapshot();
        let activation = PlayerActivation {
            track: tracks[0].clone(),
            queue: tracks,
            playlist_id: "mix-room-queue".to_string(),
            queue_source: name.to_string(),
            queue_generation: snapshot.queue_generation + 1,
            queue_index: 0,
            shuffled: false,
            repeat_mode: snapshot.repeat_mode.clone(),
            terminal_behavior: snapshot.terminal_behavior.clone(),
            activation_sequence: snapshot.activation_sequence + 1,
        };
        crate::track_cache::service::player_busy(app);
        start_track(app, activation.clone()).await?;
        AudioEngine::set_paused(false);
        crate::emit_player_event(app, "stateChanged");
        publish_media(app);
        prepare_following(app, &activation);
        Ok::<(), String>(())
    }
    .await;
    drop(working);
    if let Err(reason) = outcome {
        let _ = app.emit("queue-notice", serde_json::json!({ "kind": "advance-failed", "reason": reason }));
    }
}

/// An error code safe to log (letters, digits, underscores), or `unknown`.
fn reason_code(reason: &str) -> &str {
    if !reason.is_empty() && reason.len() <= 80 && reason.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        reason
    } else {
        "unknown"
    }
}

/// The queue is over: the player stays on the last track, paused.
fn pause_at_end(app: &tauri::AppHandle) {
    AudioEngine::set_paused(true);
    crate::emit_player_event(app, "stateChanged");
    publish_media(app);
}

async fn start_track(app: &tauri::AppHandle, activation: PlayerActivation) -> Result<(), String> {
    match activation.track.source.as_str() {
        "youtube" => {
            let video_id = activation.track.youtube_id.clone().ok_or_else(|| "activation_track_mismatch".to_string())?;
            #[cfg(feature = "native-range-playback")]
            {
                crate::play_youtube_audio_native_range(app.clone(), video_id, activation).await.map(|_| ())
            }
            #[cfg(not(feature = "native-range-playback"))]
            {
                let _ = (app, video_id, activation);
                Err("native_range_unavailable".to_string())
            }
        }
        "local" => {
            let request = crate::local_library::ResolveLocalTrackRequest {
                track_id: Some(activation.track.id.clone()),
                managed_path: activation.track.managed_path.clone(),
                correlation_id: format!("queue-{}", activation.activation_sequence),
            };
            let app = app.clone();
            tauri::async_runtime::spawn_blocking(move || crate::play_local_audio(app, request, activation))
                .await
                .map_err(|_| "queue_start_failed".to_string())?
                .map(|_| ())
                .map_err(|error| error.code)
        }
        _ => Err("unsupported_source".to_string()),
    }
}

/// Warms the YouTube track that follows the one that just started (never a local file, nor one saved).
pub(crate) fn prepare_following(app: &tauri::AppHandle, started: &PlayerActivation) {
    #[cfg(feature = "native-range-playback")]
    {
        let Ok(index) = usize::try_from(started.queue_index) else { return };
        let offline = connectivity::hub().state() != NetState::Online;
        if offline {
            return;
        }
        let saved = |id: &str| crate::track_cache::service::is_saved(app, id);
        let Choice::Play(next) = choose(&started.queue, index, &started.terminal_behavior, None, false, &saved, &[]) else { return };
        let track = &started.queue[next];
        if next == index || track.source != "youtube" {
            return;
        }
        if let Some(id) = track.youtube_id.clone().filter(|id| !saved(id)) {
            let app = app.clone();
            tauri::async_runtime::spawn(async move {
                let _ = crate::prepare_youtube_audio_native_range(app, id).await;
            });
        }
    }
    #[cfg(not(feature = "native-range-playback"))]
    let _ = (app, started);
}

/// Tells the platform's media session what is playing (Android only; elsewhere there is none).
fn publish_media(app: &tauri::AppHandle) {
    #[cfg(target_os = "android")]
    crate::android_media::publish_current(app);
    #[cfg(not(target_os = "android"))]
    let _ = app;
}

/// The page asks for the next or the previous track: the backend decides which, from the queue it holds.
/// The page learns the result through the `player-state` event, like for a track that ended by itself.
#[tauri::command]
pub async fn player_step(app: tauri::AppHandle, direction: i32) -> Result<(), String> {
    if direction == 0 {
        return Err("player_step_direction_invalid".into());
    }
    let step = if direction > 0 { Step::Forward } else { Step::Back };
    advance(&app, Some(step)).await;
    Ok(())
}

/// The lock screen's bar was dragged: the same seek the interface asks for, built from the player's own state.
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
async fn seek_to(app: &tauri::AppHandle, seconds: f64) {
    let snapshot = AudioEngine::snapshot();
    let Some(track) = snapshot.track else { return };
    let duration = AudioEngine::duration();
    let seconds = if duration > 0.0 { seconds.min(duration) } else { seconds };
    let request = crate::audio::SeekRequest { track_id: track.id, queue_generation: snapshot.queue_generation, seconds, revision: snapshot.revision };
    match crate::seek_audio(app.clone(), request).await {
        Ok(_) => publish_media(app),
        Err(_) => eprintln!("VibeDeck queue controller: a media seek was not applied"),
    }
}

/// A button of the notification, the lock screen or a headset. Returns whether it was handled here.
/// All of them are: the interface is frozen in the background, so it only gets what was not handled
/// (a command with nothing ever played).
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
pub fn media_command(app: &tauri::AppHandle, command: &str, position_ms: i64) -> bool {
    match command {
        "seek" if AudioEngine::is_active() => {
            let app = app.clone();
            let seconds = position_ms.max(0) as f64 / 1000.0;
            tauri::async_runtime::spawn(async move { seek_to(&app, seconds).await });
            true
        }
        "play" | "pause" if AudioEngine::is_active() => {
            AudioEngine::set_paused(command == "pause");
            crate::emit_player_event(app, "stateChanged");
            publish_media(app);
            true
        }
        // Nothing is loaded any more (the queue ended, or the track failed while it waited), but the
        // queue is known: play starts the current track again. It used to go to the page, which is
        // frozen exactly when a headset button is the only thing the user can reach.
        "play" if AudioEngine::activation().is_some() => {
            let app = app.clone();
            tauri::async_runtime::spawn(async move { restart_current(&app).await });
            true
        }
        "next" | "previous" if AudioEngine::activation().is_some() => {
            let step = if command == "next" { Step::Forward } else { Step::Back };
            let app = app.clone();
            tauri::async_runtime::spawn(async move { advance(&app, Some(step)).await });
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(id: &str, source: &str) -> NativeTrackSnapshot {
        NativeTrackSnapshot {
            id: id.into(),
            title: id.into(),
            artist: String::new(),
            album: String::new(),
            duration: String::new(),
            source: source.into(),
            accent: String::new(),
            cover_url: None,
            file_name: None,
            duration_seconds: None,
            entry_id: None,
            youtube_id: (source == "youtube").then(|| format!("yt-{id}")),
            managed_path: None,
            available: None,
        }
    }

    fn queue(sources: &[(&str, &str)]) -> Vec<NativeTrackSnapshot> {
        sources.iter().map(|(id, source)| track(id, source)).collect()
    }

    const NONE_SAVED: &dyn Fn(&str) -> bool = &|_| false;

    #[test]
    fn a_track_that_ends_goes_to_the_next_one() {
        assert_eq!(auto_index(3, 0, "stop"), Some(1));
        assert_eq!(auto_index(3, 1, "wrapToStart"), Some(2));
    }

    #[test]
    fn the_end_of_the_queue_stops_wraps_or_repeats_the_track() {
        assert_eq!(auto_index(3, 2, "stop"), None);
        assert_eq!(auto_index(3, 2, "wrapToStart"), Some(0));
        assert_eq!(auto_index(3, 2, "restartCurrent"), Some(2));
        assert_eq!(auto_index(3, 0, "restartCurrent"), Some(0));
    }

    #[test]
    fn bad_indexes_choose_nothing() {
        assert_eq!(auto_index(0, 0, "stop"), None);
        assert_eq!(auto_index(2, 5, "wrapToStart"), None);
        assert_eq!(manual_index(0, 0, Step::Forward, "stop"), None);
        assert_eq!(manual_index(2, 9, Step::Back, "wrapToStart"), None);
    }

    #[test]
    fn the_buttons_wrap_only_when_the_queue_repeats() {
        assert_eq!(manual_index(3, 2, Step::Forward, "stop"), None);
        assert_eq!(manual_index(3, 2, Step::Forward, "wrapToStart"), Some(0));
        assert_eq!(manual_index(3, 0, Step::Back, "stop"), None);
        assert_eq!(manual_index(3, 0, Step::Back, "wrapToStart"), Some(2));
        assert_eq!(manual_index(3, 0, Step::Back, "restartCurrent"), None);
        assert_eq!(manual_index(3, 1, Step::Back, "stop"), Some(0));
    }

    #[test]
    fn offline_the_queue_skips_unsaved_youtube_tracks_and_plays_saved_and_local_ones() {
        let q = queue(&[("a", "youtube"), ("b", "youtube"), ("c", "youtube"), ("d", "local")]);
        let saved: &dyn Fn(&str) -> bool = &|id| id == "yt-c";
        assert_eq!(choose(&q, 0, "stop", None, true, saved, &[]), Choice::Play(2), "b is not saved, c is");
        assert_eq!(choose(&q, 2, "stop", None, true, saved, &[]), Choice::Play(3), "a local file always plays");
        assert_eq!(choose(&q, 0, "stop", None, false, saved, &[]), Choice::Play(1), "online nothing is skipped");
    }

    #[test]
    fn when_nothing_can_play_it_says_so_instead_of_ending_quietly() {
        let q = queue(&[("a", "youtube"), ("b", "youtube"), ("c", "youtube")]);
        assert_eq!(choose(&q, 0, "stop", None, true, NONE_SAVED, &[]), Choice::AllBlocked);
        assert_eq!(choose(&q, 2, "stop", None, true, NONE_SAVED, &[]), Choice::End, "no next at all is simply the end");
    }

    #[test]
    fn unavailable_tracks_are_skipped_even_online() {
        let mut q = queue(&[("a", "local"), ("b", "local"), ("c", "local")]);
        q[1].available = Some(false);
        assert_eq!(choose(&q, 0, "stop", None, false, NONE_SAVED, &[]), Choice::Play(2));
        assert_eq!(choose(&q, 2, "stop", Some(Step::Back), false, NONE_SAVED, &[]), Choice::Play(0), "also going back");
    }

    #[test]
    fn repeat_track_replays_the_same_one_unless_it_cannot_play() {
        let q = queue(&[("a", "youtube"), ("b", "youtube")]);
        let saved: &dyn Fn(&str) -> bool = &|id| id == "yt-a";
        assert_eq!(choose(&q, 0, "restartCurrent", None, true, saved, &[]), Choice::Play(0));
        assert_eq!(choose(&q, 1, "restartCurrent", None, true, NONE_SAVED, &[]), Choice::AllBlocked);
    }

    #[test]
    fn wrapping_never_loops_forever_when_everything_is_blocked() {
        let q = queue(&[("a", "youtube"), ("b", "youtube")]);
        assert_eq!(choose(&q, 0, "wrapToStart", None, true, NONE_SAVED, &[]), Choice::AllBlocked);
    }

    #[test]
    fn a_track_that_failed_to_start_is_passed_over_and_the_next_one_is_chosen() {
        let q = queue(&[("a", "youtube"), ("b", "youtube"), ("c", "youtube")]);
        assert_eq!(choose(&q, 0, "stop", None, false, NONE_SAVED, &[]), Choice::Play(1));
        assert_eq!(choose(&q, 0, "stop", None, false, NONE_SAVED, &[1]), Choice::Play(2));
        assert_eq!(choose(&q, 0, "stop", None, false, NONE_SAVED, &[1, 2]), Choice::AllBlocked);
    }

    #[test]
    fn a_failed_track_is_skipped_going_back_too() {
        let q = queue(&[("a", "local"), ("b", "local"), ("c", "local")]);
        assert_eq!(choose(&q, 2, "stop", Some(Step::Back), false, NONE_SAVED, &[1]), Choice::Play(0));
    }

    #[test]
    fn error_codes_are_logged_only_when_they_look_like_codes() {
        assert_eq!(reason_code("youtube_offline"), "youtube_offline");
        assert_eq!(reason_code("https://example.com/x?a=b"), "unknown");
        assert_eq!(reason_code(""), "unknown");
    }

    #[test]
    fn the_next_activation_is_a_newer_intent_of_the_same_queue() {
        let q = queue(&[("a", "local"), ("b", "local")]);
        let current = PlayerActivation {
            track: q[0].clone(),
            queue: q.clone(),
            playlist_id: "p".into(),
            queue_source: "local".into(),
            queue_generation: 7,
            queue_index: 0,
            shuffled: true,
            repeat_mode: "off".into(),
            terminal_behavior: "stop".into(),
            activation_sequence: 41,
        };
        let next = activation_for(&current, 1);
        assert_eq!((next.queue_index, next.queue_generation, next.activation_sequence), (1, 7, 42));
        assert_eq!(next.track.id, "b");
        assert!(next.shuffled);
    }
}
