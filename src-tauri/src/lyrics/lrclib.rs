//! LRCLIB (lrclib.net), a community database. It is asked by artist, title and length, so an answer is only
//! taken when its length is close to the song's: another version of a song has another timing.

use serde::Deserialize;

use super::{Content, Found, Line, LyricsQuery};

const BASE: &str = "https://lrclib.net/api/";
const BODY_LIMIT: usize = 4 * 1024 * 1024;
const USER_AGENT: &str = concat!("VibeDeck/", env!("CARGO_PKG_VERSION"));
const DURATION_TOLERANCE_SECONDS: f64 = 2.0;
const ATTRIBUTION: &str = "Fonte: LRCLIB";

#[derive(Debug, Default, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Record {
    duration: Option<f64>,
    instrumental: bool,
    synced_lyrics: Option<String>,
    plain_lyrics: Option<String>,
}

/// `None` for the service's "not found".
async fn get(client: &reqwest::Client, path: &str, params: &[(&str, &str)]) -> Result<Option<Vec<u8>>, String> {
    let mut url = url::Url::parse(BASE).and_then(|base| base.join(path)).map_err(|_| "lyrics_lrclib_url")?;
    url.query_pairs_mut().extend_pairs(params);
    let response = client
        .get(url.as_str())
        .header("User-Agent", USER_AGENT)
        .send()
        .await
        .map_err(|error| crate::youtube_http::request_error(&error).to_string())?;
    if response.status() == reqwest::StatusCode::NOT_FOUND {
        return Ok(None);
    }
    crate::youtube_http::bounded_body(response, BODY_LIMIT).await.map(Some)
}

pub(super) async fn fetch(client: &reqwest::Client, query: &LyricsQuery) -> Result<Option<Found>, String> {
    let (artist, title) = (query.artist.trim(), search_title(&query.title));
    // Without a length there is no telling which version an answer is for.
    let Some(seconds) = query.duration_seconds.filter(|seconds| *seconds > 0) else { return Ok(None) };
    if artist.is_empty() || artist.eq_ignore_ascii_case("youtube") || title.is_empty() || artist.len() > 300 || title.len() > 300 {
        return Ok(None);
    }
    let names = [("artist_name", artist), ("track_name", title.as_str())];
    let length = seconds.to_string();
    let exact: Option<Record> = match get(client, "get", &[names[0], names[1], ("duration", &length)]).await? {
        Some(bytes) => Some(serde_json::from_slice(&bytes).map_err(|_| "lyrics_lrclib_invalid_json")?),
        None => None,
    };
    if exact.as_ref().is_some_and(|record| close(record, seconds) && (record.synced_lyrics.is_some() || record.instrumental)) {
        return Ok(exact.and_then(convert));
    }
    let others: Vec<Record> = match get(client, "search", &names).await? {
        Some(bytes) => serde_json::from_slice(&bytes).map_err(|_| "lyrics_lrclib_invalid_json")?,
        None => Vec::new(),
    };
    Ok(pick(exact.into_iter().chain(others).collect(), seconds).and_then(convert))
}

/// A video's title carries notes the song's name does not ("(Official Video)", "[Clipe Oficial]").
fn search_title(title: &str) -> String {
    const NOTES: [&str; 7] = ["official", "oficial", "video", "vídeo", "lyric", "audio", "áudio"];
    let mut kept = String::new();
    let mut rest = title;
    while let Some(open) = rest.find(['(', '[']) {
        let closing = if rest.as_bytes()[open] == b'(' { ')' } else { ']' };
        let Some(length) = rest[open..].find(closing) else { break };
        let end = open + length + 1;
        let note = rest[open..end].to_lowercase();
        kept.push_str(&rest[..open]);
        if !NOTES.iter().any(|word| note.contains(word)) {
            kept.push_str(&rest[open..end]);
        }
        rest = &rest[end..];
    }
    kept.push_str(rest);
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn close(record: &Record, seconds: u32) -> bool {
    record.duration.is_some_and(|duration| (duration - f64::from(seconds)).abs() <= DURATION_TOLERANCE_SECONDS)
}

/// Among the records of about the song's length: timed first, then plain, then instrumental; ties go to the
/// closest length.
fn pick(records: Vec<Record>, seconds: u32) -> Option<Record> {
    let kind = |record: &Record| match (&record.synced_lyrics, &record.plain_lyrics) {
        (Some(_), _) => 0,
        (None, Some(_)) => 1,
        _ => 2,
    };
    let distance = |record: &Record| (record.duration.unwrap_or_default() - f64::from(seconds)).abs();
    records
        .into_iter()
        .filter(|record| close(record, seconds))
        .min_by(|a, b| kind(a).cmp(&kind(b)).then(distance(a).total_cmp(&distance(b))))
}

fn convert(record: Record) -> Option<Found> {
    let timed = record.synced_lyrics.as_deref().map(parse_lrc).filter(|lines| !lines.is_empty());
    let content = match (timed, record.plain_lyrics.filter(|text| !text.trim().is_empty())) {
        (Some(lines), _) => Content::Synced(lines),
        (None, Some(text)) => Content::Plain(text),
        (None, None) if record.instrumental => Content::Instrumental,
        _ => return None,
    };
    Some(Found { content, attribution: Some(ATTRIBUTION.into()) })
}

/// `[mm:ss.xx]text`, one line each; a line may carry several times (a repeated verse). Rows without a time,
/// like the `[ar:…]` tags, are left out.
fn parse_lrc(text: &str) -> Vec<Line> {
    fn time(tag: &str) -> Option<u64> {
        let (minutes, rest) = tag.split_once(':')?;
        let (seconds, fraction) = rest.split_once('.').unwrap_or((rest, ""));
        let digits = |part: &str| !part.is_empty() && part.len() <= 3 && part.bytes().all(|b| b.is_ascii_digit());
        if !digits(minutes) || !digits(seconds) || !(fraction.is_empty() || digits(fraction)) {
            return None;
        }
        let seconds: u64 = seconds.parse().ok().filter(|value| *value < 60)?;
        let millis: u64 = format!("{fraction:0<3}").parse().ok()?;
        Some((minutes.parse::<u64>().ok()? * 60 + seconds) * 1000 + millis)
    }
    let mut lines = Vec::new();
    for row in text.lines() {
        let mut rest = row.trim_start();
        let mut times = Vec::new();
        while let Some((tag, after)) = rest.strip_prefix('[').and_then(|inner| inner.split_once(']')) {
            let Some(at) = time(tag) else { break };
            times.push(at);
            rest = after;
        }
        let words = rest.trim();
        lines.extend(times.into_iter().map(|start_ms| Line { start_ms, text: words.to_string() }));
        // More than the gate accepts: stop here, it refuses the whole answer.
        if lines.len() > super::MAX_LINES {
            break;
        }
    }
    lines.sort_by_key(|line| line.start_ms);
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every lyric here is made up.
    fn record(duration: f64, synced: bool, plain: bool) -> Record {
        Record { duration: Some(duration), instrumental: false, synced_lyrics: synced.then(|| "[00:01.00]um".into()), plain_lyrics: plain.then(|| "um".into()) }
    }

    #[test]
    fn lrc_times_are_read_in_milliseconds() {
        let lines = parse_lrc("[ar: Alguém]\n[00:00.41]primeira\n[01:02.5] segunda\n[00:10]\n[00:20.123][02:00.00]refrão\nsolta\n[00:99.00]errada");
        let got: Vec<(u64, &str)> = lines.iter().map(|line| (line.start_ms, line.text.as_str())).collect();
        assert_eq!(got, vec![(410, "primeira"), (10_000, ""), (20_123, "refrão"), (62_500, "segunda"), (120_000, "refrão")]);
    }

    #[test]
    fn only_a_version_of_about_the_same_length_is_taken() {
        assert!(pick(vec![record(190.0, true, true)], 211).is_none());
        let picked = pick(vec![record(211.0, false, true), record(212.5, true, false), record(213.0, true, false)], 211).unwrap();
        assert_eq!(picked.duration, Some(212.5));
    }

    #[test]
    fn a_record_becomes_timed_plain_or_instrumental() {
        assert!(matches!(convert(record(1.0, true, true)).unwrap().content, Content::Synced(_)));
        assert_eq!(convert(record(1.0, false, true)).unwrap().content, Content::Plain("um".into()));
        let silent = Record { instrumental: true, ..Record::default() };
        assert_eq!(convert(silent).unwrap().content, Content::Instrumental);
        assert_eq!(convert(Record::default()), None);
    }

    #[test]
    fn video_notes_are_left_out_of_the_title_but_versions_stay() {
        assert_eq!(search_title("Birds of a Feather (Official Music Video)"), "Birds of a Feather");
        assert_eq!(search_title("Leão [Clipe Oficial]"), "Leão");
        assert_eq!(search_title("Tempo (Acústico) (Ao Vivo)"), "Tempo (Acústico) (Ao Vivo)");
        assert_eq!(search_title("Aberto (sem fim"), "Aberto (sem fim");
    }
}
