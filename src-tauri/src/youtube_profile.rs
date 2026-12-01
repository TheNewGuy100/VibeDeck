//! The name and picture of the connected account, to show who is signed in. It is asked for any account,
//! with or without a subscription: it identifies the session and gives no access to YouTube Music.
//!
//! Only those two leave this module. They are not written to disk and not logged.

use serde::Serialize;
use serde_json::Value;

const MAX_NAME_CHARS: usize = 80;

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AccountProfile {
    pub name: String,
    pub photo_url: Option<String>,
}

fn first<'a>(value: &'a Value, key: &str) -> Option<&'a Value> {
    match value {
        Value::Object(map) => map.get(key).or_else(|| map.values().find_map(|child| first(child, key))),
        Value::Array(items) => items.iter().find_map(|child| first(child, key)),
        _ => None,
    }
}

/// Pictures come from Google's picture hosts only.
fn picture(url: &str) -> Option<String> {
    let parsed = url::Url::parse(url).ok()?;
    let host = parsed.host_str()?;
    let known = ["googleusercontent.com", "ggpht.com"].iter().any(|domain| host == *domain || host.ends_with(&format!(".{domain}")));
    (parsed.scheme() == "https" && known && parsed.username().is_empty() && url.len() <= 1024).then(|| url.to_string())
}

/// Reads the header of the active account, and nothing else of the menu (which also carries the e-mail).
pub(crate) fn parse(payload: &Value) -> Option<AccountProfile> {
    let header = first(payload, "activeAccountHeaderRenderer")?;
    let name: String = crate::youtube_home::text_runs(header.get("accountName"))
        .chars()
        .filter(|c| !c.is_control() && !matches!(c, '\u{200E}' | '\u{200F}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'))
        .take(MAX_NAME_CHARS)
        .collect();
    if name.trim().is_empty() {
        return None;
    }
    let photo_url = header
        .pointer("/accountPhoto/thumbnails")
        .and_then(Value::as_array)
        .and_then(|sizes| sizes.last())
        .and_then(|size| size.get("url"))
        .and_then(Value::as_str)
        .and_then(picture);
    Some(AccountProfile { name: name.trim().to_string(), photo_url })
}

#[tauri::command]
pub async fn youtube_account_profile(app: tauri::AppHandle) -> Result<AccountProfile, String> {
    let payload = crate::youtube_browse::account_menu(&app).await.map_err(|code| {
        crate::write_native_log(&app, &format!("YouTube account profile failed ({code})"));
        "youtube_profile_unavailable".to_string()
    })?;
    let profile = parse(&payload);
    crate::write_native_log(&app, &format!("YouTube account profile: found={}, picture={}", profile.is_some(), profile.as_ref().is_some_and(|found| found.photo_url.is_some())));
    profile.ok_or_else(|| "youtube_profile_unavailable".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // A made-up account.
    fn menu(name: &str, photo: &str) -> Value {
        json!({"actions": [{"openPopupAction": {"popup": {"multiPageMenuRenderer": {"header": {"activeAccountHeaderRenderer": {
            "accountName": {"runs": [{"text": name}]},
            "email": {"runs": [{"text": "alguem@example.com"}]},
            "accountPhoto": {"thumbnails": [{"url": "https://yt3.ggpht.com/small=s32"}, {"url": photo}]}
        }}}}}}]})
    }

    #[test]
    fn only_the_name_and_the_largest_picture_come_out() {
        let profile = parse(&menu(" Pessoa\u{202E} Exemplo ", "https://yt3.ggpht.com/big=s108")).unwrap();
        assert_eq!(profile, AccountProfile { name: "Pessoa Exemplo".into(), photo_url: Some("https://yt3.ggpht.com/big=s108".into()) });
        assert!(!serde_json::to_string(&profile).unwrap().contains("example.com"));
    }

    #[test]
    fn a_picture_from_anywhere_else_is_left_out() {
        for photo in ["http://yt3.ggpht.com/a", "https://ggpht.com.example.com/a", "https://example.com/a", "https://user@lh3.googleusercontent.com/a", "javascript:alert(1)"] {
            assert_eq!(parse(&menu("Pessoa", photo)).unwrap().photo_url, None, "{photo}");
        }
        assert!(parse(&menu("Pessoa", "https://lh3.googleusercontent.com/a")).unwrap().photo_url.is_some());
    }

    #[test]
    fn a_menu_without_an_account_gives_nothing() {
        assert_eq!(parse(&json!({"actions": []})), None);
        assert_eq!(parse(&menu("  ", "https://yt3.ggpht.com/a")), None);
    }
}
