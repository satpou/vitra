//! Artist, search, explore and mood pages, plus the account actions (playlists, follow, save).

use super::parser::*;
use super::InnerTubeClient;
use crate::auth::AuthManager;
use crate::error::{VitraError, VitraResult};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::collections::HashSet;

const SONGS_FILTER: &str = "EgWKAQIIAWoKEAkQBRAKEAMQBA==";

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ArtistPage {
    pub browse_id: String,
    pub name: String,
    pub description: String,
    pub thumbnail: String,
    pub channel_id: String,
    pub subscribed: bool,
    pub sections: Vec<HomeSection>,
}

#[derive(Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct TopResult {
    pub title: String,
    pub subtitle: String,
    pub thumbnail: String,
    pub video_id: String,
    pub browse_id: String,
}

#[derive(Debug, Default, Serialize)]
pub struct SearchPage {
    pub top: Option<TopResult>,
    #[serde(flatten)]
    pub results: SearchResults,
}

#[derive(Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Mood {
    pub title: String,
    pub browse_id: String,
    pub params: String,
}

#[derive(Debug, Serialize)]
pub struct Explore {
    pub sections: Vec<HomeSection>,
    pub moods: Vec<Mood>,
}

/// One change to a playlist.
#[derive(Debug, Deserialize)]
#[serde(tag = "type", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum PlaylistEdit {
    Rename { name: String },
    Add { video_id: String },
    Remove { video_id: String, set_video_id: String },
    /// Puts `set_video_id` before `successor` (empty: at the end).
    Move { set_video_id: String, successor: String },
}

impl PlaylistEdit {
    fn action(&self) -> Value {
        match self {
            Self::Rename { name } => json!({ "action": "ACTION_SET_PLAYLIST_NAME", "playlistName": name }),
            Self::Add { video_id } => json!({ "action": "ACTION_ADD_VIDEO", "addedVideoId": video_id }),
            Self::Remove { video_id, set_video_id } => {
                json!({ "action": "ACTION_REMOVE_VIDEO", "removedVideoId": video_id, "setVideoId": set_video_id })
            }
            Self::Move { set_video_id, successor } => {
                let mut a = json!({ "action": "ACTION_MOVE_VIDEO_BEFORE", "setVideoId": set_video_id });
                if !successor.is_empty() {
                    a["movedSetVideoIdSuccessor"] = json!(successor);
                }
                a
            }
        }
    }
}

fn playlist_id(id: &str) -> &str {
    id.strip_prefix("VL").unwrap_or(id)
}

fn first<'a>(v: &'a Value, key: &str) -> Option<&'a Value> {
    let mut found = Vec::new();
    collect_key(v, key, &mut found);
    found.first().copied()
}

fn parse_item(c: &Value) -> Option<HomeItem> {
    if let Some(two) = c.get("musicTwoRowItemRenderer") {
        return parse_two_row(two);
    }
    let r = c.get("musicResponsiveListItemRenderer")?;
    let browse = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str().unwrap_or("");
    if browse.starts_with("UC") {
        parse_responsive_artist(r).map(HomeItem::Artist)
    } else if browse.starts_with("MPRE") {
        parse_responsive_album(r).map(HomeItem::Album)
    } else if browse.starts_with("VL") {
        parse_responsive_playlist(r).map(HomeItem::Playlist)
    } else {
        parse_responsive_song(r).map(HomeItem::Song)
    }
}

/// Every shelf, carousel and grid of a page, in the order shown.
pub fn parse_sections(v: &Value) -> Vec<HomeSection> {
    fn walk(v: &Value, out: &mut Vec<HomeSection>) {
        match v {
            Value::Object(map) => {
                for (key, val) in map {
                    let (title, list) = match key.as_str() {
                        "musicCarouselShelfRenderer" => {
                            (&val["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"], &val["contents"])
                        }
                        "musicShelfRenderer" => (&val["title"], &val["contents"]),
                        "gridRenderer" => (&val["header"]["gridHeaderRenderer"]["title"], &val["items"]),
                        _ => {
                            walk(val, out);
                            continue;
                        }
                    };
                    let mut seen = HashSet::new();
                    let items: Vec<HomeItem> = list
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(parse_item)
                        .filter(|i| seen.insert(i.dedup_key()))
                        .collect();
                    if !items.is_empty() {
                        out.push(HomeSection { title: runs_text(title).unwrap_or_default(), items });
                    }
                }
            }
            Value::Array(arr) => arr.iter().for_each(|x| walk(x, out)),
            _ => {}
        }
    }
    let mut out = Vec::new();
    walk(v, &mut out);
    out
}

pub fn parse_artist_page(browse_id: &str, v: &Value) -> ArtistPage {
    let header = first(v, "musicImmersiveHeaderRenderer")
        .or_else(|| first(v, "musicVisualHeaderRenderer"))
        .unwrap_or(&Value::Null);
    let button = &header["subscriptionButton"]["subscribeButtonRenderer"];
    ArtistPage {
        browse_id: browse_id.to_string(),
        name: runs_text(&header["title"]).unwrap_or_else(|| "Artis".to_string()),
        description: runs_text(&header["description"]).unwrap_or_default(),
        thumbnail: pick_renderer_thumb(header).unwrap_or_default(),
        channel_id: button["channelId"].as_str().unwrap_or(browse_id).to_string(),
        subscribed: button["subscribed"].as_bool().unwrap_or(false),
        sections: parse_sections(v),
    }
}

pub fn parse_top_result(v: &Value) -> Option<TopResult> {
    let card = first(v, "musicCardShelfRenderer")?;
    let nav = &card["title"]["runs"][0]["navigationEndpoint"];
    let top = TopResult {
        title: runs_text(&card["title"])?,
        subtitle: runs_text(&card["subtitle"]).unwrap_or_default(),
        thumbnail: pick_renderer_thumb(card).unwrap_or_default(),
        video_id: nav["watchEndpoint"]["videoId"].as_str().unwrap_or("").to_string(),
        browse_id: nav["browseEndpoint"]["browseId"].as_str().unwrap_or("").to_string(),
    };
    Some(top).filter(|t| !t.video_id.is_empty() || !t.browse_id.is_empty())
}

/// Official audio uploads first, lyric videos and other uploads last.
pub fn rank_songs(songs: &mut [Song]) {
    songs.sort_by_key(|s| {
        let title = s.title.to_lowercase();
        let lyric = title.contains("lyric") || title.contains("lirik");
        match (s.video_type.as_str(), lyric) {
            (_, true) => 3,
            (t, _) if t.ends_with("ATV") => 0,
            (t, _) if t.ends_with("UGC") => 2,
            _ => 1,
        }
    });
}

pub fn parse_moods(v: &Value) -> Vec<Mood> {
    let mut buttons = Vec::new();
    collect_key(v, "musicNavigationButtonRenderer", &mut buttons);
    buttons
        .iter()
        .filter_map(|b| {
            let e = &b["clickCommand"]["browseEndpoint"];
            let params = e["params"].as_str().unwrap_or("").to_string();
            Some(Mood { title: runs_text(&b["buttonText"])?, browse_id: e["browseId"].as_str()?.to_string(), params })
        })
        .filter(|m| !m.params.is_empty())
        .collect()
}

fn succeeded(v: &Value) -> VitraResult<()> {
    match v["status"].as_str() {
        Some("STATUS_SUCCEEDED") | None => Ok(()),
        Some(_) => Err(VitraError::InnerTube("YouTube Music menolak perubahan ini".into())),
    }
}

impl InnerTubeClient {
    /// Reading pages also works signed out.
    async fn read(&self, auth: &AuthManager, endpoint: &str, payload: Value) -> VitraResult<Value> {
        let session = auth.require_session().await.ok();
        self.send(session.as_ref(), endpoint, payload).await
    }

    pub async fn artist_page(&self, auth: &AuthManager, browse_id: &str) -> VitraResult<ArtistPage> {
        let v = self.read(auth, "browse", json!({ "browseId": browse_id })).await?;
        Ok(parse_artist_page(browse_id, &v))
    }

    pub async fn search_page(&self, auth: &AuthManager, query: &str) -> VitraResult<SearchPage> {
        let (all, songs) = tokio::join!(
            self.read(auth, "search", json!({ "query": query })),
            self.read(auth, "search", json!({ "query": query, "params": SONGS_FILTER })),
        );
        let all = all?;
        let mut results = parse_search_results(&all);
        if let Ok(v) = songs {
            let official = parse_search_results(&v).songs;
            if !official.is_empty() {
                results.songs = official;
            }
        }
        rank_songs(&mut results.songs);
        Ok(SearchPage { top: parse_top_result(&all), results })
    }

    /// New releases, Indonesian charts and the mood list.
    pub async fn explore(&self, auth: &AuthManager) -> VitraResult<Explore> {
        let (explore, charts, moods) = tokio::join!(
            self.read(auth, "browse", json!({ "browseId": "FEmusic_explore" })),
            self.read(auth, "browse", json!({ "browseId": "FEmusic_charts", "formData": { "selectedValues": ["ID"] } })),
            self.read(auth, "browse", json!({ "browseId": "FEmusic_moods_and_genres" })),
        );
        let mut sections = parse_sections(&explore?);
        if let Ok(v) = charts {
            sections.extend(parse_sections(&v).into_iter().map(|mut s| {
                s.title = format!("Chart Indonesia · {}", if s.title.is_empty() { "Lagu" } else { &s.title });
                s
            }));
        }
        Ok(Explore { sections, moods: moods.map(|v| parse_moods(&v)).unwrap_or_default() })
    }

    pub async fn mood(&self, auth: &AuthManager, browse_id: &str, params: &str) -> VitraResult<Vec<HomeSection>> {
        let v = self.read(auth, "browse", json!({ "browseId": browse_id, "params": params })).await?;
        Ok(parse_sections(&v))
    }

    pub async fn create_playlist(&self, auth: &AuthManager, title: &str, video_id: Option<&str>) -> VitraResult<String> {
        let mut body = json!({ "title": title, "privacyStatus": "PRIVATE" });
        if let Some(id) = video_id {
            body["videoIds"] = json!([id]);
        }
        let v = self.post(auth, "playlist/create", body).await?;
        let id = v["playlistId"]
            .as_str()
            .ok_or_else(|| VitraError::InnerTube("Playlist tidak dibuat".into()))?
            .to_string();
        self.invalidate_library_cache().await;
        Ok(id)
    }

    pub async fn edit_playlist(&self, auth: &AuthManager, id: &str, edit: &PlaylistEdit) -> VitraResult<()> {
        let body = json!({ "playlistId": playlist_id(id), "actions": [edit.action()] });
        succeeded(&self.post(auth, "browse/edit_playlist", body).await?)?;
        self.invalidate_library_cache().await;
        Ok(())
    }

    pub async fn delete_playlist(&self, auth: &AuthManager, id: &str) -> VitraResult<()> {
        self.post(auth, "playlist/delete", json!({ "playlistId": playlist_id(id) })).await?;
        self.invalidate_library_cache().await;
        Ok(())
    }

    /// Follow or unfollow an artist.
    pub async fn follow(&self, auth: &AuthManager, channel_id: &str, follow: bool) -> VitraResult<()> {
        let endpoint = if follow { "subscription/subscribe" } else { "subscription/unsubscribe" };
        self.post(auth, endpoint, json!({ "channelIds": [channel_id] })).await?;
        self.invalidate_library_cache().await;
        Ok(())
    }

    /// Save an album or playlist to the library (or remove it).
    pub async fn save_list(&self, auth: &AuthManager, id: &str, save: bool) -> VitraResult<()> {
        let endpoint = if save { "like/like" } else { "like/removelike" };
        self.post(auth, endpoint, json!({ "target": { "playlistId": playlist_id(id) } })).await?;
        self.invalidate_library_cache().await;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn playlist_edits_and_song_ranking() {
        let edit: PlaylistEdit = serde_json::from_value(json!({ "type": "move", "setVideoId": "a", "successor": "b" })).unwrap();
        assert_eq!(edit.action()["movedSetVideoIdSuccessor"], "b");
        assert_eq!(playlist_id("VLPL123"), "PL123");
        let song = |t: &str, k: &str| Song { title: t.into(), video_type: k.into(), ..Song::default() };
        let mut songs = vec![song("A (Lyric Video)", "MUSIC_VIDEO_TYPE_UGC"), song("B", "MUSIC_VIDEO_TYPE_OMV"), song("C", "MUSIC_VIDEO_TYPE_ATV")];
        rank_songs(&mut songs);
        assert_eq!(songs.iter().map(|s| &s.title[..1]).collect::<String>(), "CBA");
    }

    /// Live, signed out: `cargo test live_pages -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_pages() {
        let dir = std::env::temp_dir().join(format!("vitra-pages-{}", std::process::id()));
        let ytm = InnerTubeClient::new(dir, reqwest::Client::builder().user_agent(crate::auth::SAFARI_USER_AGENT).build().unwrap());
        // A manager that is not signed in, without touching the Keychain.
        let read = |endpoint: &'static str, body: Value| {
            let ytm = &ytm;
            async move { ytm.send(None, endpoint, body).await.unwrap() }
        };
        let search = read("search", json!({ "query": "rumahsakit" })).await;
        let top = parse_top_result(&search).expect("top result");
        println!("top: {} | {}", top.title, top.subtitle);
        let artist = parse_artist_page(&top.browse_id, &read("browse", json!({ "browseId": top.browse_id })).await);
        println!("artist {}: {:?}", artist.name, artist.sections.iter().map(|s| (&s.title, s.items.len())).collect::<Vec<_>>());
        let songs = parse_search_results(&read("search", json!({ "query": "Panasea rumahsakit", "params": SONGS_FILTER })).await).songs;
        println!("song: {} {}s artist_id={} album_id={}", songs[0].title, songs[0].duration_sec, songs[0].artist_id, songs[0].album_id);
        let album = parse_detail(&songs[0].album_id, &read("browse", json!({ "browseId": songs[0].album_id })).await);
        println!("album: {} | {} | {} | list={} tracks={}", album.title, album.subtitle, album.second_subtitle, album.playlist_id, album.tracks.len());
        let explore = read("browse", json!({ "browseId": "FEmusic_explore" })).await;
        println!("explore: {:?}", parse_sections(&explore).iter().map(|s| (s.title.clone(), s.items.len())).collect::<Vec<_>>());
        let charts = read("browse", json!({ "browseId": "FEmusic_charts", "formData": { "selectedValues": ["ID"] } })).await;
        println!("charts: {:?}", parse_sections(&charts).iter().map(|s| (s.title.clone(), s.items.len())).collect::<Vec<_>>());
        let moods = parse_moods(&read("browse", json!({ "browseId": "FEmusic_moods_and_genres" })).await);
        println!("moods: {}", moods.len());
        let mood = read("browse", json!({ "browseId": moods[0].browse_id, "params": moods[0].params })).await;
        println!("mood {}: {} sections", moods[0].title, parse_sections(&mood).len());
    }
}
