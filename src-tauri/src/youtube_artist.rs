//! An artist's page on YouTube Music (the top songs, then rows of albums, singles, videos, playlists and
//! similar artists) and the artists of one track, which the "go to artist" menu opens. As in the home feed
//! and the search, the parser keeps only what it understands.

use crate::youtube_home::{card_item, last_thumbnail, text_runs, valid_id, HomeItem, HomeSection};
use serde::Serialize;
use serde_json::Value;

const MAX_SECTIONS: usize = 10;
const MAX_ITEMS: usize = 20;
const ARTIST_PAGE_TYPE: &str = "MUSIC_PAGE_TYPE_ARTIST";

#[derive(Clone, Debug, Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPage {
    pub id: String,
    pub name: String,
    pub cover: Option<String>,
    /// Listeners or subscribers, as the service words it.
    pub subtitle: String,
    pub description: String,
    /// The top songs shown on the page itself.
    pub songs: Vec<HomeItem>,
    /// The list with all the artist's songs (`VL<id>`), when the page links to it.
    pub songs_list: Option<String>,
    /// What the page's radio button starts.
    pub radio: Option<crate::youtube_radio::RadioSeed>,
    pub sections: Vec<HomeSection>,
}

#[derive(Clone, Debug, Serialize, PartialEq)]
pub struct ArtistRef {
    pub id: String,
    pub name: String,
}

/// An artist's channel id, from a link that says it leads to an artist (a user channel also starts with `UC`).
pub(crate) fn artist_link(endpoint: Option<&Value>) -> Option<&str> {
    let browse = endpoint?.get("browseEndpoint")?;
    let id = browse.get("browseId").and_then(Value::as_str).filter(|id| id.starts_with("UC") && valid_id(id))?;
    let page = browse.pointer("/browseEndpointContextSupportedConfigs/browseEndpointContextMusicConfig/pageType").and_then(Value::as_str);
    page.is_none_or(|page| page == ARTIST_PAGE_TYPE).then_some(id)
}

/// A card of another artist ("fans might also like").
fn artist_card(card: &Value) -> Option<HomeItem> {
    let id = artist_link(card.get("navigationEndpoint"))?.to_string();
    let title = text_runs(card.get("title"));
    let cover = last_thumbnail(card.pointer("/thumbnailRenderer/musicThumbnailRenderer/thumbnail/thumbnails"));
    (!title.is_empty()).then(|| HomeItem { kind: "artist".into(), id, title, subtitle: text_runs(card.get("subtitle")), cover, track: None })
}

fn carousel(shelf: &Value) -> Option<HomeSection> {
    let title = text_runs(shelf.pointer("/header/musicCarouselShelfBasicHeaderRenderer/title"));
    let mut items: Vec<HomeItem> = Vec::new();
    for card in shelf.get("contents").and_then(Value::as_array).into_iter().flatten().filter_map(|e| e.get("musicTwoRowItemRenderer")) {
        if let Some(item) = artist_card(card).or_else(|| card_item(card)) {
            if !items.iter().any(|seen| seen.id == item.id) {
                items.push(item);
            }
        }
        if items.len() >= MAX_ITEMS {
            break;
        }
    }
    (!title.is_empty() && !items.is_empty()).then_some(HomeSection { title, items })
}

/// `None` when the payload has no name: it is not an artist's page.
pub fn page_from_payload(id: &str, payload: &Value) -> Option<ArtistPage> {
    let header = payload.pointer("/header/musicImmersiveHeaderRenderer").or_else(|| payload.pointer("/header/musicVisualHeaderRenderer"))?;
    let name = text_runs(header.get("title"));
    if name.is_empty() {
        return None;
    }
    let cover = ["/thumbnail", "/foregroundThumbnail"]
        .iter()
        .find_map(|at| last_thumbnail(header.pointer(&format!("{at}/musicThumbnailRenderer/thumbnail/thumbnails"))));
    let listeners = text_runs(header.get("monthlyListenerCount"));
    let subscribers = text_runs(header.pointer("/subscriptionButton/subscribeButtonRenderer/subscriberCountText"));
    let mut page = ArtistPage { id: id.to_string(), name, cover, subtitle: if listeners.is_empty() { subscribers } else { listeners }, description: text_runs(header.get("description")), ..ArtistPage::default() };
    page.radio = crate::youtube_radio::RadioSeed::from_endpoint(header.pointer("/startRadioButton/buttonRenderer/navigationEndpoint"));

    fn visit(value: &Value, page: &mut ArtistPage) {
        match value {
            Value::Object(map) => {
                if let Some(shelf) = map.get("musicShelfRenderer") {
                    if page.songs.is_empty() {
                        let mut seen = std::collections::HashSet::new();
                        page.songs = crate::youtube_search::rows_from_payload(shelf).into_iter().filter(|i| i.kind == "song" && seen.insert(i.id.clone())).collect();
                        page.songs_list = shelf
                            .pointer("/bottomEndpoint/browseEndpoint/browseId")
                            .or_else(|| shelf.pointer("/title/runs/0/navigationEndpoint/browseEndpoint/browseId"))
                            .and_then(Value::as_str)
                            .filter(|list| list.starts_with("VL") && valid_id(list))
                            .map(str::to_string);
                    }
                    return;
                }
                if let Some(shelf) = map.get("musicCarouselShelfRenderer") {
                    if page.sections.len() < MAX_SECTIONS {
                        page.sections.extend(carousel(shelf));
                    }
                    return;
                }
                map.values().for_each(|child| visit(child, page));
            }
            Value::Array(items) => items.iter().for_each(|child| visit(child, page)),
            _ => {}
        }
    }
    if let Some(contents) = payload.get("contents") {
        visit(contents, &mut page);
    }
    Some(page)
}

/// The artists the "up next" panel links on the line of this video: exact, unlike a search by name.
pub fn artists_from_next(video_id: &str, payload: &Value) -> Vec<ArtistRef> {
    fn row<'a>(value: &'a Value, video_id: &str) -> Option<&'a Value> {
        match value {
            Value::Object(map) => {
                if let Some(row) = map.get("playlistPanelVideoRenderer") {
                    if row.get("videoId").and_then(Value::as_str) == Some(video_id) {
                        return Some(row);
                    }
                }
                map.values().find_map(|child| row(child, video_id))
            }
            Value::Array(items) => items.iter().find_map(|child| row(child, video_id)),
            _ => None,
        }
    }
    let mut artists: Vec<ArtistRef> = Vec::new();
    for run in row(payload, video_id).and_then(|r| r.pointer("/longBylineText/runs")).and_then(Value::as_array).into_iter().flatten() {
        let name = run.get("text").and_then(Value::as_str).unwrap_or_default().trim();
        if let Some(id) = artist_link(run.get("navigationEndpoint")) {
            if !name.is_empty() && !artists.iter().any(|a| a.id == id) {
                artists.push(ArtistRef { id: id.to_string(), name: name.to_string() });
            }
        }
    }
    artists
}

fn friendly(code: &str) -> String {
    if code == crate::youtube_plan::REFUSAL {
        crate::youtube_plan::REFUSAL_MESSAGE.into()
    } else if code.contains("missing_auth") || code.contains("session") {
        "Conecte o YouTube Music para ver artistas.".into()
    } else {
        "Não foi possível abrir o artista no YouTube Music agora.".into()
    }
}

#[tauri::command]
pub async fn load_youtube_artist(app: tauri::AppHandle, artist_id: String) -> Result<ArtistPage, String> {
    if !artist_id.starts_with("UC") || !valid_id(&artist_id) {
        return Err("Artista inválido.".into());
    }
    let session = crate::youtube_browse::BrowseSession::open(&app).await.map_err(|code| friendly(&code))?;
    let payload = session.browse(&artist_id, &format!("https://music.youtube.com/channel/{artist_id}")).await.map_err(|code| {
        crate::write_native_log(&app, &format!("YouTube artist page failed ({code})"));
        friendly(&code)
    })?;
    let Some(page) = page_from_payload(&artist_id, &payload) else {
        crate::write_native_log(&app, &format!("YouTube artist page not understood: shape={:?}", crate::youtube_browse::summarize(&payload)));
        return Err(friendly("artist_page_shape"));
    };
    crate::write_native_log(&app, &format!("YouTube artist page: songs={}, all_songs={}, sections={}", page.songs.len(), page.songs_list.is_some(), page.sections.len()));
    Ok(page)
}

/// The artists of one track. Empty when the service links none (some videos are plain uploads).
#[tauri::command]
pub async fn youtube_track_artists(app: tauri::AppHandle, video_id: String) -> Result<Vec<ArtistRef>, String> {
    if !valid_id(&video_id) {
        return Err("Música inválida.".into());
    }
    let session = crate::youtube_browse::BrowseSession::open(&app).await.map_err(|code| friendly(&code))?;
    let payload = session.next(&video_id).await.map_err(|code| {
        crate::write_native_log(&app, &format!("YouTube track artists failed ({code})"));
        friendly(&code)
    })?;
    let artists = artists_from_next(&video_id, &payload);
    crate::write_native_log(&app, &format!("YouTube track artists: {}", artists.len()));
    Ok(artists)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn link(id: &str, page: &str) -> Value {
        json!({"browseEndpoint": {"browseId": id, "browseEndpointContextSupportedConfigs": {"browseEndpointContextMusicConfig": {"pageType": page}}}})
    }

    #[test]
    fn only_artist_pages_count_as_artist_links() {
        assert_eq!(artist_link(Some(&link("UCa", ARTIST_PAGE_TYPE))), Some("UCa"));
        assert_eq!(artist_link(Some(&link("UCb", "MUSIC_PAGE_TYPE_USER_CHANNEL"))), None);
        assert_eq!(artist_link(Some(&link("MPREb_1", ARTIST_PAGE_TYPE))), None);
    }

    #[test]
    fn a_page_has_its_songs_and_rows_with_albums_and_similar_artists() {
        let song = json!({"musicResponsiveListItemRenderer": {
            "flexColumns": [{"musicResponsiveListItemFlexColumnRenderer": {"text": {"runs": [{"text": "Blue"}]}}}],
            "playlistItemData": {"videoId": "vid00000001"}}});
        let payload = json!({
            "header": {"musicImmersiveHeaderRenderer": {"title": {"runs": [{"text": "Eiffel 65"}]}, "monthlyListenerCount": {"runs": [{"text": "4 mi de ouvintes"}]}}},
            "contents": [
                {"musicShelfRenderer": {"contents": [song], "bottomEndpoint": {"browseEndpoint": {"browseId": "VLOLAK5uy_all"}}}},
                {"musicCarouselShelfRenderer": {
                    "header": {"musicCarouselShelfBasicHeaderRenderer": {"title": {"runs": [{"text": "Os fãs também podem gostar"}]}}},
                    "contents": [{"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "Gala"}]}, "navigationEndpoint": link("UCgala", ARTIST_PAGE_TYPE)}}]}}
            ]});
        let page = page_from_payload("UCx", &payload).unwrap();
        assert_eq!((page.name.as_str(), page.subtitle.as_str()), ("Eiffel 65", "4 mi de ouvintes"));
        assert_eq!((page.songs.len(), page.songs_list.as_deref()), (1, Some("VLOLAK5uy_all")));
        assert_eq!((page.sections[0].items[0].kind.as_str(), page.sections[0].items[0].id.as_str()), ("artist", "UCgala"));
        assert!(page_from_payload("UCx", &json!({"contents": []})).is_none());
    }

    #[test]
    fn the_artists_of_a_track_come_from_its_own_line() {
        let row = |video: &str, runs: Value| json!({"playlistPanelVideoRenderer": {"videoId": video, "longBylineText": {"runs": runs}}});
        let payload = json!([
            row("other000001", json!([{"text": "Outro", "navigationEndpoint": link("UCother", ARTIST_PAGE_TYPE)}])),
            row("vid00000001", json!([
                {"text": "Starley", "navigationEndpoint": link("UCs", ARTIST_PAGE_TYPE)}, {"text": " e "},
                {"text": "Ryan Riback", "navigationEndpoint": link("UCr", ARTIST_PAGE_TYPE)}, {"text": " • "},
                {"text": "Um Álbum", "navigationEndpoint": link("MPREb_1", "MUSIC_PAGE_TYPE_ALBUM")}]))
        ]);
        let names: Vec<String> = artists_from_next("vid00000001", &payload).into_iter().map(|a| a.name).collect();
        assert_eq!(names, vec!["Starley", "Ryan Riback"]);
        assert!(artists_from_next("missing0001", &payload).is_empty());
    }
}
