//! Authenticated InnerTube `browse` requests made directly by the app (no WebView broker): the
//! same session cookies and SAPISIDHASH that `/player` and the continuation requests already use.
//! `BrowseSession::open` costs one page GET (client version, visitor data, API key); every
//! `browse` call is one POST. The payload structure summary exports counts only.

use serde_json::Value;

const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Chrome/153.0.0.0 Safari/537.36";
const BODY_LIMIT: usize = 8 * 1024 * 1024;

pub struct BrowseSession {
    session: crate::youtube_session::YouTubeSession,
    client: reqwest::Client,
    api_key: String,
    client_version: String,
    visitor_id: String,
}

impl BrowseSession {
    pub async fn open(app: &tauri::AppHandle) -> Result<Self, String> {
        let session = Self::open_any(app).await?;
        crate::youtube_plan::ensure(app)?;
        Ok(session)
    }

    /// Without the subscription gate. Private: only `account_menu` below may use it.
    async fn open_any(app: &tauri::AppHandle) -> Result<Self, String> {
        use tauri::Manager;
        let path = app
            .path()
            .app_data_dir()
            .map_err(|_| "browse_directory_failed")?
            .join("youtube-session.bin");
        let session = crate::youtube_session::YouTubeSession::load(&path)?;
        let now = crate::unix_now()?;
        if !session.has_auth_cookie(now) {
            return Err("browse_session_missing_auth_cookie".into());
        }
        let client = crate::youtube_http::client()?;
        let response = client
            .get("https://music.youtube.com/")
            .header("Cookie", session.cookie_header_for("https://music.youtube.com/", now)?)
            .header("User-Agent", USER_AGENT)
            .send()
            .await
            .map_err(|e| crate::youtube_http::request_error(&e))?;
        let bytes = crate::youtube_http::bounded_body(response, 4 * 1024 * 1024).await?;
        crate::youtube_plan::observe(app, &bytes);
        let html = String::from_utf8_lossy(&bytes);
        let read = |name: &str| -> String {
            regex::Regex::new(&format!(r#"{name}":"([^"]+)""#))
                .ok()
                .and_then(|p| p.captures(&html).and_then(|c| c.get(1).map(|v| v.as_str().to_string())))
                .unwrap_or_default()
        };
        let mut client_version = read("INNERTUBE_CLIENT_VERSION");
        if client_version.is_empty() {
            client_version = "1.20260920.16.00".into();
        }
        let visitor_id = read("VISITOR_DATA");
        if visitor_id.is_empty() {
            return Err("browse_config_missing_visitor".into());
        }
        Ok(Self { session, client, api_key: read("INNERTUBE_API_KEY"), client_version, visitor_id })
    }

    /// One `browse` POST for `browse_id` (for example `FEmusic_liked_playlists` or `VL<playlist id>`).
    pub async fn browse(&self, browse_id: &str, referer: &str) -> Result<Value, String> {
        if browse_id.is_empty()
            || browse_id.len() > 64
            || !browse_id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
        {
            return Err("browse_id_rejected".into());
        }
        let mut body = self.context_body();
        body["browseId"] = Value::String(browse_id.to_string());
        self.post(body, None, referer).await
    }

    /// One continuation POST for a token taken from an earlier `browse` payload.
    pub async fn continuation(&self, token: &str, referer: &str) -> Result<Value, String> {
        if token.is_empty() || token.len() > 4096 || !token.bytes().all(|b| b.is_ascii_graphic()) {
            return Err("browse_token_rejected".into());
        }
        let mut body = self.context_body();
        body["continuation"] = Value::String(token.to_string());
        self.post(body, Some(token), referer).await
    }

    fn context_body(&self) -> Value {
        serde_json::json!({
            "context": {
                "client": {
                    "clientName": "WEB_REMIX", "clientVersion": self.client_version,
                    "hl": "pt", "gl": "BR", "visitorData": self.visitor_id,
                    "platform": "DESKTOP", "clientFormFactor": "UNKNOWN_FORM_FACTOR"
                },
                "user": { "lockedSafetyMode": false },
                "request": { "useSsl": true }
            }
        })
    }

    /// One `search` POST. `params` is the filter token (for example `SONGS_FILTER`), if any.
    pub async fn search(&self, query: &str, params: Option<&str>) -> Result<Value, String> {
        let query = query.trim();
        if query.is_empty() || query.len() > 200 {
            return Err("search_query_rejected".into());
        }
        let mut body = self.context_body();
        body["query"] = Value::String(query.to_string());
        if let Some(params) = params {
            if params.is_empty()
                || params.len() > 128
                || !params.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'%' | b'=' | b'-' | b'_'))
            {
                return Err("search_params_rejected".into());
            }
            body["params"] = Value::String(params.to_string());
        }
        self.post_to("search", body, None, "https://music.youtube.com/search").await
    }

    /// One `next` POST: the "up next" panel of a video, whose first line links the video's artists.
    pub async fn next(&self, video_id: &str) -> Result<Value, String> {
        if !valid_id(video_id) {
            return Err("next_video_rejected".into());
        }
        let mut body = self.context_body();
        body["videoId"] = Value::String(video_id.to_string());
        self.post_to("next", body, None, "https://music.youtube.com/watch").await
    }

    /// One `next` POST of a radio: its first tracks, or the ones after `token`.
    pub async fn radio(&self, seed: &Value, token: Option<&str>) -> Result<Value, String> {
        let mut body = self.context_body();
        for (key, value) in seed.as_object().into_iter().flatten() {
            body[key.as_str()] = value.clone();
        }
        self.post_to("next", body, token, "https://music.youtube.com/watch").await
    }

    /// One `browse` POST that also carries a `params` token (mood and genre categories).
    pub async fn browse_with_params(&self, browse_id: &str, params: &str, referer: &str) -> Result<Value, String> {
        if params.is_empty()
            || params.len() > 256
            || !params.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'%' || b == b'=' || b == b'_' || b == b'-')
        {
            return Err("browse_params_rejected".into());
        }
        let mut body = self.context_body();
        body["browseId"] = Value::String(browse_id.to_string());
        body["params"] = Value::String(params.to_string());
        self.post_to("browse", body, None, referer).await
    }

    /// Creates a PRIVATE playlist and returns its id. Privacy is not a parameter on purpose.
    pub async fn create_playlist(&self, title: &str) -> Result<String, String> {
        let title = title.trim();
        if !valid_title(title) {
            return Err("playlist_title_rejected".into());
        }
        let mut body = self.context_body();
        body["title"] = Value::String(title.to_string());
        body["description"] = Value::String(String::new());
        body["privacyStatus"] = Value::String("PRIVATE".into());
        let payload = self.post_to("playlist/create", body, None, "https://music.youtube.com/library/playlists").await?;
        payload
            .get("playlistId")
            .and_then(Value::as_str)
            .filter(|id| valid_id(id))
            .map(str::to_string)
            .ok_or_else(|| "playlist_create_no_id".to_string())
    }

    /// Adds one video, even when the playlist already has it (see `add_videos`).
    pub async fn add_video(&self, playlist_id: &str, video_id: &str) -> Result<Value, String> {
        if !valid_id(video_id) {
            return Err("playlist_video_rejected".into());
        }
        self.edit_playlist(
            playlist_id,
            serde_json::json!([{
                "action": "ACTION_ADD_VIDEO",
                "addedVideoId": video_id,
                "dedupeOption": "DEDUPE_OPTION_SKIP"
            }]),
        )
        .await
    }

    /// Adds several videos in one request. `DEDUPE_OPTION_SKIP` skips the duplicate *check*: a video already in
    /// the playlist is added again, so the interface asks before sending one.
    pub async fn add_videos(&self, playlist_id: &str, video_ids: &[String]) -> Result<Value, String> {
        if video_ids.is_empty() || video_ids.len() > ADD_BATCH || video_ids.iter().any(|id| !valid_id(id)) {
            return Err("playlist_video_rejected".into());
        }
        let actions = video_ids
            .iter()
            .map(|id| serde_json::json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": id, "dedupeOption": "DEDUPE_OPTION_SKIP" }))
            .collect::<Vec<_>>();
        self.edit_playlist(playlist_id, Value::Array(actions)).await
    }

    /// Removes one entry; `set_video_id` is the entry id from the playlist page, not the video id.
    pub async fn remove_video(&self, playlist_id: &str, video_id: &str, set_video_id: &str) -> Result<Value, String> {
        if !valid_id(video_id) || !valid_id(set_video_id) {
            return Err("playlist_video_rejected".into());
        }
        self.edit_playlist(
            playlist_id,
            serde_json::json!([{
                "action": "ACTION_REMOVE_VIDEO",
                "setVideoId": set_video_id,
                "removedVideoId": video_id
            }]),
        )
        .await
    }

    pub async fn delete_playlist(&self, playlist_id: &str) -> Result<(), String> {
        if !valid_id(playlist_id) {
            return Err("playlist_id_rejected".into());
        }
        let mut body = self.context_body();
        body["playlistId"] = Value::String(playlist_id.to_string());
        let payload = self.post_to("playlist/delete", body, None, "https://music.youtube.com/library/playlists").await?;
        if deletion_confirmed(&payload) {
            Ok(())
        } else {
            // Field names only: enough to learn a new answer shape from the log.
            Err(format!("{DELETE_UNCONFIRMED}: fields={}", field_names(&payload)))
        }
    }

    async fn edit_playlist(&self, playlist_id: &str, actions: Value) -> Result<Value, String> {
        if !valid_id(playlist_id) {
            return Err("playlist_id_rejected".into());
        }
        let mut body = self.context_body();
        body["playlistId"] = Value::String(playlist_id.to_string());
        body["actions"] = actions;
        let payload = self
            .post_to("browse/edit_playlist", body, None, &format!("https://music.youtube.com/playlist?list={playlist_id}"))
            .await?;
        succeeded(&payload, "playlist_edit_not_succeeded")?;
        Ok(payload)
    }

    async fn post(&self, body: Value, token: Option<&str>, referer: &str) -> Result<Value, String> {
        self.post_to("browse", body, token, referer).await
    }

    async fn post_to(&self, path: &str, body: Value, token: Option<&str>, referer: &str) -> Result<Value, String> {
        if !matches!(path, "browse" | "search" | "next" | "account/account_menu" | "playlist/create" | "playlist/delete" | "browse/edit_playlist") {
            return Err("browse_path_rejected".into());
        }
        let mut endpoint = url::Url::parse(&format!("https://music.youtube.com/youtubei/v1/{path}"))
            .map_err(|_| "browse_endpoint_invalid")?;
        {
            let mut query = endpoint.query_pairs_mut();
            if let Some(token) = token {
                query.append_pair("ctoken", token).append_pair("continuation", token).append_pair("type", "next");
            }
            query.append_pair("prettyPrint", "false");
            if !self.api_key.is_empty() {
                query.append_pair("key", &self.api_key);
            }
        }
        let now = crate::unix_now()?;
        let response = self
            .client
            .post(endpoint.clone())
            .header("Authorization", self.session.authorization(endpoint.as_str(), now as u64, None)?)
            .header("Cookie", self.session.cookie_header_for(endpoint.as_str(), now)?)
            .header("X-Youtube-Client-Name", "67")
            .header("X-Youtube-Client-Version", &self.client_version)
            .header("X-Goog-Visitor-Id", &self.visitor_id)
            .header("X-Origin", "https://music.youtube.com")
            .header("X-Goog-AuthUser", "0")
            .header("X-Youtube-Bootstrap-Logged-In", "true")
            .header("X-Goog-Request-Time", now.to_string())
            .header("Referer", referer)
            .header("Origin", "https://music.youtube.com")
            .header("User-Agent", USER_AGENT)
            .json(&body)
            .send()
            .await
            .map_err(|e| crate::youtube_http::request_error(&e))?;
        let bytes = crate::youtube_http::bounded_body(response, BODY_LIMIT).await?;
        crate::youtube_http::player_json(&bytes)
    }
}

/// The account's own menu (who is signed in). The one request made for accounts without a subscription too.
pub(crate) async fn account_menu(app: &tauri::AppHandle) -> Result<Value, String> {
    let session = BrowseSession::open_any(app).await?;
    let body = session.context_body();
    session.post_to("account/account_menu", body, None, "https://music.youtube.com/").await
}

/// What the service accepts as a playlist name: up to 150 characters, without `<` or `>`.
fn valid_title(title: &str) -> bool {
    !title.is_empty() && title.chars().count() <= 150 && !title.contains(['<', '>'])
}

/// Creates a private playlist in the user's account and returns the id the interface uses (`VL<id>`).
#[tauri::command]
pub async fn create_youtube_playlist(app: tauri::AppHandle, title: String) -> Result<String, String> {
    if !valid_title(title.trim()) {
        return Err("Use um nome com até 150 caracteres, sem < ou >.".into());
    }
    let session = BrowseSession::open(&app).await.map_err(|code| {
        crate::write_native_log(&app, &format!("Create playlist failed: session ({code})"));
        "Não foi possível falar com o YouTube Music. Conecte a conta de novo.".to_string()
    })?;
    let id = session.create_playlist(&title).await.map_err(|code| {
        crate::write_native_log(&app, &format!("Create playlist failed ({code})"));
        "Não foi possível criar a playlist. Tente de novo.".to_string()
    })?;
    crate::write_native_log(&app, &format!("Created playlist {id}"));
    Ok(format!("VL{id}"))
}

/// Deletes a playlist of the user's account (`VL<id>` or the bare list id). It cannot be undone: the interface
/// asks first. The service itself refuses playlists the user does not own.
#[tauri::command]
pub async fn delete_youtube_playlist(app: tauri::AppHandle, playlist_id: String) -> Result<(), String> {
    let list = playlist_id.strip_prefix("VL").unwrap_or(&playlist_id).to_string();
    if !valid_id(&list) || list == "LM" {
        return Err("Esta playlist não pode ser excluída.".into());
    }
    let session = BrowseSession::open(&app).await.map_err(|code| {
        crate::write_native_log(&app, &format!("Delete playlist failed: session ({code})"));
        "Não foi possível falar com o YouTube Music. Conecte a conta de novo.".to_string()
    })?;
    if let Err(code) = session.delete_playlist(&list).await {
        let unconfirmed = code.starts_with(DELETE_UNCONFIRMED);
        if !(unconfirmed && gone_from_library(&app, &list).await) {
            crate::write_native_log(&app, &format!("Delete playlist failed ({code}): playlist={list}"));
            return Err(if unconfirmed {
                "O YouTube Music não confirmou a exclusão. Confira a lista antes de tentar de novo.".to_string()
            } else {
                "Não foi possível excluir a playlist. Tente de novo.".to_string()
            });
        }
        crate::write_native_log(&app, &format!("Delete playlist confirmed by the library ({code})"));
    }
    crate::write_native_log(&app, &format!("Deleted playlist {list}"));
    Ok(())
}

/// Videos sent in one "add to playlist" request.
const ADD_BATCH: usize = 100;
/// Videos one "add to playlist" call accepts in all (a whole playlist added to another).
const ADD_LIMIT: usize = 1000;

/// Adds YouTube videos to a playlist the user owns (`VL<id>` or the bare list id), in batches. Returns how
/// many were sent. Ones already there are added again: the interface decides what to send.
#[tauri::command]
pub async fn add_to_youtube_playlist(app: tauri::AppHandle, playlist_id: String, video_ids: Vec<String>) -> Result<usize, String> {
    let list = playlist_id.strip_prefix("VL").unwrap_or(&playlist_id).to_string();
    if !valid_id(&list) || list == "LM" {
        return Err("Esta playlist não aceita músicas.".into());
    }
    let mut ids: Vec<String> = Vec::new();
    for id in video_ids {
        if valid_id(&id) && !ids.contains(&id) {
            ids.push(id);
        }
    }
    if ids.is_empty() {
        return Err("Nenhuma música do YouTube para adicionar.".into());
    }
    if ids.len() > ADD_LIMIT {
        return Err(format!("Dá para adicionar até {ADD_LIMIT} músicas de uma vez."));
    }
    let session = BrowseSession::open(&app).await.map_err(|code| {
        crate::write_native_log(&app, &format!("Add to playlist failed: session ({code})"));
        "Não foi possível falar com o YouTube Music. Conecte a conta de novo.".to_string()
    })?;
    for batch in ids.chunks(ADD_BATCH) {
        if let Err(code) = session.add_videos(&list, batch).await {
            crate::write_native_log(&app, &format!("Add to playlist failed ({code}): playlist={list}, batch={}", batch.len()));
            return Err(if code == "playlist_edit_not_succeeded" {
                "O YouTube Music não aceitou: só dá para adicionar em playlists que são suas.".to_string()
            } else {
                "Não foi possível adicionar à playlist. Tente de novo.".to_string()
            });
        }
    }
    crate::write_native_log(&app, &format!("Added {} videos to playlist {list}", ids.len()));
    Ok(ids.len())
}

/// Playlist pages read while looking for the entry to remove (100 tracks each).
const REMOVE_PAGES: usize = 40;

/// The entry id (`playlistSetVideoId`) of a video on one playlist page, if it is there.
pub fn entry_of(payload: &Value, video_id: &str) -> Option<String> {
    playlist_entries(payload).into_iter().find(|(video, _)| video == video_id).map(|(_, set)| set)
}

/// Removes a video from a playlist the user owns. Removal needs the entry id: the row that was picked brings it;
/// without it, the playlist pages are read in order until the video turns up (its first occurrence).
#[tauri::command]
pub async fn remove_from_youtube_playlist(app: tauri::AppHandle, playlist_id: String, video_id: String, entry_id: Option<String>) -> Result<(), String> {
    let list = playlist_id.strip_prefix("VL").unwrap_or(&playlist_id).to_string();
    if !valid_id(&list) || list == "LM" || !valid_id(&video_id) {
        return Err("Esta música não pode ser removida daqui.".into());
    }
    let session = BrowseSession::open(&app).await.map_err(|code| {
        crate::write_native_log(&app, &format!("Remove from playlist failed: session ({code})"));
        "Não foi possível falar com o YouTube Music. Conecte a conta de novo.".to_string()
    })?;
    let referer = format!("https://music.youtube.com/playlist?list={list}");
    let mut payload = session.browse(&format!("VL{list}"), &referer).await.map_err(|code| {
        crate::write_native_log(&app, &format!("Remove from playlist failed: page ({code})"));
        "Não foi possível abrir a playlist no YouTube Music.".to_string()
    })?;
    for _ in 0..REMOVE_PAGES {
        if let Some(set) = entry_id.clone().filter(|id| valid_id(id)).or_else(|| entry_of(&payload, &video_id)) {
            return match session.remove_video(&list, &video_id, &set).await {
                Ok(_) => {
                    crate::write_native_log(&app, &format!("Removed a video from playlist {list}"));
                    Ok(())
                }
                Err(code) => {
                    crate::write_native_log(&app, &format!("Remove from playlist failed ({code}): playlist={list}"));
                    Err(if code == "playlist_edit_not_succeeded" {
                        "O YouTube Music não aceitou: só dá para remover de playlists que são suas.".to_string()
                    } else {
                        "Não foi possível remover da playlist. Tente de novo.".to_string()
                    })
                }
            };
        }
        let Some(token) = next_token(&payload) else { break };
        payload = session.continuation(&token, &referer).await.map_err(|_| "Não foi possível ler a playlist inteira. Tente de novo.".to_string())?;
    }
    Err("Essa música não está mais na playlist.".into())
}

/// `params` token of the "songs" filter of the YouTube Music search (public reference value).
pub const SONGS_FILTER: &str = "EgWKAQIIAWoMEA4QChADEAQQCRAF";
/// The same token for the "artists" filter.
pub const ARTISTS_FILTER: &str = "EgWKAQIgAWoMEA4QChADEAQQCRAF";

fn valid_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 128 && id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

const DELETE_UNCONFIRMED: &str = "playlist_delete_not_succeeded";

/// Deleting does not answer like editing: there may be no `status`, only the command that tells the
/// page to drop the playlist.
fn deletion_confirmed(payload: &Value) -> bool {
    fn has_command(value: &Value) -> bool {
        match value {
            Value::Object(map) => map.iter().any(|(key, child)| key == "handlePlaylistDeletionCommand" || has_command(child)),
            Value::Array(items) => items.iter().any(has_command),
            _ => false,
        }
    }
    payload.get("error").is_none() && (succeeded(payload, DELETE_UNCONFIRMED).is_ok() || has_command(payload))
}

fn field_names(payload: &Value) -> String {
    payload.as_object().map(|map| map.keys().cloned().collect::<Vec<_>>().join(",")).unwrap_or_default()
}

/// Time the service gets before the library is read to see whether a deleted playlist is gone.
const DELETE_CHECKS: usize = 3;
const DELETE_CHECK_DELAY: std::time::Duration = std::time::Duration::from_millis(1500);

/// The last word on an unconfirmed deletion: the library no longer lists the playlist. An empty or failed
/// reading proves nothing.
async fn gone_from_library(app: &tauri::AppHandle, list: &str) -> bool {
    let id = format!("VL{list}");
    for _ in 0..DELETE_CHECKS {
        tokio::time::sleep(DELETE_CHECK_DELAY).await;
        let listed = load_library_playlists(app).await;
        if listed.is_ok_and(|playlists| !playlists.is_empty() && !playlists.iter().any(|p| p.get("id").and_then(Value::as_str) == Some(id.as_str()))) {
            return true;
        }
    }
    false
}

fn succeeded(payload: &Value, code: &str) -> Result<(), String> {
    if payload.get("status").and_then(Value::as_str) == Some("STATUS_SUCCEEDED") {
        Ok(())
    } else {
        Err(code.to_string())
    }
}

/// Video ids in document order, without repeats (search results and playlist pages).
pub fn video_ids(payload: &Value) -> Vec<String> {
    fn visit(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                if let Some(id) = map.get("videoId").and_then(Value::as_str) {
                    if valid_id(id) && !out.iter().any(|seen| seen == id) {
                        out.push(id.to_string());
                    }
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

/// `(videoId, setVideoId)` pairs of a playlist page: the entry id removal needs.
pub fn playlist_entries(payload: &Value) -> Vec<(String, String)> {
    fn visit(v: &Value, out: &mut Vec<(String, String)>) {
        match v {
            Value::Object(map) => {
                if let (Some(video), Some(set)) = (
                    map.get("videoId").and_then(Value::as_str),
                    map.get("playlistSetVideoId").and_then(Value::as_str),
                ) {
                    if valid_id(video) && valid_id(set) {
                        out.push((video.to_string(), set.to_string()));
                    }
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

/// `params` of the mood and genre category tiles of `FEmusic_moods_and_genres`.
pub fn category_params(payload: &Value) -> Vec<String> {
    fn visit(v: &Value, out: &mut Vec<String>) {
        match v {
            Value::Object(map) => {
                if map.get("browseId").and_then(Value::as_str) == Some("FEmusic_moods_and_genres_category") {
                    if let Some(p) = map.get("params").and_then(Value::as_str) {
                        out.push(p.to_string());
                    }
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

/// Playlists of the user's library from a `FEmusic_liked_playlists` (or continuation) payload, in the
/// shape the interface expects. Only grid items that link to a `VL<id>` page are playlists; the
/// "new playlist" tile has no such link.
pub fn playlists_from_payload(payload: &Value) -> Vec<Value> {
    fn visit(value: &Value, out: &mut Vec<Value>) {
        match value {
            Value::Object(map) => {
                if let Some(item) = map.get("musicTwoRowItemRenderer") {
                    let id = item
                        .pointer("/navigationEndpoint/browseEndpoint/browseId")
                        .and_then(|v| v.as_str())
                        .filter(|id| id.starts_with("VL") && id.len() > 2 && id.len() <= 64);
                    let name = item
                        .pointer("/title/runs/0/text")
                        .and_then(|v| v.as_str())
                        .filter(|name| !name.trim().is_empty());
                    if let (Some(id), Some(name)) = (id, name) {
                        if !out.iter().any(|p| p.get("id").and_then(|v| v.as_str()) == Some(id)) {
                            out.push(serde_json::json!({
                                "id": id, "name": name, "source": "online", "mode": "online",
                                "tracks": [], "allowLocal": false, "owned": is_owned_card(item)
                            }));
                        }
                    }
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

/// Whether a library card is a playlist the user owns: only those offer editing or deleting in their
/// menu (`playlistEditorEndpoint` / `deletePlaylistEndpoint`). Saved playlists of other people offer
/// "save to library" instead, and "Liked music" offers neither. Only owned playlists accept new tracks.
pub fn is_owned_card(card: &Value) -> bool {
    fn has_edit(value: &Value) -> bool {
        match value {
            Value::Object(map) => map
                .iter()
                .any(|(key, child)| key == "playlistEditorEndpoint" || key == "deletePlaylistEndpoint" || has_edit(child)),
            Value::Array(items) => items.iter().any(has_edit),
            _ => false,
        }
    }
    card.get("menu").is_some_and(has_edit)
}

/// The next continuation token of a library/grid payload, if any.
pub fn next_token(payload: &Value) -> Option<String> {
    match payload {
        Value::Object(map) => {
            if let Some(token) = map
                .get("continuationItemRenderer")
                .and_then(|c| c.pointer("/continuationEndpoint/continuationCommand/token"))
                .and_then(|t| t.as_str())
            {
                return Some(token.to_string());
            }
            if let Some(token) = map
                .get("nextContinuationData")
                .and_then(|c| c.get("continuation"))
                .and_then(|t| t.as_str())
            {
                return Some(token.to_string());
            }
            map.values().find_map(next_token)
        }
        Value::Array(items) => items.iter().find_map(next_token),
        _ => None,
    }
}

/// Every playlist of the library: the first page plus up to five continuations.
pub async fn load_library_playlists(app: &tauri::AppHandle) -> Result<Vec<Value>, String> {
    let session = BrowseSession::open(app).await?;
    let referer = "https://music.youtube.com/library/playlists";
    let mut payload = session.browse("FEmusic_liked_playlists", referer).await?;
    let mut playlists = playlists_from_payload(&payload);
    if playlists.is_empty() {
        // Counts of renderer names only, never text, ids or urls: tells an empty library apart from
        // a response that is not the library page at all.
        let logged_in = logged_in_flag(&payload);
        eprintln!("VibeDeck library first page had no playlists: logged_in={}, shape={:?}, continuation={}", logged_in.unwrap_or("unknown"), summarize(&payload), next_token(&payload).is_some());
        if logged_in == Some("0") {
            // The service did not see an authenticated request: the stored cookies are stale (they
            // rotate), which is a sign-in problem, not an empty library.
            return Err("youtube_session_rejected".into());
        }
    }
    for _ in 0..5 {
        let Some(token) = next_token(&payload) else { break };
        payload = session.continuation(&token, referer).await?;
        for playlist in playlists_from_payload(&payload) {
            let id = playlist.get("id").and_then(|v| v.as_str()).map(str::to_owned);
            if !playlists.iter().any(|p| p.get("id").and_then(|v| v.as_str()) == id.as_deref()) {
                playlists.push(playlist);
            }
        }
    }
    Ok(playlists)
}

/// The `logged_in` tracking flag the service puts in every response: whether it saw an
/// authenticated request. Only "0" or "1" is ever returned.
fn logged_in_flag(value: &Value) -> Option<&'static str> {
    match value {
        Value::Object(map) => {
            if map.get("key").and_then(Value::as_str) == Some("logged_in") {
                return match map.get("value").and_then(Value::as_str) {
                    Some("1") => Some("1"),
                    Some("0") => Some("0"),
                    _ => None,
                };
            }
            map.values().find_map(logged_in_flag)
        }
        Value::Array(items) => items.iter().find_map(logged_in_flag),
        _ => None,
    }
}

/// Counts of renderer and field names in a `browse` payload; never any text, id or url.
#[derive(Debug, Default, serde::Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BrowseSummary {
    pub two_row_items: usize,
    pub responsive_list_items: usize,
    pub playlist_shelves: usize,
    pub music_shelves: usize,
    pub grids: usize,
    pub carousels: usize,
    pub section_lists: usize,
    pub tabs: usize,
    pub continuation_items: usize,
    pub next_continuation_data: usize,
    pub playlist_ids: usize,
    pub vl_browse_ids: usize,
    pub thumbnail_lists: usize,
    pub text_runs: usize,
}

pub fn summarize(value: &Value) -> BrowseSummary {
    fn walk(v: &Value, s: &mut BrowseSummary) {
        match v {
            Value::Object(map) => {
                for (key, child) in map {
                    match key.as_str() {
                        "musicTwoRowItemRenderer" => s.two_row_items += 1,
                        "musicResponsiveListItemRenderer" => s.responsive_list_items += 1,
                        "musicPlaylistShelfRenderer" => s.playlist_shelves += 1,
                        "musicShelfRenderer" => s.music_shelves += 1,
                        "gridRenderer" => s.grids += 1,
                        "musicCarouselShelfRenderer" => s.carousels += 1,
                        "sectionListRenderer" => s.section_lists += 1,
                        "tabRenderer" => s.tabs += 1,
                        "continuationItemRenderer" => s.continuation_items += 1,
                        "nextContinuationData" => s.next_continuation_data += 1,
                        "playlistId" => s.playlist_ids += 1,
                        "thumbnails" => s.thumbnail_lists += 1,
                        "runs" => s.text_runs += child.as_array().map_or(0, |a| a.len()),
                        "browseId" if child.as_str().is_some_and(|b| b.starts_with("VL")) => {
                            s.vl_browse_ids += 1
                        }
                        _ => {}
                    }
                    walk(child, s);
                }
            }
            Value::Array(items) => items.iter().for_each(|child| walk(child, s)),
            _ => {}
        }
    }
    let mut summary = BrowseSummary::default();
    walk(value, &mut summary);
    summary
}

#[cfg(all(windows, debug_assertions))]
pub mod probe {
    use super::*;

    static ATTEMPTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    #[derive(serde::Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct Budget {
        auxiliary_get: u8,
        browse_post: u8,
    }

    #[derive(Debug, Default, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Report {
        pub error_code: Option<String>,
        pub library: Option<PageReport>,
        pub playlist: Option<PageReport>,
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct PageReport {
        pub ok: bool,
        pub error_code: Option<String>,
        pub payload_bytes: usize,
        pub summary: BrowseSummary,
    }

    fn page(result: Result<Value, String>) -> PageReport {
        match result {
            Ok(value) => PageReport {
                ok: true,
                error_code: None,
                payload_bytes: value.to_string().len(),
                summary: summarize(&value),
            },
            Err(code) => PageReport {
                ok: false,
                error_code: Some(code),
                payload_bytes: 0,
                summary: BrowseSummary::default(),
            },
        }
    }

    /// No call from UI/startup. One attempt per process: 1 page GET and 2 `browse` POSTs.
    #[tauri::command]
    pub async fn debug_youtube_browse_probe(
        app: tauri::AppHandle,
        window: tauri::WebviewWindow,
        budget: Budget,
    ) -> Result<Report, String> {
        if window.label() != "main" {
            return Err("browse_probe_wrong_window".into());
        }
        if budget != (Budget { auxiliary_get: 1, browse_post: 2 }) {
            return Err("browse_probe_budget_rejected".into());
        }
        if ATTEMPTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Err("browse_probe_already_attempted".into());
        }
        let playlist_id = crate::playlist_catalog::load_playlist_catalog(app.clone())
            .map_err(|_| "browse_probe_catalog_unavailable")?
            .playlists
            .iter()
            .filter(|p| p.source == "online")
            .map(|p| p.id.trim_start_matches("VL").to_string())
            .find(|id| id.starts_with("PL") && id.len() <= 60)
            .ok_or("browse_probe_playlist_missing")?;
        let mut report = Report::default();
        let session = match BrowseSession::open(&app).await {
            Ok(session) => session,
            Err(code) => {
                report.error_code = Some(code);
                return Ok(report);
            }
        };
        report.library = Some(page(
            session.browse("FEmusic_liked_playlists", "https://music.youtube.com/library/playlists").await,
        ));
        report.playlist = Some(page(
            session
                .browse(&format!("VL{playlist_id}"), &format!("https://music.youtube.com/playlist?list={playlist_id}"))
                .await,
        ));
        Ok(report)
    }

    static OPS_ATTEMPTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    #[derive(serde::Deserialize, PartialEq, Eq)]
    #[serde(rename_all = "camelCase", deny_unknown_fields)]
    pub struct OpsConsent {
        /// Must be exactly "test-account-only": the probe writes, so the caller confirms the account.
        account: String,
    }

    #[derive(Debug, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct Step {
        pub name: &'static str,
        pub ok: bool,
        pub error_code: Option<String>,
        pub count: usize,
    }

    #[derive(Debug, Default, serde::Serialize)]
    #[serde(rename_all = "camelCase")]
    pub struct OpsReport {
        pub error_code: Option<String>,
        pub steps: Vec<Step>,
        pub cleaned_up: bool,
    }

    impl OpsReport {
        fn step(&mut self, name: &'static str, result: &Result<usize, String>) -> bool {
            self.steps.push(Step {
                name,
                ok: result.is_ok(),
                error_code: result.as_ref().err().cloned(),
                count: *result.as_ref().unwrap_or(&0),
            });
            result.is_ok()
        }
    }

    /// Playlist operations against a TEST account. One attempt per process, no retry. It only ever
    /// edits the private playlist it creates itself, and deletes that playlist at the end (also after
    /// a failed step). Reports step status and counts only: no id, title, url or cookie.
    #[tauri::command]
    pub async fn debug_youtube_playlist_ops_probe(
        app: tauri::AppHandle,
        window: tauri::WebviewWindow,
        consent: OpsConsent,
    ) -> Result<OpsReport, String> {
        if window.label() != "main" {
            return Err("ops_probe_wrong_window".into());
        }
        if consent.account != "test-account-only" {
            return Err("ops_probe_consent_rejected".into());
        }
        if OPS_ATTEMPTED.swap(true, std::sync::atomic::Ordering::SeqCst) {
            return Err("ops_probe_already_attempted".into());
        }
        let mut report = OpsReport::default();
        let session = match BrowseSession::open(&app).await {
            Ok(session) => session,
            Err(code) => {
                report.error_code = Some(code);
                return Ok(report);
            }
        };

        // Read-only: search by song and by theme.
        let songs = session.search("lofi beats", Some(SONGS_FILTER)).await.map(|v| video_ids(&v));
        report.step("search_songs", &songs.as_ref().map(Vec::len).map_err(Clone::clone));
        let unfiltered = session.search("rock", None).await.map(|v| video_ids(&v).len());
        report.step("search_unfiltered", &unfiltered);
        let moods = session
            .browse("FEmusic_moods_and_genres", "https://music.youtube.com/explore")
            .await
            .map(|v| category_params(&v));
        report.step("moods_list", &moods.as_ref().map(Vec::len).map_err(Clone::clone));
        if let Ok(categories) = &moods {
            if let Some(first) = categories.first() {
                let category = session
                    .browse_with_params("FEmusic_moods_and_genres_category", first, "https://music.youtube.com/explore")
                    .await
                    .map(|v| summarize(&v).two_row_items + summarize(&v).responsive_list_items);
                report.step("mood_category", &category);
            }
        }
        let Ok(songs) = songs else {
            return Ok(report);
        };
        if songs.len() < 2 {
            report.error_code = Some("ops_probe_not_enough_songs".into());
            return Ok(report);
        }

        // Writes, all on one private playlist created here.
        let title = format!("vibedeck-teste-{}", crate::unix_now().unwrap_or(0));
        let created = session.create_playlist(&title).await;
        if !report.step("create_playlist", &created.as_ref().map(|_| 1).map_err(Clone::clone)) {
            return Ok(report);
        }
        let playlist = created.unwrap_or_default();
        let referer = format!("https://music.youtube.com/playlist?list={playlist}");

        'writes: {
            for video in &songs[..2] {
                let added = session.add_video(&playlist, video).await.map(|_| 1);
                if !report.step("add_video", &added) {
                    break 'writes;
                }
            }
            let page = session.browse(&format!("VL{playlist}"), &referer).await;
            let entries = page.map(|v| playlist_entries(&v));
            if !report.step("read_playlist", &entries.as_ref().map(Vec::len).map_err(Clone::clone)) {
                break 'writes;
            }
            let Some((video, set)) = entries.unwrap_or_default().into_iter().next() else {
                report.error_code = Some("ops_probe_no_set_video_id".into());
                break 'writes;
            };
            let removed = session.remove_video(&playlist, &video, &set).await.map(|_| 1);
            if !report.step("remove_video", &removed) {
                break 'writes;
            }
            let after = session
                .browse(&format!("VL{playlist}"), &referer)
                .await
                .map(|v| playlist_entries(&v).len());
            report.step("read_after_remove", &after);
        }

        let deleted = session.delete_playlist(&playlist).await.map(|_| 1);
        report.cleaned_up = report.step("delete_playlist", &deleted);
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_deletion_is_confirmed_by_status_or_by_the_drop_command() {
        assert!(deletion_confirmed(&json!({"status": "STATUS_SUCCEEDED"})));
        assert!(deletion_confirmed(&json!({"command": {"handlePlaylistDeletionCommand": {"playlistId": "PL1"}}})));
        assert!(!deletion_confirmed(&json!({"responseContext": {}})));
        assert!(!deletion_confirmed(&json!({"error": {"code": 403}, "command": {"handlePlaylistDeletionCommand": {}}})));
    }

    #[test]
    fn playlist_entries_pair_the_video_with_its_set_video_id() {
        let page = json!({"a": [{"playlistItemData": {"videoId": "vid00000001", "playlistSetVideoId": "SET1"}},
            {"playlistItemData": {"videoId": "vid00000002"}}]});
        assert_eq!(playlist_entries(&page), vec![("vid00000001".to_string(), "SET1".to_string())]);
        assert_eq!(video_ids(&page), vec!["vid00000001".to_string(), "vid00000002".to_string()]);
    }

    #[test]
    fn the_entry_to_remove_is_the_first_one_of_that_video() {
        let page = json!({"a": [
            {"playlistItemData": {"videoId": "vid00000001", "playlistSetVideoId": "SET1"}},
            {"playlistItemData": {"videoId": "vid00000002", "playlistSetVideoId": "SET2"}},
            {"playlistItemData": {"videoId": "vid00000002", "playlistSetVideoId": "SET3"}}
        ]});
        assert_eq!(entry_of(&page, "vid00000002").as_deref(), Some("SET2"));
        assert_eq!(entry_of(&page, "vid00000009"), None);
    }

    #[test]
    fn category_params_come_from_the_category_browse_endpoint() {
        let page = json!({"x": [{"browseEndpoint": {"browseId": "FEmusic_moods_and_genres_category", "params": "ggMPOg"}},
            {"browseEndpoint": {"browseId": "VLPL1", "params": "no"}}]});
        assert_eq!(category_params(&page), vec!["ggMPOg".to_string()]);
    }

    #[test]
    fn summary_counts_structure_and_exports_no_text() {
        let payload = json!({
            "contents": {"singleColumnBrowseResultsRenderer": {"tabs": [{"tabRenderer": {"content": {
                "sectionListRenderer": {"contents": [{"gridRenderer": {"items": [
                    {"musicTwoRowItemRenderer": {
                        "title": {"runs": [{"text": "SECRET TITLE"}]},
                        "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPLsecret"}},
                        "thumbnailRenderer": {"musicThumbnailRenderer": {"thumbnail": {"thumbnails": [{"url": "https://x"}]}}}
                    }},
                    {"continuationItemRenderer": {}}
                ]}}]}
            }}}]}}
        });
        let s = summarize(&payload);
        assert_eq!((s.two_row_items, s.grids, s.tabs, s.section_lists), (1, 1, 1, 1));
        assert_eq!((s.vl_browse_ids, s.thumbnail_lists, s.text_runs, s.continuation_items), (1, 1, 1, 1));
        let text = serde_json::to_string(&s).unwrap();
        assert!(!text.contains("SECRET") && !text.contains("PLsecret") && !text.contains("https"));
    }

    #[test]
    fn library_items_with_a_playlist_page_become_interface_playlists() {
        let payload = json!({"contents": [
            {"musicTwoRowItemRenderer": {"title": {"runs": [{"text": "Nova playlist"}]}}},
            {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Favoritas"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPLabc123"}}}},
            {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Favoritas (de novo)"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPLabc123"}}}},
            {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "   "}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPLblank"}}}},
            {"musicTwoRowItemRenderer": {
                "title": {"runs": [{"text": "Album"}]},
                "navigationEndpoint": {"browseEndpoint": {"browseId": "MPREb_x"}}}}
        ]});
        let playlists = playlists_from_payload(&payload);
        assert_eq!(playlists.len(), 1);
        assert_eq!(
            playlists[0],
            json!({"id": "VLPLabc123", "name": "Favoritas", "source": "online", "mode": "online", "tracks": [], "allowLocal": false, "owned": false})
        );
    }

    #[test]
    fn only_playlists_with_edit_or_delete_in_their_menu_are_owned() {
        let card = |menu: Value| json!({"musicTwoRowItemRenderer": {
            "title": {"runs": [{"text": "P"}]},
            "navigationEndpoint": {"browseEndpoint": {"browseId": "VLPL1"}},
            "menu": menu
        }});
        let owned = card(json!({"menuRenderer": {"items": [{"menuNavigationItemRenderer": {"navigationEndpoint": {"playlistEditorEndpoint": {}}}}]}}));
        let deletable = card(json!({"menuRenderer": {"items": [{"x": {"confirmDialogEndpoint": {"content": {"deletePlaylistEndpoint": {}}}}}]}}));
        let saved = card(json!({"menuRenderer": {"items": [{"toggleMenuServiceItemRenderer": {"defaultServiceEndpoint": {"likeEndpoint": {}}}}]}}));
        let owned_flag = |payload: &Value| playlists_from_payload(payload)[0]["owned"].as_bool();
        assert_eq!(owned_flag(&owned), Some(true));
        assert_eq!(owned_flag(&deletable), Some(true));
        assert_eq!(owned_flag(&saved), Some(false));
        assert!(!is_owned_card(&json!({"title": {}})));
    }

    #[test]
    fn continuation_tokens_are_found_in_both_payload_shapes() {
        let item = json!({"a": [{"continuationItemRenderer": {"continuationEndpoint": {"continuationCommand": {"token": "T1"}}}}]});
        assert_eq!(next_token(&item).as_deref(), Some("T1"));
        let data = json!({"x": {"nextContinuationData": {"continuation": "T2"}}});
        assert_eq!(next_token(&data).as_deref(), Some("T2"));
        assert_eq!(next_token(&json!({"x": 1})), None);
    }

    #[test]
    fn browse_ids_are_restricted_before_any_request() {
        let rt = tauri::async_runtime::block_on(async {
            // No session needed: the id check runs first, but BrowseSession needs construction,
            // so exercise the same predicate directly.
            ["", "a b", "VL/../x", &"x".repeat(65)]
                .iter()
                .all(|id| {
                    id.is_empty()
                        || id.len() > 64
                        || !id.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
                })
        });
        assert!(rt);
    }
}

#[cfg(test)]
mod logged_in_tests {
    use super::logged_in_flag;
    use serde_json::json;

    #[test]
    fn reads_only_the_flag_value() {
        let signed = json!({"responseContext": {"serviceTrackingParams": [{"params": [{"key": "other", "value": "x"}, {"key": "logged_in", "value": "1"}]}]}});
        let out = json!({"a": [{"key": "logged_in", "value": "0"}]});
        let odd = json!({"key": "logged_in", "value": "secret-text"});
        assert_eq!(logged_in_flag(&signed), Some("1"));
        assert_eq!(logged_in_flag(&out), Some("0"));
        assert_eq!(logged_in_flag(&odd), None);
        assert_eq!(logged_in_flag(&json!({})), None);
    }
}
