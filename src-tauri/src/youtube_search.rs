//! YouTube Music search as sections the app shows: the top result, songs, albums and playlists. A
//! search without a filter brings only a few songs per shelf, so the songs come from a second search
//! with the "songs" filter. Each shelf also carries the filter of its own "see more" search.
//!
//! Like the home feed, the parser keeps only what it understands: podcasts, episodes, profiles and items
//! without an id are dropped, so a change in the service's layout shrinks the results instead of failing.

use crate::youtube_home::{last_thumbnail, text_runs, valid_id, HomeItem};
use serde::Serialize;
use serde_json::Value;

const REFERER: &str = "https://music.youtube.com/search";
/// Items kept per section.
const MAX_ITEMS: usize = 30;
/// Words YouTube puts before the artist to say what an item is ("Música • Artist • Album").
const TYPE_WORDS: [&str; 12] = ["Música", "Vídeo", "Song", "Video", "Álbum", "Album", "Single", "EP", "Playlist", "Episódio", "Artista", "Artist"];
/// Artists kept in the plain results: enough to tell namesakes apart without pushing the rest away.
const MAX_ARTISTS: usize = 12;

#[derive(Clone, Debug, Serialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct SearchSection {
    pub title: String,
    /// `songs`, `artists`, `albums` or `playlists`: how the interface shows the section.
    pub kind: String,
    pub items: Vec<HomeItem>,
    /// The filter of this section's own search, for "see more".
    pub more_params: Option<String>,
}

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub top: Option<HomeItem>,
    pub sections: Vec<SearchSection>,
}

fn is_duration(text: &str) -> bool {
    !text.is_empty() && text.split(':').count() >= 2 && text.split(':').all(|part| !part.is_empty() && part.bytes().all(|b| b.is_ascii_digit()))
}

/// The meaningful texts of a second line (a `{runs}` text): no separators, no type word, no duration.
fn details(runs: Option<&Value>) -> (Vec<String>, Option<String>) {
    // Fields are split by the " • " runs only: several artists come as runs of one field ("A", " e ", "B").
    let mut fields = vec![String::new()];
    for text in runs.and_then(|text| text.get("runs")).and_then(Value::as_array).into_iter().flatten().filter_map(|r| r.get("text").and_then(Value::as_str)) {
        if text.trim() == "•" {
            fields.push(String::new());
        } else if let Some(field) = fields.last_mut() {
            field.push_str(text);
        }
    }
    let mut words = Vec::new();
    let mut duration = None;
    for field in fields {
        let field = field.trim();
        if field.is_empty() || TYPE_WORDS.contains(&field) {
            continue;
        }
        if is_duration(field) {
            duration = Some(field.to_string());
        } else {
            words.push(field.to_string());
        }
    }
    (words, duration)
}

fn play_endpoint(item: &Value) -> Option<&Value> {
    item.pointer("/overlay/musicItemThumbnailOverlayRenderer/content/musicPlayButtonRenderer/playNavigationEndpoint")
}

fn song_item(video: &str, title: String, line: Option<&Value>, fixed: Option<&str>, cover: Option<String>) -> HomeItem {
    let (words, duration) = details(line);
    let artist = words.first().cloned().unwrap_or_else(|| "YouTube".into());
    let album = words.get(1).cloned().unwrap_or_else(|| "YouTube Music".into());
    let duration = fixed.map(str::to_string).or(duration).unwrap_or_else(|| "--:--".into());
    let track = serde_json::json!({
        "id": format!("youtube-{video}"), "youtubeId": video, "title": title, "artist": artist, "album": album,
        "duration": duration, "coverUrl": cover, "source": "youtube", "accent": "#ff5f55"
    });
    let subtitle = words.join(" • ");
    HomeItem { kind: "song".into(), id: video.to_string(), title, subtitle, cover, track: Some(track) }
}

/// The list an album or playlist plays: its own page, or the list its play button starts.
fn list_id(browse: &str, play: Option<&Value>) -> Option<String> {
    if let Some(id) = browse.strip_prefix("VL") {
        return Some(id.to_string()).filter(|id| valid_id(id));
    }
    play.and_then(|p| p.pointer("/watchPlaylistEndpoint/playlistId").or_else(|| p.pointer("/watchEndpoint/playlistId")))
        .and_then(Value::as_str)
        .filter(|id| valid_id(id))
        .map(str::to_string)
}

/// One row of a search shelf.
fn list_item(row: &Value) -> Option<HomeItem> {
    let column = |n: usize| row.pointer(&format!("/flexColumns/{n}/musicResponsiveListItemFlexColumnRenderer/text"));
    let title = text_runs(column(0));
    if title.is_empty() || row.get("musicItemRendererDisplayPolicy").and_then(Value::as_str).is_some_and(|p| p.contains("GREY_OUT")) {
        return None;
    }
    let cover = last_thumbnail(row.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails"));
    let browse = row.pointer("/navigationEndpoint/browseEndpoint/browseId").and_then(Value::as_str).unwrap_or("");
    if browse.is_empty() {
        let video = row
            .pointer("/playlistItemData/videoId")
            .or_else(|| play_endpoint(row).and_then(|p| p.pointer("/watchEndpoint/videoId")))
            .and_then(Value::as_str)
            .filter(|v| valid_id(v))?;
        let fixed = row.pointer("/fixedColumns/0/musicResponsiveListItemFixedColumnRenderer/text/runs/0/text").and_then(Value::as_str);
        return Some(song_item(video, title, column(1), fixed, cover));
    }
    if let Some(id) = crate::youtube_artist::artist_link(row.get("navigationEndpoint")) {
        let (words, _) = details(column(1));
        return Some(HomeItem { kind: "artist".into(), id: id.to_string(), title, subtitle: words.join(" • "), cover, track: None });
    }
    if !(browse.starts_with("VL") || browse.starts_with("MPRE")) {
        return None; // podcasts, profiles
    }
    let list = list_id(browse, play_endpoint(row))?;
    let kind = if browse.starts_with("MPRE") || list.starts_with("OLAK5uy_") { "album" } else { "playlist" };
    let (words, _) = details(column(1));
    Some(HomeItem { kind: kind.into(), id: format!("VL{list}"), title, subtitle: words.join(" • "), cover, track: None })
}

/// What can share a section: albums and playlists are shown the same way, songs and artists are not.
fn family(item: &HomeItem) -> &'static str {
    match item.kind.as_str() {
        "song" => "song",
        "artist" => "artist",
        _ => "list",
    }
}

fn kind_of(items: &[HomeItem]) -> &'static str {
    if items.iter().any(|i| i.kind == "song") {
        "songs"
    } else if items.iter().all(|i| i.kind == "artist") {
        "artists"
    } else if items.iter().all(|i| i.kind == "album") {
        "albums"
    } else {
        "playlists"
    }
}

fn section_from_items(title: String, mut items: Vec<HomeItem>, more_params: Option<String>) -> Option<SearchSection> {
    let kind = kind_of(&items);
    // A section is one kind: songs with songs, artists with artists, lists with lists.
    let wanted = match kind {
        "songs" => "song",
        "artists" => "artist",
        _ => "list",
    };
    items.retain(|i| family(i) == wanted);
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| seen.insert(i.id.clone()));
    items.truncate(MAX_ITEMS);
    (!items.is_empty() && !title.is_empty()).then(|| SearchSection { title, kind: kind.into(), items, more_params })
}

fn shelf_rows(shelf: &Value) -> Vec<HomeItem> {
    shelf
        .get("contents")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|entry| entry.get("musicResponsiveListItemRenderer"))
        .filter_map(list_item)
        .collect()
}

/// The top result card ("Melhor resultado"), when it is something the app can play or open.
fn top_item(card: &Value) -> Option<HomeItem> {
    let title = text_runs(card.get("title"));
    if title.is_empty() {
        return None;
    }
    let cover = last_thumbnail(card.pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails"));
    let link = card.pointer("/title/runs/0/navigationEndpoint");
    if let Some(video) = link.and_then(|l| l.pointer("/watchEndpoint/videoId")).and_then(Value::as_str).filter(|v| valid_id(v)) {
        return Some(song_item(video, title, card.get("subtitle"), None, cover));
    }
    let browse = link.and_then(|l| l.pointer("/browseEndpoint/browseId")).and_then(Value::as_str).unwrap_or("");
    if let Some(id) = crate::youtube_artist::artist_link(link) {
        let (words, _) = details(card.get("subtitle"));
        return Some(HomeItem { kind: "artist".into(), id: id.to_string(), title, subtitle: words.join(" • "), cover, track: None });
    }
    if !(browse.starts_with("VL") || browse.starts_with("MPRE")) {
        return None;
    }
    // The card's play button starts the album's list.
    fn find_list(v: &Value) -> Option<&str> {
        match v {
            Value::Object(m) => m.get("watchPlaylistEndpoint").and_then(|w| w.get("playlistId")).and_then(Value::as_str).or_else(|| m.values().find_map(find_list)),
            Value::Array(a) => a.iter().find_map(find_list),
            _ => None,
        }
    }
    let list = browse.strip_prefix("VL").map(str::to_string).or_else(|| find_list(card).map(str::to_string)).filter(|id| valid_id(id))?;
    let kind = if browse.starts_with("MPRE") || list.starts_with("OLAK5uy_") { "album" } else { "playlist" };
    let (words, _) = details(card.get("subtitle"));
    Some(HomeItem { kind: kind.into(), id: format!("VL{list}"), title, subtitle: words.join(" • "), cover, track: None })
}

/// The sections of a search without a filter. The service has shown results two ways: titled shelves
/// ("Músicas", "Álbuns"...) and, now, one flat list that mixes every kind, each item in a block of its own.
/// Shelves are kept as they come; the loose items of the flat list are grouped by kind. The filter chips
/// at the top ("Álbuns", "Playlists da comunidade"...) give the grouped sections their "see more".
pub fn results_from_payload(payload: &Value) -> SearchResults {
    struct Found {
        results: SearchResults,
        loose: Vec<HomeItem>,
        chips: Vec<(String, String)>,
    }
    fn visit(value: &Value, out: &mut Found) {
        match value {
            Value::Object(map) => {
                if let Some(card) = map.get("musicCardShelfRenderer") {
                    if out.results.top.is_none() {
                        out.results.top = top_item(card);
                    }
                    return;
                }
                if let Some(shelf) = map.get("musicShelfRenderer") {
                    let more = shelf.pointer("/bottomEndpoint/searchEndpoint/params").and_then(Value::as_str).map(str::to_string);
                    if let Some(section) = section_from_items(text_runs(shelf.get("title")), shelf_rows(shelf), more) {
                        out.results.sections.push(section);
                    }
                    return;
                }
                if let Some(row) = map.get("musicResponsiveListItemRenderer") {
                    if let Some(item) = list_item(row) {
                        out.loose.push(item);
                    }
                    return;
                }
                if let Some(chip) = map.get("chipCloudChipRenderer") {
                    let label = text_runs(chip.get("text"));
                    if let Some(params) = chip.pointer("/navigationEndpoint/searchEndpoint/params").and_then(Value::as_str) {
                        out.chips.push((label, params.to_string()));
                    }
                    return;
                }
                map.values().for_each(|child| visit(child, out));
            }
            Value::Array(items) => items.iter().for_each(|child| visit(child, out)),
            _ => {}
        }
    }
    let mut found = Found { results: SearchResults::default(), loose: Vec::new(), chips: Vec::new() };
    visit(payload, &mut found);
    let chip = |words: &[&str]| {
        found.chips.iter().find(|(label, _)| words.iter().any(|w| label.contains(w))).map(|(_, params)| params.clone())
    };
    let groups = [
        ("songs", "Músicas", "song", chip(&["Músicas", "Songs"])),
        ("artists", "Artistas", "artist", chip(&["Artistas", "Artists"])),
        ("albums", "Álbuns", "album", chip(&["Álbu", "Album"])),
        ("playlists", "Playlists", "playlist", chip(&["Playlists da comunidade", "Community playlists", "Playlist"])),
    ];
    for (kind, title, item_kind, more) in groups {
        if found.results.sections.iter().any(|s| s.kind == kind) {
            continue;
        }
        let items: Vec<HomeItem> = found.loose.iter().filter(|i| i.kind == item_kind).cloned().collect();
        if let Some(section) = section_from_items(title.to_string(), items, more) {
            found.results.sections.push(section);
        }
    }
    found.results
}

/// Every row of a filtered search (one shelf, or its continuation), in order.
pub fn rows_from_payload(payload: &Value) -> Vec<HomeItem> {
    fn visit(value: &Value, out: &mut Vec<HomeItem>) {
        match value {
            Value::Object(map) => {
                if let Some(row) = map.get("musicResponsiveListItemRenderer") {
                    if let Some(item) = list_item(row) {
                        out.push(item);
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

fn friendly(code: &str) -> String {
    if code == crate::youtube_plan::REFUSAL {
        crate::youtube_plan::REFUSAL_MESSAGE.into()
    } else if code.contains("missing_auth") || code.contains("session") {
        "Conecte o YouTube Music para buscar.".into()
    } else {
        "Não foi possível buscar no YouTube Music agora.".into()
    }
}

/// Search with every kind of result: the top result, albums and playlists from the plain search, and up
/// to 30 songs from the "songs" search (which also gives the songs section its "see more").
#[tauri::command]
pub async fn search_youtube_sections(app: tauri::AppHandle, query: String) -> Result<SearchResults, String> {
    let session = crate::youtube_browse::BrowseSession::open(&app).await.map_err(|code| friendly(&code))?;
    let plain = session.search(&query, None).await.map_err(|code| {
        crate::write_native_log(&app, &format!("YouTube search failed ({code})"));
        friendly(&code)
    })?;
    let mut results = results_from_payload(&plain);
    // The songs come from the songs search: the plain one has only a few.
    if let Ok(songs) = session.search(&query, Some(crate::youtube_browse::SONGS_FILTER)).await {
        let rows = rows_from_payload(&songs);
        let at = results.sections.iter().position(|s| s.kind == "songs");
        let title = at.map(|i| results.sections[i].title.clone()).unwrap_or_else(|| "Músicas".into());
        if let Some(section) = section_from_items(title, rows, Some(crate::youtube_browse::SONGS_FILTER.into())) {
            match at {
                Some(i) => results.sections[i] = section,
                None => results.sections.insert(0, section),
            }
        }
    }
    add_artists(&session, &query, &mut results).await;
    let counts: Vec<String> = results.sections.iter().map(|s| format!("{}:{}", s.kind, s.items.len())).collect();
    crate::write_native_log(&app, &format!("YouTube search sections: top={}, {}", results.top.is_some(), counts.join(", ")));
    Ok(results)
}

/// The artists matching the query come from the artists search (the plain one shows one or two), after the songs.
async fn add_artists(session: &crate::youtube_browse::BrowseSession, query: &str, results: &mut SearchResults) {
    let filter = crate::youtube_browse::ARTISTS_FILTER;
    let Ok(payload) = session.search(query, Some(filter)).await else { return };
    let mut rows = rows_from_payload(&payload);
    rows.retain(|i| i.kind == "artist");
    rows.truncate(MAX_ARTISTS);
    let at = results.sections.iter().position(|s| s.kind == "artists");
    let title = at.map(|i| results.sections[i].title.clone()).unwrap_or_else(|| "Artistas".into());
    let Some(section) = section_from_items(title, rows, None) else { return };
    match at {
        Some(i) => results.sections[i] = section,
        None => {
            let after_songs = results.sections.iter().position(|s| s.kind == "songs").map_or(0, |i| i + 1);
            results.sections.insert(after_songs, section);
        }
    }
}

/// "See more" of one section: its filtered search, with one more page.
#[tauri::command]
pub async fn search_youtube_more(app: tauri::AppHandle, query: String, params: String) -> Result<Vec<HomeItem>, String> {
    let session = crate::youtube_browse::BrowseSession::open(&app).await.map_err(|code| friendly(&code))?;
    let first = session.search(&query, Some(&params)).await.map_err(|code| {
        crate::write_native_log(&app, &format!("YouTube search (more) failed ({code})"));
        friendly(&code)
    })?;
    let mut items = rows_from_payload(&first);
    if let Some(token) = crate::youtube_browse::next_token(&first) {
        if let Ok(next) = session.continuation(&token, REFERER).await {
            items.extend(rows_from_payload(&next));
        }
    }
    let first_family = items.first().map(family);
    let mut seen = std::collections::HashSet::new();
    items.retain(|i| Some(family(i)) == first_family && seen.insert(i.id.clone()));
    items.truncate(60);
    Ok(items)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn runs(texts: &[&str]) -> Value {
        json!({"runs": texts.iter().map(|t| json!({"text": t})).collect::<Vec<_>>()})
    }
    fn col(texts: &[&str]) -> Value {
        json!({"musicResponsiveListItemFlexColumnRenderer": {"text": runs(texts)}})
    }
    fn song_row(id: &str, title: &str, line: &[&str]) -> Value {
        json!({"musicResponsiveListItemRenderer": {
            "flexColumns": [col(&[title]), col(line)],
            "playlistItemData": {"videoId": id},
            "thumbnail": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "https://c"}]}}}
        }})
    }
    fn list_row(browse: &str, title: &str, line: &[&str], play_list: Option<&str>) -> Value {
        let mut row = json!({"musicResponsiveListItemRenderer": {
            "flexColumns": [col(&[title]), col(line)],
            "navigationEndpoint": {"browseEndpoint": {"browseId": browse}}
        }});
        if let Some(list) = play_list {
            row["musicResponsiveListItemRenderer"]["overlay"] = json!({"musicItemThumbnailOverlayRenderer": {"content": {"musicPlayButtonRenderer": {
                "playNavigationEndpoint": {"watchPlaylistEndpoint": {"playlistId": list}}}}}});
        }
        row
    }
    fn shelf(title: &str, rows: Vec<Value>, more: Option<&str>) -> Value {
        let mut s = json!({"musicShelfRenderer": {"title": runs(&[title]), "contents": rows}});
        if let Some(p) = more {
            s["musicShelfRenderer"]["bottomEndpoint"] = json!({"searchEndpoint": {"params": p}});
        }
        s
    }

    #[test]
    fn songs_keep_artist_album_and_duration_without_the_type_word() {
        let items = rows_from_payload(&json!([song_row("vid00000001", "Blue", &["Música", " • ", "Eiffel 65", " • ", "Europop", " • ", "3:40"])]));
        let track = items[0].track.as_ref().unwrap();
        assert_eq!((track["artist"].as_str(), track["album"].as_str(), track["duration"].as_str()), (Some("Eiffel 65"), Some("Europop"), Some("3:40")));
        assert_eq!(items[0].subtitle, "Eiffel 65 • Europop");
        let duo = rows_from_payload(&json!([song_row("vid00000002", "Call on Me", &["Música", " • ", "Starley", " e ", "Ryan Riback", " • ", "One of One", " • ", "3:43"])]));
        let track = duo[0].track.as_ref().unwrap();
        assert_eq!((track["artist"].as_str(), track["album"].as_str()), (Some("Starley e Ryan Riback"), Some("One of One")));
    }

    #[test]
    fn shelves_become_sections_of_one_kind_with_their_see_more_filter() {
        let page = json!({"contents": [
            {"musicCardShelfRenderer": {"title": {"runs": [{"text": "Blue", "navigationEndpoint": {"watchEndpoint": {"videoId": "vid00000001"}}}]}, "subtitle": runs(&["Música", " • ", "Eiffel 65"])}},
            shelf("Músicas", vec![song_row("vid00000002", "Blue (KNY)", &["Música", " • ", "Eiffel 65"])], Some("SONGS")),
            shelf("Álbuns", vec![list_row("MPREb_1", "Europop", &["Álbum", " • ", "Eiffel 65", " • ", "1999"], Some("OLAK5uy_a"))], Some("ALBUMS")),
            shelf("Playlists da comunidade", vec![list_row("VLPLabc", "Anos 90", &["Playlist", " • ", "Fulano"], None)], None),
            shelf("Artistas", vec![list_row("UCartist", "Eiffel 65", &["Artista"], None)], None)
        ]});
        let results = results_from_payload(&page);
        assert_eq!(results.top.as_ref().map(|t| (t.kind.as_str(), t.id.as_str())), Some(("song", "vid00000001")));
        let shape: Vec<(&str, &str, usize, Option<&str>)> = results.sections.iter().map(|s| (s.title.as_str(), s.kind.as_str(), s.items.len(), s.more_params.as_deref())).collect();
        assert_eq!(shape, vec![("Músicas", "songs", 1, Some("SONGS")), ("Álbuns", "albums", 1, Some("ALBUMS")), ("Playlists da comunidade", "playlists", 1, None), ("Artistas", "artists", 1, None)]);
        assert_eq!(results.sections[1].items[0].id, "VLOLAK5uy_a");
        assert_eq!(results.sections[1].items[0].subtitle, "Eiffel 65 • 1999");
        assert_eq!(results.sections[2].items[0].id, "VLPLabc");
    }

    #[test]
    fn the_flat_mixed_list_is_grouped_by_kind_with_the_chip_filters() {
        let block = |row: Value| json!({"itemSectionRenderer": {"contents": [row]}});
        let page = json!({
            "header": {"chipCloudRenderer": {"chips": [
                {"chipCloudChipRenderer": {"text": runs(&["Músicas"]), "navigationEndpoint": {"searchEndpoint": {"params": "SONGS"}}}},
                {"chipCloudChipRenderer": {"text": runs(&["Álbuns"]), "navigationEndpoint": {"searchEndpoint": {"params": "ALBUMS"}}}},
                {"chipCloudChipRenderer": {"text": runs(&["Playlists da comunidade"]), "navigationEndpoint": {"searchEndpoint": {"params": "COMMUNITY"}}}}
            ]}},
            "contents": [
                {"musicCardShelfRenderer": {"title": {"runs": [{"text": "Eiffel 65", "navigationEndpoint": {"browseEndpoint": {"browseId": "UCartist"}}}]},
                    "contents": [song_row("vid00000009", "Inside the card", &["Música"])]}},
                block(song_row("vid00000001", "Blue", &["Música", " • ", "Eiffel 65"])),
                block(list_row("MPREb_1", "Europop", &["Álbum", " • ", "Eiffel 65"], Some("OLAK5uy_a"))),
                block(list_row("UCartist", "Eiffel 65", &["Artista"], None)),
                block(list_row("VLPLabc", "Anos 90", &["Playlist", " • ", "Fulano"], None)),
                block(list_row("MPREb_2", "Contact!", &["Álbum"], Some("OLAK5uy_b")))
            ]
        });
        let results = results_from_payload(&page);
        assert_eq!(results.top.as_ref().map(|t| (t.kind.as_str(), t.id.as_str())), Some(("artist", "UCartist")));
        let shape: Vec<(&str, usize, Option<&str>)> = results.sections.iter().map(|s| (s.kind.as_str(), s.items.len(), s.more_params.as_deref())).collect();
        assert_eq!(shape, vec![("songs", 1, Some("SONGS")), ("artists", 1, None), ("albums", 2, Some("ALBUMS")), ("playlists", 1, Some("COMMUNITY"))]);
        assert_eq!(results.sections[0].items[0].id, "vid00000001", "songs inside the top card are not loose results");
    }

    #[test]
    fn greyed_rows_profiles_and_albums_without_a_list_are_dropped() {
        let mut grey = song_row("vid00000003", "Saiu", &["Música"]);
        grey["musicResponsiveListItemRenderer"]["musicItemRendererDisplayPolicy"] = json!("MUSIC_ITEM_RENDERER_DISPLAY_POLICY_GREY_OUT");
        let mut profile = list_row("UC1", "Perfil", &[], None);
        profile["musicResponsiveListItemRenderer"]["navigationEndpoint"]["browseEndpoint"]["browseEndpointContextSupportedConfigs"] =
            json!({"browseEndpointContextMusicConfig": {"pageType": "MUSIC_PAGE_TYPE_USER_CHANNEL"}});
        let items = rows_from_payload(&json!([grey, profile, list_row("MPREb_2", "Sem lista", &[], None)]));
        assert!(items.is_empty());
    }

    #[test]
    fn durations_are_told_apart_from_names() {
        assert!(is_duration("3:40") && is_duration("1:02:03"));
        assert!(!is_duration("Eiffel 65") && !is_duration("2:") && !is_duration("1999"));
    }
}
