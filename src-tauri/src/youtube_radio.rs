//! Radios (of an artist or of a song): not a list, but a queue the service keeps extending. The page
//! starts one and plays its first tracks; from then on this module keeps it going. It runs here, and
//! not in the page, for the same reason the queue advance does: with the screen off the page is
//! frozen and the radio has to go on.
//!
//! The queue is a window of at most [`KEEP_BLOCKS`] blocks. It stays still while the user moves around
//! it, in any order. Only on reaching the last track does the next block (asked for in advance) join
//! the end, and then, if there are too many, the oldest leaves. So a radio has no end and its queue
//! does not grow without bound.

use std::collections::{HashSet, VecDeque};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::audio::{AudioEngine, NativeTrackSnapshot, PlayerActivation};
use crate::youtube_home::{last_thumbnail, text_runs, valid_id};

/// The next block is asked for when this few tracks are left after the current one.
const LOW_WATER: usize = 10;
/// The size of a block, and the least worth asking no further for (answers repeat each other, so one
/// alone often brings fewer new tracks than a block).
const BLOCK: usize = 50;
const ENOUGH: usize = 40;
const KEEP_BLOCKS: usize = 3;
/// Tracks that do not come back yet.
const REMEMBER: usize = 1000;
/// The radios remembered: the one playing, and the ones just replaced in case their start fails.
const MAX_SESSIONS: usize = 3;
/// The wait after a failure or an answer with nothing new, doubling up to the longest.
const RETRY_AFTER: Duration = Duration::from_secs(30);
const RETRY_AT_MOST: Duration = Duration::from_secs(600);

fn retry_wait(attempts: u32) -> Duration {
    RETRY_AFTER.saturating_mul(1 << attempts.saturating_sub(1).min(8)).min(RETRY_AT_MOST)
}

/// What starts a radio, as the service links it.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct RadioSeed {
    pub playlist_id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub video_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub params: Option<String>,
}

impl RadioSeed {
    fn valid(&self) -> bool {
        valid_id(&self.playlist_id)
            && self.playlist_id.starts_with("RD")
            && self.video_id.as_deref().is_none_or(valid_id)
            && self.params.as_deref().is_none_or(|params| !params.is_empty() && params.len() <= 64 && params.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'%' | b'=' | b'-' | b'_')))
    }

    /// The seed in a button's `watchEndpoint`.
    pub(crate) fn from_endpoint(endpoint: Option<&Value>) -> Option<Self> {
        let endpoint = endpoint?;
        let watch = endpoint.get("watchEndpoint").or_else(|| endpoint.get("watchPlaylistEndpoint"))?;
        let text = |key: &str| watch.get(key).and_then(Value::as_str).map(str::to_string);
        let seed = Self { playlist_id: text("playlistId")?, video_id: text("videoId"), params: text("params") };
        seed.valid().then_some(seed)
    }

    fn body(&self) -> Value {
        let mut body = json!({"playlistId": self.playlist_id, "isAudioOnly": true});
        if let Some(video) = &self.video_id {
            body["videoId"] = json!(video);
        }
        if let Some(params) = &self.params {
            body["params"] = json!(params);
        }
        body
    }
}

#[derive(Debug, Default)]
pub struct Batch {
    /// In the shape of a playlist track, ready to play.
    pub tracks: Vec<Value>,
    /// Asks for the tracks after these.
    pub token: Option<String>,
}

fn track_of(row: &Value) -> Option<Value> {
    let video = row.get("videoId").and_then(Value::as_str).filter(|id| valid_id(id))?;
    let title = text_runs(row.get("title"));
    if title.is_empty() || row.get("unplayableText").is_some() {
        return None;
    }
    // "Artist • Album • Year" (or "Artist • views • likes" for a video).
    let line = text_runs(row.get("longBylineText"));
    let mut parts = line.split(" • ").map(str::trim);
    let artist = parts.next().filter(|part| !part.is_empty()).unwrap_or("YouTube");
    let has_album = row
        .pointer("/longBylineText/runs")
        .and_then(Value::as_array)
        .is_some_and(|runs| runs.iter().any(|run| run.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(Value::as_str).is_some_and(|id| id.starts_with("MPRE"))));
    let album = parts.next().filter(|_| has_album).unwrap_or("YouTube Music");
    let duration = text_runs(row.get("lengthText"));
    Some(json!({
        "id": format!("youtube-{video}"), "youtubeId": video, "title": title, "artist": artist, "album": album,
        "duration": if duration.is_empty() { "--:--".into() } else { duration },
        "coverUrl": last_thumbnail(row.pointer("/thumbnail/thumbnails")), "source": "youtube", "accent": "#ff5f55"
    }))
}

/// The rows of the "up next" panel, from the first answer or from a continuation.
pub fn batch_from_payload(payload: &Value) -> Batch {
    fn panel(value: &Value) -> Option<&Value> {
        match value {
            Value::Object(map) => map
                .get("playlistPanelRenderer")
                .or_else(|| map.get("playlistPanelContinuation"))
                .or_else(|| map.values().find_map(panel)),
            Value::Array(items) => items.iter().find_map(panel),
            _ => None,
        }
    }
    let Some(panel) = panel(payload) else { return Batch::default() };
    let mut seen = HashSet::new();
    let tracks = panel
        .get("contents")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        // A row with a song and a video version comes wrapped; only the one that would play counts.
        .filter_map(|entry| entry.get("playlistPanelVideoRenderer").or_else(|| entry.pointer("/playlistPanelVideoWrapperRenderer/primaryRenderer/playlistPanelVideoRenderer")))
        .filter_map(track_of)
        .filter(|track| seen.insert(track["youtubeId"].as_str().unwrap_or_default().to_string()))
        .collect();
    let token = panel
        .get("continuations")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .find_map(|item| ["nextRadioContinuationData", "nextContinuationData"].iter().find_map(|key| item.pointer(&format!("/{key}/continuation")).and_then(Value::as_str)))
        .filter(|token| !token.is_empty() && token.len() <= 4096)
        .map(str::to_string);
    Batch { tracks, token }
}

fn video(track: &NativeTrackSnapshot) -> &str {
    track.youtube_id.as_deref().unwrap_or(&track.id)
}

/// What a radio remembers about its queue: no player, no network.
#[derive(Default)]
pub struct Window {
    /// The blocks in the queue, oldest first.
    blocks: VecDeque<Vec<NativeTrackSnapshot>>,
    /// Arrived and waiting for the end of the queue to be reached.
    reserve: Vec<NativeTrackSnapshot>,
    /// The latest [`REMEMBER`] tracks offered, oldest first.
    recent: VecDeque<String>,
    known: HashSet<String>,
    /// Left the front of the queue: a late copy of the queue must not bring them back.
    retired: HashSet<String>,
}

impl Window {
    fn remember(&mut self, id: &str) {
        if !self.known.insert(id.to_string()) {
            return;
        }
        self.recent.push_back(id.to_string());
        while self.recent.len() > REMEMBER {
            if let Some(old) = self.recent.pop_front() {
                self.known.remove(&old);
                self.retired.remove(&old);
            }
        }
    }

    /// The first block: what the page starts playing.
    pub fn start(&mut self, batch: &[Value]) {
        self.offer(batch);
        let first: Vec<NativeTrackSnapshot> = self.reserve.drain(..).collect();
        if !first.is_empty() {
            self.blocks.push_back(first);
        }
    }

    /// Keeps the tracks of an answer that were not offered lately. Says how many.
    pub fn offer(&mut self, batch: &[Value]) -> usize {
        let mut added = 0;
        for track in batch.iter().filter_map(|track| serde_json::from_value::<NativeTrackSnapshot>(track.clone()).ok()) {
            let id = video(&track).to_string();
            if !self.known.contains(&id) {
                self.remember(&id);
                self.reserve.push(track);
                added += 1;
            }
        }
        added
    }

    pub fn wants_more(&self, len: usize, index: usize) -> bool {
        index < len && len - 1 - index <= LOW_WATER && self.reserve.len() < ENOUGH
    }

    /// Whether the next block should join now: the user is on the last track, and there is a block
    /// worth adding (or nothing more is on its way).
    pub fn ready(&self, len: usize, index: usize, fetching: bool) -> bool {
        index + 1 == len && !self.reserve.is_empty() && (self.reserve.len() >= ENOUGH || !fetching)
    }

    /// Adds the next block after the last track and lets the oldest go when there are too many.
    /// Tracks the user queued by hand stay until what is around them leaves.
    pub fn roll(&mut self, queue: &mut Vec<NativeTrackSnapshot>, index: &mut usize) -> bool {
        if *index + 1 != queue.len() || self.reserve.is_empty() {
            return false;
        }
        let take = self.reserve.len().min(BLOCK);
        let queued: HashSet<String> = queue.iter().map(|track| video(track).to_string()).collect();
        let block: Vec<NativeTrackSnapshot> = self.reserve.drain(..take).filter(|track| !queued.contains(video(track))).collect();
        if block.is_empty() {
            return false;
        }
        queue.extend(block.iter().cloned());
        self.blocks.push_back(block);
        if self.blocks.len() > KEEP_BLOCKS {
            self.blocks.pop_front();
            // Everything before the first track still in a kept block goes. Never the current one.
            let kept: HashSet<&str> = self.blocks.iter().flatten().map(video).collect();
            let end = queue.iter().position(|track| kept.contains(video(track))).unwrap_or(0).min(*index);
            let gone: Vec<String> = queue.drain(..end).map(|track| video(&track).to_string()).collect();
            self.retired.extend(gone);
            *index -= end;
        }
        true
    }

    /// Brings a queue the page sends up to date: it may have been copied before the window moved. What
    /// left the front stays out, and blocks it never saw are put back at the end.
    pub fn reconcile(&self, queue: &mut Vec<NativeTrackSnapshot>, index: &mut i64) {
        let Some(current) = usize::try_from(*index).ok().and_then(|at| queue.get(at)).map(|track| video(track).to_string()) else { return };
        // Unless the track asked for is itself one that left: then it was picked from what is on screen,
        // and what comes before it stays too, until the window moves again.
        let stale = if self.retired.contains(&current) { 0 } else { queue.iter().take_while(|track| self.retired.contains(video(track))).count() };
        queue.drain(..stale);
        let queued: HashSet<String> = queue.iter().map(|track| video(track).to_string()).collect();
        let unseen = self.blocks.iter().rev().take_while(|block| block.iter().all(|track| !queued.contains(video(track)))).count();
        // A queue with none of the blocks is not a late copy of this one.
        if unseen > 0 && unseen < self.blocks.len() {
            queue.extend(self.blocks.iter().skip(self.blocks.len() - unseen).flatten().cloned());
        }
        if let Some(at) = queue.iter().position(|track| video(track) == current) {
            *index = at as i64;
        }
    }
}

struct Session {
    /// The id the page plays this radio under.
    queue_id: String,
    body: Value,
    /// `None` when the service offered no continuation: the radio is asked for again from its start.
    token: Option<String>,
    fetching: bool,
    retry_at: Option<Instant>,
    /// Failures and empty answers in a row.
    attempts: u32,
    window: Window,
}

static SESSIONS: Mutex<Vec<Session>> = Mutex::new(Vec::new());

fn sessions() -> std::sync::MutexGuard<'static, Vec<Session>> {
    SESSIONS.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

async fn request(app: &tauri::AppHandle, body: &Value, token: Option<&str>) -> Result<Batch, String> {
    let session = crate::youtube_browse::BrowseSession::open(app).await?;
    let payload = session.radio(body, token).await?;
    Ok(batch_from_payload(&payload))
}

/// A queue the page is about to put in place of the player's. Call it before locking the player.
pub fn reconcile(playlist_id: &str, queue: &mut Vec<NativeTrackSnapshot>, index: &mut i64) {
    if let Some(session) = sessions().iter().find(|session| session.queue_id == playlist_id) {
        session.window.reconcile(queue, index);
    }
}

/// Called by the queue watcher: asks for the next block ahead of time and, on the last track, adds it.
pub fn tick(app: &tauri::AppHandle, current: &PlayerActivation) {
    let Ok(index) = usize::try_from(current.queue_index) else { return };
    let len = current.queue.len();
    let mut sessions = sessions();
    let Some(session) = sessions.iter_mut().find(|session| session.queue_id == current.playlist_id) else { return };
    let waiting = session.retry_at.is_some_and(|at| Instant::now() < at);
    if !session.fetching && !waiting && session.window.wants_more(len, index) {
        session.fetching = true;
        let (app, queue_id, body, token) = (app.clone(), session.queue_id.clone(), session.body.clone(), session.token.clone());
        tauri::async_runtime::spawn(async move { fetch(&app, queue_id, body, token).await });
    }
    if !session.window.ready(len, index, session.fetching) {
        return;
    }
    // A track that ran out with nothing after it: the radio goes on by itself once there is.
    let duration = AudioEngine::duration();
    let ran_out = AudioEngine::is_paused() && duration > 0.0 && AudioEngine::position() >= duration - 0.5;
    // The player's lock is taken while this one is held, never the other way around.
    let rolled = AudioEngine::edit_queue(&current.playlist_id, |activation| {
        // An advance under way holds a copy of the queue and puts it back: not now.
        let Ok(mut at) = usize::try_from(activation.queue_index) else { return false };
        if crate::queue_controller::busy() || !session.window.roll(&mut activation.queue, &mut at) {
            return false;
        }
        activation.queue_index = at as i64;
        true
    });
    if !rolled {
        return;
    }
    drop(sessions);
    let started = AudioEngine::activation();
    crate::write_native_log(app, &format!("YouTube radio: next block added, queue={}", started.as_ref().map_or(0, |activation| activation.queue.len())));
    crate::emit_player_event(app, "stateChanged");
    if ran_out {
        let app = app.clone();
        tauri::async_runtime::spawn(async move {
            crate::queue_controller::advance(&app, None).await;
            AudioEngine::set_paused(false);
            crate::emit_player_event(&app, "stateChanged");
        });
    } else if let Some(started) = started {
        // There is a next track now: get it ready like any other.
        crate::queue_controller::prepare_following(app, &started);
    }
}

/// Puts an answer in the reserve. The player is not touched, so it can arrive at any moment.
async fn fetch(app: &tauri::AppHandle, queue_id: String, body: Value, token: Option<String>) {
    let answer = request(app, &body, token.as_deref()).await;
    let mut sessions = sessions();
    // A radio replaced meanwhile: the answer is nobody's.
    let Some(session) = sessions.iter_mut().find(|session| session.queue_id == queue_id && session.body == body) else { return };
    session.fetching = false;
    let (added, failed) = match answer {
        Ok(batch) => {
            session.token = batch.token;
            (session.window.offer(&batch.tracks), false)
        }
        Err(_) => (0, true),
    };
    if added > 0 {
        (session.attempts, session.retry_at) = (0, None);
    } else {
        session.attempts = session.attempts.saturating_add(1);
        session.retry_at = Some(Instant::now() + retry_wait(session.attempts));
    }
    drop(sessions);
    let message = if failed { "YouTube radio: the next tracks did not arrive, trying again later".to_string() } else { format!("YouTube radio: {added} new tracks in reserve") };
    crate::write_native_log(app, &message);
}

/// The first tracks of a radio. The page plays them under `queue_id`, which is how the queue is
/// recognised as this radio's afterwards.
#[tauri::command]
pub async fn start_youtube_radio(app: tauri::AppHandle, seed: RadioSeed, queue_id: String) -> Result<Vec<Value>, String> {
    if !seed.valid() || queue_id.is_empty() || queue_id.len() > 128 {
        return Err("Descoberta inválida.".into());
    }
    let body = seed.body();
    let batch = request(&app, &body, None).await.map_err(|code| {
        crate::write_native_log(&app, &format!("YouTube radio did not start ({code})"));
        if code == crate::youtube_plan::REFUSAL { crate::youtube_plan::REFUSAL_MESSAGE } else { "Não foi possível abrir a descoberta." }.to_string()
    })?;
    if batch.tracks.is_empty() {
        return Err("Esta descoberta não tem músicas disponíveis.".into());
    }
    crate::write_native_log(&app, &format!("YouTube radio started: {} tracks", batch.tracks.len()));
    let mut sessions = sessions();
    sessions.retain(|session| session.queue_id != queue_id);
    let mut window = Window::default();
    window.start(&batch.tracks);
    sessions.insert(0, Session { queue_id, body, token: batch.token, fetching: false, retry_at: None, attempts: 0, window });
    sessions.truncate(MAX_SESSIONS);
    Ok(batch.tracks)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(video: &str, byline: Value) -> Value {
        json!({"playlistPanelVideoRenderer": {"videoId": video, "title": {"runs": [{"text": "Faixa"}]}, "lengthText": {"runs": [{"text": "3:21"}]}, "longBylineText": {"runs": byline},
            "thumbnail": {"thumbnails": [{"url": "https://example.test/cover"}]}}})
    }

    fn answer(key: &str, contents: Vec<Value>) -> Value {
        json!({"contents": {"tabs": [{key: {"contents": contents, "continuations": [{"nextRadioContinuationData": {"continuation": "next-token"}}]}}]}})
    }

    #[test]
    fn reads_the_rows_and_the_token_of_both_kinds_of_answer() {
        let song = row("vid00000001", json!([{"text": "Artista"}, {"text": " • "}, {"text": "Disco", "navigationEndpoint": {"browseEndpoint": {"browseId": "MPREb_1"}}}, {"text": " • "}, {"text": "2013"}]));
        let video = row("vid00000002", json!([{"text": "Canal"}, {"text": " • "}, {"text": "3 mi de visualizações"}]));
        let wrapped = json!({"playlistPanelVideoWrapperRenderer": {"primaryRenderer": row("vid00000003", json!([{"text": "A"}])), "counterpart": [{"counterpartRenderer": row("vid00000009", json!([]))}]}});
        for key in ["playlistPanelRenderer", "playlistPanelContinuation"] {
            let batch = batch_from_payload(&answer(key, vec![song.clone(), video.clone(), wrapped.clone(), song.clone()]));
            let ids: Vec<&str> = batch.tracks.iter().map(|t| t["youtubeId"].as_str().unwrap()).collect();
            assert_eq!(ids, ["vid00000001", "vid00000002", "vid00000003"]);
            assert_eq!(batch.tracks[0]["album"], "Disco");
            assert_eq!(batch.tracks[1]["album"], "YouTube Music");
            assert_eq!(batch.tracks[0]["duration"], "3:21");
            assert_eq!(batch.token.as_deref(), Some("next-token"));
        }
        assert!(batch_from_payload(&json!({})).tracks.is_empty());
    }

    fn raw(from: usize, to: usize) -> Vec<Value> {
        (from..to).map(|n| json!({"id": format!("youtube-v{n}"), "youtubeId": format!("v{n}"), "title": "t", "artist": "a", "album": "b", "duration": "1:00", "source": "youtube", "accent": "#000"})).collect()
    }

    fn parsed(from: usize, to: usize) -> Vec<NativeTrackSnapshot> {
        raw(from, to).into_iter().map(|track| serde_json::from_value(track).unwrap()).collect()
    }

    fn numbers(queue: &[NativeTrackSnapshot]) -> Vec<usize> {
        queue.iter().map(|track| video(track)[1..].parse().unwrap()).collect()
    }

    /// A radio whose first block is playing: the window and the queue as the player has it.
    fn started() -> (Window, Vec<NativeTrackSnapshot>) {
        let mut window = Window::default();
        window.start(&raw(0, 50));
        (window, parsed(0, 50))
    }

    /// Reaches the last track with 50 new ones in reserve.
    fn turn(window: &mut Window, queue: &mut Vec<NativeTrackSnapshot>, from: usize) -> usize {
        window.offer(&raw(from, from + 50));
        let mut index = queue.len() - 1;
        let playing = video(&queue[index]).to_string();
        assert!(window.roll(queue, &mut index));
        assert_eq!(video(&queue[index]), playing, "the current track does not change");
        index
    }

    #[test]
    fn answers_repeat_each_other_and_only_new_tracks_are_kept() {
        let (mut window, _) = started();
        assert_eq!(window.offer(&raw(30, 80)), 30);
        assert_eq!(window.offer(&raw(30, 80)), 0);
    }

    #[test]
    fn asks_ahead_and_waits_for_the_last_track() {
        let (mut window, mut queue) = started();
        assert!(!window.wants_more(50, 38));
        assert!(window.wants_more(50, 39));
        window.offer(&raw(50, 70));
        assert!(window.wants_more(50, 45), "20 are not enough yet");
        assert!(!window.ready(50, 49, true));
        assert!(window.ready(50, 49, false), "nothing more on its way: take what there is");
        window.offer(&raw(70, 100));
        assert!(!window.wants_more(50, 49));
        assert!(window.ready(50, 49, true));
        assert!(!window.ready(50, 48, false));
        assert!(!window.roll(&mut queue, &mut 48));
        assert_eq!(queue.len(), 50);
    }

    #[test]
    fn keeps_three_blocks_and_the_queue_stops_growing() {
        let (mut window, mut queue) = started();
        assert_eq!(turn(&mut window, &mut queue, 50), 49);
        assert_eq!(turn(&mut window, &mut queue, 100), 99);
        assert_eq!(numbers(&queue), (0..150).collect::<Vec<_>>());
        // The fourth block: the first leaves, with 99 tracks still behind.
        assert_eq!(turn(&mut window, &mut queue, 150), 99);
        assert_eq!(numbers(&queue), (50..200).collect::<Vec<_>>());
        for n in 4..40 {
            turn(&mut window, &mut queue, n * 50);
            assert_eq!(queue.len(), 150);
        }
        assert!(window.recent.len() <= REMEMBER && window.known.len() <= REMEMBER && window.retired.len() <= REMEMBER);
    }

    #[test]
    fn what_left_does_not_come_back_soon_and_hand_picked_tracks_leave_with_their_block() {
        let (mut window, mut queue) = started();
        // Queued by hand in the first block, and again in the second.
        queue.insert(10, parsed(9000, 9001).remove(0));
        turn(&mut window, &mut queue, 50);
        queue.insert(70, parsed(9001, 9002).remove(0));
        turn(&mut window, &mut queue, 100);
        assert!(numbers(&queue).contains(&9000), "still among the kept blocks");
        turn(&mut window, &mut queue, 150);
        assert!(!numbers(&queue).contains(&9000));
        assert!(numbers(&queue).contains(&9001));
        assert_eq!(window.offer(&raw(0, 50)), 0);
    }

    #[test]
    fn a_late_copy_of_the_queue_neither_revives_nor_erases_a_block() {
        let (mut window, mut queue) = started();
        turn(&mut window, &mut queue, 50);
        turn(&mut window, &mut queue, 100);
        let before = queue.clone();
        turn(&mut window, &mut queue, 150);
        // The page still had the queue from before, and asks for track 120.
        let (mut late, mut index) = (before, 120i64);
        window.reconcile(&mut late, &mut index);
        assert_eq!(numbers(&late), numbers(&queue));
        assert_eq!(video(&late[index as usize]), "v120");
        // Picking one that had just left keeps it and what was before it, and adds the unseen block.
        let (mut old, mut at) = (parsed(0, 150), 10i64);
        window.reconcile(&mut old, &mut at);
        assert_eq!((video(&old[at as usize]), at), ("v10", 10));
        assert_eq!(numbers(&old), (0..200).collect::<Vec<_>>());
        // An up to date queue is left as it is, and so is one with none of this radio's blocks.
        let (mut same, mut here) = (queue.clone(), 5i64);
        window.reconcile(&mut same, &mut here);
        assert_eq!((numbers(&same), here), (numbers(&queue), 5));
        let mut other = parsed(9000, 9003);
        window.reconcile(&mut other, &mut 0);
        assert_eq!(numbers(&other), [9000, 9001, 9002]);
    }

    #[test]
    fn waits_longer_each_time_nothing_new_comes() {
        assert_eq!(retry_wait(1), RETRY_AFTER);
        assert_eq!(retry_wait(2), RETRY_AFTER * 2);
        assert_eq!(retry_wait(60), RETRY_AT_MOST);
    }

    #[test]
    fn a_seed_comes_from_a_radio_button_only() {
        let button = json!({"watchEndpoint": {"videoId": "vid00000001", "playlistId": "RDEMabc", "params": "wAEB"}});
        assert_eq!(RadioSeed::from_endpoint(Some(&button)).unwrap().playlist_id, "RDEMabc");
        let list = json!({"watchEndpoint": {"playlistId": "PLabc"}});
        assert!(RadioSeed::from_endpoint(Some(&list)).is_none());
        assert!(RadioSeed::from_endpoint(None).is_none());
    }
}
