//! The messages of the link. JSON, one message per encrypted frame.
//!
//! Rules (docs/device-link.md): a closed list of commands, each with the values it carries; a command that is
//! not known, or is not allowed to the role, is refused with a code, never executed; every request has an id;
//! nothing is toggled ("play", "pause", "volume 40", not "switch"); "next" names the item it was meant for, so
//! a late or repeated request cannot skip a second track.

use serde::{Deserialize, Serialize};
use serde_json::Value;

/// The version of the protocol. It is also part of the handshake's prologue: two versions never get to talk.
pub const VERSION: u16 = 1;
/// The biggest message accepted or sent, before encryption.
pub const MAX_MESSAGE_BYTES: usize = 16 * 1024;
const MAX_TRACK_ID_CHARS: usize = 64;
const MAX_TEXT_CHARS: usize = 200;

/// What a paired device may do. The host decides it, from its own records, never from what the device says.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Role {
    /// The owner's own device: the playback commands.
    Controller,
    /// May look, may not command (the guest profile of a later phase starts here).
    Guest,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "name", rename_all = "snake_case")]
pub enum Command {
    Play,
    Pause,
    /// `track_id` is the item the sender saw playing.
    Next { track_id: String },
    Previous { track_id: String },
    /// `level` is 0 to 100.
    SetVolume { level: u8, muted: bool },
    /// Plays an item of the queue. `position` and `track_id` must name the same item, as the sender saw it: a
    /// queue that moved in the meantime makes the request stale instead of acting on another item.
    PlayItem { position: u32, track_id: String },
    /// Takes an item out of the queue (never the one that is playing).
    RemoveItem { position: u32, track_id: String },
    /// Moves an item to `to` (never the one that is playing); the one that is playing keeps playing.
    MoveItem { position: u32, track_id: String, to: u32 },
    /// Adds a YouTube track to the queue, right after the one that is playing or at the end. The host builds the
    /// item itself from the video id; the title and the artist are only what the queue shows.
    AddItem { video_id: String, title: String, artist: String, place: Place },
    /// Starts a queue of YouTube tracks, only when nothing is playing (a queue that is playing is not replaced by
    /// someone else's).
    StartQueue { items: Vec<NewItem> },
    /// Adds several YouTube tracks at once (a list), in the order given, right after the one that is playing or at
    /// the end. What is in the queue already is skipped.
    AddItems { items: Vec<NewItem>, place: Place },
}

/// A track to put in a queue: what a controller may say about it. The host builds everything else.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewItem {
    pub video_id: String,
    pub title: String,
    pub artist: String,
}

/// How many tracks start a queue at once: the message has a limit.
pub const MAX_START_ITEMS: usize = 25;

/// Where an added item goes in the queue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    Next,
    End,
}

/// A video id of YouTube: 11 characters of the URL-safe alphabet. Nothing else is ever put in a request to the network.
pub fn is_video_id(text: &str) -> bool {
    text.len() == 11 && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

const KNOWN_COMMANDS: [&str; 11] = ["play", "pause", "next", "previous", "set_volume", "play_item", "remove_item", "move_item", "add_item", "start_queue", "add_items"];
/// A position beyond this is not a position of any queue the app makes.
pub const MAX_QUEUE_POSITION: u32 = 10_000;

impl Command {
    /// The values must be sane before anything looks at the player.
    pub fn check(&self) -> Result<(), Refusal> {
        match self {
            Command::Next { track_id } | Command::Previous { track_id } => {
                if track_id.is_empty() || track_id.chars().count() > MAX_TRACK_ID_CHARS {
                    return Err(Refusal::Invalid);
                }
            }
            Command::SetVolume { level, .. } if *level > 100 => return Err(Refusal::Invalid),
            Command::PlayItem { position, track_id } | Command::RemoveItem { position, track_id } => {
                if *position > MAX_QUEUE_POSITION || track_id.is_empty() || track_id.chars().count() > MAX_TRACK_ID_CHARS {
                    return Err(Refusal::Invalid);
                }
            }
            Command::MoveItem { position, track_id, to } => {
                if *position > MAX_QUEUE_POSITION || *to > MAX_QUEUE_POSITION || track_id.is_empty() || track_id.chars().count() > MAX_TRACK_ID_CHARS {
                    return Err(Refusal::Invalid);
                }
            }
            Command::AddItem { video_id, title, artist, .. } => check_new_item(video_id, title, artist)?,
            Command::StartQueue { items } | Command::AddItems { items, .. } => {
                if items.is_empty() || items.len() > MAX_START_ITEMS {
                    return Err(Refusal::Invalid);
                }
                for item in items {
                    check_new_item(&item.video_id, &item.title, &item.artist)?;
                }
            }
            _ => {}
        }
        Ok(())
    }
}

fn check_new_item(video_id: &str, title: &str, artist: &str) -> Result<(), Refusal> {
    let sane = |text: &str, most: usize| text.chars().count() <= most && !text.chars().any(char::is_control);
    if is_video_id(video_id) && !title.trim().is_empty() && sane(title, MAX_TEXT_CHARS) && sane(artist, MAX_TEXT_CHARS) {
        Ok(())
    } else {
        Err(Refusal::Invalid)
    }
}

/// Whether a role may send a command. The one place that decides it.
pub fn allows(role: Role, command: &Command) -> bool {
    match role {
        Role::Controller => matches!(
            command,
            Command::Play
                | Command::Pause
                | Command::Next { .. }
                | Command::Previous { .. }
                | Command::SetVolume { .. }
                | Command::PlayItem { .. }
                | Command::RemoveItem { .. }
                | Command::MoveItem { .. }
                | Command::AddItem { .. }
                | Command::StartQueue { .. }
                | Command::AddItems { .. }
        ),
        Role::Guest => false,
    }
}

/// Why a request was not carried out. A code each side translates, never a sentence.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Refusal {
    UnknownCommand,
    Invalid,
    NotAllowed,
    /// "next" or "previous" for an item that is no longer the current one.
    StaleTrack,
    /// The item is the one that is playing: it is neither removed nor moved.
    IsCurrent,
    NothingPlaying,
    Busy,
    /// The track is already in the queue.
    AlreadyQueued,
    /// A queue is playing: it is not replaced.
    AlreadyPlaying,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrackInfo {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub duration_seconds: f64,
}

/// What a controller is shown. Small on purpose: no account, no addresses, nothing more than the player.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct PlayerState {
    pub revision: u64,
    pub track: Option<TrackInfo>,
    pub is_playing: bool,
    pub position_seconds: f64,
    pub volume_level: u8,
    pub muted: bool,
    /// The host is busy starting a track (loading it, moving in the queue). The controller only shows it.
    #[serde(default)]
    pub loading: bool,
    pub queue_index: i64,
    pub queue_len: u32,
    /// A window of the queue, not all of it: `QUEUE_WINDOW` items from `queue_start` on, around the current one.
    #[serde(default)]
    pub queue: Vec<QueueItem>,
    #[serde(default)]
    pub queue_start: u32,
    /// Devices paired with this host while its room is open; 0 when there is no room. Filled by the host.
    #[serde(default)]
    pub room_devices: u32,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct QueueItem {
    pub id: String,
    pub title: String,
    pub artist: String,
}

/// How many queue items a state carries, and how much of a title: a message has a limit.
pub const QUEUE_WINDOW: usize = 40;
const QUEUE_BEFORE_CURRENT: usize = 5;
const ITEM_TITLE_CHARS: usize = 80;
const ITEM_ARTIST_CHARS: usize = 60;
/// A state stays well under the limit of a message, so that nothing else ever has to be cut.
const STATE_BUDGET_BYTES: usize = MAX_MESSAGE_BYTES * 3 / 4;

impl PlayerState {
    /// Cuts what is too long, so that a state always fits in a message.
    pub fn trimmed(mut self) -> Self {
        if let Some(track) = &mut self.track {
            track.id = track.id.chars().take(MAX_TRACK_ID_CHARS).collect();
            track.title = track.title.chars().take(MAX_TEXT_CHARS).collect();
            track.artist = track.artist.chars().take(MAX_TEXT_CHARS).collect();
        }
        for item in &mut self.queue {
            item.id = item.id.chars().take(MAX_TRACK_ID_CHARS).collect();
            item.title = item.title.chars().take(ITEM_TITLE_CHARS).collect();
            item.artist = item.artist.chars().take(ITEM_ARTIST_CHARS).collect();
        }
        self.queue.truncate(QUEUE_WINDOW);
        while self.queue.len() > 1 && serde_json::to_vec(&self).map_or(0, |bytes| bytes.len()) > STATE_BUDGET_BYTES {
            self.queue.pop();
        }
        self
    }

    /// Which part of a queue of `len` items a state carries when `current` is playing: from a few before it.
    pub fn queue_window(len: usize, current: i64) -> std::ops::Range<usize> {
        let start = usize::try_from(current).unwrap_or(0).saturating_sub(QUEUE_BEFORE_CURRENT).min(len);
        start..(start + QUEUE_WINDOW).min(len)
    }
}

/// What the host sends.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Outgoing {
    Response { id: u64, accepted: bool, refusal: Option<Refusal> },
    State { state: PlayerState },
    Pong { seq: u64 },
}

impl Outgoing {
    pub fn accepted(id: u64) -> Self {
        Outgoing::Response { id, accepted: true, refusal: None }
    }

    pub fn refused(id: u64, refusal: Refusal) -> Self {
        Outgoing::Response { id, accepted: false, refusal: Some(refusal) }
    }
}

/// What the host receives, already looked at. A request keeps its id even when the command is no good, so the
/// answer can name it.
#[derive(Debug, Clone, PartialEq)]
pub enum Incoming {
    Request { id: u64, command: Result<Command, Refusal> },
    Ping { seq: u64 },
    /// The first message of a pairing: what the device calls itself.
    Hello { name: String },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DecodeError {
    TooLarge,
    /// Not JSON, or not a message of this protocol: the connection is closed, there is nothing to answer.
    Malformed,
}

#[derive(Deserialize)]
struct Raw {
    #[serde(rename = "type")]
    kind: String,
    id: Option<u64>,
    seq: Option<u64>,
    command: Option<Value>,
    name: Option<String>,
}

pub fn decode(bytes: &[u8]) -> Result<Incoming, DecodeError> {
    if bytes.len() > MAX_MESSAGE_BYTES {
        return Err(DecodeError::TooLarge);
    }
    let raw: Raw = serde_json::from_slice(bytes).map_err(|_| DecodeError::Malformed)?;
    match raw.kind.as_str() {
        "ping" => Ok(Incoming::Ping { seq: raw.seq.ok_or(DecodeError::Malformed)? }),
        "hello" => {
            let name = raw.name.ok_or(DecodeError::Malformed)?;
            if name.chars().count() > MAX_TEXT_CHARS {
                return Err(DecodeError::Malformed);
            }
            Ok(Incoming::Hello { name })
        }
        "request" => {
            let id = raw.id.ok_or(DecodeError::Malformed)?;
            let value = raw.command.ok_or(DecodeError::Malformed)?;
            Ok(Incoming::Request { id, command: parse_command(value) })
        }
        _ => Err(DecodeError::Malformed),
    }
}

fn parse_command(value: Value) -> Result<Command, Refusal> {
    let known = value.get("name").and_then(Value::as_str).is_some_and(|name| KNOWN_COMMANDS.contains(&name));
    if !known {
        return Err(Refusal::UnknownCommand);
    }
    let command: Command = serde_json::from_value(value).map_err(|_| Refusal::Invalid)?;
    command.check()?;
    Ok(command)
}

pub fn encode(message: &Outgoing) -> Result<Vec<u8>, DecodeError> {
    let bytes = serde_json::to_vec(message).map_err(|_| DecodeError::Malformed)?;
    if bytes.len() > MAX_MESSAGE_BYTES { Err(DecodeError::TooLarge) } else { Ok(bytes) }
}

/// What the controller reads from the host.
pub fn decode_outgoing(bytes: &[u8]) -> Option<Outgoing> {
    if bytes.len() > MAX_MESSAGE_BYTES {
        return None;
    }
    serde_json::from_slice(bytes).ok()
}

/// What a controller sends; the host only decodes it, but the controller side and the tests build it here.
pub fn encode_request(id: u64, command: &Command) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "type": "request", "id": id, "command": command })).unwrap_or_default()
}

pub fn encode_hello(name: &str) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "type": "hello", "name": name })).unwrap_or_default()
}

pub fn encode_ping(seq: u64) -> Vec<u8> {
    serde_json::to_vec(&serde_json::json!({ "type": "ping", "seq": seq })).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(text: &str) -> Result<Incoming, DecodeError> {
        decode(text.as_bytes())
    }

    #[test]
    fn a_request_for_each_known_command_is_understood() {
        for command in [
            Command::Play,
            Command::Pause,
            Command::Next { track_id: "abc".into() },
            Command::Previous { track_id: "abc".into() },
            Command::SetVolume { level: 40, muted: false },
            Command::PlayItem { position: 3, track_id: "abc".into() },
            Command::RemoveItem { position: 3, track_id: "abc".into() },
            Command::MoveItem { position: 3, track_id: "abc".into(), to: 0 },
            Command::AddItem { video_id: "dQw4w9WgXcQ".into(), title: "Song".into(), artist: "Band".into(), place: Place::Next },
            Command::StartQueue { items: vec![NewItem { video_id: "dQw4w9WgXcQ".into(), title: "Song".into(), artist: "Band".into() }] },
            Command::AddItems { items: vec![NewItem { video_id: "dQw4w9WgXcQ".into(), title: "Song".into(), artist: "Band".into() }], place: Place::End },
        ] {
            assert_eq!(decode(&encode_request(7, &command)), Ok(Incoming::Request { id: 7, command: Ok(command) }));
        }
        assert_eq!(decode(&encode_ping(3)), Ok(Incoming::Ping { seq: 3 }));
        assert_eq!(decode(&encode_hello("Moto")), Ok(Incoming::Hello { name: "Moto".into() }));
        assert_eq!(request(r#"{"type":"hello"}"#), Err(DecodeError::Malformed));
        let long = format!(r#"{{"type":"hello","name":"{}"}}"#, "n".repeat(201));
        assert_eq!(request(&long), Err(DecodeError::Malformed));
    }

    #[test]
    fn an_unknown_command_is_refused_and_keeps_its_id() {
        assert_eq!(
            request(r#"{"type":"request","id":9,"command":{"name":"delete_everything"}}"#),
            Ok(Incoming::Request { id: 9, command: Err(Refusal::UnknownCommand) })
        );
        // A command with no name, or with a name that is not text, is as unknown.
        assert_eq!(
            request(r#"{"type":"request","id":9,"command":{"x":1}}"#),
            Ok(Incoming::Request { id: 9, command: Err(Refusal::UnknownCommand) })
        );
        assert_eq!(
            request(r#"{"type":"request","id":9,"command":{"name":5}}"#),
            Ok(Incoming::Request { id: 9, command: Err(Refusal::UnknownCommand) })
        );
    }

    #[test]
    fn values_out_of_range_or_missing_are_invalid() {
        for text in [
            r#"{"type":"request","id":1,"command":{"name":"set_volume","level":101,"muted":false}}"#,
            r#"{"type":"request","id":1,"command":{"name":"set_volume","level":-1,"muted":false}}"#,
            r#"{"type":"request","id":1,"command":{"name":"set_volume","level":10}}"#,
            r#"{"type":"request","id":1,"command":{"name":"next"}}"#,
            r#"{"type":"request","id":1,"command":{"name":"next","track_id":""}}"#,
            r#"{"type":"request","id":1,"command":{"name":"play_item","position":-1,"track_id":"a"}}"#,
            r#"{"type":"request","id":1,"command":{"name":"play_item","position":10001,"track_id":"a"}}"#,
            r#"{"type":"request","id":1,"command":{"name":"remove_item","position":99999999999,"track_id":"a"}}"#,
            r#"{"type":"request","id":1,"command":{"name":"remove_item","position":1}}"#,
            r#"{"type":"request","id":1,"command":{"name":"move_item","position":1,"track_id":"a"}}"#,
            r#"{"type":"request","id":1,"command":{"name":"move_item","position":1,"track_id":"a","to":10001}}"#,
            r#"{"type":"request","id":1,"command":{"name":"move_item","position":1,"track_id":"","to":2}}"#,
        ] {
            assert_eq!(request(text), Ok(Incoming::Request { id: 1, command: Err(Refusal::Invalid) }), "{text}");
        }
        let long = "x".repeat(65);
        let text = format!(r#"{{"type":"request","id":1,"command":{{"name":"next","track_id":"{long}"}}}}"#);
        assert_eq!(request(&text), Ok(Incoming::Request { id: 1, command: Err(Refusal::Invalid) }));
    }

    #[test]
    fn what_is_not_a_message_closes_the_connection() {
        for text in ["", "not json", "[]", "{}", r#"{"type":"fly"}"#, r#"{"type":"request"}"#, r#"{"type":"request","id":1}"#, r#"{"type":"ping"}"#, r#"{"type":"request","id":"1","command":{"name":"play"}}"#] {
            assert_eq!(request(text), Err(DecodeError::Malformed), "{text:?}");
        }
        assert_eq!(decode(&[0xff, 0xfe, 0x00]), Err(DecodeError::Malformed));
        // Deep nesting is refused by the parser, not followed.
        let deep = format!("{}{}", "[".repeat(4_000), "]".repeat(4_000));
        assert_eq!(decode(deep.as_bytes()), Err(DecodeError::Malformed));
    }

    #[test]
    fn a_message_over_the_limit_is_refused_before_it_is_read() {
        let big = vec![b' '; MAX_MESSAGE_BYTES + 1];
        assert_eq!(decode(&big), Err(DecodeError::TooLarge));
        let base = r#"{"type":"ping","seq":1}"#;
        let at_the_limit = format!("{base}{}", " ".repeat(MAX_MESSAGE_BYTES - base.len()));
        assert_eq!(at_the_limit.len(), MAX_MESSAGE_BYTES);
        assert_eq!(decode(at_the_limit.as_bytes()), Ok(Incoming::Ping { seq: 1 }));
    }

    #[test]
    fn an_added_item_names_a_real_video_and_a_sane_text() {
        let add = |id: &str, title: &str| Command::AddItem { video_id: id.into(), title: title.into(), artist: "Band".into(), place: Place::End };
        assert_eq!(add("dQw4w9WgXcQ", "Song").check(), Ok(()));
        for bad in [add("short", "Song"), add("dQw4w9WgXcQ/../x", "Song"), add("dQw4w9WgXcQ", " "), add("dQw4w9WgXcQ", "a
b"), add("dQw4w9WgXcQ", &"x".repeat(201))] {
            assert_eq!(bad.check(), Err(Refusal::Invalid), "{bad:?}");
        }
    }

    #[test]
    fn a_queue_to_start_is_not_empty_not_long_and_made_of_real_videos() {
        let item = |id: &str| NewItem { video_id: id.into(), title: "Song".into(), artist: "Band".into() };
        assert_eq!(Command::StartQueue { items: vec![item("dQw4w9WgXcQ")] }.check(), Ok(()));
        assert_eq!(Command::StartQueue { items: vec![] }.check(), Err(Refusal::Invalid));
        assert_eq!(Command::StartQueue { items: vec![item("dQw4w9WgXcQ"); MAX_START_ITEMS + 1] }.check(), Err(Refusal::Invalid));
        assert_eq!(Command::StartQueue { items: vec![item("dQw4w9WgXcQ"), item("bad")] }.check(), Err(Refusal::Invalid));
    }

    #[test]
    fn only_a_controller_may_command() {
        for command in [
            Command::Play,
            Command::Pause,
            Command::Next { track_id: "a".into() },
            Command::Previous { track_id: "a".into() },
            Command::SetVolume { level: 1, muted: false },
            Command::PlayItem { position: 0, track_id: "a".into() },
            Command::RemoveItem { position: 0, track_id: "a".into() },
            Command::MoveItem { position: 0, track_id: "a".into(), to: 1 },
            Command::AddItem { video_id: "dQw4w9WgXcQ".into(), title: "Song".into(), artist: "Band".into(), place: Place::Next },
            Command::StartQueue { items: vec![NewItem { video_id: "dQw4w9WgXcQ".into(), title: "Song".into(), artist: "Band".into() }] },
            Command::AddItems { items: vec![NewItem { video_id: "dQw4w9WgXcQ".into(), title: "Song".into(), artist: "Band".into() }], place: Place::End },
        ] {
            assert!(allows(Role::Controller, &command));
            assert!(!allows(Role::Guest, &command));
        }
    }

    #[test]
    fn a_state_always_fits_in_a_message() {
        let state = PlayerState {
            revision: 1,
            track: Some(TrackInfo { id: "i".repeat(5_000), title: "t".repeat(50_000), artist: "a".repeat(50_000), duration_seconds: 1.0 }),
            is_playing: true,
            position_seconds: 0.0,
            volume_level: 10,
            muted: false,
            queue_index: 0,
            queue_len: 1,
            ..Default::default()
        }
        .trimmed();
        assert!(encode(&Outgoing::State { state }).is_ok());
    }

    #[test]
    fn the_queue_window_follows_the_current_item_and_stays_inside_the_queue() {
        assert_eq!(PlayerState::queue_window(0, 0), 0..0);
        assert_eq!(PlayerState::queue_window(10, 0), 0..10);
        assert_eq!(PlayerState::queue_window(10, -1), 0..10);
        assert_eq!(PlayerState::queue_window(500, 100), 95..135);
        assert_eq!(PlayerState::queue_window(500, 499), 494..500);
        assert_eq!(PlayerState::queue_window(3, 99), 3..3);
    }

    #[test]
    fn a_state_with_a_long_queue_still_fits_and_keeps_its_first_items() {
        let items: Vec<QueueItem> = (0..500).map(|n| QueueItem { id: format!("{n}-{}", "i".repeat(500)), title: "t".repeat(5_000), artist: "a".repeat(5_000) }).collect();
        let state = PlayerState { queue: items, queue_len: 500, ..Default::default() }.trimmed();
        assert!(!state.queue.is_empty() && state.queue.len() <= QUEUE_WINDOW);
        assert!(state.queue[0].id.starts_with("0-"));
        assert!(state.queue.iter().all(|i| i.title.chars().count() <= 80 && i.artist.chars().count() <= 60 && i.id.chars().count() <= 64));
        assert!(encode(&Outgoing::State { state }).is_ok());
    }

    #[test]
    fn a_state_from_an_older_host_without_a_queue_still_reads() {
        let old = r#"{"type":"state","state":{"revision":1,"track":null,"is_playing":false,"position_seconds":0.0,"volume_level":5,"muted":false,"queue_index":-1,"queue_len":0}}"#;
        match decode_outgoing(old.as_bytes()) {
            Some(Outgoing::State { state }) => assert!(state.queue.is_empty() && state.room_devices == 0),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn answers_name_the_request_they_belong_to() {
        assert_eq!(Outgoing::accepted(4), Outgoing::Response { id: 4, accepted: true, refusal: None });
        let refused = Outgoing::refused(5, Refusal::StaleTrack);
        let text = String::from_utf8(encode(&refused).unwrap()).unwrap();
        assert!(text.contains(r#""id":5"#) && text.contains(r#""refusal":"stale_track""#), "{text}");
    }
}
