#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod auth;
mod desktop;
mod social;
mod error;
mod img_cache;
mod innertube;
mod lyrics;
mod queue;
#[cfg(all(target_os = "macos", debug_assertions))]
mod signing;

use auth::{AuthManager, AuthStatus};
use error::VitraResult;
use img_cache::ImageCache;
use innertube::pages::{ArtistPage, Explore, PlaylistEdit, SearchPage};
use innertube::parser::{AccountInfo, DetailPage, HomeSection, SearchResults, Song};
use innertube::{HomeFeed, InnerTubeClient, LibraryData};
use lyrics::{LyricLine, LyricsResult, LyricsService};
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, State, WebviewUrl, WebviewWindowBuilder};

#[cfg(target_os = "macos")]
mod macos_shot {
    use std::ffi::{c_char, c_void, CString};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicI32, Ordering};
    use std::time::Duration;
    use tauri::WebviewWindow;

    static DONE: AtomicI32 = AtomicI32::new(-1);

    extern "C" {
        fn vitra_macos_keep_drawing(webview_ptr: *mut c_void);
        fn vitra_macos_capture_webview(
            webview_ptr: *mut c_void,
            path_utf8: *const c_char,
            done_cb: extern "C" fn(i32),
        );
    }

    extern "C" fn on_done(ok: i32) {
        DONE.store(ok, Ordering::SeqCst);
    }

    pub fn keep_drawing(window: &WebviewWindow) {
        let _ = window.with_webview(|wv| unsafe { vitra_macos_keep_drawing(wv.inner()) });
    }

    pub async fn capture(window: &WebviewWindow, out_path: &str) -> bool {
        DONE.store(-1, Ordering::SeqCst);
        let abs_path = std::env::current_dir()
            .map(|d| d.join(out_path))
            .unwrap_or_else(|_| PathBuf::from(out_path));
        let Ok(c_path) = CString::new(abs_path.to_string_lossy().as_ref()) else {
            return false;
        };
        let res = window.with_webview(move |wv| unsafe {
            vitra_macos_capture_webview(wv.inner(), c_path.as_ptr(), on_done);
        });
        if res.is_err() {
            return false;
        }
        for _ in 0..100 {
            let v = DONE.load(Ordering::SeqCst);
            if v >= 0 {
                return v == 1;
            }
            tokio::time::sleep(Duration::from_millis(50)).await;
        }
        false
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
struct BootFlags {
    screenshot_mode: bool,
    demo: bool,
    embed_port: u16,
}

struct AppState {
    auth: Arc<AuthManager>,
    ytm: Arc<InnerTubeClient>,
    lyrics: Arc<LyricsService>,
    http: reqwest::Client,
    queue: tokio::sync::Mutex<queue::engine::Engine>,
    boot: BootFlags,
}

/// Frontend problems (blocked scripts, failed images, player errors) in the debug log.
#[tauri::command]
fn js_log(message: String) {
    if cfg!(debug_assertions) {
        eprintln!("[ui] {message}");
    }
}

#[tauri::command]
fn get_boot_flags(state: State<'_, AppState>) -> BootFlags {
    state.boot.clone()
}

#[tauri::command]
async fn auth_restore(state: State<'_, AppState>) -> VitraResult<AuthStatus> {
    state.auth.restore_session().await
}

#[tauri::command]
async fn auth_login(app: AppHandle, state: State<'_, AppState>) -> VitraResult<AuthStatus> {
    state.auth.start_webview_login(&app).await
}

#[tauri::command]
async fn auth_cancel(app: AppHandle, state: State<'_, AppState>) -> VitraResult<()> {
    state.auth.cancel_login(&app).await;
    Ok(())
}

#[tauri::command]
async fn auth_offline(state: State<'_, AppState>) -> VitraResult<AuthStatus> {
    Ok(state.auth.enter_offline().await)
}

#[tauri::command]
async fn auth_logout(app: AppHandle, state: State<'_, AppState>, dir: State<'_, desktop::DataDir>) -> VitraResult<AuthStatus> {
    desktop::forget_listener(&dir);
    state.ytm.clear_caches().await;
    state.auth.logout(&app).await
}

#[derive(Serialize)]
struct Cached {
    home: Option<HomeFeed>,
    library: Option<LibraryData>,
}

/// The last saved Home and Library, however old, for an instant first screen.
#[tauri::command]
async fn ytm_cached(state: State<'_, AppState>) -> VitraResult<Cached> {
    Ok(Cached {
        home: state.ytm.read_home_cache(u64::MAX).await,
        library: state.ytm.read_library_cache(u64::MAX).await,
    })
}

#[tauri::command]
async fn ytm_home(state: State<'_, AppState>, force: Option<bool>) -> VitraResult<HomeFeed> {
    state.ytm.home(&state.auth, force.unwrap_or(false)).await
}

#[tauri::command]
async fn ytm_library(state: State<'_, AppState>, force: Option<bool>) -> VitraResult<LibraryData> {
    state.ytm.library(&state.auth, force.unwrap_or(false)).await
}

/// The signed-in account's name, handle and photo, for the profile screen.
#[tauri::command]
async fn ytm_account(state: State<'_, AppState>) -> VitraResult<AccountInfo> {
    state.ytm.account(&state.auth).await
}

#[tauri::command]
async fn ytm_detail(state: State<'_, AppState>, browse_id: String) -> VitraResult<DetailPage> {
    state.ytm.browse_detail(&state.auth, &browse_id).await
}

#[tauri::command]
async fn ytm_search(
    state: State<'_, AppState>,
    query: String,
    filter: Option<String>,
) -> VitraResult<SearchResults> {
    state
        .ytm
        .search(&state.auth, &query, filter.as_deref().unwrap_or("all"))
        .await
}

#[tauri::command]
async fn ytm_suggestions(state: State<'_, AppState>, input: String) -> VitraResult<Vec<String>> {
    state.ytm.search_suggestions(&state.auth, &input).await
}

#[tauri::command]
async fn ytm_up_next(
    state: State<'_, AppState>,
    video_id: String,
    playlist_id: Option<String>,
) -> VitraResult<Vec<Song>> {
    state
        .ytm
        .up_next(&state.auth, &video_id, playlist_id.as_deref())
        .await
}

#[tauri::command]
async fn ytm_set_like(
    state: State<'_, AppState>,
    video_id: String,
    liked: bool,
) -> VitraResult<()> {
    state.ytm.set_like(&state.auth, &video_id, liked).await
}

/// The next autoplay songs. `before` is what has been played and queued, oldest first.
#[tauri::command]
async fn queue_fill(
    state: State<'_, AppState>,
    seed: String,
    current: String,
    before: Vec<Song>,
    count: usize,
) -> VitraResult<Vec<queue::Pick>> {
    use queue::Source;
    let session = state.auth.require_session().await?;
    loop {
        // The personal songs (and the playlist fetch behind them) are only
        // mixed in when a new radio starts; building them on every fill
        // wasted a request. The lock is not held while building, so the
        // need is checked again before filling.
        let needed = state.queue.lock().await.needs_personal(&seed);
        let mut personal = Vec::new();
        let mut followed = None;
        if needed {
            let mut followed_artists = std::collections::HashSet::new();
            if let Some(lib) = state.ytm.read_library_cache(u64::MAX).await {
                followed_artists = lib.artists.iter().map(|a| queue::artist_key(&a.name)).collect();
                // One of the listener's playlists, a different one as the hours pass.
                if !lib.playlists.is_empty() {
                    let pick = queue::engine::now_secs() as usize / 3600 % lib.playlists.len();
                    if let Ok(page) = state.ytm.browse_detail(&state.auth, &lib.playlists[pick].browse_id).await {
                        personal.push((Source::Playlist, page.tracks));
                    }
                }
                personal.push((Source::Liked, lib.liked));
            }
            followed = Some(followed_artists);
        }
        let mut engine = state.queue.lock().await;
        if !needed && engine.needs_personal(&seed) {
            // Another fill started a different radio while this one waited.
            continue;
        }
        return engine
            .fill(&state.ytm, Some(&session), &seed, &current, &before, personal, followed.as_ref(), count)
            .await;
    }
}

/// What the listener did with a song: "start", "finished", "like" or "skip".
#[tauri::command]
async fn queue_feedback(state: State<'_, AppState>, song: Song, event: String, position: f64) -> VitraResult<()> {
    let mut engine = state.queue.lock().await;
    match event.as_str() {
        "start" => engine.stats.started(&song, queue::engine::now_secs()),
        "finished" | "like" => engine.stats.enjoyed(&song),
        "skip" => engine.stats.skipped(&song, position),
        _ => {}
    }
    engine.save();
    Ok(())
}

/// The audio upload of a song that was picked as a video clip.
#[tauri::command]
async fn ytm_audio_version(state: State<'_, AppState>, song: Song) -> VitraResult<Option<Song>> {
    let session = state.auth.require_session().await?;
    let query = format!("{} {}", song.title, song.artist);
    let found = state.ytm.find_song(Some(&session), &query).await?;
    Ok(found.filter(|f| queue::song_key(f) == queue::song_key(&song)))
}

#[tauri::command]
async fn ytm_artist(state: State<'_, AppState>, browse_id: String) -> VitraResult<ArtistPage> {
    state.ytm.artist_page(&state.auth, &browse_id).await
}

#[tauri::command]
async fn ytm_search_page(state: State<'_, AppState>, query: String) -> VitraResult<SearchPage> {
    state.ytm.search_page(&state.auth, &query).await
}

#[tauri::command]
async fn ytm_explore(state: State<'_, AppState>) -> VitraResult<Explore> {
    state.ytm.explore(&state.auth).await
}

#[tauri::command]
async fn ytm_mood(state: State<'_, AppState>, browse_id: String, params: String) -> VitraResult<Vec<HomeSection>> {
    state.ytm.mood(&state.auth, &browse_id, &params).await
}

#[tauri::command]
async fn ytm_create_playlist(state: State<'_, AppState>, title: String, video_id: Option<String>) -> VitraResult<String> {
    state.ytm.create_playlist(&state.auth, &title, video_id.as_deref()).await
}

#[tauri::command]
async fn ytm_edit_playlist(state: State<'_, AppState>, id: String, edit: PlaylistEdit) -> VitraResult<()> {
    state.ytm.edit_playlist(&state.auth, &id, &edit).await
}

#[tauri::command]
async fn ytm_delete_playlist(state: State<'_, AppState>, id: String) -> VitraResult<()> {
    state.ytm.delete_playlist(&state.auth, &id).await
}

#[tauri::command]
async fn ytm_follow(state: State<'_, AppState>, channel_id: String, follow: bool) -> VitraResult<()> {
    state.ytm.follow(&state.auth, &channel_id, follow).await
}

#[tauri::command]
async fn ytm_save_list(state: State<'_, AppState>, id: String, save: bool) -> VitraResult<()> {
    state.ytm.save_list(&state.auth, &id, save).await
}

#[tauri::command]
async fn fetch_lyrics(
    state: State<'_, AppState>,
    video_id: String,
    title: String,
    artist: String,
    channel_title: String,
    album: String,
    duration_sec: u32,
) -> VitraResult<LyricsResult> {
    state
        .lyrics
        .get_lyrics(
            Some(&state.auth),
            Some(&state.ytm),
            &video_id,
            &title,
            &artist,
            &channel_title,
            &album,
            duration_sec,
        )
        .await
}

#[tauri::command]
async fn prefetch_lyrics(
    state: State<'_, AppState>,
    video_id: String,
    title: String,
    artist: String,
    channel_title: String,
    album: String,
    duration_sec: u32,
) -> VitraResult<()> {
    let _ = state
        .lyrics
        .get_lyrics(
            Some(&state.auth),
            Some(&state.ytm),
            &video_id,
            &title,
            &artist,
            &channel_title,
            &album,
            duration_sec,
        )
        .await?;
    Ok(())
}

#[tauri::command]
async fn save_manual_lyrics(state: State<'_, AppState>, video_id: String, lines: Vec<LyricLine>) -> VitraResult<()> {
    state.lyrics.save_manual(&video_id, &lines).await
}

#[tauri::command]
async fn publish_lyrics(
    state: State<'_, AppState>,
    title: String,
    artist: String,
    album: String,
    duration_sec: u32,
    lines: Vec<LyricLine>,
) -> VitraResult<()> {
    lyrics::publish_lrclib(&state.http, &title, &artist, &album, duration_sec, &lines).await
}

#[tauri::command]
async fn set_lyrics_offset(
    state: State<'_, AppState>,
    video_id: String,
    offset_ms: i64,
) -> VitraResult<i64> {
    state.lyrics.set_offset(&video_id, offset_ms).await
}

fn app_data_dir() -> PathBuf {
    let base = std::env::var_os("HOME")
        .map(|h| PathBuf::from(h).join("Library/Application Support"))
        .or_else(|| std::env::var_os("APPDATA").map(PathBuf::from))
        .unwrap_or_else(std::env::temp_dir);
    base.join("Vitra")
}

fn start_embed_server() -> u16 {
    let Ok(listener) = std::net::TcpListener::bind("127.0.0.1:0") else {
        return 0;
    };
    let port = listener.local_addr().map(|a| a.port()).unwrap_or(0);
    std::thread::spawn(move || {
        use std::io::{Read, Write};
        for mut stream in listener.incoming().flatten() {
            // One thread each: an idle preconnect must not block the player page.
            std::thread::spawn(move || {
            let _ = stream.set_read_timeout(Some(std::time::Duration::from_secs(5)));
            let mut buf = [0u8; 2048];
            let Ok(n) = stream.read(&mut buf) else { return };
            let req = String::from_utf8_lossy(&buf[..n]);
            let path = req
                .lines()
                .next()
                .and_then(|l| l.split_whitespace().nth(1))
                .unwrap_or("/");
            let vid = url::Url::parse(&format!("http://127.0.0.1{path}"))
                .ok()
                .and_then(|u| {
                    u.query_pairs()
                        .find(|(k, _)| k == "v")
                        .map(|(_, v)| v.into_owned())
                })
                .unwrap_or_else(|| "dQw4w9WgXcQ".to_string());
            let safe_vid: String = vid
                .chars()
                .filter(|c| c.is_ascii_alphanumeric() || *c == '-' || *c == '_')
                .take(24)
                .collect();
            let token: u64 = url::Url::parse(&format!("http://127.0.0.1{path}"))
                .ok()
                .and_then(|u| u.query_pairs().find(|(k, _)| k == "t").and_then(|(_, v)| v.parse().ok()))
                .unwrap_or(0);
            let html = format!(
                "<!doctype html><html><head><meta charset=\"utf-8\">\
                <meta name=\"referrer\" content=\"strict-origin-when-cross-origin\">\
                <style>html,body,#p{{margin:0;width:100%;height:100%;background:#070910;overflow:hidden;}}</style></head>\
                <body><div id=\"p\"></div><script src=\"https://www.youtube.com/iframe_api\"></script>\
                <script>\
                var pl=null,token={token};\
                function tell(type,extra){{\
                  var d=pl&&pl.getVideoData?pl.getVideoData():null;\
                  window.parent.postMessage(Object.assign({{type:type,token:token,vid:d?d.video_id:'',\
                    timeSec:pl&&pl.getCurrentTime?pl.getCurrentTime()||0:0,\
                    durationSec:pl&&pl.getDuration?pl.getDuration()||0:0}},extra),'*');\
                }}\
                function onYouTubeIframeAPIReady(){{\
                  pl=new YT.Player('p',{{width:'100%',height:'100%',videoId:'{safe_vid}',playerVars:{{autoplay:0,controls:1,modestbranding:1,rel:0}},events:{{\
                    onReady:function(){{tell('yt-ready',{{vid:'{safe_vid}'}});}},\
                    onError:function(e){{tell('yt-error',{{data:e.data}});}},\
                    onStateChange:function(e){{tell('yt-state',{{data:e.data}});}}}}}});\
                  setInterval(function(){{\
                    if(!pl||typeof pl.getPlayerState!=='function')return;\
                    tell('yt-time',{{state:pl.getPlayerState()}});\
                  }},200);\
                }}\
                window.addEventListener('message',function(ev){{\
                  if(!pl||!ev.data)return;\
                  if(ev.data.token!==undefined)token=ev.data.token;\
                  if(ev.data.cmd==='play')pl.playVideo();\
                  if(ev.data.cmd==='pause')pl.pauseVideo();\
                  if(ev.data.cmd==='seek')pl.seekTo(ev.data.sec,true);\
                  if(ev.data.cmd==='vol')pl.setVolume(ev.data.val);\
                  if(ev.data.cmd==='rate')pl.setPlaybackRate(ev.data.val);\
                  if(ev.data.cmd==='cue')pl.cueVideoById(ev.data.vid,ev.data.start||0);\
                  if(ev.data.cmd==='load')pl.loadVideoById(ev.data.vid,ev.data.start||0);\
                }});\
                </script></body></html>"
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                html.len(),
                html
            );
            let _ = stream.write_all(resp.as_bytes());
            });
        }
    });
    port
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let screenshot_path = args
        .windows(2)
        .find(|w| w[0] == "--screenshot")
        .map(|w| w[1].clone());
    let demo = args.iter().any(|a| a == "--demo");
    let screenshot_mode = screenshot_path.is_some();
    #[cfg(all(target_os = "macos", debug_assertions))]
    if !screenshot_mode && !demo {
        signing::sign_and_restart_if_needed();
    }
    let embed_port = if screenshot_mode { 0 } else { start_embed_server() };

    let data_dir = app_data_dir();
    // One client for everything, so connections are reused.
    let http = reqwest::Client::builder()
        .user_agent(auth::SAFARI_USER_AGENT)
        .timeout(std::time::Duration::from_secs(20))
        .build()
        .unwrap_or_default();
    let img_cache = Arc::new(ImageCache::new(data_dir.clone(), http.clone()));
    let img_cache_proto = img_cache.clone();

    let social_http = http.clone();
    let state = AppState {
        auth: Arc::new(AuthManager::new()),
        ytm: Arc::new(InnerTubeClient::new(data_dir.clone(), http.clone())),
        queue: tokio::sync::Mutex::new(queue::engine::Engine::load(data_dir.clone())),
        http: http.clone(),
        lyrics: Arc::new(LyricsService::new(data_dir, http)),
        boot: BootFlags {
            screenshot_mode,
            demo,
            embed_port,
        },
    };

    let builder = tauri::Builder::default()
        .manage(state)
        .manage(desktop::DataDir(app_data_dir()))
        .manage(social::Social::new(social_http))
        .register_asynchronous_uri_scheme_protocol("vitra-img", move |_ctx, request, responder| {
            let cache = img_cache_proto.clone();
            let uri_str = request.uri().to_string();
            tauri::async_runtime::spawn(async move {
                let (status, mime, bytes) = cache.respond(&uri_str).await;
                // Only a real image may be cached by the WebView; a 404 must be
                // retried next time, not remembered for a day.
                let cache_control = if status == 200 { "public, max-age=86400" } else { "no-store" };
                let resp = tauri::http::Response::builder()
                    .status(status)
                    .header("Content-Type", mime)
                    .header("Cache-Control", cache_control)
                    .body(bytes)
                    .unwrap_or_default();
                responder.respond(resp);
            });
        })
        .invoke_handler(tauri::generate_handler![
            js_log,
            get_boot_flags,
            auth_restore,
            auth_login,
            auth_cancel,
            auth_offline,
            auth_logout,
            ytm_cached,
            ytm_home,
            ytm_library,
            ytm_account,
            ytm_detail,
            ytm_search,
            ytm_suggestions,
            ytm_up_next,
            ytm_set_like,
            ytm_artist,
            ytm_search_page,
            ytm_explore,
            ytm_mood,
            ytm_create_playlist,
            ytm_edit_playlist,
            ytm_delete_playlist,
            ytm_follow,
            ytm_save_list,
            desktop::kv_get,
            desktop::kv_set,
            desktop::clear_cache,
            desktop::now_playing,
            desktop::toggle_mini,
            social::lastfm,
            social::discord_status,
            queue_fill,
            queue_feedback,
            ytm_audio_version,
            fetch_lyrics,
            prefetch_lyrics,
            set_lyrics_offset,
            save_manual_lyrics,
            publish_lyrics,
        ])
        .setup(move |app| {
            #[cfg(target_os = "macos")]
            if screenshot_mode {
                app.set_activation_policy(tauri::ActivationPolicy::Accessory);
            }

            let mut win_builder =
                WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
                    .title("Vitra")
                    .inner_size(1280.0, 800.0)
                    .min_inner_size(1000.0, 640.0)
                    .decorations(true)
                    .resizable(true)
                    .minimizable(true)
                    .maximizable(true)
                    .closable(true)
                    .transparent(true)
                    .focused(!screenshot_mode)
                    // Drag to reorder needs the page to receive drag events itself.
                    .disable_drag_drop_handler();

            #[cfg(target_os = "macos")]
            {
                win_builder = win_builder
                    .title_bar_style(tauri::TitleBarStyle::Overlay)
                    .traffic_light_position(tauri::LogicalPosition::new(18.0, 30.0))
                    .hidden_title(true);
            }

            let window = win_builder.build()?;
            // Hidden or covered, the player still has to notice that a song ended.
            #[cfg(target_os = "macos")]
            macos_shot::keep_drawing(&window);
            if !screenshot_mode {
                if let Err(err) = desktop::install(app.handle()) {
                    eprintln!("Menu tray gagal dibuat: {err}");
                }
            }

            #[cfg(target_os = "macos")]
            {
                use window_vibrancy::{apply_vibrancy, NSVisualEffectMaterial};
                let _ = apply_vibrancy(
                    &window,
                    NSVisualEffectMaterial::HudWindow,
                    None,
                    None, // the window itself rounds its corners, also after resize
                );
            }

            #[cfg(target_os = "windows")]
            {
                use window_vibrancy::apply_mica;
                let _ = apply_mica(&window, Some(true));
            }

            if let Some(shot_dest) = screenshot_path.clone() {
                let app_handle = app.handle().clone();
                let win_clone = window.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(std::time::Duration::from_millis(2100)).await;
                    #[cfg(target_os = "macos")]
                    {
                        let mut saved = false;
                        for _ in 0..3 {
                            saved = macos_shot::capture(&win_clone, &shot_dest).await;
                            if saved {
                                break;
                            }
                            tokio::time::sleep(std::time::Duration::from_millis(700)).await;
                        }
                        if !saved {
                            eprintln!("Screenshot gagal: macOS tidak menggambar jendela.");
                        }
                    }
                    let _ = &win_clone;
                    let _ = &shot_dest;
                    app_handle.exit(0);
                });
            }

            Ok(())
        });

    let builder = if screenshot_mode {
        builder
    } else {
        use tauri_plugin_window_state::StateFlags;
        let flags = StateFlags::SIZE | StateFlags::POSITION | StateFlags::MAXIMIZED | StateFlags::FULLSCREEN;
        builder.plugin(tauri_plugin_window_state::Builder::default().with_state_flags(flags).build())
    };
    let app = builder
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event {
                if window.label() == "main" {
                    api.prevent_close();
                    let _ = window.hide();
                }
            }
        })
        .build(tauri::generate_context!());
    match app {
        Ok(app) => app.run(|handle, event| {
            #[cfg(target_os = "macos")]
            if let tauri::RunEvent::Reopen { .. } = event {
                desktop::show_main(handle);
            }
            #[cfg(not(target_os = "macos"))]
            let _ = (handle, event);
        }),
        Err(err) => eprintln!("Gagal menjalankan Vitra: {err}"),
    }
}
