//! Lyrics from more than one provider, in one shape.
//!
//! Each provider has its own file: it asks its service and converts the answer into a [`Found`]. Nothing
//! a provider returns reaches the interface before [`clean`], which is the same for all of them. Lyrics are
//! text from outside: the interface shows them as text, never as markup. They are not written to disk and
//! not logged.

mod lrclib;
mod youtube;

use serde::{Deserialize, Serialize};

/// What one song asks the providers for.
#[derive(Debug, Clone, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsQuery {
    #[serde(default)]
    pub video_id: Option<String>,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub duration_seconds: Option<u32>,
    /// Whether providers other than the one that plays the song may be asked (they learn its title and artist).
    #[serde(default)]
    pub third_party: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Line {
    pub start_ms: u64,
    /// Empty for a break in the singing.
    pub text: String,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Content {
    Synced(Vec<Line>),
    Plain(String),
    Instrumental,
}

/// A provider's answer, converted and not yet trusted.
#[derive(Debug, Clone, PartialEq)]
pub struct Found {
    pub content: Content,
    pub attribution: Option<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Youtube,
    Lrclib,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Status {
    Synced,
    Plain,
    Instrumental,
    None,
}

/// What the interface gets.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    pub video_id: Option<String>,
    pub status: Status,
    pub source: Option<Source>,
    pub attribution: Option<String>,
    pub lines: Vec<Line>,
    pub plain: Option<String>,
}

const MAX_LINES: usize = 2000;
const MAX_LINE_CHARS: usize = 500;
const MAX_PLAIN_CHARS: usize = 30_000;
const MAX_ATTRIBUTION_CHARS: usize = 120;
const MAX_TIME_MS: u64 = 4 * 60 * 60 * 1000;

/// Control characters and the marks that reorder text on screen. Joiners stay: scripts and emoji need them.
fn is_unwanted(c: char) -> bool {
    c.is_control() || matches!(c, '\u{061C}' | '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}' | '\u{FEFF}')
}

fn clean_line(text: &str, limit: usize) -> String {
    let spaced: String = text.chars().map(|c| if c == '\t' { ' ' } else { c }).filter(|c| !is_unwanted(*c)).collect();
    spaced.trim().chars().take(limit).collect::<String>().trim_end().to_string()
}

/// The one gate every provider goes through. `None` when nothing worth showing is left.
fn clean(found: Found) -> Option<Found> {
    let content = match found.content {
        Content::Synced(lines) => {
            if lines.len() > MAX_LINES || lines.iter().any(|line| line.start_ms > MAX_TIME_MS) {
                return None;
            }
            let mut lines: Vec<Line> = lines
                .into_iter()
                .map(|line| {
                    let text = clean_line(&line.text, MAX_LINE_CHARS);
                    // A note on its own is how a provider writes a break.
                    let text = if text.chars().all(|c| matches!(c, '♪' | '♫' | ' ')) { String::new() } else { text };
                    Line { start_ms: line.start_ms, text }
                })
                .collect();
            lines.sort_by_key(|line| line.start_ms);
            // One sung line, or every line at the same instant, is not a timing that can be followed.
            let sung: Vec<u64> = lines.iter().filter(|line| !line.text.is_empty()).map(|line| line.start_ms).collect();
            if sung.len() < 2 || sung.first() == sung.last() {
                return None;
            }
            Content::Synced(lines)
        }
        Content::Plain(text) => {
            let text = text.replace("\r\n", "\n").replace('\r', "\n");
            let joined = text.split('\n').take(MAX_LINES).map(|line| clean_line(line, MAX_LINE_CHARS)).collect::<Vec<_>>().join("\n");
            let limited: String = joined.trim().chars().take(MAX_PLAIN_CHARS).collect();
            if limited.is_empty() {
                return None;
            }
            Content::Plain(limited)
        }
        Content::Instrumental => Content::Instrumental,
    };
    let attribution = found.attribution.map(|text| clean_line(&text, MAX_ATTRIBUTION_CHARS)).filter(|text| !text.is_empty());
    Some(Found { content, attribution })
}

/// What one provider came back with: an answer (maybe empty) or a failure to ask.
type Answer = Result<Option<Found>, String>;

fn is_synced(answer: &Answer) -> bool {
    matches!(answer, Ok(Some(Found { content: Content::Synced(_), .. })))
}

fn rank(content: &Content) -> u8 {
    match content {
        Content::Synced(_) => 0,
        Content::Plain(_) => 1,
        Content::Instrumental => 2,
    }
}

/// One source for a song, never a mix: timed text first, then plain, then "instrumental"; between equals the
/// earlier answer wins. A failure only counts when nothing was found, so that it is not taken for "no lyrics".
fn choose(video_id: Option<String>, answers: Vec<(Source, Answer)>) -> Result<Lyrics, String> {
    let mut best: Option<(Source, Found)> = None;
    let mut failure = None;
    for (source, answer) in answers {
        match answer {
            Ok(Some(found)) => {
                if best.as_ref().is_none_or(|(_, held)| rank(&found.content) < rank(&held.content)) {
                    best = Some((source, found));
                }
            }
            Ok(None) => {}
            Err(code) => failure = failure.or(Some(code)),
        }
    }
    let empty = Lyrics { video_id, status: Status::None, source: None, attribution: None, lines: Vec::new(), plain: None };
    let Some((source, found)) = best else {
        return match failure {
            Some(code) => Err(code),
            None => Ok(empty),
        };
    };
    let held = Lyrics { source: Some(source), attribution: found.attribution, ..empty };
    Ok(match found.content {
        Content::Synced(lines) => Lyrics { status: Status::Synced, lines, ..held },
        Content::Plain(text) => Lyrics { status: Status::Plain, plain: Some(text), ..held },
        Content::Instrumental => Lyrics { status: Status::Instrumental, ..held },
    })
}

/// Asks the providers in order and stops at the first timed answer.
pub async fn find(client: &reqwest::Client, query: &LyricsQuery) -> Result<Lyrics, String> {
    let mut answers = Vec::new();
    if let Some(video_id) = query.video_id.as_deref().filter(|id| crate::youtube_home::valid_id(id)) {
        let answer = youtube::fetch(client, video_id).await.map(|found| found.and_then(clean));
        answers.push((Source::Youtube, answer));
    }
    if query.third_party && !answers.iter().any(|(_, answer)| is_synced(answer)) {
        let answer = lrclib::fetch(client, query).await.map(|found| found.and_then(clean));
        answers.push((Source::Lrclib, answer));
    }
    choose(query.video_id.clone(), answers)
}

#[tauri::command]
pub async fn load_lyrics(app: tauri::AppHandle, query: LyricsQuery) -> Result<Lyrics, String> {
    let client = crate::youtube_http::client()?;
    match find(&client, &query).await {
        Ok(lyrics) => {
            crate::write_native_log(&app, &format!("Lyrics: status={:?}, source={:?}, lines={}", lyrics.status, lyrics.source, lyrics.lines.len()));
            Ok(lyrics)
        }
        Err(code) => {
            crate::write_native_log(&app, &format!("Lyrics failed ({code})"));
            Err("Não foi possível buscar a letra.".into())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // Every lyric in these tests is made up.
    fn line(start_ms: u64, text: &str) -> Line {
        Line { start_ms, text: text.into() }
    }

    fn found(content: Content) -> Found {
        Found { content, attribution: None }
    }

    #[test]
    fn markup_stays_text_while_control_and_reordering_marks_are_removed() {
        let cleaned = clean(Found {
            content: Content::Synced(vec![line(2000, "<img src=x onerror=alert(1)>"), line(1000, "a\u{202E}b\u{0000}c\td"), line(3000, "♪")]),
            attribution: Some(" Fonte:\u{200F} teste\n".into()),
        })
        .unwrap();
        assert_eq!(cleaned.content, Content::Synced(vec![line(1000, "abc d"), line(2000, "<img src=x onerror=alert(1)>"), line(3000, "")]));
        assert_eq!(cleaned.attribution.as_deref(), Some("Fonte: teste"));
    }

    #[test]
    fn other_scripts_and_joined_emoji_are_kept() {
        let text = "夜の歌 👩\u{200D}🎤 ação";
        assert_eq!(clean_line(text, MAX_LINE_CHARS), text);
    }

    #[test]
    fn limits_and_timings_that_cannot_be_followed_are_refused() {
        assert_eq!(clean(found(Content::Synced(vec![line(0, "um"), line(MAX_TIME_MS + 1, "dois")]))), None);
        assert_eq!(clean(found(Content::Synced((0..=MAX_LINES as u64).map(|n| line(n, "x")).collect()))), None);
        assert_eq!(clean(found(Content::Synced(vec![line(0, "um"), line(0, "dois")]))), None);
        assert_eq!(clean(found(Content::Synced(vec![line(0, "só uma"), line(9, "")]))), None);
        assert_eq!(clean(found(Content::Plain(" \r\n \u{FEFF} ".into()))), None);
        assert_eq!(clean_line(&"é".repeat(MAX_LINE_CHARS + 50), MAX_LINE_CHARS).chars().count(), MAX_LINE_CHARS);
    }

    #[test]
    fn timed_text_wins_over_plain_and_equals_keep_the_order() {
        let timed = found(Content::Synced(vec![line(0, "um"), line(9, "dois")]));
        let lyrics = choose(None, vec![(Source::Youtube, Ok(Some(found(Content::Plain("um".into()))))), (Source::Lrclib, Ok(Some(timed)))]).unwrap();
        assert_eq!((lyrics.status, lyrics.source), (Status::Synced, Some(Source::Lrclib)));
        let both = choose(None, vec![(Source::Youtube, Ok(Some(found(Content::Plain("a".into()))))), (Source::Lrclib, Ok(Some(found(Content::Plain("b".into())))))]).unwrap();
        assert_eq!((both.source, both.plain.as_deref()), (Some(Source::Youtube), Some("a")));
    }

    #[test]
    fn a_failure_is_not_reported_as_a_song_without_lyrics() {
        assert!(choose(None, vec![(Source::Youtube, Ok(None)), (Source::Lrclib, Err("offline".into()))]).is_err());
        assert_eq!(choose(None, vec![(Source::Youtube, Ok(None))]).unwrap().status, Status::None);
        let partial = choose(None, vec![(Source::Youtube, Err("offline".into())), (Source::Lrclib, Ok(Some(found(Content::Instrumental))))]).unwrap();
        assert_eq!(partial.status, Status::Instrumental);
    }

    #[test]
    fn the_interface_gets_the_agreed_field_names() {
        let lyrics = choose(Some("vid00000001".into()), vec![(Source::Youtube, Ok(Some(found(Content::Synced(vec![line(1, "um"), line(2, "dois")])))))]).unwrap();
        let json = serde_json::to_value(lyrics).unwrap();
        assert_eq!(json["videoId"], "vid00000001");
        assert_eq!((json["status"].as_str(), json["source"].as_str()), (Some("synced"), Some("youtube")));
        assert_eq!(json["lines"][0], serde_json::json!({"startMs": 1, "text": "um"}));
    }

    /// Asks the real services, anonymously, and prints counts only.
    /// `cargo test --lib lyrics::tests::live -- --ignored --nocapture`
    #[test]
    #[ignore = "uses the network"]
    fn live_providers_answer_in_the_common_shape() {
        let client = crate::youtube_http::client().unwrap();
        // (video id, artist, title, seconds); without a video id only the third party can answer.
        let songs = [
            (Some("WKZO-CWeOVA"), "Billie Eilish", "Birds of a Feather", 211),
            (None, "Billie Eilish", "Birds of a Feather (Official Music Video)", 211),
            (None, "Daft Punk", "Veridis Quo", 346),
            (None, "Artista Que Nao Existe 7731", "Faixa Que Nao Existe 9912", 100),
        ];
        for (video_id, artist, title, seconds) in songs {
            let query = LyricsQuery { video_id: video_id.map(str::to_string), title: title.into(), artist: artist.into(), duration_seconds: Some(seconds), third_party: true };
            match tauri::async_runtime::block_on(find(&client, &query)) {
                Ok(lyrics) => println!("{title} (video={}): {:?} from {:?}, lines={}, plain={}, attribution={:?}", video_id.is_some(), lyrics.status, lyrics.source, lyrics.lines.len(), lyrics.plain.is_some(), lyrics.attribution),
                Err(code) => println!("{title}: error {code}"),
            }
        }
    }
}
