pub mod pages;
pub mod parser;

use crate::auth::{AuthManager, WebViewSession};
use crate::error::{VitraError, VitraResult};
use parser::{
    is_type_label, parse_account, parse_artists, parse_detail, parse_home_sections,
    parse_lyrics_browse_id, parse_playlists, parse_search_results, parse_song_list,
    parse_suggestions, parse_up_next, parse_radio_continuation, parse_ytm_lyrics, AccountInfo,
    Artist, DetailPage, HomeSection, Playlist, SearchResults, Song, YtmLyrics,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use tokio::sync::Mutex;

const YTM_ORIGIN: &str = "https://music.youtube.com";
const CLIENT_VERSION_FALLBACK: &str = "1.20250101.01.00";
const HOME_CACHE_TTL_SECS: u64 = 30 * 60;
const LIBRARY_CACHE_TTL_SECS: u64 = 6 * 3600;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeFeed {
    pub sections: Vec<HomeSection>,
    pub synced_at_secs: u64,
    pub from_cache: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LibraryData {
    pub playlists: Vec<Playlist>,
    pub liked: Vec<Song>,
    pub artists: Vec<Artist>,
    pub history: Vec<Song>,
    pub synced_at_secs: u64,
    pub from_cache: bool,
}

pub struct InnerTubeClient {
    http: reqwest::Client,
    client_version: Mutex<Option<String>>,
    version_cache_path: PathBuf,
    home_cache_path: PathBuf,
    library_cache_path: PathBuf,
    io_lock: Mutex<()>,
}

fn now_secs() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

/// One library section after a refresh: the fresh list, unless the request
/// failed or parsed empty while a saved list exists — then the saved list,
/// and the section does not count as synced.
fn merge_section<T: Clone>(
    res: &VitraResult<Value>,
    parse: fn(&Value) -> Vec<T>,
    old: Option<&Vec<T>>,
) -> (Vec<T>, bool) {
    if let Ok(v) = res {
        let fresh = parse(v);
        if !fresh.is_empty() || old.is_none_or(|o| o.is_empty()) {
            return (fresh, true);
        }
    }
    (old.cloned().unwrap_or_default(), false)
}

pub fn sapisid_hash(sapisid: &str, ts: u64) -> String {
    let input = format!("{ts} {sapisid} {YTM_ORIGIN}");
    let mut hasher = Sha1::new();
    hasher.update(input.as_bytes());
    let digest = hasher.finalize();
    let hex: String = digest.iter().map(|b| format!("{b:02x}")).collect();
    format!("SAPISIDHASH {ts}_{hex}")
}

impl InnerTubeClient {
    pub fn new(app_data_dir: PathBuf, http: reqwest::Client) -> Self {
        let _ = std::fs::create_dir_all(&app_data_dir);
        Self {
            http,
            client_version: Mutex::new(None),
            version_cache_path: app_data_dir.join("client_version.json"),
            home_cache_path: app_data_dir.join("home_cache.json"),
            library_cache_path: app_data_dir.join("library_cache.json"),
            io_lock: Mutex::new(()),
        }
    }

    async fn resolve_client_version(&self, cookie_header: &str) -> String {
        // Held while fetching, so parallel requests fetch it only once.
        let mut slot = self.client_version.lock().await;
        if let Some(v) = slot.clone() {
            return v;
        }
        let saved: Option<(u64, String)> = std::fs::read(&self.version_cache_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok());
        if let Some((at, v)) = saved {
            if now_secs().saturating_sub(at) < 24 * 3600 {
                *slot = Some(v.clone());
                return v;
            }
        }
        let fetched = self
            .http
            .get(format!("{YTM_ORIGIN}/"))
            .header("Cookie", cookie_header)
            .send()
            .await
            .ok();
        let html = match fetched {
            Some(r) => r.text().await.ok().unwrap_or_default(),
            None => String::new(),
        };
        let key = "\"INNERTUBE_CLIENT_VERSION\":\"";
        let version = html
            .find(key)
            .map(|idx| {
                html[idx + key.len()..]
                    .chars()
                    .take_while(|c| c.is_ascii_digit() || *c == '.')
                    .collect::<String>()
            })
            .filter(|v| v.starts_with("1.") && v.len() > 6);
        if let Some(ref v) = version {
            if let Ok(json) = serde_json::to_vec(&(now_secs(), v)) {
                let _ = std::fs::write(&self.version_cache_path, json);
            }
        }
        let version = version.unwrap_or_else(|| CLIENT_VERSION_FALLBACK.to_string());
        *slot = Some(version.clone());
        version
    }

    async fn post(&self, auth: &AuthManager, endpoint: &str, payload: Value) -> VitraResult<Value> {
        let sess = auth.require_session().await?;
        self.send(Some(&sess), endpoint, payload).await
    }

    async fn send(&self, sess: Option<&WebViewSession>, endpoint: &str, payload: Value) -> VitraResult<Value> {
        let ver = self.resolve_client_version(sess.map_or("", |s| &s.cookie_header)).await;

        let mut body = match payload {
            Value::Object(m) => m,
            _ => serde_json::Map::new(),
        };
        body.insert(
            "context".to_string(),
            json!({
                "client": {
                    "clientName": "WEB_REMIX",
                    "clientVersion": ver,
                    "hl": "en",
                    "gl": "ID"
                }
            }),
        );

        let url = format!("{YTM_ORIGIN}/youtubei/v1/{endpoint}?prettyPrint=false");
        let mut request = self
            .http
            .post(&url)
            .header("Origin", YTM_ORIGIN)
            .header("X-Origin", YTM_ORIGIN);
        if let Some(s) = sess {
            request = request
                .header("Cookie", &s.cookie_header)
                .header("X-Goog-AuthUser", "0")
                .header("Authorization", sapisid_hash(&s.sapisid, now_secs()));
        }
        let resp = request.json(&Value::Object(body)).send().await?;

        // Status first: an expired session answers 401/403, and an error
        // body is not always JSON, so parsing it first would report a
        // misleading JSON error instead of what actually happened.
        let status = resp.status();
        if status == reqwest::StatusCode::UNAUTHORIZED || status == reqwest::StatusCode::FORBIDDEN {
            return Err(VitraError::NotAuthenticated);
        }
        if !status.is_success() {
            let text = resp.text().await.unwrap_or_default();
            let msg = serde_json::from_str::<Value>(&text)
                .ok()
                .and_then(|v| v["error"]["message"].as_str().map(str::to_string))
                .unwrap_or_else(|| "Permintaan InnerTube gagal".to_string());
            return Err(VitraError::InnerTube(msg));
        }
        let val: Value = resp.json().await?;
        Ok(val)
    }

    pub async fn home(&self, auth: &AuthManager, force: bool) -> VitraResult<HomeFeed> {
        if !force {
            if let Some(mut c) = self.read_home_cache(HOME_CACHE_TTL_SECS).await {
                c.from_cache = true;
                return Ok(c);
            }
        }
        match self.post(auth, "browse", json!({ "browseId": "FEmusic_home" })).await {
            Ok(v) => {
                let sections = parse_home_sections(&v);
                if sections.is_empty() {
                    // An empty parse must not replace a saved feed; without
                    // one, answer empty but save nothing, so the next load retries.
                    if let Some(mut c) = self.read_home_cache(u64::MAX).await.filter(|c| !c.sections.is_empty()) {
                        c.from_cache = true;
                        return Ok(c);
                    }
                    return Ok(HomeFeed { sections, synced_at_secs: now_secs(), from_cache: false });
                }
                let feed = HomeFeed { sections, synced_at_secs: now_secs(), from_cache: false };
                self.write_home_cache(&feed).await;
                Ok(feed)
            }
            Err(e) => {
                // A failed refresh keeps showing the saved feed; only an
                // expired session is reported, so the listener can sign in again.
                if !matches!(e, VitraError::NotAuthenticated) {
                    if let Some(mut c) = self.read_home_cache(u64::MAX).await.filter(|c| !c.sections.is_empty()) {
                        c.from_cache = true;
                        return Ok(c);
                    }
                }
                Err(e)
            }
        }
    }

    pub async fn library(&self, auth: &AuthManager, force: bool) -> VitraResult<LibraryData> {
        if !force {
            if let Some(mut c) = self.read_library_cache(LIBRARY_CACHE_TTL_SECS).await {
                c.from_cache = true;
                return Ok(c);
            }
        }

        let (pl_res, lm_res, art_res, hist_res) = tokio::join!(
            self.post(auth, "browse", json!({ "browseId": "FEmusic_liked_playlists" })),
            self.post(auth, "browse", json!({ "browseId": "FEmusic_liked_videos" })),
            self.post(auth, "browse", json!({ "browseId": "FEmusic_library_corpus_artists" })),
            self.post(auth, "browse", json!({ "browseId": "FEmusic_history" })),
        );

        let old = self.read_library_cache(u64::MAX).await;
        if pl_res.is_err() && lm_res.is_err() && art_res.is_err() && hist_res.is_err() {
            // Nothing refreshed: keep showing the saved library instead of
            // erroring, unless the session expired or nothing is saved.
            if !matches!(pl_res, Err(VitraError::NotAuthenticated)) {
                let saved = old.filter(|c| {
                    !c.playlists.is_empty() || !c.liked.is_empty() || !c.artists.is_empty() || !c.history.is_empty()
                });
                if let Some(mut c) = saved {
                    c.from_cache = true;
                    return Ok(c);
                }
            }
            return Err(pl_res.err().unwrap_or_else(|| VitraError::InnerTube("Library gagal dimuat".into())));
        }
        let (playlists, pl_ok) = merge_section(&pl_res, parse_playlists, old.as_ref().map(|o| &o.playlists));
        let (liked, lm_ok) = merge_section(&lm_res, parse_song_list, old.as_ref().map(|o| &o.liked));
        let (artists, art_ok) = merge_section(&art_res, parse_artists, old.as_ref().map(|o| &o.artists));
        let (history, hist_ok) = merge_section(&hist_res, parse_song_list, old.as_ref().map(|o| &o.history));

        // The sync time only moves when every section really refreshed;
        // otherwise it stays old, so the next load retries instead of
        // trusting this mix for the whole cache lifetime.
        let synced_at_secs = if pl_ok && lm_ok && art_ok && hist_ok {
            now_secs()
        } else {
            old.as_ref().map_or(0, |o| o.synced_at_secs)
        };
        let data = LibraryData { playlists, liked, artists, history, synced_at_secs, from_cache: false };
        self.write_library_cache(&data).await;
        Ok(data)
    }

    /// Name, handle and photo of the signed-in account, for the profile screen.
    pub async fn account(&self, auth: &AuthManager) -> VitraResult<AccountInfo> {
        let v = self.post(auth, "account/account_menu", json!({})).await?;
        Ok(parse_account(&v))
    }

    pub async fn browse_detail(&self, auth: &AuthManager, browse_id: &str) -> VitraResult<DetailPage> {
        let v = self
            .post(auth, "browse", json!({ "browseId": browse_id }))
            .await?;
        Ok(parse_detail(browse_id, &v))
    }

    pub async fn search(&self, auth: &AuthManager, query: &str, filter: &str) -> VitraResult<SearchResults> {
        let q = query.trim();
        if q.is_empty() {
            return Ok(SearchResults::default());
        }
        let params = match filter {
            "songs" => Some("EgWKAQIIAWoKEAkQBRAKEAMQBA=="),
            "albums" => Some("EgWKAQIYAWoKEAkQBRAKEAMQBA=="),
            "artists" => Some("EgWKAQIgAWoKEAkQBRAKEAMQBA=="),
            "playlists" => Some("EgWKAQIoAWoKEAkQBRAKEAMQBA=="),
            _ => None,
        };
        let body = match params {
            Some(p) => json!({ "query": q, "params": p }),
            None => json!({ "query": q }),
        };
        let v = self.post(auth, "search", body).await?;
        Ok(parse_search_results(&v))
    }

    pub async fn search_suggestions(&self, auth: &AuthManager, input: &str) -> VitraResult<Vec<String>> {
        let q = input.trim();
        if q.is_empty() {
            return Ok(Vec::new());
        }
        let v = self
            .post(auth, "music/get_search_suggestions", json!({ "input": q }))
            .await?;
        Ok(parse_suggestions(&v))
    }

    pub async fn up_next(
        &self,
        auth: &AuthManager,
        video_id: &str,
        playlist_id: Option<&str>,
    ) -> VitraResult<Vec<Song>> {
        let mut payload = json!({
            "videoId": video_id,
            "isAudioOnly": true
        });
        if let Some(pid) = playlist_id.filter(|s| !s.is_empty()) {
            payload["playlistId"] = Value::String(pid.to_string());
        }
        let v = self.post(auth, "next", payload).await?;
        let mut list = parse_up_next(&v);
        // Fallback: if any song still has empty artist, fill from next/player videoDetails.author
        let fallback_author = v["videoDetails"]["author"]
            .as_str()
            .map(|s| s.trim_end_matches(" - Topic").trim().to_string())
            .filter(|s| !s.is_empty() && !is_type_label(s));
        for s in &mut list {
            if (s.artist.is_empty() || is_type_label(&s.artist)) && s.id == video_id {
                if let Some(ref a) = fallback_author {
                    s.artist = a.clone();
                }
            }
        }
        Ok(list)
    }

    /// The radio of one song (`RDAMVM…`), or its next page when `continuation` is given.
    pub async fn radio(
        &self,
        session: Option<&WebViewSession>,
        video_id: &str,
        continuation: Option<&str>,
    ) -> VitraResult<(Vec<Song>, Option<String>)> {
        let mut payload = json!({
            "videoId": video_id,
            "playlistId": format!("RDAMVM{video_id}"),
            "isAudioOnly": true
        });
        if let Some(token) = continuation {
            payload["continuation"] = Value::String(token.to_string());
        }
        let v = self.send(session, "next", payload).await?;
        Ok((parse_up_next(&v), parse_radio_continuation(&v)))
    }

    /// First match in the "Songs" (audio uploads) search.
    pub async fn find_song(&self, session: Option<&WebViewSession>, query: &str) -> VitraResult<Option<Song>> {
        let body = json!({ "query": query, "params": "EgWKAQIIAWoKEAkQBRAKEAMQBA==" });
        let v = self.send(session, "search", body).await?;
        Ok(parse_search_results(&v).songs.into_iter().next())
    }

    /// Lyrics of a song: timed ones from the mobile client when it has them, else the web text.
    /// Works signed out too.
    pub async fn fetch_ytm_lyrics(&self, session: Option<&WebViewSession>, video_id: &str) -> Option<YtmLyrics> {
        let v = self
            .send(session, "next", json!({ "videoId": video_id, "isAudioOnly": true }))
            .await
            .ok()?;
        let bid = parse_lyrics_browse_id(&v)?;
        if let Some(timed) = self.mobile_lyrics(&bid).await.filter(|l| l.synced) {
            return Some(timed);
        }
        let web = self.send(session, "browse", json!({ "browseId": bid })).await.ok()?;
        parse_ytm_lyrics(&web)
    }

    /// Sent without cookies: the mobile client does not accept a web sign-in.
    async fn mobile_lyrics(&self, browse_id: &str) -> Option<YtmLyrics> {
        let body = json!({
            "browseId": browse_id,
            "context": { "client": { "clientName": "ANDROID_MUSIC", "clientVersion": "7.21.50", "hl": "en", "gl": "ID" } }
        });
        let v: Value = self
            .http
            .post(format!("{YTM_ORIGIN}/youtubei/v1/browse?prettyPrint=false"))
            .json(&body)
            .send()
            .await
            .ok()?
            .json()
            .await
            .ok()?;
        parse_ytm_lyrics(&v)
    }

    pub async fn resolve_author_via_player(&self, auth: &AuthManager, video_id: &str) -> Option<String> {
        let v = self
            .post(auth, "player", json!({ "videoId": video_id }))
            .await
            .ok()?;
        v["videoDetails"]["author"]
            .as_str()
            .map(|s| s.trim_end_matches(" - Topic").trim().to_string())
            .filter(|s| !s.is_empty() && !is_type_label(s))
    }

    pub async fn set_like(&self, auth: &AuthManager, video_id: &str, liked: bool) -> VitraResult<()> {
        let ep = if liked { "like/like" } else { "like/removelike" };
        let _ = self
            .post(auth, ep, json!({ "target": { "videoId": video_id } }))
            .await?;
        self.invalidate_library_cache().await;
        Ok(())
    }

    pub async fn clear_caches(&self) {
        let _guard = self.io_lock.lock().await;
        let _ = std::fs::remove_file(&self.home_cache_path);
        let _ = std::fs::remove_file(&self.library_cache_path);
    }

    pub(crate) async fn invalidate_library_cache(&self) {
        let _guard = self.io_lock.lock().await;
        let _ = std::fs::remove_file(&self.library_cache_path);
    }

    pub async fn read_home_cache(&self, max_age: u64) -> Option<HomeFeed> {
        let _guard = self.io_lock.lock().await;
        let bytes = std::fs::read(&self.home_cache_path).ok()?;
        let data: HomeFeed = serde_json::from_slice(&bytes).ok()?;
        if now_secs().saturating_sub(data.synced_at_secs) < max_age {
            Some(data)
        } else {
            None
        }
    }

    async fn write_home_cache(&self, data: &HomeFeed) {
        let _guard = self.io_lock.lock().await;
        if let Ok(json) = serde_json::to_vec(data) {
            let _ = std::fs::write(&self.home_cache_path, json);
        }
    }

    pub async fn read_library_cache(&self, max_age: u64) -> Option<LibraryData> {
        let _guard = self.io_lock.lock().await;
        let bytes = std::fs::read(&self.library_cache_path).ok()?;
        let data: LibraryData = serde_json::from_slice(&bytes).ok()?;
        if now_secs().saturating_sub(data.synced_at_secs) < max_age {
            Some(data)
        } else {
            None
        }
    }

    async fn write_library_cache(&self, data: &LibraryData) {
        let _guard = self.io_lock.lock().await;
        if let Ok(json) = serde_json::to_vec(data) {
            let _ = std::fs::write(&self.library_cache_path, json);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::sapisid_hash;

    #[test]
    fn generates_valid_sapisidhash_format() {
        let h = sapisid_hash("MY_SAPISID", 1700000000);
        assert!(h.starts_with("SAPISIDHASH 1700000000_"));
        assert_eq!(h.len(), "SAPISIDHASH 1700000000_".len() + 40);
    }
}
