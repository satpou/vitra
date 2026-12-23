use sha1::{Digest, Sha1};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::sync::Semaphore;

const MAX_CACHE_BYTES: u64 = 300 * 1024 * 1024;
const MAX_PARALLEL_DOWNLOADS: usize = 8;
/// A burst of downloads must not turn into a burst of directory scans.
const EVICT_MIN_INTERVAL_SECS: u64 = 60;
/// A `.part` file older than this is a leftover from an interrupted
/// download (a live one is renamed within seconds), not work in progress.
const PART_ORPHAN_AGE_SECS: u64 = 3600;

pub struct ImageCache {
    dir: PathBuf,
    http: reqwest::Client,
    sem: Arc<Semaphore>,
    evicting: Arc<AtomicBool>,
    last_evict_secs: Arc<AtomicU64>,
}

impl ImageCache {
    pub fn new(app_data_dir: PathBuf, http: reqwest::Client) -> Self {
        let dir = app_data_dir.join("img_cache");
        let _ = std::fs::create_dir_all(&dir);
        Self {
            dir,
            http,
            sem: Arc::new(Semaphore::new(MAX_PARALLEL_DOWNLOADS)),
            evicting: Arc::new(AtomicBool::new(false)),
            last_evict_secs: Arc::new(AtomicU64::new(0)),
        }
    }

    /// Answer for one `vitra-img` request: always a status, a type and a body.
    pub async fn respond(&self, uri: &str) -> (u16, &'static str, Vec<u8>) {
        let hit = match extract_query_url(uri) {
            Some(url) => self.get_or_fetch(&url).await,
            None => None,
        };
        match hit {
            Some((bytes, mime)) => (200, mime, bytes),
            None => (404, "text/plain", Vec::new()),
        }
    }

    pub async fn get_or_fetch(&self, raw_url: &str) -> Option<(Vec<u8>, &'static str)> {
        if !is_allowed_image_url(raw_url) {
            return None;
        }
        let key = sha1_hex(raw_url);
        let path = self.dir.join(format!("{key}.bin"));

        if let Ok(bytes) = tokio::fs::read(&path).await {
            if !bytes.is_empty() {
                touch_mtime(&path);
                let mime = detect_mime(&bytes);
                return Some((bytes, mime));
            }
        }

        let _permit = self.sem.acquire().await.ok()?;
        // Double-check after acquiring semaphore
        if let Ok(bytes) = tokio::fs::read(&path).await {
            if !bytes.is_empty() {
                let mime = detect_mime(&bytes);
                return Some((bytes, mime));
            }
        }

        let resp = self.http.get(raw_url).timeout(Duration::from_secs(12)).send().await.ok()?;
        if !resp.status().is_success() {
            return None;
        }
        let bytes = resp.bytes().await.ok()?.to_vec();
        if bytes.is_empty() {
            return None;
        }

        let tmp = self.dir.join(format!("{key}.part"));
        if tokio::fs::write(&tmp, &bytes).await.is_ok() {
            let _ = tokio::fs::rename(&tmp, &path).await;
        }
        let dir_clone = self.dir.clone();
        let evicting = self.evicting.clone();
        let last_evict_secs = self.last_evict_secs.clone();
        tokio::spawn(async move {
            // At most one eviction scan at a time, and not more often
            // than the minimum interval, however many downloads finish.
            let now = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs());
            if now.saturating_sub(last_evict_secs.load(Ordering::Relaxed)) < EVICT_MIN_INTERVAL_SECS {
                return;
            }
            if evicting.swap(true, Ordering::AcqRel) {
                return;
            }
            last_evict_secs.store(now, Ordering::Relaxed);
            evict_lru_if_needed(&dir_clone).await;
            evicting.store(false, Ordering::Release);
        });

        let mime = detect_mime(&bytes);
        Some((bytes, mime))
    }
}

pub fn extract_query_url(uri: &str) -> Option<String> {
    let parsed = url::Url::parse(uri).ok()?;
    for (k, v) in parsed.query_pairs() {
        if k == "u" {
            return Some(v.into_owned());
        }
    }
    None
}

fn is_allowed_image_url(raw: &str) -> bool {
    let Ok(u) = url::Url::parse(raw) else { return false };
    if u.scheme() != "https" {
        return false;
    }
    let host = u.host_str().unwrap_or("");
    ["googleusercontent.com", "ggpht.com", "ytimg.com"]
        .iter()
        .any(|d| host == *d || host.ends_with(&format!(".{d}")))
}

fn sha1_hex(s: &str) -> String {
    let mut h = Sha1::new();
    h.update(s.as_bytes());
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

fn detect_mime(bytes: &[u8]) -> &'static str {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        "image/png"
    } else if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        "image/webp"
    } else {
        "image/jpeg"
    }
}

fn touch_mtime(path: &PathBuf) {
    if let Ok(f) = std::fs::OpenOptions::new().write(true).open(path) {
        let _ = f.set_modified(SystemTime::now());
    }
}

async fn evict_lru_if_needed(dir: &PathBuf) {
    let Ok(mut rd) = tokio::fs::read_dir(dir).await else { return };
    let mut entries: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    let mut total = 0u64;
    while let Ok(Some(entry)) = rd.next_entry().await {
        let p = entry.path();
        let ext = p.extension().and_then(|e| e.to_str());
        if ext != Some("bin") && ext != Some("part") {
            continue;
        }
        if let Ok(meta) = entry.metadata().await {
            let mtime = meta.modified().unwrap_or(UNIX_EPOCH);
            if ext == Some("part") {
                // Clean up interrupted downloads while we are scanning anyway.
                let age = SystemTime::now().duration_since(mtime).map_or(0, |d| d.as_secs());
                if age >= PART_ORPHAN_AGE_SECS {
                    let _ = tokio::fs::remove_file(&p).await;
                }
                continue;
            }
            let len = meta.len();
            total = total.saturating_add(len);
            entries.push((mtime, len, p));
        }
    }
    if total <= MAX_CACHE_BYTES {
        return;
    }
    entries.sort_by_key(|(m, _, _)| *m);
    for (_, len, p) in entries {
        if total <= MAX_CACHE_BYTES * 85 / 100 {
            break;
        }
        if tokio::fs::remove_file(&p).await.is_ok() {
            total = total.saturating_sub(len);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::ImageCache;

    /// Needs internet: a real thumbnail through the handler, then again from disk.
    #[tokio::test]
    async fn serves_a_thumbnail_then_reads_it_from_disk() {
        let dir = std::env::temp_dir().join(format!("vitra-img-test-{}", std::process::id()));
        let uri = "vitra-img://localhost/img?u=https%3A%2F%2Fi.ytimg.com%2Fvi%2FM7lc1UVf-VE%2Fhqdefault.jpg";
        let online = ImageCache::new(dir.clone(), reqwest::Client::new());
        let (status, mime, first) = online.respond(uri).await;
        assert_eq!(status, 200);
        assert!(mime.starts_with("image/"));
        assert!(!first.is_empty());

        // This client cannot reach anything, so a second answer can only come from the cache.
        let dead = reqwest::Proxy::all("http://127.0.0.1:9").unwrap();
        let offline = ImageCache::new(dir, reqwest::Client::builder().proxy(dead).build().unwrap());
        let (status, _, second) = offline.respond(uri).await;
        assert_eq!(status, 200);
        assert_eq!(first, second);
    }
}
