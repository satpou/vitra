//! Fetches radio candidates and remembers the listener's statistics on disk.

use super::{artist_key, build, Candidate, Pick, Source, Stats};
use crate::auth::WebViewSession;
use crate::error::VitraResult;
use crate::innertube::parser::Song;
use crate::innertube::InnerTubeClient;
use std::collections::HashSet;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Default)]
pub struct Engine {
    pub stats: Stats,
    path: PathBuf,
    /// Song the radio started from.
    seed: String,
    pool: Vec<Candidate>,
    /// Artists the listener follows, as last handed in with the personal
    /// songs; later fills of the same radio reuse it for new candidates.
    followed: HashSet<String>,
    continuation: Option<String>,
    /// Radio of the song playing now: (song id, ids in it).
    near: (String, HashSet<String>),
}

/// What is needed to carry on the same radio after a restart.
#[derive(Default, serde::Serialize, serde::Deserialize)]
struct Position {
    seed: String,
    continuation: Option<String>,
}

pub fn now_secs() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl Engine {
    pub fn load(dir: PathBuf) -> Self {
        let path = dir.join("queue_stats.json");
        let stats = std::fs::read(&path)
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let position: Position = std::fs::read(path.with_file_name("queue_position.json"))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        Self { stats, path, seed: position.seed, continuation: position.continuation, ..Self::default() }
    }

    pub fn save(&self) {
        if let Ok(json) = serde_json::to_vec(&self.stats) {
            let _ = std::fs::write(&self.path, json);
        }
    }

    fn add(&mut self, songs: Vec<Song>, source: Source, followed: &HashSet<String>) {
        let start = self.pool.iter().filter(|c| c.source == source).count();
        for (i, song) in songs.into_iter().enumerate() {
            if self.pool.iter().any(|c| c.song.id == song.id) {
                continue;
            }
            let source = if source == Source::Radio && followed.contains(&artist_key(&song.artist)) {
                Source::Followed
            } else {
                source
            };
            self.pool.push(Candidate { song, source, rank: start + i, near_current: false });
        }
    }

    /// Whether `fill` will mix in the listener's personal songs for this
    /// seed, so the caller only builds them (a playlist fetch) when used.
    pub fn needs_personal(&self, seed: &str) -> bool {
        self.seed != seed || self.pool.is_empty()
    }

    /// Next songs for the queue. `before` is what was played and queued, oldest first.
    /// A new `seed` starts a new radio with the listener's `personal` songs mixed in.
    /// `followed` is handed in with the personal songs; `None` reuses the last set.
    #[allow(clippy::too_many_arguments)]
    pub async fn fill(
        &mut self,
        ytm: &InnerTubeClient,
        session: Option<&WebViewSession>,
        seed: &str,
        current: &str,
        before: &[Song],
        personal: Vec<(Source, Vec<Song>)>,
        followed: Option<&HashSet<String>>,
        count: usize,
    ) -> VitraResult<Vec<Pick>> {
        if let Some(followed) = followed {
            self.followed.clone_from(followed);
        }
        let followed = self.followed.clone();
        if self.needs_personal(seed) {
            let saved = self.continuation.take().filter(|_| self.seed == seed && self.pool.is_empty());
            let page = match saved {
                Some(token) => ytm.radio(session, seed, Some(&token)).await.ok().filter(|p| !p.0.is_empty()),
                None => None,
            };
            let (songs, continuation) = match page {
                Some(page) => page,
                None => ytm.radio(session, seed, None).await?,
            };
            self.seed = seed.to_string();
            self.pool.clear();
            self.near = Default::default();
            self.continuation = continuation;
            self.add(songs, Source::Radio, &followed);
            for (source, list) in personal {
                self.add(list, source, &followed);
            }
        }
        if current != seed && self.near.0 != current {
            if let Ok((songs, _)) = ytm.radio(session, current, None).await {
                self.near = (current.to_string(), songs.iter().map(|s| s.id.clone()).collect());
                self.add(songs, Source::Radio, &followed);
            }
        }
        for c in &mut self.pool {
            c.near_current = self.near.1.contains(&c.song.id);
        }
        let mut picks = build(&self.pool, before, &self.stats, now_secs(), count);
        // Not enough that passes the rules: read further into the radio.
        for _ in 0..4 {
            if picks.len() >= count {
                break;
            }
            let Some(token) = self.continuation.take() else { break };
            let (songs, continuation) = ytm.radio(session, seed, Some(&token)).await?;
            self.continuation = continuation;
            self.add(songs, Source::Radio, &followed);
            picks = build(&self.pool, before, &self.stats, now_secs(), count);
        }
        let position = Position { seed: self.seed.clone(), continuation: self.continuation.clone() };
        if let Ok(json) = serde_json::to_vec(&position) {
            let _ = std::fs::write(self.path.with_file_name("queue_position.json"), json);
        }
        Ok(picks)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::queue::{artist_allowed, song_key};

    /// Live, signed out: `cargo test live_radio -- --ignored --nocapture`
    #[tokio::test]
    #[ignore]
    async fn live_radio() {
        let dir = std::env::temp_dir().join(format!("vitra-radio-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ytm = InnerTubeClient::new(dir.clone(), reqwest::Client::builder().user_agent(crate::auth::SAFARI_USER_AGENT).build().unwrap());
        let seed = ytm.find_song(None, "Kabar Bahagia Rumahsakit").await.unwrap().expect("seed song");
        println!("seed: {} — {} [{}] {}s {}", seed.title, seed.artist, seed.id, seed.duration_sec, seed.video_type);
        let mut engine = Engine::load(dir);
        let before = vec![seed.clone()];
        let picks = engine
            .fill(&ytm, None, &seed.id, &seed.id, &before, Vec::new(), None, 20)
            .await
            .unwrap();
        let mut artists = vec![artist_key(&seed.artist)];
        let mut keys = HashSet::from([song_key(&seed)]);
        for (i, p) in picks.iter().enumerate() {
            println!("{:>2}. {} — {} | {:?} | {}s {} [{}]", i + 1, p.song.title, p.song.artist, p.source, p.song.duration_sec, p.song.video_type.replace("MUSIC_VIDEO_TYPE_", ""), p.song.id);
            assert!(keys.insert(song_key(&p.song)), "duplicate");
            assert!(artist_allowed(&artists, &artist_key(&p.song.artist)), "artist rule");
            artists.push(artist_key(&p.song.artist));
        }
        assert_eq!(picks.len(), 20);
    }
}
