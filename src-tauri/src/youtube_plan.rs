//! Whether the connected YouTube Music account has a subscription. For an account confirmed as free, the app
//! does not use YouTube Music (playback, saved tracks, downloads, browsing); local music is not affected.
//!
//! The answer comes from two flags of the home page the app already downloads (an unofficial interface):
//! `LOGGED_IN` and `IS_SUBSCRIBER`. Only a signed-in page with a readable flag confirms anything. A page that
//! says nothing keeps the last confirmed answer, and with none the account is *unconfirmed*: it is not
//! blocked, and never called free. Only the answer is kept on disk, and cleared with the session.

use std::sync::Mutex;

use serde::Serialize;
use tauri::{Emitter, Manager};

/// The code every refused call returns.
pub const REFUSAL: &str = "youtube_subscription_required";
/// The same refusal, for the places that answer the person with a sentence instead of a code.
pub const REFUSAL_MESSAGE: &str = "Contas sem assinatura não usam o YouTube Music no VibeDeck.";
const FILE: &str = "youtube-plan.txt";

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Plan {
    Subscriber,
    Free,
    Unconfirmed,
}

impl Plan {
    fn as_str(self) -> &'static str {
        match self {
            Plan::Subscriber => "subscriber",
            Plan::Free => "free",
            Plan::Unconfirmed => "unconfirmed",
        }
    }

    fn parse(text: &str) -> Plan {
        match text.trim() {
            "subscriber" => Plan::Subscriber,
            "free" => Plan::Free,
            _ => Plan::Unconfirmed,
        }
    }
}

/// `None` when the flag is missing, is not a boolean or says two different things.
fn flag(html: &str, name: &str) -> Option<bool> {
    let pattern = regex::Regex::new(&format!(r#""{name}"\s*:\s*(true|false)\b"#)).ok()?;
    let mut values = pattern.captures_iter(html).map(|found| &found[1] == "true");
    let first = values.next()?;
    values.all(|value| value == first).then_some(first)
}

pub(crate) fn classify(html: &str) -> Plan {
    match (flag(html, "LOGGED_IN"), flag(html, "IS_SUBSCRIBER")) {
        (Some(true), Some(true)) => Plan::Subscriber,
        (Some(true), Some(false)) => Plan::Free,
        _ => Plan::Unconfirmed,
    }
}

/// A page that confirms nothing changes nothing.
fn after(previous: Plan, observed: Plan) -> Plan {
    if observed == Plan::Unconfirmed { previous } else { observed }
}

/// `None` until read from disk.
static CURRENT: Mutex<Option<Plan>> = Mutex::new(None);

fn path(app: &tauri::AppHandle) -> Option<std::path::PathBuf> {
    app.path().app_data_dir().ok().map(|dir| dir.join(FILE))
}

pub(crate) fn current(app: &tauri::AppHandle) -> Plan {
    let mut held = CURRENT.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    *held.get_or_insert_with(|| {
        path(app).and_then(|file| std::fs::read_to_string(file).ok()).map_or(Plan::Unconfirmed, |text| Plan::parse(&text))
    })
}

fn set(app: &tauri::AppHandle, plan: Plan) {
    if current(app) == plan {
        return;
    }
    *CURRENT.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = Some(plan);
    if let Some(file) = path(app) {
        let saved = if plan == Plan::Unconfirmed { std::fs::remove_file(file) } else { std::fs::write(file, plan.as_str()) };
        if saved.is_err_and(|error| error.kind() != std::io::ErrorKind::NotFound) {
            crate::write_native_log(app, "YouTube plan: the answer could not be saved");
        }
    }
    crate::write_native_log(app, &format!("YouTube plan: {}", plan.as_str()));
    apply(app, plan);
    let _ = app.emit("youtube-plan", plan);
}

/// What the answer changes beyond refusing new calls: downloads wait, and a YouTube track stops.
pub(crate) fn apply(app: &tauri::AppHandle, plan: Plan) {
    let free = plan == Plan::Free;
    crate::track_cache::service::hold(app, crate::track_cache::worker::Hold::Plan, free);
    if free && crate::audio::AudioEngine::activation().is_some_and(|playing| playing.track.source == "youtube") {
        crate::stop_audio(app.clone());
    }
}

/// Reads the flags of a home page that was downloaded with the account's session.
pub(crate) fn observe(app: &tauri::AppHandle, body: &[u8]) {
    let observed = classify(&String::from_utf8_lossy(body));
    set(app, after(current(app), observed));
}

/// The session changed (sign-out): nothing known about the old account holds, nor its cached page.
pub(crate) fn forget(app: &tauri::AppHandle) {
    crate::youtube_page::invalidate();
    set(app, Plan::Unconfirmed);
}

fn allowed(plan: Plan) -> Result<(), String> {
    if plan == Plan::Free { Err(REFUSAL.to_string()) } else { Ok(()) }
}

/// For work nobody asked for by hand (preparing, browsing, downloading): refuses a free account.
pub(crate) fn ensure(app: &tauri::AppHandle) -> Result<(), String> {
    allowed(current(app))
}

/// For something the person asked for: with nothing confirmed yet it first looks at the page (when there is a
/// connection), and a refusal brings the notice back.
pub(crate) async fn require(app: &tauri::AppHandle) -> Result<(), String> {
    if current(app) == Plan::Unconfirmed && crate::connectivity::hub().state() == crate::connectivity::NetState::Online {
        // Fetching the page observes it; a failure leaves the account unconfirmed.
        let _ = crate::youtube_page::home_html(app).await;
    }
    ensure(app).inspect_err(|_| {
        let _ = app.emit("youtube-plan-refused", ());
    })
}

#[tauri::command]
pub fn get_youtube_plan(app: tauri::AppHandle) -> Plan {
    current(&app)
}

/// Looks again, with a fresh page: after connecting, or when the person subscribed meanwhile.
#[tauri::command]
pub async fn check_youtube_plan(app: tauri::AppHandle) -> Result<Plan, String> {
    crate::youtube_page::invalidate();
    crate::youtube_page::home_html(&app).await.map_err(|_| "youtube_plan_unavailable".to_string())?;
    Ok(current(&app))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn page(logged: &str, subscriber: &str) -> String {
        format!(r#"ytcfg.set({{"LOGGED_IN":{logged},"IS_SUBSCRIBER": {subscriber},"OTHER":1}});"#)
    }

    #[test]
    fn only_a_signed_in_page_with_a_readable_flag_confirms_a_plan() {
        assert_eq!(classify(&page("true", "true")), Plan::Subscriber);
        assert_eq!(classify(&page("true", "false")), Plan::Free);
        for unreadable in [page("false", "false"), page("false", "true"), page("true", "\"yes\""), page("true", "falsey"), r#"{"LOGGED_IN":true}"#.to_string(), String::new()] {
            assert_eq!(classify(&unreadable), Plan::Unconfirmed, "{unreadable}");
        }
    }

    #[test]
    fn a_page_that_contradicts_itself_confirms_nothing() {
        let both = page("true", "true") + &page("true", "false");
        assert_eq!(classify(&both), Plan::Unconfirmed);
        assert_eq!(classify(&(page("true", "false") + &page("true", "false"))), Plan::Free);
    }

    #[test]
    fn an_unreadable_page_keeps_the_last_confirmed_answer() {
        assert_eq!(after(Plan::Free, Plan::Unconfirmed), Plan::Free);
        assert_eq!(after(Plan::Subscriber, Plan::Unconfirmed), Plan::Subscriber);
        assert_eq!(after(Plan::Free, Plan::Subscriber), Plan::Subscriber);
        assert_eq!(after(Plan::Unconfirmed, Plan::Unconfirmed), Plan::Unconfirmed);
    }

    #[test]
    fn only_a_confirmed_free_account_is_refused() {
        assert_eq!(allowed(Plan::Free), Err(REFUSAL.to_string()));
        assert!(allowed(Plan::Subscriber).is_ok() && allowed(Plan::Unconfirmed).is_ok());
        for plan in [Plan::Free, Plan::Subscriber, Plan::Unconfirmed] {
            assert_eq!(Plan::parse(plan.as_str()), plan);
        }
        assert_eq!(Plan::parse("garbage"), Plan::Unconfirmed);
    }
}
