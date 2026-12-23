use crate::auth::AuthManager;
use crate::error::{VitraError, VitraResult};
use crate::innertube::parser::is_type_label;
use crate::innertube::InnerTubeClient;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::time::Duration;
use tokio::sync::Mutex;

const LRCLIB_BASE: &str = "https://lrclib.net/api";

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub time_ms: u64,
    pub text: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricsResult {
    pub video_id: String,
    pub found: bool,
    pub synced: bool,
    pub lines: Vec<LyricLine>,
    pub plain_lines: Vec<String>,
    pub source: String,
    pub offset_ms: i64,
    /// "manual", "ytm", "lrclib", "static" or "none".
    pub kind: &'static str,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct CachedLyrics {
    found: bool,
    synced: bool,
    lines: Vec<LyricLine>,
    plain_lines: Vec<String>,
    source: String,
    #[serde(default)]
    offset_ms: i64,
    #[serde(default)]
    checked_at: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CleanedQuery {
    pub artist: String,
    pub title: String,
    pub title_no_parens: String,
    pub artist_no_feat: String,
}

pub trait LyricsProvider: Send + Sync {
    fn name(&self) -> &'static str;
    fn fetch<'a>(
        &'a self,
        q: &'a CleanedQuery,
        album: &'a str,
        duration_sec: u32,
    ) -> Pin<Box<dyn Future<Output = VitraResult<Option<CachedLyrics>>> + Send + 'a>>;
}

pub struct LrcLibProvider {
    http: reqwest::Client,
}

impl LrcLibProvider {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    async fn call_get(
        &self,
        title: &str,
        artist: &str,
        album: &str,
        duration_sec: u32,
    ) -> Option<CachedLyrics> {
        let dur_str = duration_sec.to_string();
        let mut params = vec![
            ("track_name", title),
            ("artist_name", artist),
            ("duration", dur_str.as_str()),
        ];
        if !album.is_empty() && album != "YouTube Music" {
            params.push(("album_name", album));
        }
        let resp = self
            .http
            .get(format!("{LRCLIB_BASE}/get"))
            .query(&params)
            .header("User-Agent", "Vitra/0.3.0")
            .timeout(Duration::from_secs(12))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let v: Value = resp.json().await.ok()?;
        parse_lrclib_entry(&v)
    }

    async fn call_search(&self, q_text: &str, target_dur: u32, want_title: &str, want_artist: &str) -> Option<CachedLyrics> {
        let resp = self
            .http
            .get(format!("{LRCLIB_BASE}/search"))
            .query(&[("q", q_text)])
            .header("User-Agent", "Vitra/0.3.0")
            .timeout(Duration::from_secs(12))
            .send()
            .await
            .ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let arr: Vec<Value> = resp.json().await.ok()?;
        let t_low = want_title.to_lowercase();
        let a_low = want_artist.to_lowercase();

        let mut best: Option<(i32, CachedLyrics)> = None;
        for entry in arr {
            let dur = entry["duration"].as_f64().map(|d| d.round() as i64).unwrap_or(0);
            if target_dur > 0 && (dur - target_dur as i64).abs() > 3 {
                continue;
            }
            let Some(parsed) = parse_lrclib_entry(&entry) else { continue };
            let et = entry["trackName"].as_str().unwrap_or("").to_lowercase();
            let ea = entry["artistName"].as_str().unwrap_or("").to_lowercase();
            let mut score = if parsed.synced { 20 } else { 5 };
            if et == t_low { score += 40; } else if et.contains(&t_low) || t_low.contains(&et) { score += 20; }
            if ea == a_low { score += 40; } else if ea.contains(&a_low) || a_low.contains(&ea) { score += 20; }
            if best.as_ref().map(|(s, _)| score > *s).unwrap_or(true) {
                best = Some((score, parsed));
            }
        }
        best.map(|(_, c)| c)
    }
}

impl LyricsProvider for LrcLibProvider {
    fn name(&self) -> &'static str {
        "LRCLIB"
    }

    fn fetch<'a>(
        &'a self,
        q: &'a CleanedQuery,
        album: &'a str,
        duration_sec: u32,
    ) -> Pin<Box<dyn Future<Output = VitraResult<Option<CachedLyrics>>> + Send + 'a>> {
        Box::pin(async move {
            let mut plain = None;
            let mut variants = vec![(&q.title, &q.artist)];
            if q.title_no_parens != q.title || q.artist_no_feat != q.artist {
                variants.push((&q.title_no_parens, &q.artist_no_feat));
            }
            for (title, artist) in variants {
                match self.call_get(title, artist, album, duration_sec).await {
                    Some(hit) if hit.synced => return Ok(Some(hit)),
                    hit => plain = plain.or(hit),
                }
            }
            // Search, within 3 seconds of the song's length.
            let search_q = format!("{} {}", q.title_no_parens, q.artist_no_feat);
            match self
                .call_search(&search_q, duration_sec, &q.title_no_parens, &q.artist_no_feat)
                .await
            {
                Some(hit) if hit.synced => Ok(Some(hit)),
                hit => Ok(plain.or(hit)),
            }
        })
    }
}

/// Optional official Musixmatch API slot (remains inactive unless MUSIXMATCH_API_KEY is set).
pub struct MusixmatchProvider;

impl LyricsProvider for MusixmatchProvider {
    fn name(&self) -> &'static str {
        "Musixmatch"
    }

    fn fetch<'a>(
        &'a self,
        _q: &'a CleanedQuery,
        _album: &'a str,
        _duration_sec: u32,
    ) -> Pin<Box<dyn Future<Output = VitraResult<Option<CachedLyrics>>> + Send + 'a>> {
        Box::pin(async move {
            let key = std::env::var("MUSIXMATCH_API_KEY")
                .ok()
                .filter(|s| !s.trim().is_empty());
            if key.is_none() {
                return Ok(None);
            }
            // Slot ready for official licensed key; disabled without key.
            Ok(None)
        })
    }
}

pub struct LyricsService {
    providers: Vec<Box<dyn LyricsProvider>>,
    cache_path: PathBuf,
    io_lock: Mutex<()>,
}

impl LyricsService {
    pub fn new(app_data_dir: PathBuf, http: reqwest::Client) -> Self {
        let _ = std::fs::create_dir_all(&app_data_dir);
        let cache_path = app_data_dir.join("lyrics_cache.json");
        let marker = app_data_dir.join(".lyrics_v4_ytm_fixed");
        if !marker.exists() {
            let _ = std::fs::remove_file(&cache_path);
            let _ = std::fs::write(&marker, b"ok");
        }
        Self {
            providers: vec![Box::new(LrcLibProvider::new(http)), Box::new(MusixmatchProvider)],
            cache_path,
            io_lock: Mutex::new(()),
        }
    }

    #[allow(clippy::too_many_arguments)] // one value per field of the song
    pub async fn get_lyrics(
        &self,
        auth: Option<&AuthManager>,
        ytm: Option<&InnerTubeClient>,
        video_id: &str,
        raw_title: &str,
        raw_artist: &str,
        channel_title: &str,
        album: &str,
        duration_sec: u32,
    ) -> VitraResult<LyricsResult> {
        let mut effective_artist = raw_artist.trim().to_string();
        if effective_artist.is_empty() || is_type_label(&effective_artist) {
            if let (Some(a), Some(client)) = (auth, ytm) {
                if let Some(author) = client.resolve_author_via_player(a, video_id).await {
                    effective_artist = author;
                }
            }
        }

        let cache = self.read_cache().await;
        let offset = cache.get(video_id).map_or(0, |c| c.offset_ms);
        // The listener's own timing wins over everything.
        if let Some(lines) = self.read_manual(video_id) {
            return Ok(LyricsResult {
                video_id: video_id.to_string(),
                found: true,
                synced: true,
                lines,
                plain_lines: Vec::new(),
                source: "kamu".to_string(),
                offset_ms: offset,
                kind: "manual",
            });
        }
        if let Some(entry) = cache.get(video_id) {
            // Timed YouTube Music lyrics are final; anything lower is looked up again after a day,
            // in case a better source has appeared.
            let fresh = now_secs().saturating_sub(entry.checked_at) < 24 * 3600;
            if kind_of(entry) == "ytm" || (entry.checked_at > 0 && fresh) {
                return Ok(to_result(video_id, entry, offset));
            }
        }

        // 1) Try YouTube Music's own InnerTube lyrics (MPLYt...)
        let session = match auth {
            Some(a) => a.require_session().await.ok(),
            None => None,
        };
        let ytm_hit = match ytm {
            Some(client) => client.fetch_ytm_lyrics(session.as_ref(), video_id).await,
            None => None,
        };

        let mut resolved: Option<CachedLyrics> = None;
        if let Some(ref y) = ytm_hit {
            if y.synced {
                resolved = Some(CachedLyrics {
                    found: true,
                    synced: true,
                    lines: y
                        .timed
                        .iter()
                        .map(|(time_ms, text)| LyricLine {
                            time_ms: *time_ms,
                            text: text.clone(),
                        })
                        .collect(),
                    plain_lines: Vec::new(),
                    source: y.source.clone(),
                    offset_ms: 0,
                    checked_at: 0,
                });
            }
        }

        // 2) If no synced lyrics yet, query LRCLIB with clean artist/title
        if resolved.is_none() {
            let cleaned = clean_youtube_metadata(raw_title, &effective_artist, channel_title);
            let mut lrc_hit: Option<CachedLyrics> = None;
            for provider in &self.providers {
                if let Ok(Some(mut found)) = provider.fetch(&cleaned, album, duration_sec).await {
                    if found.source.is_empty() {
                        found.source = provider.name().to_string();
                    }
                    lrc_hit = Some(found);
                    break;
                }
            }

            // Upgrade static YTM lyrics if LRCLIB has synced LRC; otherwise keep YTM static + source
            resolved = match (lrc_hit, ytm_hit) {
                (Some(lrc), _) if lrc.synced => Some(lrc),
                (_, Some(y)) => Some(CachedLyrics {
                    found: true,
                    synced: false,
                    lines: Vec::new(),
                    plain_lines: y.plain,
                    source: y.source,
                    offset_ms: 0,
                    checked_at: 0,
                }),
                (Some(lrc), None) => Some(lrc),
                (None, None) => None,
            };
        }

        let entry = resolved.unwrap_or(CachedLyrics {
            found: false,
            synced: false,
            lines: Vec::new(),
            plain_lines: Vec::new(),
            source: String::new(),
            offset_ms: 0,
            checked_at: 0,
        });

        let mut cache_w = self.read_cache().await;
        let mut to_store = entry;
        to_store.offset_ms = offset;
        to_store.checked_at = now_secs();
        // Only cache "not found" when metadata had a real artist (never cache broken "Song" misses)
        if to_store.found || (!effective_artist.is_empty() && !is_type_label(&effective_artist)) {
            cache_w.insert(video_id.to_string(), to_store.clone());
            self.write_cache(&cache_w).await;
        }

        Ok(to_result(video_id, &to_store, offset))
    }

    fn manual_path(&self, video_id: &str) -> Option<PathBuf> {
        let safe = !video_id.is_empty() && video_id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_');
        safe.then(|| self.cache_path.with_file_name("lrc").join(format!("{video_id}.lrc")))
    }

    fn read_manual(&self, video_id: &str) -> Option<Vec<LyricLine>> {
        let text = std::fs::read_to_string(self.manual_path(video_id)?).ok()?;
        Some(parse_lrc(&text)).filter(|l| !l.is_empty())
    }

    /// Keeps a hand-timed LRC file for this song, on this computer only.
    pub async fn save_manual(&self, video_id: &str, lines: &[LyricLine]) -> VitraResult<()> {
        let path = self
            .manual_path(video_id)
            .ok_or_else(|| VitraError::InnerTube("ID lagu tidak valid".into()))?;
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(path, to_lrc(lines))?;
        // The new timing starts without the old offset.
        let mut cache = self.read_cache().await;
        if let Some(entry) = cache.get_mut(video_id) {
            entry.offset_ms = 0;
            self.write_cache(&cache).await;
        }
        Ok(())
    }

    pub async fn set_offset(&self, video_id: &str, offset_ms: i64) -> VitraResult<i64> {
        let mut cache = self.read_cache().await;
        let entry = cache.entry(video_id.to_string()).or_insert(CachedLyrics {
            found: false,
            synced: false,
            lines: Vec::new(),
            plain_lines: Vec::new(),
            source: String::new(),
            offset_ms: 0,
            checked_at: 0,
        });
        entry.offset_ms = offset_ms.clamp(-15_000, 15_000);
        let saved = entry.offset_ms;
        self.write_cache(&cache).await;
        Ok(saved)
    }

    async fn read_cache(&self) -> HashMap<String, CachedLyrics> {
        let _guard = self.io_lock.lock().await;
        std::fs::read(&self.cache_path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    async fn write_cache(&self, cache: &HashMap<String, CachedLyrics>) {
        let _guard = self.io_lock.lock().await;
        if let Ok(json) = serde_json::to_vec(cache) {
            let _ = std::fs::write(&self.cache_path, json);
        } else {
            let _ = VitraError::Io(std::io::Error::other("cache encode"));
        }
    }
}

fn now_secs() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

fn kind_of(e: &CachedLyrics) -> &'static str {
    match (e.found, e.synced) {
        (false, _) => "none",
        (_, false) => "static",
        _ if e.source.contains("LRCLIB") => "lrclib",
        _ => "ytm",
    }
}

fn to_result(video_id: &str, e: &CachedLyrics, offset_ms: i64) -> LyricsResult {
    LyricsResult {
        video_id: video_id.to_string(),
        found: e.found,
        synced: e.synced,
        lines: e.lines.clone(),
        plain_lines: e.plain_lines.clone(),
        source: e.source.clone(),
        offset_ms,
        kind: kind_of(e),
    }
}

pub fn to_lrc(lines: &[LyricLine]) -> String {
    lines
        .iter()
        .map(|l| {
            let cs = l.time_ms.saturating_add(5) / 10;
            format!("[{:02}:{:02}.{:02}]{}\n", cs / 6000, cs / 100 % 60, cs % 100, l.text.replace('\n', " "))
        })
        .collect()
}

/// LRCLIB asks for a small proof of work before accepting a publication:
/// SHA-256(prefix + nonce) must not be greater than the target.
pub fn solve_challenge(prefix: &str, target_hex: &str) -> Option<u64> {
    let target: Vec<u8> = (0..target_hex.len() / 2)
        .map(|i| u8::from_str_radix(target_hex.get(i * 2..i * 2 + 2)?, 16).ok())
        .collect::<Option<_>>()?;
    if target.len() != 32 {
        return None;
    }
    (0..2_000_000_000u64).find(|n| Sha256::digest(format!("{prefix}{n}").as_bytes()).as_slice() <= target.as_slice())
}

/// Publishes to LRCLIB's public database. Only ever called from the listener's own button.
pub async fn publish_lrclib(
    http: &reqwest::Client,
    title: &str,
    artist: &str,
    album: &str,
    duration_sec: u32,
    lines: &[LyricLine],
) -> VitraResult<()> {
    let fail = |m: &str| VitraError::InnerTube(format!("LRCLIB: {m}"));
    let challenge: Value = http
        .post(format!("{LRCLIB_BASE}/request-challenge"))
        .header("User-Agent", "Vitra/0.3.0")
        .send()
        .await?
        .json()
        .await?;
    let prefix = challenge["prefix"].as_str().ok_or_else(|| fail("tantangan tidak lengkap"))?.to_string();
    let target = challenge["target"].as_str().ok_or_else(|| fail("tantangan tidak lengkap"))?.to_string();
    let p = prefix.clone();
    let nonce = tokio::task::spawn_blocking(move || solve_challenge(&p, &target))
        .await
        .ok()
        .flatten()
        .ok_or_else(|| fail("tantangan tidak terpecahkan"))?;
    let plain: Vec<&str> = lines.iter().map(|l| l.text.as_str()).collect();
    let resp = http
        .post(format!("{LRCLIB_BASE}/publish"))
        .header("User-Agent", "Vitra/0.3.0")
        .header("X-Publish-Token", format!("{prefix}:{nonce}"))
        .json(&serde_json::json!({
            "trackName": title,
            "artistName": artist,
            "albumName": album,
            "duration": duration_sec,
            "plainLyrics": plain.join("\n"),
            "syncedLyrics": to_lrc(lines),
        }))
        .send()
        .await?;
    if !resp.status().is_success() {
        return Err(fail(&format!("ditolak ({})", resp.status())));
    }
    Ok(())
}

fn parse_lrclib_entry(v: &Value) -> Option<CachedLyrics> {
    if let Some(synced) = v["syncedLyrics"].as_str().filter(|s| !s.trim().is_empty()) {
        let lines = parse_lrc(synced);
        if !lines.is_empty() {
            return Some(CachedLyrics {
                found: true,
                synced: true,
                lines,
                plain_lines: Vec::new(),
                source: "LRCLIB".to_string(),
                offset_ms: 0,
                checked_at: 0,
            });
        }
    }
    let plain = v["plainLyrics"].as_str().filter(|s| !s.trim().is_empty())?;
    let plain_lines: Vec<String> = plain.lines().map(|l| l.trim().to_string()).collect();
    if plain_lines.is_empty() {
        return None;
    }
    Some(CachedLyrics {
        found: true,
        synced: false,
        lines: Vec::new(),
        plain_lines,
        source: "LRCLIB".to_string(),
        offset_ms: 0,
        checked_at: 0,
    })
}

pub fn parse_lrc(text: &str) -> Vec<LyricLine> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut rest = line.trim();
        let mut stamps = Vec::new();
        while rest.starts_with('[') {
            let Some(end) = rest.find(']') else { break };
            if let Some(ms) = parse_lrc_timestamp_ms(&rest[1..end]) {
                stamps.push(ms);
            }
            rest = rest[end + 1..].trim_start();
        }
        for time_ms in stamps {
            out.push(LyricLine {
                time_ms,
                text: rest.to_string(),
            });
        }
    }
    out.sort_by_key(|l| l.time_ms);
    out
}

fn parse_lrc_timestamp_ms(s: &str) -> Option<u64> {
    let (m_str, sec_str) = s.trim().split_once(':')?;
    let mins: u64 = m_str.trim().parse().ok()?;
    let secs: f64 = sec_str.trim().parse().ok()?;
    Some(mins.saturating_mul(60_000).saturating_add((secs * 1000.0).round() as u64))
}

pub fn clean_youtube_metadata(raw_title: &str, raw_artist: &str, channel_title: &str) -> CleanedQuery {
    let stripped_emoji = strip_emojis(raw_title);
    let (mut artist, mut title) = if let Some((a, t)) = stripped_emoji.split_once(" - ") {
        (a.trim().to_string(), t.trim().to_string())
    } else {
        let ch = channel_title.trim();
        let clean_ch = if ch.ends_with(" - Topic") {
            ch.trim_end_matches(" - Topic").trim().to_string()
        } else if !raw_artist.trim().is_empty() {
            raw_artist.trim().to_string()
        } else {
            ch.to_string()
        };
        (clean_ch, stripped_emoji.trim().to_string())
    };

    if channel_title.trim().ends_with(" - Topic") {
        artist = channel_title.trim().trim_end_matches(" - Topic").trim().to_string();
    }

    title = strip_youtube_noise(&title);
    let title_no_parens = strip_all_parens_and_feat(&title);
    let artist_no_feat = strip_featuring(&strip_emojis(&artist));

    CleanedQuery {
        artist: strip_emojis(&artist).trim().to_string(),
        title: title.trim().to_string(),
        title_no_parens: title_no_parens.trim().to_string(),
        artist_no_feat: artist_no_feat.trim().to_string(),
    }
}

fn strip_emojis(s: &str) -> String {
    s.chars()
        .filter(|&c| {
            let cp = c as u32;
            !(0x1F300..=0x1FAFF).contains(&cp)
                && !(0x2600..=0x27BF).contains(&cp)
                && cp != 0xFE0F
        })
        .collect()
}

fn strip_youtube_noise(s: &str) -> String {
    let mut out = s.to_string();
    if let Some((left, _)) = out.split_once('|') {
        out = left.to_string();
    }
    let markers = [
        "(Official Music Video)",
        "(Official Video)",
        "(Official Audio)",
        "(Official Lyric Video)",
        "(Lyric Video)",
        "(Lyrics)",
        "(Audio)",
        "(Lirik)",
        "[Official Music Video]",
        "[Official Audio]",
        "[Official Video]",
        "[Lyrics]",
        "[MV]",
        "[HD]",
        "[4K]",
    ];
    for m in markers {
        out = replace_case_insensitive(&out, m);
    }
    for word in [" HD", " 4K", " MV"] {
        if out.to_ascii_uppercase().ends_with(word) {
            let keep = out.len().saturating_sub(word.len());
            out.truncate(keep);
        }
    }
    collapse_spaces(&strip_featuring(&out))
}

fn strip_all_parens_and_feat(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut depth_round = 0i32;
    let mut depth_sq = 0i32;
    for ch in s.chars() {
        match ch {
            '(' => depth_round += 1,
            ')' => depth_round = (depth_round - 1).max(0),
            '[' => depth_sq += 1,
            ']' => depth_sq = (depth_sq - 1).max(0),
            _ if depth_round == 0 && depth_sq == 0 => out.push(ch),
            _ => {}
        }
    }
    collapse_spaces(&strip_featuring(&out))
}

fn strip_featuring(s: &str) -> String {
    let low = s.to_ascii_lowercase();
    for pat in [" feat.", " feat ", " ft.", " ft ", " featuring "] {
        if let Some(idx) = low.find(pat) {
            return s[..idx].trim().to_string();
        }
    }
    s.trim().to_string()
}

fn replace_case_insensitive(haystack: &str, needle: &str) -> String {
    let low = haystack.to_ascii_lowercase();
    let n_low = needle.to_ascii_lowercase();
    if let Some(pos) = low.find(&n_low) {
        let mut res = String::with_capacity(haystack.len());
        res.push_str(&haystack[..pos]);
        res.push_str(&haystack[pos + needle.len()..]);
        res
    } else {
        haystack.to_string()
    }
}

fn collapse_spaces(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[cfg(test)]
mod tests {
    use super::{clean_youtube_metadata, parse_lrc};

    #[test]
    fn cleans_dirty_youtube_titles() {
        let q = clean_youtube_metadata(
            "Sheila On 7 - Sederhana (Official Music Video) ft. Guest | Lirik HD 🔥",
            "",
            "Sheila On 7VEVO",
        );
        assert_eq!(q.artist, "Sheila On 7");
        assert_eq!(q.title, "Sederhana");
    }

    #[test]
    fn uses_topic_channel_as_artist() {
        let q = clean_youtube_metadata("seasons (Audio)", "", "wave to earth - Topic");
        assert_eq!(q.artist, "wave to earth");
        assert_eq!(q.title, "seasons");
    }

    /// Live check against the public LRCLIB database (needs internet):
    /// `cargo test live_lrclib -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_lrclib() {
        use super::{LrcLibProvider, LyricsProvider};
        let provider = LrcLibProvider::new(reqwest::Client::new());
        for (title, artist) in [
            ("Kabar Bahagia", "Rumahsakit"),
            ("Rosemary", "Deftones"),
            ("Cherry Waves", "Deftones"),
            ("seasons", "wave to earth"),
            ("夜に駆ける", "YOASOBI"),
        ] {
            let q = clean_youtube_metadata(title, artist, "");
            match provider.fetch(&q, "", 0).await {
                Ok(Some(l)) => println!("{title} — {artist}: found, synced={}", l.synced),
                _ => println!("{title} — {artist}: not found"),
            }
        }
    }

    #[test]
    fn lrc_round_trip_and_publish_challenge() {
        use super::{solve_challenge, to_lrc, LyricLine};
        let lines = vec![LyricLine { time_ms: 62_340, text: "Panasea".into() }];
        assert_eq!(to_lrc(&lines), "[01:02.34]Panasea\n");
        assert_eq!(parse_lrc(&to_lrc(&lines))[0].time_ms, 62_340);
        let target = format!("0FFF{}", "F".repeat(60));
        assert!(solve_challenge("abc", &target).is_some());
    }

    /// Live, signed out: `cargo test live_lyrics -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_lyrics() {
        let dir = std::env::temp_dir().join(format!("vitra-lyrics-{}", std::process::id()));
        let http = reqwest::Client::builder().user_agent(crate::auth::SAFARI_USER_AGENT).build().unwrap();
        let ytm = crate::innertube::InnerTubeClient::new(dir.clone(), http.clone());
        let service = super::LyricsService::new(dir, http);
        for query in [
            "Panasea rumahsakit", "Kabar Bahagia rumahsakit", "Sederhana Sheila On 7", "Tarian Penghancur Raya .Feast",
            "Rosemary Deftones", "About You The 1975", "夜に駆ける YOASOBI", "Pretender Official髭男dism",
        ] {
            let Ok(Some(s)) = ytm.find_song(None, query).await else {
                println!("| {query} | lagu tidak ketemu |");
                continue;
            };
            let r = service
                .get_lyrics(None, Some(&ytm), &s.id, &s.title, &s.artist, "", &s.album, s.duration_sec)
                .await
                .unwrap();
            let count = if r.synced { r.lines.len() } else { r.plain_lines.len() };
            let first = r.lines.iter().find(|l| !l.text.is_empty() && l.text != "♪").map_or(0, |l| l.time_ms / 1000);
            let last = r.lines.last().map_or(0, |l| l.time_ms / 1000);
            println!("| {} — {} | {} | {} | {count} baris, {first}s-{last}s dari {}s | {}", s.title, s.artist, r.source, r.kind, s.duration_sec, s.id);
        }
    }

    #[test]
    fn parses_lrc_timestamps() {
        let lines = parse_lrc("[00:12.50]Lamp lights up\n[01:02.00]Midnight glass");
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].time_ms, 12_500);
        assert_eq!(lines[1].time_ms, 62_000);
    }
}
