//! What the cache holds and why (D-019). The index is the one record the worker keeps: for each track
//! its format, size, progress, and the playlists that keep it saved. A track stays on the device
//! while at least one playlist with downloads turned on holds it; releasing the last holder is what
//! makes its file deletable.
//!
//! The index is derived data. If its file is missing or damaged the cache starts empty, and the
//! worker rebuilds it from the playlists that have downloads on.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io;
use std::path::Path;

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const VERSION: u32 = 1;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    /// Wanted, not started (or not resolved yet).
    Queued,
    /// A partial file exists and the worker is, or will be, filling it.
    Downloading,
    /// Every byte is on disk and the player may read it.
    Complete,
    /// The last attempt failed; the worker retries later.
    Failed,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub video_id: String,
    /// The format chosen when the track was resolved; the player must use the same one to read it.
    pub itag: Option<u32>,
    /// The audio size in bytes (the stream's `clen`), known after the first resolve.
    pub clen: Option<u64>,
    /// Audio bytes safely on disk (whole blocks while downloading, `clen` when complete).
    pub bytes: u64,
    /// How loud YouTube says the track is, in hundredths of a dB (the player's `loudnessDb`), so the saved
    /// copy gets the same gain as the streamed one. Whole numbers keep `Entry` comparable.
    #[serde(default)]
    pub loudness_cdb: Option<i32>,
    pub state: State,
    /// The playlists that keep this track saved.
    pub holders: BTreeSet<String>,
}

impl Entry {
    fn new(video_id: &str) -> Self {
        Self { video_id: video_id.to_string(), itag: None, clen: None, bytes: 0, loudness_cdb: None, state: State::Queued, holders: BTreeSet::new() }
    }
}

/// What changed for a playlist when its track list was reconciled.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct Reconciled {
    /// Tracks that now need to be fetched (new, or not complete).
    pub wanted: Vec<String>,
    /// Entries nobody holds any more: their files can be deleted.
    pub released: Vec<Entry>,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Index {
    version: u32,
    entries: BTreeMap<String, Entry>,
    /// The playlists with downloads on, each with the unix time its track list was last reconciled
    /// (0 = never). This is the user's choice, kept here so the interface does not have to.
    #[serde(default)]
    playlists: BTreeMap<String, u64>,
    /// Download only on a network that is not metered (Wi-Fi): the user's choice, kept here.
    #[serde(default)]
    wifi_only: bool,
}

/// The name of a track's file, without the extension: a hash, so the folder reveals no track ids.
pub fn file_stem(video_id: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(b"vibedeck-track-file-v1");
    hasher.update(video_id.as_bytes());
    hasher.finalize().iter().take(12).map(|b| format!("{b:02x}")).collect()
}

impl Index {
    pub fn new() -> Self {
        Self { version: VERSION, entries: BTreeMap::new(), playlists: BTreeMap::new(), wifi_only: false }
    }

    /// Turns downloads on for a playlist. Keeps the time of its last reconciliation if it was on.
    pub fn wifi_only(&self) -> bool {
        self.wifi_only
    }

    pub fn set_wifi_only(&mut self, on: bool) {
        self.wifi_only = on;
    }

    pub fn enable_playlist(&mut self, playlist: &str) {
        self.playlists.entry(playlist.to_string()).or_insert(0);
    }

    pub fn is_enabled(&self, playlist: &str) -> bool {
        self.playlists.contains_key(playlist)
    }

    /// The playlists with downloads on and when each was last reconciled.
    pub fn enabled_playlists(&self) -> Vec<(String, u64)> {
        self.playlists.iter().map(|(id, at)| (id.clone(), *at)).collect()
    }

    pub fn mark_listed(&mut self, playlist: &str, now: u64) {
        if let Some(at) = self.playlists.get_mut(playlist) {
            *at = now;
        }
    }

    /// Reads the index; a missing, unreadable or newer file gives an empty one.
    pub fn load(path: &Path) -> Self {
        let Ok(text) = fs::read_to_string(path) else { return Self::new() };
        match serde_json::from_str::<Index>(&text) {
            Ok(index) if index.version == VERSION => index,
            _ => Self::new(),
        }
    }

    /// Writes through a temporary file and a rename, so a crash leaves the old index or the new one.
    pub fn save(&self, path: &Path) -> io::Result<()> {
        let temporary = path.with_extension("tmp");
        fs::write(&temporary, serde_json::to_vec(self).map_err(io::Error::other)?)?;
        fs::rename(&temporary, path)
    }

    pub fn get(&self, video_id: &str) -> Option<&Entry> {
        self.entries.get(video_id)
    }

    pub fn entries(&self) -> impl Iterator<Item = &Entry> {
        self.entries.values()
    }

    /// Makes `playlist` hold exactly `videos` (its current track list). New tracks are created as
    /// queued; tracks it no longer lists lose this holder, and those left with none are removed.
    pub fn reconcile_playlist(&mut self, playlist: &str, videos: &[String]) -> Reconciled {
        let keep: BTreeSet<&str> = videos.iter().map(String::as_str).collect();
        let mut result = Reconciled::default();
        for video in videos {
            let entry = self.entries.entry(video.clone()).or_insert_with(|| Entry::new(video));
            entry.holders.insert(playlist.to_string());
            if entry.state != State::Complete && !result.wanted.contains(video) {
                result.wanted.push(video.clone());
            }
        }
        let stale: Vec<String> = self
            .entries
            .values()
            .filter(|e| e.holders.contains(playlist) && !keep.contains(e.video_id.as_str()))
            .map(|e| e.video_id.clone())
            .collect();
        for video in stale {
            if let Some(entry) = self.entries.get_mut(&video) {
                entry.holders.remove(playlist);
                if entry.holders.is_empty() {
                    if let Some(gone) = self.entries.remove(&video) {
                        result.released.push(gone);
                    }
                }
            }
        }
        result
    }

    /// Turning downloads off for a playlist: it holds nothing any more.
    pub fn release_playlist(&mut self, playlist: &str) -> Vec<Entry> {
        self.playlists.remove(playlist);
        self.reconcile_playlist(playlist, &[]).released
    }

    /// Keeps the loudness the resolve reported (none leaves what was known).
    pub fn set_loudness(&mut self, video_id: &str, loudness_db: Option<f32>) {
        let Some(db) = loudness_db.filter(|db| db.is_finite()) else { return };
        if let Some(entry) = self.entries.get_mut(video_id) {
            entry.loudness_cdb = Some((db * 100.0).round() as i32);
        }
    }

    /// Records what resolving the track found. A different size or format means the partial file
    /// belongs to another stream: progress starts over and `true` tells the caller to delete it.
    pub fn resolved(&mut self, video_id: &str, itag: u32, clen: u64) -> bool {
        let Some(entry) = self.entries.get_mut(video_id) else { return false };
        let changed = entry.itag.is_some_and(|i| i != itag) || entry.clen.is_some_and(|c| c != clen);
        if changed {
            entry.bytes = 0;
        }
        entry.itag = Some(itag);
        entry.clen = Some(clen);
        if entry.state != State::Complete || changed {
            entry.state = State::Downloading;
        }
        changed
    }

    pub fn progress(&mut self, video_id: &str, bytes: u64) {
        if let Some(entry) = self.entries.get_mut(video_id) {
            entry.bytes = entry.clen.map_or(bytes, |c| bytes.min(c));
            entry.state = State::Downloading;
        }
    }

    pub fn complete(&mut self, video_id: &str) {
        if let Some(entry) = self.entries.get_mut(video_id) {
            if let Some(clen) = entry.clen {
                entry.bytes = clen;
                entry.state = State::Complete;
            }
        }
    }

    pub fn fail(&mut self, video_id: &str) {
        if let Some(entry) = self.entries.get_mut(video_id) {
            entry.state = State::Failed;
        }
    }

    /// Bytes on disk for everything in the cache, partial files included.
    pub fn total_bytes(&self) -> u64 {
        self.entries.values().map(|e| e.bytes).sum()
    }

    /// Bytes each playlist keeps saved. A track shared by two playlists counts for both, so the
    /// figures can add up to more than [`Index::total_bytes`].
    pub fn bytes_by_playlist(&self) -> BTreeMap<String, u64> {
        let mut usage: BTreeMap<String, u64> = BTreeMap::new();
        for entry in self.entries.values() {
            for holder in &entry.holders {
                *usage.entry(holder.clone()).or_default() += entry.bytes;
            }
        }
        usage
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_loudness_is_kept_with_the_track_and_an_unknown_one_changes_nothing() {
        let mut index = Index::default();
        index.reconcile_playlist("p1", &ids(&["a"]));
        index.set_loudness("a", Some(-16.22));
        assert_eq!(index.get("a").unwrap().loudness_cdb, Some(-1622));
        index.set_loudness("a", None);
        index.set_loudness("a", Some(f32::NAN));
        index.set_loudness("missing", Some(1.0));
        assert_eq!(index.get("a").unwrap().loudness_cdb, Some(-1622), "no news keeps what was known");
        let old: Entry = serde_json::from_str(r#"{"videoId":"a","itag":140,"clen":1,"bytes":1,"state":"complete","holders":[]}"#).unwrap();
        assert_eq!(old.loudness_cdb, None, "an entry saved before this field still loads");
    }

    fn ids(list: &[&str]) -> Vec<String> {
        list.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_playlist_with_downloads_on_queues_its_tracks() {
        let mut index = Index::new();
        let result = index.reconcile_playlist("p1", &ids(&["a", "b"]));
        assert_eq!(result.wanted, ids(&["a", "b"]));
        assert!(result.released.is_empty());
        assert_eq!(index.get("a").unwrap().state, State::Queued);
        assert!(index.get("a").unwrap().holders.contains("p1"));
    }

    #[test]
    fn a_shared_track_stays_until_the_last_playlist_lets_go() {
        let mut index = Index::new();
        index.reconcile_playlist("p1", &ids(&["a", "b"]));
        index.reconcile_playlist("p2", &ids(&["b", "c"]));
        let released = index.release_playlist("p1");
        assert_eq!(released.iter().map(|e| e.video_id.as_str()).collect::<Vec<_>>(), vec!["a"]);
        assert!(index.get("b").unwrap().holders.contains("p2"), "b is still kept by p2");
        assert!(!index.get("b").unwrap().holders.contains("p1"));
        let released = index.release_playlist("p2");
        let mut gone: Vec<_> = released.iter().map(|e| e.video_id.clone()).collect();
        gone.sort();
        assert_eq!(gone, ids(&["b", "c"]));
        assert_eq!(index.entries().count(), 0);
    }

    #[test]
    fn reconciling_follows_the_cloud_list() {
        let mut index = Index::new();
        index.reconcile_playlist("p1", &ids(&["a", "b"]));
        index.resolved("a", 140, 1000);
        index.complete("a");
        let result = index.reconcile_playlist("p1", &ids(&["a", "c"]));
        assert_eq!(result.wanted, ids(&["c"]), "a is already complete");
        assert_eq!(result.released.len(), 1);
        assert_eq!(result.released[0].video_id, "b");
    }

    #[test]
    fn a_changed_stream_discards_the_partial_progress() {
        let mut index = Index::new();
        index.reconcile_playlist("p1", &ids(&["a"]));
        assert!(!index.resolved("a", 140, 1000));
        index.progress("a", 400);
        assert!(!index.resolved("a", 140, 1000), "same stream keeps its progress");
        assert_eq!(index.get("a").unwrap().bytes, 400);
        assert!(index.resolved("a", 140, 1200), "other size");
        assert_eq!(index.get("a").unwrap().bytes, 0);
        assert!(index.resolved("a", 251, 1200), "other format");
    }

    #[test]
    fn complete_needs_a_known_size_and_progress_is_capped() {
        let mut index = Index::new();
        index.reconcile_playlist("p1", &ids(&["a"]));
        index.complete("a");
        assert_eq!(index.get("a").unwrap().state, State::Queued, "nothing resolved yet");
        index.resolved("a", 140, 1000);
        index.progress("a", 5000);
        assert_eq!(index.get("a").unwrap().bytes, 1000);
        index.complete("a");
        assert_eq!(index.get("a").unwrap().state, State::Complete);
    }

    #[test]
    fn usage_is_counted_per_playlist_and_in_total() {
        let mut index = Index::new();
        index.reconcile_playlist("p1", &ids(&["a", "b"]));
        index.reconcile_playlist("p2", &ids(&["b"]));
        index.resolved("a", 140, 100);
        index.complete("a");
        index.resolved("b", 140, 50);
        index.complete("b");
        let usage = index.bytes_by_playlist();
        assert_eq!(usage["p1"], 150);
        assert_eq!(usage["p2"], 50);
        assert_eq!(index.total_bytes(), 150, "the shared track is stored once");
    }

    #[test]
    fn the_index_survives_a_restart_and_a_damaged_file_starts_empty() {
        let path = std::env::temp_dir().join(format!("vibedeck-index-{}.json", std::process::id()));
        let mut index = Index::new();
        index.reconcile_playlist("p1", &ids(&["a"]));
        index.resolved("a", 140, 10);
        index.save(&path).unwrap();
        let loaded = Index::load(&path);
        assert_eq!(loaded.get("a"), index.get("a"));
        fs::write(&path, b"{ not json").unwrap();
        assert_eq!(Index::load(&path).entries().count(), 0);
        let _ = fs::remove_file(&path);
        assert_eq!(Index::load(&path).entries().count(), 0, "missing file");
    }

    #[test]
    fn the_choice_of_playlists_is_kept_with_when_each_was_listed() {
        let path = std::env::temp_dir().join(format!("vibedeck-index-choice-{}.json", std::process::id()));
        let mut index = Index::new();
        index.enable_playlist("p1");
        index.enable_playlist("p2");
        index.mark_listed("p1", 1000);
        index.mark_listed("other", 5);
        index.enable_playlist("p1");
        assert_eq!(index.enabled_playlists(), vec![("p1".to_string(), 1000), ("p2".to_string(), 0)]);
        index.save(&path).unwrap();
        let loaded = Index::load(&path);
        assert!(loaded.is_enabled("p1") && loaded.is_enabled("p2") && !loaded.is_enabled("other"));
        index.release_playlist("p1");
        assert!(!index.is_enabled("p1"));
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn an_index_written_before_the_choice_was_kept_still_loads() {
        let path = std::env::temp_dir().join(format!("vibedeck-index-old-{}.json", std::process::id()));
        fs::write(&path, br#"{"version":1,"entries":{}}"#).unwrap();
        let index = Index::load(&path);
        assert!(index.enabled_playlists().is_empty());
        let _ = fs::remove_file(&path);
    }

    #[test]
    fn file_names_hide_the_track_id() {
        let stem = file_stem("dQw4w9WgXcQ");
        assert_eq!(stem.len(), 24);
        assert!(!stem.contains("dQw4"));
        assert_eq!(stem, file_stem("dQw4w9WgXcQ"));
        assert_ne!(stem, file_stem("other"));
    }
}
