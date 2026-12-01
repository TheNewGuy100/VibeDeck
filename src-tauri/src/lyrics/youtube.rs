//! YouTube Music (unofficial, asked without the account). The "up next" panel of a video names its lyrics
//! page; the Android client's answer for that page carries the timing, the web client's the plain text.

use serde_json::{json, Value};

use super::{Content, Found, Line};

const BASE: &str = "https://music.youtube.com/youtubei/v1/";
const BODY_LIMIT: usize = 4 * 1024 * 1024;
const WEB: (&str, &str) = ("WEB_REMIX", "1.20261125.01.00");
const ANDROID: (&str, &str) = ("ANDROID_MUSIC", "7.21.50");

async fn post(client: &reqwest::Client, endpoint: &str, (name, version): (&str, &str), mut body: Value) -> Result<Value, String> {
    body["context"] = json!({"client": {"clientName": name, "clientVersion": version, "hl": "pt", "gl": "BR"}});
    let response = client
        .post(format!("{BASE}{endpoint}?prettyPrint=false"))
        .header("Origin", "https://music.youtube.com")
        .header("User-Agent", "Mozilla/5.0")
        .json(&body)
        .send()
        .await
        .map_err(|error| crate::youtube_http::request_error(&error).to_string())?;
    let bytes = crate::youtube_http::bounded_body(response, BODY_LIMIT).await?;
    serde_json::from_slice(&bytes).map_err(|_| "lyrics_youtube_invalid_json".into())
}

pub(super) async fn fetch(client: &reqwest::Client, video_id: &str) -> Result<Option<Found>, String> {
    let panel = post(client, "next", WEB, json!({"videoId": video_id, "isAudioOnly": true})).await?;
    let Some(page) = lyrics_page(&panel) else { return Ok(None) };
    let body = json!({"browseId": page});
    if let Some(found) = timed(&post(client, "browse", ANDROID, body.clone()).await?) {
        return Ok(Some(found));
    }
    Ok(plain(&post(client, "browse", WEB, body).await?))
}

/// The first value under `key`, at any depth: the path to it is long and changes with the client.
fn first<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|child| first(child, key))),
        Value::Array(items) => items.iter().find_map(|child| first(child, key)),
        _ => None,
    }
}

fn lyrics_page(value: &Value) -> Option<&str> {
    match value {
        Value::Object(map) => map
            .get("browseId")
            .and_then(Value::as_str)
            .filter(|id| id.starts_with("MPLY") && crate::youtube_home::valid_id(id))
            .or_else(|| map.values().find_map(lyrics_page)),
        Value::Array(items) => items.iter().find_map(lyrics_page),
        _ => None,
    }
}

/// All the lines or none: a line without a readable start would leave a hole nobody notices.
fn timed(payload: &Value) -> Option<Found> {
    let rows = first(payload, "timedLyricsData")?.as_array()?;
    let lines = rows
        .iter()
        .map(|row| {
            let start_ms = row.pointer("/cueRange/startTimeMilliseconds")?.as_str()?.parse().ok()?;
            Some(Line { start_ms, text: row.get("lyricLine").and_then(Value::as_str).unwrap_or_default().to_string() })
        })
        .collect::<Option<Vec<_>>>()?;
    let attribution = first(payload, "sourceMessage").and_then(Value::as_str).map(str::to_string);
    (!lines.is_empty()).then_some(Found { content: Content::Synced(lines), attribution })
}

fn plain(payload: &Value) -> Option<Found> {
    let shelf = first(payload, "musicDescriptionShelfRenderer")?;
    let text = crate::youtube_home::text_runs(shelf.get("description"));
    let attribution = Some(crate::youtube_home::text_runs(shelf.get("footer"))).filter(|text| !text.is_empty());
    (!text.is_empty()).then_some(Found { content: Content::Plain(text), attribution })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Made-up lyrics in the shape the service answers with.
    fn row(start: &str, text: &str) -> Value {
        json!({"lyricLine": text, "cueRange": {"startTimeMilliseconds": start, "endTimeMilliseconds": "9999", "metadata": {"id": "0"}}})
    }

    #[test]
    fn the_lyrics_page_is_the_one_the_panel_names() {
        let panel = json!({"tabs": [{"endpoint": {"browseEndpoint": {"browseId": "MPTRt_abc"}}}, {"endpoint": {"browseEndpoint": {"browseId": "MPLYt_abc-1"}}}]});
        assert_eq!(lyrics_page(&panel), Some("MPLYt_abc-1"));
        assert_eq!(lyrics_page(&json!({"browseEndpoint": {"browseId": "MPLY/../x"}})), None);
    }

    #[test]
    fn timed_lines_keep_their_starts_and_the_credit() {
        let payload = json!({"contents": {"model": {"lyricsData": {"timedLyricsData": [row("450", "linha um"), row("3610", "linha dois")], "sourceMessage": "Fonte: teste"}}}});
        let found = timed(&payload).unwrap();
        assert_eq!(found.content, Content::Synced(vec![Line { start_ms: 450, text: "linha um".into() }, Line { start_ms: 3610, text: "linha dois".into() }]));
        assert_eq!(found.attribution.as_deref(), Some("Fonte: teste"));
    }

    #[test]
    fn a_broken_line_refuses_the_timing() {
        assert_eq!(timed(&json!({"timedLyricsData": [row("450", "um"), row("-3", "dois")]})), None);
        assert_eq!(timed(&json!({"timedLyricsData": []})), None);
    }

    #[test]
    fn the_web_page_gives_the_plain_text() {
        let payload = json!({"contents": [{"musicDescriptionShelfRenderer": {"description": {"runs": [{"text": "verso um\nverso dois"}]}, "footer": {"runs": [{"text": "Fonte: teste"}]}}}]});
        assert_eq!(plain(&payload), Some(Found { content: Content::Plain("verso um\nverso dois".into()), attribution: Some("Fonte: teste".into()) }));
        assert_eq!(plain(&json!({"contents": []})), None);
    }
}
