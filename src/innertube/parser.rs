use serde::{Deserialize, Serialize};
use serde_json::Value;
use std::collections::HashSet;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Song {
    pub id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration_sec: u32,
    pub thumbnail: String,
    pub playlist_id: String,
    pub color: String,
    /// `MUSIC_VIDEO_TYPE_ATV` is the audio upload; `OMV`/`UGC` are video clips.
    pub video_type: String,
    pub artist_id: String,
    pub album_id: String,
    /// Position token inside a playlist, needed to remove or move it.
    pub set_video_id: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Album {
    pub browse_id: String,
    pub title: String,
    pub artist: String,
    pub subtitle: String,
    pub thumbnail: String,
    pub color: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Artist {
    pub browse_id: String,
    pub name: String,
    pub subtitle: String,
    pub thumbnail: String,
    pub color: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Playlist {
    pub browse_id: String,
    pub title: String,
    pub subtitle: String,
    pub thumbnail: String,
    pub color: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HomeItem {
    Song(Song),
    Album(Album),
    Artist(Artist),
    Playlist(Playlist),
}

impl HomeItem {
    pub(crate) fn dedup_key(&self) -> String {
        match self {
            HomeItem::Song(s) => format!("s:{}", s.id),
            HomeItem::Album(a) => format!("al:{}", a.browse_id),
            HomeItem::Artist(a) => format!("ar:{}", a.browse_id),
            HomeItem::Playlist(p) => format!("pl:{}", p.browse_id),
        }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HomeSection {
    pub title: String,
    pub items: Vec<HomeItem>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct DetailPage {
    pub browse_id: String,
    pub title: String,
    pub subtitle: String,
    pub thumbnail: String,
    pub tracks: Vec<Song>,
    /// "12 songs • 45 minutes", as YouTube Music words it.
    pub second_subtitle: String,
    pub playlist_id: String,
    pub artist_id: String,
    /// The listener's own playlist.
    pub editable: bool,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    pub songs: Vec<Song>,
    pub albums: Vec<Album>,
    pub artists: Vec<Artist>,
    pub playlists: Vec<Playlist>,
}

/// The signed-in Google / YouTube Music account, for the profile screen.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AccountInfo {
    pub name: String,
    /// Channel handle such as `@satria`, when the account has one.
    pub handle: String,
    pub email: String,
    pub avatar: String,
}

#[derive(Clone, Debug)]
pub struct YtmLyrics {
    pub synced: bool,
    pub timed: Vec<(u64, String)>,
    pub plain: Vec<String>,
    pub source: String,
}

pub fn is_type_label(s: &str) -> bool {
    matches!(
        s.trim().to_ascii_lowercase().as_str(),
        "song" | "video" | "lagu" | "playlist" | "album" | "ep" | "single" | "podcast" | "episode"
    )
}

fn is_separator_or_noise(s: &str) -> bool {
    let t = s.trim();
    if t.is_empty() || t == "•" || t == "·" || t == "|" || t == "-" {
        return true;
    }
    let low = t.to_ascii_lowercase();
    low.ends_with(" plays")
        || low.ends_with(" views")
        || low.ends_with(" ditonton")
        || low.ends_with(" kali diputar")
        || low.ends_with(" monthly listeners")
}

/// Resizes Google / YouTube thumbnail URLs (`=w544-h544...` / `=w60-h60...`) to target square size,
/// avoiding oversized 544+ downloads for compact cards & list items.
pub fn normalize_thumb_url(raw: &str, target_px: u32) -> String {
    let u = raw.trim();
    if u.is_empty() {
        return String::new();
    }
    if u.contains("googleusercontent.com") || u.contains("yt3.ggpht.com") {
        if let Some(eq_idx) = u.rfind("=w").or_else(|| u.rfind("=s")) {
            let prefix = &u[..eq_idx];
            return format!("{prefix}=w{target_px}-h{target_px}-l90-rj");
        }
    }
    u.to_string()
}

pub fn song_thumb_or_fallback(raw: Option<String>, video_id: &str) -> String {
    match raw {
        Some(u) if !u.trim().is_empty() => normalize_thumb_url(&u, 226),
        _ if !video_id.is_empty() => format!("https://i.ytimg.com/vi/{video_id}/hqdefault.jpg"),
        _ => String::new(),
    }
}

pub fn parse_home_sections(v: &Value) -> Vec<HomeSection> {
    let mut sections = Vec::new();
    let mut shelves = Vec::new();
    collect_key(v, "musicCarouselShelfRenderer", &mut shelves);
    if shelves.is_empty() {
        collect_key(v, "musicShelfRenderer", &mut shelves);
    }

    for shelf in shelves {
        let title = runs_text(&shelf["header"]["musicCarouselShelfBasicHeaderRenderer"]["title"])
            .or_else(|| runs_text(&shelf["title"]))
            .unwrap_or_else(|| "Rekomendasi".to_string());
        let contents = shelf["contents"].as_array().cloned().unwrap_or_default();
        let mut items = Vec::new();
        let mut seen = HashSet::new();
        for c in contents {
            let parsed = if let Some(two) = c.get("musicTwoRowItemRenderer") {
                parse_two_row(two)
            } else if let Some(resp) = c.get("musicResponsiveListItemRenderer") {
                parse_responsive_song(resp).map(HomeItem::Song)
            } else {
                None
            };
            if let Some(item) = parsed {
                if seen.insert(item.dedup_key()) {
                    items.push(item);
                }
            }
        }
        if !items.is_empty() {
            sections.push(HomeSection { title, items });
        }
    }
    sections
}

pub fn parse_song_list(v: &Value) -> Vec<Song> {
    let mut renderers = Vec::new();
    collect_key(v, "musicResponsiveListItemRenderer", &mut renderers);
    let mut songs = Vec::new();
    let mut seen = HashSet::new();
    for r in renderers {
        if let Some(s) = parse_responsive_song(r) {
            if seen.insert(s.id.clone()) {
                songs.push(s);
            }
        }
    }
    songs
}

pub fn parse_playlists(v: &Value) -> Vec<Playlist> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut two_rows = Vec::new();
    collect_key(v, "musicTwoRowItemRenderer", &mut two_rows);
    for r in two_rows {
        if let Some(HomeItem::Playlist(pl)) = parse_two_row(r) {
            if !is_duplicate_liked_playlist(&pl) && seen.insert(pl.browse_id.clone()) {
                out.push(pl);
            }
        }
    }
    if out.is_empty() {
        let mut list_items = Vec::new();
        collect_key(v, "musicResponsiveListItemRenderer", &mut list_items);
        for r in list_items {
            if let Some(pl) = parse_responsive_playlist(r) {
                if !is_duplicate_liked_playlist(&pl) && seen.insert(pl.browse_id.clone()) {
                    out.push(pl);
                }
            }
        }
    }
    out
}

fn is_duplicate_liked_playlist(pl: &Playlist) -> bool {
    let id_up = pl.browse_id.to_ascii_uppercase();
    let title_low = pl.title.trim().to_ascii_lowercase();
    let sub_low = pl.subtitle.trim().to_ascii_lowercase();
    id_up == "VLLM"
        || id_up == "LM"
        || id_up == "VLSE"
        || title_low == "liked music"
        || (title_low == "your likes" && sub_low.contains("auto playlist"))
        || sub_low == "auto playlist"
}

pub fn parse_artists(v: &Value) -> Vec<Artist> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    let mut list_items = Vec::new();
    collect_key(v, "musicResponsiveListItemRenderer", &mut list_items);
    for r in list_items {
        if let Some(a) = parse_responsive_artist(r) {
            if seen.insert(a.browse_id.clone()) {
                out.push(a);
            }
        }
    }
    if out.is_empty() {
        let mut two_rows = Vec::new();
        collect_key(v, "musicTwoRowItemRenderer", &mut two_rows);
        for r in two_rows {
            if let Some(HomeItem::Artist(a)) = parse_two_row(r) {
                if seen.insert(a.browse_id.clone()) {
                    out.push(a);
                }
            }
        }
    }
    out
}

pub fn parse_detail(browse_id: &str, v: &Value) -> DetailPage {
    let header = v
        .get("header")
        .and_then(|h| {
            h.get("musicDetailHeaderRenderer")
                .or_else(|| h.get("musicResponsiveHeaderRenderer"))
                .or_else(|| h.get("musicImmersiveHeaderRenderer"))
        })
        .unwrap_or(&Value::Null);

    let title = runs_text(&header["title"])
        .or_else(|| {
            let mut resp_headers = Vec::new();
            collect_key(v, "musicResponsiveHeaderRenderer", &mut resp_headers);
            resp_headers.first().and_then(|h| runs_text(&h["title"]))
        })
        .unwrap_or_else(|| "Detail".to_string());

    let subtitle = runs_text(&header["subtitle"])
        .or_else(|| runs_text(&header["description"]))
        .unwrap_or_default();

    let thumbnail = pick_renderer_thumb(header)
        .or_else(|| {
            let mut thumbs = Vec::new();
            collect_key(v, "musicThumbnailRenderer", &mut thumbs);
            thumbs.first().and_then(|t| pick_thumb_array(&t["thumbnail"]["thumbnails"]))
        })
        .map(|u| normalize_thumb_url(&u, 226))
        .unwrap_or_default();

    let mut tracks = parse_song_list(v);
    if tracks.is_empty() {
        let mut two_rows = Vec::new();
        collect_key(v, "musicTwoRowItemRenderer", &mut two_rows);
        let mut seen = HashSet::new();
        for r in two_rows {
            if let Some(HomeItem::Song(s)) = parse_two_row(r) {
                if seen.insert(s.id.clone()) {
                    tracks.push(s);
                }
            }
        }
    }

    // For album detail pages (MPRE...), inherit header thumbnail & artist if individual tracks lack them.
    let album_artist = header["straplineTextOne"]["runs"]
        .as_array()
        .and_then(|a| a.first())
        .and_then(|r| r["text"].as_str())
        .filter(|s| !is_type_label(s))
        .unwrap_or("");
    for tr in &mut tracks {
        if tr.thumbnail.is_empty() {
            tr.thumbnail = if !thumbnail.is_empty() {
                thumbnail.clone()
            } else {
                song_thumb_or_fallback(None, &tr.id)
            };
        }
        if (tr.artist.is_empty() || is_type_label(&tr.artist)) && !album_artist.is_empty() {
            tr.artist = album_artist.to_string();
        }
    }

    let mut own = Vec::new();
    collect_key(v, "musicEditablePlaylistDetailHeaderRenderer", &mut own);
    let mut responsive = Vec::new();
    collect_key(v, "musicResponsiveHeaderRenderer", &mut responsive);
    let full = responsive.first().copied().unwrap_or(header);
    let mut lists = Vec::new();
    collect_key(full, "playlistId", &mut lists);
    let playlist_id = browse_id
        .strip_prefix("VL")
        .map(str::to_string)
        .or_else(|| lists.iter().find_map(|l| l.as_str().map(str::to_string)))
        .unwrap_or_default();

    DetailPage {
        second_subtitle: runs_text(&full["secondSubtitle"]).unwrap_or_default(),
        artist_id: page_link(&full["straplineTextOne"], "ARTIST"),
        editable: !own.is_empty(),
        playlist_id,
        browse_id: browse_id.to_string(),
        title,
        subtitle: if subtitle.is_empty() { runs_text(&full["subtitle"]).unwrap_or_default() } else { subtitle },
        thumbnail,
        tracks,
    }
}

pub fn parse_search_results(v: &Value) -> SearchResults {
    let mut out = SearchResults::default();
    let mut seen_s = HashSet::new();
    let mut seen_al = HashSet::new();
    let mut seen_ar = HashSet::new();
    let mut seen_pl = HashSet::new();

    let mut renderers = Vec::new();
    collect_key(v, "musicResponsiveListItemRenderer", &mut renderers);
    for r in renderers {
        let browse_id = r["navigationEndpoint"]["browseEndpoint"]["browseId"]
            .as_str()
            .unwrap_or("");
        let page_type = r["navigationEndpoint"]["browseEndpoint"]["browseEndpointContextSupportedConfigs"]
            ["browseEndpointContextMusicConfig"]["pageType"]
            .as_str()
            .unwrap_or("");

        if r["playlistItemData"]["videoId"].as_str().is_some()
            || r["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]
                ["playNavigationEndpoint"]["watchEndpoint"]["videoId"]
                .as_str()
                .is_some()
        {
            if let Some(s) = parse_responsive_song(r) {
                if seen_s.insert(s.id.clone()) {
                    out.songs.push(s);
                }
            }
        } else if page_type == "MUSIC_PAGE_TYPE_ALBUM" || browse_id.starts_with("MPRE") {
            if let Some(al) = parse_responsive_album(r) {
                if seen_al.insert(al.browse_id.clone()) {
                    out.albums.push(al);
                }
            }
        } else if page_type == "MUSIC_PAGE_TYPE_ARTIST" || browse_id.starts_with("UC") {
            if let Some(ar) = parse_responsive_artist(r) {
                if seen_ar.insert(ar.browse_id.clone()) {
                    out.artists.push(ar);
                }
            }
        } else if page_type == "MUSIC_PAGE_TYPE_PLAYLIST" || browse_id.starts_with("VL") {
            if let Some(pl) = parse_responsive_playlist(r) {
                if seen_pl.insert(pl.browse_id.clone()) {
                    out.playlists.push(pl);
                }
            }
        }
    }
    out
}

pub fn parse_suggestions(v: &Value) -> Vec<String> {
    let mut out = Vec::new();
    let mut items = Vec::new();
    collect_key(v, "searchSuggestionRenderer", &mut items);
    for it in items {
        if let Some(txt) = runs_text(&it["suggestion"]) {
            if !txt.is_empty() && !out.contains(&txt) {
                out.push(txt);
            }
        }
    }
    out
}

pub fn parse_up_next(v: &Value) -> Vec<Song> {
    let vd_author = v["videoDetails"]["author"]
        .as_str()
        .map(|s| s.trim_end_matches(" - Topic").trim().to_string())
        .filter(|s| !s.is_empty() && !is_type_label(s));
    let vd_vid = v["videoDetails"]["videoId"].as_str().unwrap_or("");

    let mut panels = Vec::new();
    collect_queue_panels(v, &mut panels);
    let mut songs = Vec::new();
    let mut seen = HashSet::new();
    for p in panels {
        let Some(id) = p["videoId"]
            .as_str()
            .or_else(|| p["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str())
        else {
            eprintln!("[innertube] skip playlistPanelVideoRenderer without videoId");
            continue;
        };
        if !seen.insert(id.to_string()) {
            continue;
        }
        let title = runs_text(&p["title"]).unwrap_or_else(|| "Lagu".to_string());
        let (mut artist, album_opt) = extract_artist_and_album(&p["longBylineText"]);
        if artist.is_empty() && id == vd_vid {
            artist = vd_author.clone().unwrap_or_default();
        }
        if artist.is_empty() {
            artist = runs_text(&p["shortBylineText"])
                .filter(|s| !is_type_label(s))
                .unwrap_or_else(|| "YouTube Music".to_string());
        }
        let album = album_opt.unwrap_or_else(|| "YouTube Music".to_string());
        let duration_sec = runs_text(&p["lengthText"])
            .and_then(|t| parse_mm_ss(&t))
            .unwrap_or(0); // live streams have no length
        let thumbnail = song_thumb_or_fallback(pick_thumb_array(&p["thumbnail"]["thumbnails"]), id);
        let playlist_id = p["navigationEndpoint"]["watchEndpoint"]["playlistId"]
            .as_str()
            .unwrap_or("")
            .to_string();

        songs.push(Song {
            color: color_for_id(id),
            id: id.to_string(),
            title,
            artist,
            album,
            duration_sec,
            thumbnail,
            playlist_id,
            video_type: video_type(p),
            artist_id: page_link(p, "ARTIST"),
            album_id: page_link(p, "ALBUM"),
            set_video_id: String::new(),
        });
    }
    songs
}

/// Browse id of the artist or album a row links to (in its text or its menu).
fn page_link(renderer: &Value, kind: &str) -> String {
    let mut found = Vec::new();
    collect_key(renderer, "browseEndpoint", &mut found);
    let page = format!("MUSIC_PAGE_TYPE_{kind}");
    found
        .iter()
        .find(|e| e["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]["pageType"] == page.as_str())
        .and_then(|e| e["browseId"].as_str())
        .unwrap_or("")
        .to_string()
}

fn video_type(renderer: &Value) -> String {
    let mut found = Vec::new();
    collect_key(renderer, "musicVideoType", &mut found);
    found.first().and_then(|v| v.as_str()).unwrap_or("").to_string()
}

/// Queue rows. Where a row offers both the song and its video clip, the audio upload wins.
fn collect_queue_panels<'a>(v: &'a Value, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            if let Some(wrapper) = map.get("playlistPanelVideoWrapperRenderer") {
                let mut versions = Vec::new();
                collect_key(wrapper, "playlistPanelVideoRenderer", &mut versions);
                let audio = versions.iter().find(|p| video_type(p).ends_with("ATV"));
                out.extend(audio.or(versions.first()).copied());
            } else if let Some(panel) = map.get("playlistPanelVideoRenderer") {
                out.push(panel);
            } else {
                map.values().for_each(|val| collect_queue_panels(val, out));
            }
        }
        Value::Array(arr) => arr.iter().for_each(|item| collect_queue_panels(item, out)),
        _ => {}
    }
}

/// Token for the next page of a radio queue.
pub fn parse_radio_continuation(v: &Value) -> Option<String> {
    let mut found = Vec::new();
    collect_key(v, "nextRadioContinuationData", &mut found);
    collect_key(v, "nextContinuationData", &mut found);
    found.iter().find_map(|c| c["continuation"].as_str().map(str::to_string))
}

pub fn parse_lyrics_browse_id(v: &Value) -> Option<String> {
    let mut tabs = Vec::new();
    collect_key(v, "tabRenderer", &mut tabs);
    for tab in tabs {
        // The "Up next" tab has no browse endpoint: skip it, don't give up.
        let Some(bid) = tab["endpoint"]["browseEndpoint"]["browseId"].as_str() else {
            continue;
        };
        if bid.starts_with("MPLYt") {
            return Some(bid.to_string());
        }
    }
    // Deep fallback in case endpoint appears elsewhere
    let mut eps = Vec::new();
    collect_key(v, "browseEndpoint", &mut eps);
    for ep in eps {
        if let Some(bid) = ep["browseId"].as_str() {
            if bid.starts_with("MPLYt") {
                return Some(bid.to_string());
            }
        }
    }
    None
}

pub fn parse_ytm_lyrics(v: &Value) -> Option<YtmLyrics> {
    // 1) Check timed lyrics renderer (`timedLyricsModel.lyricsData.timedLyrics` or `timedLyricsData`)
    let mut timed_lists = Vec::new();
    collect_key(v, "timedLyricsData", &mut timed_lists);
    let mut timed_lines = Vec::new();
    for list in timed_lists {
        if let Some(arr) = list.as_array() {
            for item in arr {
                let text = item["lyricLine"].as_str().unwrap_or("").trim().to_string();
                let ms = item["cueRange"]["startTimeMilliseconds"]
                    .as_str()
                    .and_then(|s| s.parse::<u64>().ok())
                    .or_else(|| item["cueRange"]["startTimeMilliseconds"].as_u64());
                if let Some(t) = ms {
                    timed_lines.push((t, text));
                }
            }
        }
    }

    let mut desc_shelves = Vec::new();
    collect_key(v, "musicDescriptionShelfRenderer", &mut desc_shelves);
    let source = desc_shelves
        .first()
        .and_then(|s| runs_text(&s["footer"]))
        .or_else(|| {
            let mut src_runs = Vec::new();
            collect_key(v, "sourceMessage", &mut src_runs);
            src_runs.first().and_then(|s| s.as_str().map(str::to_string).or_else(|| runs_text(s)))
        })
        .unwrap_or_else(|| "YouTube Music".to_string());

    if !timed_lines.is_empty() {
        timed_lines.sort_by_key(|(t, _)| *t);
        return Some(YtmLyrics {
            synced: true,
            timed: timed_lines,
            plain: Vec::new(),
            source,
        });
    }

    // 2) Static lyrics in `musicDescriptionShelfRenderer.description`
    if let Some(shelf) = desc_shelves.first() {
        if let Some(raw) = runs_text(&shelf["description"]) {
            let lines: Vec<String> = raw.lines().map(|l| l.trim().to_string()).collect();
            if !lines.is_empty() {
                return Some(YtmLyrics {
                    synced: false,
                    timed: Vec::new(),
                    plain: lines,
                    source,
                });
            }
        }
    }

    None
}

/// Extracts `(artist, album)` from InnerTube `runs`, prioritizing `UC`/`MUSIC_PAGE_TYPE_ARTIST`
/// and `MPRE`/`MUSIC_PAGE_TYPE_ALBUM`, and strictly ignoring `"Song"`, `"Video"`, `" • "`, etc.
fn extract_artist_and_album(text_obj: &Value) -> (String, Option<String>) {
    let Some(runs) = text_obj["runs"].as_array() else {
        return (String::new(), None);
    };

    let mut artists = Vec::new();
    let mut album: Option<String> = None;
    let mut fallback_candidates = Vec::new();

    for run in runs {
        let txt = run["text"].as_str().unwrap_or("").trim();
        if is_separator_or_noise(txt) || is_type_label(txt) {
            continue;
        }
        let bid = run["navigationEndpoint"]["browseEndpoint"]["browseId"]
            .as_str()
            .unwrap_or("");
        let page_type = run["navigationEndpoint"]["browseEndpoint"]
            ["browseEndpointContextSupportedConfigs"]["browseEndpointContextMusicConfig"]
            ["pageType"]
            .as_str()
            .unwrap_or("");

        if page_type == "MUSIC_PAGE_TYPE_ARTIST" || bid.starts_with("UC") {
            artists.push(txt.to_string());
        } else if page_type == "MUSIC_PAGE_TYPE_ALBUM" || bid.starts_with("MPRE") {
            if album.is_none() {
                album = Some(txt.to_string());
            }
        } else if parse_mm_ss(txt).is_none() {
            fallback_candidates.push(txt.to_string());
        }
    }

    let artist = if !artists.is_empty() {
        artists.join(", ")
    } else {
        fallback_candidates.first().cloned().unwrap_or_default()
    };

    (artist, album)
}

pub(crate) fn parse_two_row(r: &Value) -> Option<HomeItem> {
    let title = runs_text(&r["title"])?;
    let subtitle = runs_text(&r["subtitle"]).unwrap_or_default();
    let raw_thumb = pick_renderer_thumb(r);

    let nav = &r["navigationEndpoint"];
    if let Some(vid) = nav["watchEndpoint"]["videoId"].as_str() {
        let (mut artist, album_opt) = extract_artist_and_album(&r["subtitle"]);
        if artist.is_empty() {
            artist = subtitle
                .split('•')
                .map(str::trim)
                .find(|s| !is_separator_or_noise(s) && !is_type_label(s) && parse_mm_ss(s).is_none())
                .unwrap_or("YouTube Music")
                .to_string();
        }
        return Some(HomeItem::Song(Song {
            color: color_for_id(vid),
            id: vid.to_string(),
            title,
            artist,
            album: album_opt.unwrap_or_else(|| "YouTube Music".to_string()),
            duration_sec: 0,
            thumbnail: song_thumb_or_fallback(raw_thumb, vid),
            playlist_id: nav["watchEndpoint"]["playlistId"]
                .as_str()
                .unwrap_or("")
                .to_string(),
            video_type: video_type(r),
            artist_id: page_link(r, "ARTIST"),
            album_id: page_link(r, "ALBUM"),
            set_video_id: String::new(),
        }));
    }

    let browse_id = nav["browseEndpoint"]["browseId"].as_str()?;
    let page_type = nav["browseEndpoint"]["browseEndpointContextSupportedConfigs"]
        ["browseEndpointContextMusicConfig"]["pageType"]
        .as_str()
        .unwrap_or("");
    let thumb = raw_thumb.map(|u| normalize_thumb_url(&u, 226)).unwrap_or_default();

    if page_type == "MUSIC_PAGE_TYPE_ARTIST" || browse_id.starts_with("UC") {
        Some(HomeItem::Artist(Artist {
            color: color_for_id(browse_id),
            browse_id: browse_id.to_string(),
            name: title,
            subtitle,
            thumbnail: thumb,
        }))
    } else if page_type == "MUSIC_PAGE_TYPE_ALBUM" || browse_id.starts_with("MPRE") {
        let (mut artist, _) = extract_artist_and_album(&r["subtitle"]);
        if artist.is_empty() {
            artist = subtitle
                .split('•')
                .map(str::trim)
                .rfind(|s| !is_separator_or_noise(s) && !is_type_label(s))
                .unwrap_or("Album")
                .to_string();
        }
        Some(HomeItem::Album(Album {
            color: color_for_id(browse_id),
            browse_id: browse_id.to_string(),
            title,
            artist,
            subtitle,
            thumbnail: thumb,
        }))
    } else {
        Some(HomeItem::Playlist(Playlist {
            color: color_for_id(browse_id),
            browse_id: browse_id.to_string(),
            title,
            subtitle,
            thumbnail: thumb,
        }))
    }
}

pub(crate) fn parse_responsive_song(r: &Value) -> Option<Song> {
    let id = r["playlistItemData"]["videoId"]
        .as_str()
        .or_else(|| {
            r["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]
                ["playNavigationEndpoint"]["watchEndpoint"]["videoId"]
                .as_str()
        })
        .or_else(|| {
            r["flexColumns"]
                .get(0)
                .and_then(|c| c["musicResponsiveListItemFlexColumnRenderer"]["text"]["runs"].get(0))
                .and_then(|run| run["navigationEndpoint"]["watchEndpoint"]["videoId"].as_str())
        })?;

    let cols = r["flexColumns"].as_array()?;
    let title = cols
        .first()
        .and_then(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))
        .unwrap_or_else(|| {
            eprintln!("[innertube] song {id} missing title");
            "Lagu".to_string()
        });

    let mut artist = String::new();
    let mut album: Option<String> = None;
    let mut duration_sec: Option<u32> = None;

    for col in cols.iter().skip(1) {
        let text_obj = &col["musicResponsiveListItemFlexColumnRenderer"]["text"];
        let (a, al) = extract_artist_and_album(text_obj);
        if artist.is_empty() && !a.is_empty() {
            artist = a;
        }
        if album.is_none() && al.is_some() {
            album = al;
        }
        if duration_sec.is_none() {
            if let Some(runs) = text_obj["runs"].as_array() {
                for run in runs {
                    if let Some(t) = run["text"].as_str().and_then(parse_mm_ss) {
                        duration_sec = Some(t);
                        break;
                    }
                }
            }
        }
    }

    if duration_sec.is_none() {
        duration_sec = r["fixedColumns"]
            .get(0)
            .and_then(|c| runs_text(&c["musicResponsiveListItemFixedColumnRenderer"]["text"]))
            .and_then(|t| parse_mm_ss(&t));
    }

    let thumbnail = song_thumb_or_fallback(pick_renderer_thumb(r), id);
    let playlist_id = r["overlay"]["musicItemThumbnailOverlayRenderer"]["content"]["musicPlayButtonRenderer"]
        ["playNavigationEndpoint"]["watchEndpoint"]["playlistId"]
        .as_str()
        .unwrap_or("")
        .to_string();

    Some(Song {
        color: color_for_id(id),
        id: id.to_string(),
        title,
        artist,
        album: album.unwrap_or_else(|| "YouTube Music".to_string()),
        duration_sec: duration_sec.unwrap_or(0),
        thumbnail,
        playlist_id,
        video_type: video_type(r),
        artist_id: page_link(r, "ARTIST"),
        album_id: page_link(r, "ALBUM"),
        set_video_id: r["playlistItemData"]["playlistSetVideoId"].as_str().unwrap_or("").to_string(),
    })
}

pub(crate) fn parse_responsive_playlist(r: &Value) -> Option<Playlist> {
    let browse_id = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?;
    let cols = r["flexColumns"].as_array()?;
    let title = cols
        .first()
        .and_then(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))?;
    let subtitle = cols
        .get(1)
        .and_then(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))
        .unwrap_or_else(|| "Playlist".to_string());
    let thumbnail = pick_renderer_thumb(r)
        .map(|u| normalize_thumb_url(&u, 226))
        .unwrap_or_default();
    Some(Playlist {
        color: color_for_id(browse_id),
        browse_id: browse_id.to_string(),
        title,
        subtitle,
        thumbnail,
    })
}

pub(crate) fn parse_responsive_album(r: &Value) -> Option<Album> {
    let browse_id = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?;
    let cols = r["flexColumns"].as_array()?;
    let title = cols
        .first()
        .and_then(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))?;
    let text_obj = cols
        .get(1)
        .map(|c| &c["musicResponsiveListItemFlexColumnRenderer"]["text"])
        .unwrap_or(&Value::Null);
    let subtitle = runs_text(text_obj).unwrap_or_default();
    let (mut artist, _) = extract_artist_and_album(text_obj);
    if artist.is_empty() {
        artist = "Album".to_string();
    }
    let thumbnail = pick_renderer_thumb(r)
        .map(|u| normalize_thumb_url(&u, 226))
        .unwrap_or_default();
    Some(Album {
        color: color_for_id(browse_id),
        browse_id: browse_id.to_string(),
        title,
        artist,
        subtitle,
        thumbnail,
    })
}

pub(crate) fn parse_responsive_artist(r: &Value) -> Option<Artist> {
    let browse_id = r["navigationEndpoint"]["browseEndpoint"]["browseId"].as_str()?;
    let cols = r["flexColumns"].as_array()?;
    let name = cols
        .first()
        .and_then(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))?;
    let subtitle = cols
        .get(1)
        .and_then(|c| runs_text(&c["musicResponsiveListItemFlexColumnRenderer"]["text"]))
        .unwrap_or_else(|| "Artis".to_string());
    let thumbnail = pick_renderer_thumb(r)
        .map(|u| normalize_thumb_url(&u, 226))
        .unwrap_or_default();
    Some(Artist {
        color: color_for_id(browse_id),
        browse_id: browse_id.to_string(),
        name,
        subtitle,
        thumbnail,
    })
}

pub(crate) fn collect_key<'a>(v: &'a Value, target_key: &str, out: &mut Vec<&'a Value>) {
    match v {
        Value::Object(map) => {
            if let Some(found) = map.get(target_key) {
                out.push(found);
            }
            for val in map.values() {
                collect_key(val, target_key, out);
            }
        }
        Value::Array(arr) => {
            for item in arr {
                collect_key(item, target_key, out);
            }
        }
        _ => {}
    }
}

fn runs_vec(v: &Value) -> Vec<String> {
    v["runs"]
        .as_array()
        .map(|arr| {
            arr.iter()
                .filter_map(|r| r["text"].as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default()
}

pub(crate) fn runs_text(v: &Value) -> Option<String> {
    let s = runs_vec(v).concat();
    if s.trim().is_empty() {
        None
    } else {
        Some(s)
    }
}

/// Checks every InnerTube thumbnail path (`musicThumbnailRenderer`, `croppedSquareThumbnailRenderer`, direct `thumbnails`).
pub(crate) fn pick_renderer_thumb(r: &Value) -> Option<String> {
    let paths = [
        &r["thumbnail"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
        &r["thumbnailRenderer"]["musicThumbnailRenderer"]["thumbnail"]["thumbnails"],
        &r["thumbnail"]["croppedSquareThumbnailRenderer"]["thumbnail"]["thumbnails"],
        &r["thumbnailRenderer"]["croppedSquareThumbnailRenderer"]["thumbnail"]["thumbnails"],
        &r["croppedSquareThumbnailRenderer"]["thumbnail"]["thumbnails"],
        &r["thumbnail"]["thumbnails"],
    ];
    for p in paths {
        if let Some(url) = pick_thumb_array(p) {
            return Some(url);
        }
    }
    None
}

fn pick_thumb_array(v: &Value) -> Option<String> {
    v.as_array()?
        .last()
        .and_then(|item| item["url"].as_str())
        .map(str::to_string)
}

/// Reads `account/account_menu`: the active account header carries the name,
/// handle and photo the profile screen shows. Every field is optional in the
/// wild, so a missing piece stays empty instead of failing the whole menu.
pub fn parse_account(v: &Value) -> AccountInfo {
    let mut headers = Vec::new();
    collect_key(v, "activeAccountHeaderRenderer", &mut headers);
    let Some(header) = headers.first() else {
        return AccountInfo::default();
    };
    let text = |key: &str| {
        runs_text(&header[key])
            .or_else(|| header[key].as_str().map(str::to_string))
            .unwrap_or_default()
            .trim()
            .to_string()
    };
    let avatar = pick_thumb_array(&header["accountPhoto"]["thumbnails"])
        .or_else(|| pick_renderer_thumb(header))
        .map(|u| normalize_thumb_url(&u, 272))
        .unwrap_or_default();
    AccountInfo {
        name: text("accountName"),
        handle: text("channelHandle"),
        email: text("email"),
        avatar,
    }
}

pub fn parse_mm_ss(s: &str) -> Option<u32> {
    let trimmed = s.trim();
    if trimmed.is_empty() || !trimmed.contains(':') {
        return None;
    }
    let mut total = 0u32;
    for part in trimmed.split(':') {
        let n: u32 = part.trim().parse().ok()?;
        total = total.saturating_mul(60).saturating_add(n);
    }
    Some(total.max(1))
}

fn color_for_id(id: &str) -> String {
    const PALETTE: [&str; 6] = [
        "#6366f1", "#8b5cf6", "#3b82f6", "#0ea5e9", "#14b8a6", "#a855f7",
    ];
    let sum = id.bytes().fold(0usize, |acc, b| acc.wrapping_add(b as usize));
    PALETTE[sum % PALETTE.len()].to_string()
}

#[cfg(test)]
mod tests {
    use super::{
        normalize_thumb_url, parse_account, parse_home_sections, parse_lyrics_browse_id,
        parse_playlists, parse_song_list, parse_up_next, parse_ytm_lyrics, HomeItem,
    };
    use serde_json::Value;

    #[test]
    fn fixture_song_responsive_extracts_artist_not_song_label() {
        let raw = include_str!("../../tests/fixtures/song_responsive.json");
        let v: Value = serde_json::from_str(raw).unwrap();
        let songs = parse_song_list(&v);
        assert_eq!(songs.len(), 1);
        assert_eq!(songs[0].title, "Kabar Bahagia");
        assert_eq!(songs[0].artist, "Rumahsakit");
        assert_eq!(songs[0].album, "Satu");
        assert_eq!(songs[0].duration_sec, 200);
        assert!(songs[0].thumbnail.contains("=w226-h226"));
    }

    #[test]
    fn fixture_music_video_two_row_extracts_artist_and_cropped_thumb() {
        let raw = include_str!("../../tests/fixtures/music_video_two_row.json");
        let v: Value = serde_json::from_str(raw).unwrap();
        let wrapper = serde_json::json!({
            "musicCarouselShelfRenderer": {
                "header": { "musicCarouselShelfBasicHeaderRenderer": { "title": { "runs": [{ "text": "Listen again" }] } } },
                "contents": [v]
            }
        });
        let secs = parse_home_sections(&wrapper);
        assert_eq!(secs.len(), 1);
        match &secs[0].items[0] {
            HomeItem::Song(s) => {
                assert_eq!(s.title, "Rosemary");
                assert_eq!(s.artist, "Deftones");
                assert!(s.thumbnail.contains("=w226-h226"));
                assert!(!s.thumbnail.contains("=w544"));
            }
            _ => panic!("expected Song"),
        }
    }

    #[test]
    fn fixture_playlist_dedups_liked_and_parses_next_and_mplyt_lyrics() {
        let raw = include_str!("../../tests/fixtures/playlist_and_lyrics.json");
        let v: Value = serde_json::from_str(raw).unwrap();
        let pls = parse_playlists(&v["playlistsResponse"]);
        assert_eq!(pls.len(), 1);
        assert_eq!(pls[0].title, "Night Drive");
        assert!(pls[0].thumbnail.contains("=w226-h226"));

        let up = parse_up_next(&v["nextResponse"]);
        assert_eq!(up.len(), 1);
        assert_eq!(up[0].title, "Cherry Waves");
        assert_eq!(up[0].artist, "Deftones");
        assert_eq!(up[0].album, "Saturday Night Wrist");
        assert_eq!(up[0].thumbnail, "https://i.ytimg.com/vi/cherry_vid_03/hqdefault.jpg");

        let bid = parse_lyrics_browse_id(&v["nextResponse"]).unwrap();
        assert_eq!(bid, "MPLYt_cherry_03");

        let lyr = parse_ytm_lyrics(&v["lyricsBrowseResponse"]).unwrap();
        assert!(!lyr.synced);
        assert_eq!(lyr.plain[0], "A sea of waves");
        assert_eq!(lyr.source, "Source: Musixmatch");
        assert_eq!(
            normalize_thumb_url("https://lh3.googleusercontent.com/x=w60-h60", 120),
            "https://lh3.googleusercontent.com/x=w120-h120-l90-rj"
        );
    }

    #[test]
    fn account_menu_header_gives_name_handle_and_avatar() {
        let v = serde_json::json!({
            "actions": [{
                "openPopupAction": { "popup": { "multiPageMenuRenderer": { "header": {
                    "activeAccountHeaderRenderer": {
                        "accountName": { "runs": [{ "text": "Satria Rahmaddhani" }] },
                        "channelHandle": { "runs": [{ "text": "@satria" }] },
                        "email": { "runs": [{ "text": "satria@example.com" }] },
                        "accountPhoto": { "thumbnails": [
                            { "url": "https://yt3.ggpht.com/abc=s88-c-k-c0x00ffffff-no-rj", "width": 88, "height": 88 }
                        ] }
                    }
                } } } }
            }]
        });
        let account = parse_account(&v);
        assert_eq!(account.name, "Satria Rahmaddhani");
        assert_eq!(account.handle, "@satria");
        assert_eq!(account.email, "satria@example.com");
        assert!(account.avatar.contains("yt3.ggpht.com"));
        // No header at all: empty fields, never a panic.
        assert_eq!(parse_account(&serde_json::json!({})).name, "");
    }
}
