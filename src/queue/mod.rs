//! Autoplay ("radio") ordering: filtering, spacing, cooldown and learning from the listener.
//! Everything here is pure logic; `engine.rs` does the fetching. Statistics stay on this computer.

pub mod engine;

use crate::innertube::parser::Song;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

pub const COOLDOWN_PLAYS: usize = 50;
pub const COOLDOWN_SECS: u64 = 2 * 3600;
/// The same artist may not appear twice within this many consecutive songs.
pub const ARTIST_GAP: usize = 3;
pub const ARTIST_MAX_PER_10: usize = 2;
pub const MIN_SONG_SECS: u32 = 60;
pub const MAX_SONG_SECS: u32 = 12 * 60;
pub const EARLY_SKIP_SECS: f64 = 30.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Radio,
    Liked,
    Playlist,
    Followed,
}

#[derive(Clone, Debug)]
pub struct Candidate {
    pub song: Song,
    pub source: Source,
    /// Position in the list it came from (0 = first).
    pub rank: usize,
    /// Also in the radio of the song playing now (keeps the mood continuous).
    pub near_current: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Pick {
    #[serde(flatten)]
    pub song: Song,
    pub source: Source,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct Count {
    pub plays: u32,
    pub skips: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Played {
    pub id: String,
    pub key: String,
    pub at: u64,
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Stats {
    pub songs: HashMap<String, Count>,
    pub artists: HashMap<String, Count>,
    pub history: Vec<Played>,
    /// Penalties from early skips; forgotten when the app closes.
    #[serde(skip)]
    pub session_songs: HashMap<String, f64>,
    #[serde(skip)]
    pub session_artists: HashMap<String, f64>,
}

impl Stats {
    pub fn started(&mut self, song: &Song, now: u64) {
        self.history.push(Played { id: song.id.clone(), key: song_key(song), at: now });
        if self.history.len() > 400 {
            self.history.drain(..self.history.len() - 400);
        }
    }

    /// Played to the end, or liked.
    pub fn enjoyed(&mut self, song: &Song) {
        self.songs.entry(song.id.clone()).or_default().plays += 1;
        self.artists.entry(artist_key(&song.artist)).or_default().plays += 1;
    }

    /// The listener pressed next/another song at `position` seconds.
    pub fn skipped(&mut self, song: &Song, position: f64) {
        if position >= EARLY_SKIP_SECS {
            return;
        }
        self.songs.entry(song.id.clone()).or_default().skips += 1;
        let artist = artist_key(&song.artist);
        self.artists.entry(artist.clone()).or_default().skips += 1;
        *self.session_songs.entry(song_key(song)).or_default() += 30.0;
        *self.session_artists.entry(artist).or_default() += 6.0;
    }

    fn weight(&self, song: &Song) -> f64 {
        let artist = artist_key(&song.artist);
        let liked_artist = self.artists.get(&artist).map_or(0, |c| c.plays).min(10) as f64;
        let song_skips = self.songs.get(&song.id).map_or(0, |c| c.skips).min(5) as f64;
        liked_artist * 1.5
            - song_skips * 4.0
            - self.session_songs.get(&song_key(song)).copied().unwrap_or(0.0)
            - self.session_artists.get(&artist).copied().unwrap_or(0.0)
    }

    fn cooling(&self, song: &Song, now: u64) -> bool {
        let key = song_key(song);
        self.history.iter().rev().enumerate().any(|(age, p)| {
            (age < COOLDOWN_PLAYS || now.saturating_sub(p.at) < COOLDOWN_SECS)
                && (p.id == song.id || p.key == key)
        })
    }
}

/// First credited artist, lower case.
pub fn artist_key(artist: &str) -> String {
    let mut a = artist.to_lowercase();
    for sep in [",", " & ", " feat", " ft.", " x ", " • ", " - topic"] {
        if let Some(i) = a.find(sep) {
            a.truncate(i);
        }
    }
    a.trim().to_string()
}

/// Title without "(Official Video)", "(Live)", "- Remastered 2011", "Lyric" and the like.
pub fn normalize_title(title: &str) -> String {
    const NOISE: [&str; 14] = [
        "official", "video", "audio", "live", "remaster", "lyric", "lirik", "visualizer",
        "music video", "mv", "version", "versi", "feat", "ft.",
    ];
    let noisy = |part: &str| NOISE.iter().any(|n| part.split_whitespace().any(|w| w.starts_with(n)));
    let lower = title.to_lowercase();
    let mut out = String::new();
    let mut group = String::new();
    let mut depth = 0;
    for c in lower.chars() {
        match c {
            '(' | '[' => depth += 1,
            ')' | ']' if depth > 0 => {
                depth -= 1;
                if depth == 0 {
                    // "(Part 2)" stays: it is a different song.
                    if !noisy(&group) {
                        out.push_str(&group);
                    }
                    group.clear();
                }
            }
            _ if depth > 0 => group.push(c),
            _ => out.push(c),
        }
    }
    if let Some((head, tail)) = out.rsplit_once(" - ") {
        if noisy(tail) {
            out = head.to_string();
        }
    }
    if let Some((head, _)) = out.split_once('|') {
        out = head.to_string();
    }
    let mut words: Vec<&str> = out.split_whitespace().collect();
    while words.len() > 1 && matches!(words.last(), Some(&("lyrics" | "lyric" | "lirik" | "audio" | "mv" | "hd"))) {
        words.pop();
    }
    words.join(" ")
}

pub fn song_key(song: &Song) -> String {
    let artist = artist_key(&song.artist);
    let mut title = normalize_title(&song.title);
    // Video uploads are often titled "Artist - Title".
    if let Some(rest) = title.strip_prefix(&format!("{artist} - ")) {
        title = rest.to_string();
    }
    format!("{title}|{artist}")
}

/// A normal song: 1 to 12 minutes, not a live stream, podcast or long compilation.
pub fn is_song(song: &Song) -> bool {
    const NOT_SONGS: [&str; 8] = [
        "podcast", "episode", "full album", "nonstop", "non stop", "kompilasi", "compilation", "playlist",
    ];
    let title = song.title.to_lowercase();
    (MIN_SONG_SECS..=MAX_SONG_SECS).contains(&song.duration_sec) && !NOT_SONGS.iter().any(|w| title.contains(w))
}

/// Whether `artist` may come next after `before` (oldest first).
pub fn artist_allowed(before: &[String], artist: &str) -> bool {
    let recent = |n: usize| before.iter().rev().take(n);
    !recent(ARTIST_GAP - 1).any(|a| a == artist) && recent(9).filter(|a| *a == artist).count() < ARTIST_MAX_PER_10
}

/// Picks up to `count` songs. `before` holds what is already played and queued (oldest first).
/// One slot in five goes to the listener's own music when something there fits.
pub fn build(candidates: &[Candidate], before: &[Song], stats: &Stats, now: u64, count: usize) -> Vec<Pick> {
    let mut used_ids: HashSet<&str> = before.iter().map(|s| s.id.as_str()).collect();
    let mut used_keys: HashSet<String> = before.iter().map(song_key).collect();
    let mut artists: Vec<String> = before.iter().map(|s| artist_key(&s.artist)).collect();

    let score = |c: &Candidate| {
        -(c.rank as f64)
            + if c.near_current { 8.0 } else { 0.0 }
            // Prefer the album/audio upload over a video clip of the same song.
            + if c.song.video_type.ends_with("ATV") { 3.0 } else { 0.0 }
            + stats.weight(&c.song)
    };
    let mut ordered: Vec<(f64, &Candidate)> = candidates
        .iter()
        .filter(|c| is_song(&c.song) && !stats.cooling(&c.song, now))
        .map(|c| (score(c), c))
        .collect();
    ordered.sort_by(|a, b| b.0.total_cmp(&a.0));

    let mut picks = Vec::new();
    while picks.len() < count {
        let fits = |c: &Candidate| {
            !used_ids.contains(c.song.id.as_str())
                && !used_keys.contains(&song_key(&c.song))
                && artist_allowed(&artists, &artist_key(&c.song.artist))
        };
        let personal_turn = picks.len() % 5 == 4;
        let next = ordered
            .iter()
            .find(|(_, c)| (c.source != Source::Radio) == personal_turn && fits(c))
            .or_else(|| ordered.iter().find(|(_, c)| c.source == Source::Radio && fits(c)));
        let Some((_, c)) = next else { break };
        used_ids.insert(&c.song.id);
        used_keys.insert(song_key(&c.song));
        artists.push(artist_key(&c.song.artist));
        picks.push(Pick { song: c.song.clone(), source: c.source });
    }
    picks
}

#[cfg(test)]
mod tests {
    use super::*;

    fn song(id: &str, title: &str, artist: &str) -> Song {
        Song {
            id: id.into(),
            title: title.into(),
            artist: artist.into(),
            duration_sec: 200,
            ..Song::default()
        }
    }

    fn radio(songs: Vec<Song>) -> Vec<Candidate> {
        songs
            .into_iter()
            .enumerate()
            .map(|(rank, song)| Candidate { song, rank, source: Source::Radio, near_current: false })
            .collect()
    }

    fn ids(picks: &[Pick]) -> Vec<&str> {
        picks.iter().map(|p| p.song.id.as_str()).collect()
    }

    #[test]
    fn versions_of_one_song_are_kept_once() {
        let list = radio(vec![
            song("a", "Kabar Bahagia", "Rumahsakit"),
            song("b", "Kabar Bahagia (Official Video)", "Rumahsakit"),
            song("c", "Kabar Bahagia - Remastered 2011", "Rumahsakit"),
            song("d", "Rumahsakit - Kabar Bahagia [Lyric]", "Rumahsakit"),
            song("e", "Kabar Bahagia (Live at Jakarta)", "Rumahsakit"),
            song("f", "Kabar Bahagia (Part 2)", "Other"),
        ]);
        assert_eq!(ids(&build(&list, &[], &Stats::default(), 0, 10)), ["a", "f"]);
    }

    #[test]
    fn an_artist_is_spaced_out_and_capped() {
        let mut songs: Vec<Song> = (0..6).map(|i| song(&format!("x{i}"), &format!("X {i}"), "Same")).collect();
        songs.extend((0..20).map(|i| song(&format!("o{i}"), &format!("O {i}"), &format!("Other {i}"))));
        let picks = build(&radio(songs), &[], &Stats::default(), 0, 20);
        let artists: Vec<&str> = picks.iter().map(|p| p.song.artist.as_str()).collect();
        assert_eq!(picks.len(), 20);
        assert!(artists.windows(3).all(|w| w.iter().filter(|a| **a == "Same").count() <= 1));
        assert!(artists.windows(10).all(|w| w.iter().filter(|a| **a == "Same").count() <= 2));
    }

    #[test]
    fn recently_played_songs_wait() {
        let list = radio(vec![song("a", "One", "A"), song("b", "Two", "B")]);
        let mut stats = Stats::default();
        stats.started(&song("other-upload", "One (Official Audio)", "A"), 1_000);
        // Inside two hours.
        assert_eq!(ids(&build(&list, &[], &stats, 1_100, 5)), ["b"]);
        // Older than two hours but still among the last 50 plays.
        assert_eq!(ids(&build(&list, &[], &stats, 100_000, 5)), ["b"]);
        // 50 other songs later, and more than two hours on: allowed again.
        for i in 0..50 {
            stats.started(&song(&format!("n{i}"), &format!("N{i}"), "N"), 2_000);
        }
        assert_eq!(ids(&build(&list, &[], &stats, 100_000, 5)), ["a", "b"]);
    }

    #[test]
    fn an_early_skip_pushes_a_song_and_its_artist_down() {
        let list = radio(vec![song("a", "One", "A"), song("a2", "Three", "A"), song("b", "Two", "B")]);
        let mut late = Stats::default();
        late.skipped(&list[0].song, 45.0);
        assert_eq!(build(&list, &[], &late, 0, 1)[0].song.id, "a");

        let mut early = Stats::default();
        early.skipped(&list[0].song, 12.0);
        assert_eq!(ids(&build(&list, &[], &early, 0, 2)), ["b", "a2"]);
        assert_eq!(early.songs["a"].skips, 1);
    }

    #[test]
    fn one_in_five_is_from_the_listeners_own_music_and_non_songs_are_dropped() {
        let mut list = radio((0..12).map(|i| song(&format!("r{i}"), &format!("R {i}"), &format!("R{i}"))).collect());
        list.push(Candidate { song: song("l", "Mine", "Me"), rank: 0, source: Source::Liked, near_current: false });
        let mut long = song("mix", "Chill", "Z");
        long.duration_sec = 3600;
        list.insert(0, Candidate { song: long, rank: 0, source: Source::Radio, near_current: true });
        let picks = build(&list, &[], &Stats::default(), 0, 10);
        assert_eq!(picks[4].song.id, "l");
        assert!(picks.iter().all(|p| p.song.id != "mix"));
    }
}
