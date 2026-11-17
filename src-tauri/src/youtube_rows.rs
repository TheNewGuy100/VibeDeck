//! Pure helpers for the rows of a YouTube Music `browse` playlist payload: the episode layout
//! (`musicMultiRowListItemRenderer`, used by podcast playlists such as "Episodes for later") and a
//! count of the row kinds present, so an empty playlist is told apart from an unreadable one.
//! No requests, no IDs or provider text are logged from here.

use serde_json::{json, Value};

pub(super) const SONG_ROW: &str = "musicResponsiveListItemRenderer";
pub(super) const EPISODE_ROW: &str = "musicMultiRowListItemRenderer";

/// How many times `key` appears as an object key anywhere in the payload.
pub(super) fn count_key(value: &Value, key: &str) -> usize {
    match value {
        Value::Object(object) => object
            .iter()
            .map(|(name, item)| usize::from(name == key) + count_key(item, key))
            .sum(),
        Value::Array(items) => items.iter().map(|item| count_key(item, key)).sum(),
        _ => 0,
    }
}

#[derive(Debug, PartialEq, Eq)]
pub(super) struct RowCounts {
    pub songs: usize,
    pub episodes: usize,
}

pub(super) fn row_counts(payload: &Value) -> RowCounts {
    RowCounts {
        songs: count_key(payload, SONG_ROW),
        episodes: count_key(payload, EPISODE_ROW),
    }
}

fn first_string<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    match value {
        Value::Object(object) => object
            .get(key)
            .and_then(Value::as_str)
            .or_else(|| object.values().find_map(|item| first_string(item, key))),
        Value::Array(items) => items.iter().find_map(|item| first_string(item, key)),
        _ => None,
    }
}

/// One episode row as the track the interface shows. Best effort: the layout is read without a
/// published schema, so a row without a video id or a title is skipped rather than guessed.
pub(super) fn episode_from_row(row: &Value) -> Option<Value> {
    let video_id = first_string(row, "videoId")?;
    let title = row.pointer("/title/runs/0/text").and_then(Value::as_str)?;
    let show = row
        .pointer("/subtitle/runs")
        .and_then(Value::as_array)
        .and_then(|runs| runs.iter().filter_map(|run| run.get("text").and_then(Value::as_str)).find(|text| !text.trim().is_empty() && *text != " • "))
        .unwrap_or("Episódio");
    let cover = row
        .pointer("/thumbnail/musicThumbnailRenderer/thumbnail/thumbnails")
        .and_then(Value::as_array)
        .and_then(|items| items.last())
        .and_then(|item| item.get("url"))
        .and_then(Value::as_str);
    Some(json!({
        "id": format!("youtube-{video_id}"),
        "youtubeId": video_id,
        "title": title,
        "artist": show,
        "album": "Episódios",
        "duration": "--:--",
        "coverUrl": cover,
        "source": "youtube",
        "accent": "#ff5f55",
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    // Synthetic payload shaped like the episode layout; not a recorded response.
    fn episode(video_id: &str, title: &str) -> Value {
        json!({ "musicMultiRowListItemRenderer": {
            "title": { "runs": [{ "text": title }] },
            "subtitle": { "runs": [{ "text": "Some Show" }, { "text": " • " }, { "text": "Jan 1" }] },
            "thumbnail": { "musicThumbnailRenderer": { "thumbnail": { "thumbnails": [{ "url": "https://img.test/small" }, { "url": "https://img.test/large" }] } } },
            "onTap": { "watchEndpoint": { "videoId": video_id } },
        } })
    }

    #[test]
    fn counts_each_row_kind_anywhere_in_the_payload() {
        let payload = json!({ "contents": [
            { "shelf": [episode("a", "A"), episode("b", "B")] },
            { "musicResponsiveListItemRenderer": {} },
        ] });
        assert_eq!(row_counts(&payload), RowCounts { songs: 1, episodes: 2 });
        assert_eq!(row_counts(&json!({ "contents": [] })), RowCounts { songs: 0, episodes: 0 });
        assert_eq!(count_key(&json!({ "a": { "a": 1 } }), "a"), 2);
    }

    #[test]
    fn reads_an_episode_row_as_a_track() {
        let row = episode("vid1", "Episode one");
        let track = episode_from_row(&row["musicMultiRowListItemRenderer"]).unwrap();
        assert_eq!(track["youtubeId"], "vid1");
        assert_eq!(track["id"], "youtube-vid1");
        assert_eq!(track["title"], "Episode one");
        assert_eq!(track["artist"], "Some Show");
        assert_eq!(track["coverUrl"], "https://img.test/large");
        assert_eq!(track["source"], "youtube");
    }

    #[test]
    fn skips_rows_without_a_video_id_or_a_title() {
        assert!(episode_from_row(&json!({ "title": { "runs": [{ "text": "No id" }] } })).is_none());
        assert!(episode_from_row(&json!({ "onTap": { "watchEndpoint": { "videoId": "x" } } })).is_none());
    }
}
