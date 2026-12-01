//! The YouTube Music home feed (`FEmusic_home`) as the rows the app's Home shows: each carousel shelf
//! becomes a section with a title and its items (playlists, albums and mixes that open as playlists,
//! and single songs that play directly). The feed is personal (it goes with the session cookies), so it
//! is cached on disk: the Home shows the cached rows at once and refreshes them in the background.
//!
//! The parser keeps only what it understands: an item without an id or of an unknown kind is dropped,
//! never an error, so a change in the service's layout shrinks the feed instead of breaking the Home.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// How long a cached feed counts as fresh.
pub const FRESH_SECONDS: u64 = 3 * 60 * 60;
/// Continuation pages fetched after the first one (the home comes in pieces of a few shelves).
const CONTINUATIONS: usize = 2;
/// Sections and items kept, so a long feed stays light to cache and to render on a TV.
const MAX_SECTIONS: usize = 10;
const MAX_ITEMS: usize = 20;
const REFERER: &str = "https://music.youtube.com/";
const CACHE_FILE: &str = "youtube-home.json";

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HomeItem {
    /// `playlist` (also mixes), `album` or `song`.
    pub kind: String,
    /// `VL<list id>` for playlists and albums (opens with the playlist loader), the video id for songs.
    pub id: String,
    pub title: String,
    pub subtitle: String,
    pub cover: Option<String>,
    /// A song in the same shape as a playlist track, ready to play.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub track: Option<Value>,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HomeSection {
    pub title: String,
    pub items: Vec<HomeItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeFeed {
    pub sections: Vec<HomeSection>,
    /// Unix seconds of the fetch.
    pub fetched_at: u64,
    /// True when this is an older cached feed returned because a refresh failed.
    #[serde(default)]
    pub stale: bool,
}

pub(crate) fn text_runs(value: Option<&Value>) -> String {
    value
        .and_then(|v| v.get("runs"))
        .and_then(Value::as_array)
        .map(|runs| runs.iter().filter_map(|r| r.get("text").and_then(Value::as_str)).collect::<String>())
        .unwrap_or_default()
        .trim()
        .to_string()
}

pub(crate) fn last_thumbnail(value: Option<&Value>) -> Option<String> {
    value
        .and_then(Value::as_array)
        .and_then(|items| items.last())
        .and_then(|t| t.get("url"))
        .and_then(Value::as_str)
        .filter(|url| url.starts_with("https://"))
        .map(str::to_string)
}

pub(crate) fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

/// The list a card plays: its own playlist page, or the list its play button starts (albums carry an
/// `OLAK5uy_` list there, mixes an `RD…` list).
fn card_list_id(card: &Value) -> Option<String> {
    let browse = card.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(Value::as_str);
    if let Some(id) = browse.and_then(|b| b.strip_prefix("VL")) {
        return Some(id.to_string()).filter(|id| valid_id(id));
    }
    let play = card.pointer("/thumbnailOverlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint");
    play.and_then(|p| p.pointer("/watchPlaylistEndpoint/playlistId").or_else(|| p.pointer("/watchEndpoint/playlistId")))
        .or_else(|| card.pointer("/navigationEndpoint/watchPlaylistEndpoint/playlistId"))
        .or_else(|| card.pointer("/navigationEndpoint/watchEndpoint/playlistId"))
        .and_then(Value::as_str)
        .filter(|id| valid_id(id))
        .map(str::to_string)
}

/// A two-row card (playlists, albums, mixes and some songs).
pub(crate) fn card_item(card: &Value) -> Option<HomeItem> {
    let title = text_runs(card.get("title"));
    if title.is_empty() {
        return None;
    }
    let subtitle = text_runs(card.get("subtitle"));
    let cover = last_thumbnail(card.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails"));
    let browse = card.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(Value::as_str).unwrap_or("");
    // A card that opens a song (not a list) plays that song.
    if browse.is_empty() {
        if let Some(video) = card.pointer("/navigationEndpoint/watchEndpoint/videoId").and_then(Value::as_str).filter(|v| valid_id(v)) {
            let artist = card.pointer("/subtitle/runs/0/text").and_then(Value::as_str).unwrap_or("YouTube").to_string();
            let track = serde_json::json!({
                "id": format!("youtube-{video}"), "youtubeId": video, "title": title, "artist": artist,
                "album": "YouTube Music", "duration": "--:--", "coverUrl": cover, "source": "youtube", "accent": "#ff5f55"
            });
            return Some(HomeItem { kind: "song".into(), id: video.to_string(), title, subtitle, cover, track: Some(track) });
        }
    }
    // Artists, podcasts and other pages without a list to play are left out.
    if browse.starts_with("UC") || browse.starts_with("MPSP") {
        return None;
    }
    let list = card_list_id(card)?;
    let kind = if browse.starts_with("MPRE") || list.starts_with("OLAK5uy_") { "album" } else { "playlist" };
    Some(HomeItem { kind: kind.into(), id: format!("VL{list}"), title, subtitle, cover, track: None })
}

/// A list row (the "quick picks" songs), in the playlist track shape.
fn row_item(row_wrapper: &Value) -> Option<HomeItem> {
    let track = crate::playlist_tracks_from_payload(row_wrapper).into_iter().next()?;
    if track.get("unavailableReason").is_some() {
        return None;
    }
    let id = track.get("youtubeId").and_then(Value::as_str).filter(|v| valid_id(v))?.to_string();
    let title = track.get("title").and_then(Value::as_str).unwrap_or_default().to_string();
    let subtitle = track.get("artist").and_then(Value::as_str).unwrap_or_default().to_string();
    let cover = track.get("coverUrl").and_then(Value::as_str).map(str::to_string);
    Some(HomeItem { kind: "song".into(), id, title, subtitle, cover, track: Some(track) })
}

fn section_from_shelf(shelf: &Value) -> Option<HomeSection> {
    let title = text_runs(shelf.pointer("/header/musicCarouselShelfBasicHeaderRenderer/title"));
    if title.is_empty() {
        return None;
    }
    let mut items: Vec<HomeItem> = Vec::new();
    for entry in shelf.get("contents").and_then(Value::as_array).into_iter().flatten() {
        let item = if let Some(card) = entry.get("musicTwoRowItemRenderer") {
            card_item(card)
        } else if entry.get("musicResponsiveListItemRenderer").is_some() {
            row_item(entry)
        } else {
            None
        };
        if let Some(item) = item {
            if !items.iter().any(|seen| seen.id == item.id) {
                items.push(item);
            }
        }
        if items.len() >= MAX_ITEMS {
            break;
        }
    }
    (!items.is_empty()).then_some(HomeSection { title, items })
}

/// The carousel shelves of a home page or continuation, in document order.
pub fn sections_from_payload(payload: &Value) -> Vec<HomeSection> {
    fn visit(value: &Value, out: &mut Vec<HomeSection>) {
        match value {
            Value::Object(map) => {
                if let Some(shelf) = map.get("musicCarouselShelfRenderer") {
                    if let Some(section) = section_from_shelf(shelf) {
                        out.push(section);
                    }
                    return;
                }
                map.values().for_each(|child| visit(child, out));
            }
            Value::Array(items) => items.iter().for_each(|child| visit(child, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    visit(payload, &mut out);
    out
}

/// Adds sections not seen yet (same title), up to the section limit.
fn merge(into: &mut Vec<HomeSection>, more: Vec<HomeSection>) {
    for section in more {
        if into.len() >= MAX_SECTIONS {
            break;
        }
        if !into.iter().any(|s| s.title == section.title) {
            into.push(section);
        }
    }
}

async fn fetch(app: &tauri::AppHandle) -> Result<Vec<HomeSection>, String> {
    let session = crate::youtube_browse::BrowseSession::open(app).await?;
    let mut payload = session.browse("FEmusic_home", REFERER).await?;
    let mut sections = sections_from_payload(&payload);
    sections.truncate(MAX_SECTIONS);
    for _ in 0..CONTINUATIONS {
        if sections.len() >= MAX_SECTIONS {
            break;
        }
        let Some(token) = crate::youtube_browse::next_token(&payload) else { break };
        payload = session.continuation(&token, REFERER).await?;
        merge(&mut sections, sections_from_payload(&payload));
    }
    if sections.is_empty() {
        // Counts only, never text or ids: tells an empty answer apart from a page of another shape.
        eprintln!("VibeDeck home feed had no sections: shape={:?}", crate::youtube_browse::summarize(&payload));
    }
    Ok(sections)
}

fn cache_path(app: &tauri::AppHandle) -> Result<std::path::PathBuf, String> {
    use tauri::Manager;
    Ok(app.path().app_data_dir().map_err(|_| "home_directory_failed")?.join(CACHE_FILE))
}

fn read_cache(app: &tauri::AppHandle) -> Option<HomeFeed> {
    let bytes = std::fs::read(cache_path(app).ok()?).ok()?;
    serde_json::from_slice(&bytes).ok()
}

fn write_cache(app: &tauri::AppHandle, feed: &HomeFeed) -> Result<(), String> {
    let path = cache_path(app)?;
    let bytes = serde_json::to_vec(feed).map_err(|_| "home_cache_encode_failed")?;
    let temp = path.with_extension("json.tmp");
    std::fs::write(&temp, bytes).map_err(|_| "home_cache_write_failed")?;
    std::fs::rename(&temp, &path).map_err(|_| "home_cache_write_failed".to_string())
}

/// Whether a feed fetched at `fetched_at` is still fresh at `now`.
pub fn is_fresh(fetched_at: u64, now: u64) -> bool {
    now >= fetched_at && now - fetched_at < FRESH_SECONDS
}

/// The cached feed, without any request: what the Home shows the moment it opens.
#[tauri::command]
pub fn cached_youtube_home(app: tauri::AppHandle) -> Option<HomeFeed> {
    crate::youtube_plan::ensure(&app).ok()?;
    read_cache(&app)
}

/// The home feed: the cached one while fresh (unless `force`), otherwise fetched and cached. A failed
/// fetch falls back to the cached feed marked `stale`; with no cache it is an error.
#[tauri::command]
pub async fn load_youtube_home(app: tauri::AppHandle, force: bool) -> Result<HomeFeed, String> {
    crate::youtube_plan::ensure(&app)?;
    let now = crate::unix_now()? as u64;
    let cached = read_cache(&app);
    if !force {
        if let Some(feed) = cached.as_ref().filter(|feed| is_fresh(feed.fetched_at, now)) {
            return Ok(feed.clone());
        }
    }
    match fetch(&app).await {
        Ok(sections) if !sections.is_empty() => {
            let items: usize = sections.iter().map(|s| s.items.len()).sum();
            crate::write_native_log(&app, &format!("YouTube home feed loaded: {} sections, {items} items", sections.len()));
            let feed = HomeFeed { sections, fetched_at: now, stale: false };
            if let Err(code) = write_cache(&app, &feed) {
                crate::write_native_log(&app, &format!("YouTube home feed not cached ({code})"));
            }
            Ok(feed)
        }
        outcome => {
            let code = match outcome {
                Err(code) => code,
                _ => "home_feed_empty".to_string(),
            };
            crate::write_native_log(&app, &format!("YouTube home feed failed ({code})"));
            cached.map(|feed| HomeFeed { stale: true, ..feed }).ok_or(code)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn shelf(title: &str, contents: Value) -> Value {
        json!({"musicCarouselShelfRenderer": {
            "header": {"musicCarouselShelfBasicHeaderRenderer": {"title": {"runs": [{"text": title}]}}},
            "contents": contents
        }})
    }

    fn thumbs(url: &str) -> Value {
        json!({"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "https://small"}, {"url": url}]}}})
    }

    #[test]
    fn cards_become_playlists_albums_and_songs_and_artists_are_left_out() {
        let page = json!({"contents": {"sectionListRenderer": {"contents": [shelf("Mixes para você", json!([
            {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Foco"}]}, "subtitle": {"runs": [{"text": "Playlist"}, {"text": " • "}, {"text": "YouTube Music"}]},
                "thumbnailRenderer": thumbs("https://big"),
                "navigationEndpoint": {"browseEndpoint": {"browseId": "VLRDCLAK5uy_abc"}}}},
            {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Um Álbum"}]}, "subtitle": {"runs": [{"text": "Álbum"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "MPREb_album"}},
                "thumbnailOverlay": {"musicItemThumbnailOverlayRenderer": {"content": {"musicPlayButtonRenderer": {
                    "playNavigationEndpoint": {"watchPlaylistEndpoint": {"playlistId": "OLAK5uy_album"}}}}}}}},
            {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Um Vídeo"}]}, "subtitle": {"runs": [{"text": "Artista"}]},
                "navigationEndpoint": {"watchEndpoint": {"videoId": "vid00000001"}}}},
            {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Um Artista"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "UCartist"}}}},
            {"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "Sem link"}]}}}
        ]))]}}});
        let sections = sections_from_payload(&page);
        assert_eq!(sections.len(), 1);
        let items = &sections[0].items;
        assert_eq!(sections[0].title, "Mixes para você");
        assert_eq!(items.iter().map(|i| (i.kind.as_str(), i.id.as_str())).collect::<Vec<_>>(), vec![
            ("playlist", "VLRDCLAK5uy_abc"), ("album", "VLOLAK5uy_album"), ("song", "vid00000001")
        ]);
        assert_eq!(items[0].subtitle, "Playlist • YouTube Music");
        assert_eq!(items[0].cover.as_deref(), Some("https://big"));
        assert_eq!(items[2].track.as_ref().unwrap()["youtubeId"], "vid00000001");
    }

    #[test]
    fn quick_pick_rows_become_playable_songs() {
        let row = |id: &str, title: &str| json!({"musicResponsiveListItemRenderer": {
            "playlistItemData": {"videoId": id},
            "flexColumns": [
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": title}]}}},
                {"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Artista"}]}}}
            ],
            "thumbnail": thumbs("https://cover")
        }});
        let page = json!([shelf("Seleção rápida", json!([row("vid00000001", "Primeira"), row("vid00000001", "Repetida"), row("vid00000002", "Segunda")]))]);
        let items = &sections_from_payload(&page)[0].items;
        assert_eq!(items.len(), 2);
        assert_eq!((items[0].kind.as_str(), items[0].title.as_str(), items[0].subtitle.as_str()), ("song", "Primeira", "Artista"));
        assert_eq!(items[0].track.as_ref().unwrap()["source"], "youtube");
    }

    #[test]
    fn shelves_without_a_title_or_usable_items_are_dropped() {
        let page = json!([
            shelf("", json!([{"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "X"}]}, "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPL1"}}}}])),
            shelf("Só artistas", json!([{"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "A"}]}, "navigationEndpoint": {"browseEndpoint": {"browseId": "UC1"}}}}])),
            shelf("Vazia", json!([]))
        ]);
        assert!(sections_from_payload(&page).is_empty());
    }

    #[test]
    fn merging_skips_repeated_titles_and_stops_at_the_limit() {
        let section = |t: &str| HomeSection { title: t.into(), items: vec![] };
        let mut sections = vec![section("A")];
        merge(&mut sections, vec![section("A"), section("B")]);
        assert_eq!(sections.iter().map(|s| s.title.as_str()).collect::<Vec<_>>(), vec!["A", "B"]);
        merge(&mut sections, (0..20).map(|i| section(&i.to_string())).collect());
        assert_eq!(sections.len(), MAX_SECTIONS);
    }

    #[test]
    fn a_feed_is_fresh_for_three_hours() {
        assert!(is_fresh(1_000, 1_000 + FRESH_SECONDS - 1));
        assert!(!is_fresh(1_000, 1_000 + FRESH_SECONDS));
        assert!(!is_fresh(2_000, 1_000));
    }
}
