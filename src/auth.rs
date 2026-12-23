use crate::error::{VitraError, VitraResult};
use keyring::Entry;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;
use tauri::webview::PageLoadEvent;
use tauri::{AppHandle, Manager, WebviewUrl, WebviewWindowBuilder};
use tokio::sync::{watch, Mutex, RwLock};
use url::Url;

const KEYRING_SERVICE: &str = "com.vitra.music";
const KEYRING_ACCOUNT: &str = "ytm_webview_cookies";
const LOGIN_WINDOW_LABEL: &str = "google-login";
const GOOGLE_LOGIN_URL: &str =
    "https://accounts.google.com/ServiceLogin?ltmpl=music&service=youtube&continue=https%3A%2F%2Fmusic.youtube.com%2F";
pub const SAFARI_USER_AGENT: &str =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/18.2 Safari/605.1.15";

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct WebViewSession {
    pub cookie_header: String,
    pub sapisid: String,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuthStatus {
    pub logged_in: bool,
    pub offline: bool,
}

pub struct AuthManager {
    session: Arc<RwLock<Option<WebViewSession>>>,
    offline: Arc<RwLock<bool>>,
    /// What the Keychain answered, asked at most once per run.
    stored: Mutex<Option<Result<Option<WebViewSession>, String>>>,
    cancel_tx: Mutex<Option<watch::Sender<bool>>>,
}

impl AuthManager {
    pub fn new() -> Self {
        Self {
            session: Arc::new(RwLock::new(None)),
            offline: Arc::new(RwLock::new(false)),
            stored: Mutex::new(None),
            cancel_tx: Mutex::new(None),
        }
    }

    fn keyring_entry() -> VitraResult<Entry> {
        Entry::new(KEYRING_SERVICE, KEYRING_ACCOUNT)
            .map_err(|e| VitraError::Keychain(e.to_string()))
    }

    fn save_session(sess: &WebViewSession) -> VitraResult<()> {
        let json = serde_json::to_string(sess)?;
        Self::keyring_entry()?
            .set_password(&json)
            .map_err(|e| VitraError::Keychain(e.to_string()))
    }

    /// `Ok(None)`: never signed in. `Err`: the Keychain refused or the item is unreadable.
    fn load_session() -> Result<Option<WebViewSession>, String> {
        let entry = Self::keyring_entry().map_err(|e| e.to_string())?;
        let raw = match entry.get_password() {
            Ok(raw) => raw,
            Err(keyring::Error::NoEntry) => return Ok(None),
            Err(e) => return Err(e.to_string()),
        };
        let sess: WebViewSession = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
        Ok(Some(sess).filter(|s| !s.sapisid.is_empty() && !s.cookie_header.is_empty()))
    }

    async fn stored_session(&self) -> VitraResult<Option<WebViewSession>> {
        let mut slot = self.stored.lock().await;
        slot.get_or_insert_with(Self::load_session)
            .clone()
            .map_err(VitraError::Keychain)
    }

    fn delete_session() -> VitraResult<()> {
        match Self::keyring_entry()?.delete_credential() {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(VitraError::Keychain(e.to_string())),
        }
    }

    pub async fn status(&self) -> AuthStatus {
        let logged_in = self.session.read().await.is_some();
        let offline = *self.offline.read().await;
        AuthStatus { logged_in, offline }
    }

    pub async fn restore_session(&self) -> VitraResult<AuthStatus> {
        if self.session.read().await.is_some() {
            return Ok(self.status().await);
        }
        if let Some(sess) = self.stored_session().await? {
            *self.session.write().await = Some(sess);
            *self.offline.write().await = false;
        }
        Ok(self.status().await)
    }

    pub async fn enter_offline(&self) -> AuthStatus {
        *self.offline.write().await = true;
        *self.session.write().await = None;
        self.status().await
    }

    /// Returns stored WebView cookies strictly inside Rust (never sent to JavaScript).
    pub async fn require_session(&self) -> VitraResult<WebViewSession> {
        if let Some(s) = self.session.read().await.clone() {
            return Ok(s);
        }
        // Signed out on purpose: do not go near the Keychain.
        if *self.offline.read().await {
            return Err(VitraError::NotAuthenticated);
        }
        let stored = self.stored_session().await?.ok_or(VitraError::NotAuthenticated)?;
        *self.session.write().await = Some(stored.clone());
        Ok(stored)
    }

    pub async fn cancel_login(&self, app: &AppHandle) {
        if let Some(tx) = self.cancel_tx.lock().await.take() {
            let _ = tx.send(true);
        }
        if let Some(w) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
            let _ = w.close();
        }
    }

    /// Opens an in-app Tauri WebView to Google Login -> music.youtube.com,
    /// extracts `.youtube.com` cookies (including SAPISID / __Secure-3PAPISID),
    /// saves them in Vitra's Keychain, closes the login WebView, and focuses main.
    pub async fn start_webview_login(&self, app: &AppHandle) -> VitraResult<AuthStatus> {
        self.cancel_login(app).await;

        let login_url = Url::parse(GOOGLE_LOGIN_URL)
            .map_err(|e| VitraError::Auth(format!("URL login tidak valid: {e}")))?;

        let (cancel_tx, mut cancel_rx) = watch::channel(false);
        *self.cancel_tx.lock().await = Some(cancel_tx);

        let reached_ytm = Arc::new(AtomicBool::new(false));
        let rejected = Arc::new(AtomicBool::new(false));
        let reached_flag = reached_ytm.clone();
        let rejected_flag = rejected.clone();

        let login_win = WebviewWindowBuilder::new(
            app,
            LOGIN_WINDOW_LABEL,
            WebviewUrl::External(login_url),
        )
        .title("Masuk dengan Google — Vitra")
        .inner_size(520.0, 700.0)
        .center()
        .user_agent(SAFARI_USER_AGENT)
        .on_page_load(move |_win, payload| {
            let u = payload.url();
            let host = u.host_str().unwrap_or("");
            let path = u.path();
            if host == "accounts.google.com" && path.contains("rejected") {
                rejected_flag.store(true, Ordering::SeqCst);
            }
            if host == "music.youtube.com" && matches!(payload.event(), PageLoadEvent::Finished) {
                reached_flag.store(true, Ordering::SeqCst);
            }
        })
        .build()
        .map_err(|e| VitraError::Auth(format!("Gagal membuka jendela login: {e}")))?;

        let deadline = tokio::time::Instant::now() + Duration::from_secs(300);
        let mut ytm_since: Option<tokio::time::Instant> = None;

        let result: VitraResult<WebViewSession> = loop {
            if tokio::time::Instant::now() >= deadline {
                break Err(VitraError::Auth("Waktu tunggu login habis.".into()));
            }
            if *cancel_rx.borrow() {
                break Err(VitraError::LoginCancelled);
            }
            if app.get_webview_window(LOGIN_WINDOW_LABEL).is_none() {
                break Err(VitraError::LoginCancelled);
            }
            if rejected.load(Ordering::SeqCst) {
                break Err(VitraError::GoogleRejected);
            }

            let cur_is_ytm = reached_ytm.load(Ordering::SeqCst)
                || login_win
                    .url()
                    .ok()
                    .and_then(|u| u.host_str().map(|h| h == "music.youtube.com"))
                    .unwrap_or(false);

            if cur_is_ytm {
                if ytm_since.is_none() {
                    ytm_since = Some(tokio::time::Instant::now());
                }
                if let Some(sess) = extract_youtube_cookies(&login_win) {
                    break Ok(sess);
                }
                if let Some(since) = ytm_since {
                    if since.elapsed() > Duration::from_secs(8) {
                        break Err(VitraError::Auth(
                            "Cookie SAPISID / __Secure-3PAPISID tidak ditemukan setelah masuk ke music.youtube.com."
                                .into(),
                        ));
                    }
                }
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
                _ = cancel_rx.changed() => {
                    if *cancel_rx.borrow() {
                        break Err(VitraError::LoginCancelled);
                    }
                }
            }
        };

        if let Some(w) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
            let _ = w.close();
        }

        let sess = result?;
        Self::save_session(&sess)?;
        *self.stored.lock().await = Some(Ok(Some(sess.clone())));
        *self.session.write().await = Some(sess);
        *self.offline.write().await = false;

        if let Some(main_win) = app.get_webview_window("main") {
            let _ = main_win.unminimize();
            let _ = main_win.set_focus();
        }

        Ok(self.status().await)
    }

    /// Removes stored cookies from Keychain and wipes WebView browsing data.
    pub async fn logout(&self, app: &AppHandle) -> VitraResult<AuthStatus> {
        Self::delete_session()?;
        *self.stored.lock().await = Some(Ok(None));
        *self.session.write().await = None;
        *self.offline.write().await = false;

        if let Some(w) = app.get_webview_window(LOGIN_WINDOW_LABEL) {
            let _ = w.clear_all_browsing_data();
            let _ = w.close();
        }
        if let Some(main_win) = app.get_webview_window("main") {
            let _ = main_win.clear_all_browsing_data();
        }
        Ok(self.status().await)
    }
}

fn extract_youtube_cookies(win: &tauri::WebviewWindow) -> Option<WebViewSession> {
    let mut map: HashMap<String, String> = HashMap::new();

    if let Ok(url) = Url::parse("https://music.youtube.com/") {
        if let Ok(list) = win.cookies_for_url(url) {
            for c in list {
                map.insert(c.name().to_string(), c.value().to_string());
            }
        }
    }
    if let Ok(all) = win.cookies() {
        for c in all {
            let dom = c.domain().unwrap_or("").trim_start_matches('.');
            if dom == "youtube.com" || dom.ends_with(".youtube.com") {
                map.entry(c.name().to_string())
                    .or_insert_with(|| c.value().to_string());
            }
        }
    }

    let sapisid = map
        .get("SAPISID")
        .or_else(|| map.get("__Secure-3PAPISID"))
        .cloned()
        .filter(|s| !s.is_empty())?;

    let mut pairs: Vec<String> = map.into_iter().map(|(k, v)| format!("{k}={v}")).collect();
    pairs.sort();
    Some(WebViewSession {
        cookie_header: pairs.join("; "),
        sapisid,
    })
}
