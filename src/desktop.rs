//! Desktop integration: saved state on disk, macOS Now Playing, tray, mini player.

use crate::error::{VitraError, VitraResult};
use serde::Deserialize;
use std::path::PathBuf;
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder};

/// The files the front end may keep; nothing else can be read or written.
const STORES: [&str; 5] = ["session", "settings", "search_history", "local_history", "profile"];

pub struct DataDir(pub PathBuf);

impl DataDir {
    fn store(&self, name: &str) -> VitraResult<PathBuf> {
        STORES
            .contains(&name)
            .then(|| self.0.join(format!("{name}.json")))
            .ok_or_else(|| VitraError::InnerTube("Nama simpanan tidak dikenal".into()))
    }
}

#[tauri::command]
pub fn kv_get(dir: State<'_, DataDir>, name: String) -> VitraResult<Option<String>> {
    Ok(std::fs::read_to_string(dir.store(&name)?).ok())
}

/// Written to a second file first, so a crash never leaves half a file.
#[tauri::command]
pub fn kv_set(dir: State<'_, DataDir>, name: String, value: String) -> VitraResult<()> {
    let path = dir.store(&name)?;
    let part = path.with_extension("part");
    std::fs::create_dir_all(&dir.0)?;
    std::fs::write(&part, value)?;
    std::fs::rename(part, path)?;
    Ok(())
}

/// Downloads and copies from YouTube Music. Hand-timed lyrics and settings stay.
#[tauri::command]
pub fn clear_cache(dir: State<'_, DataDir>) -> VitraResult<()> {
    let _ = std::fs::remove_dir_all(dir.0.join("img_cache"));
    std::fs::create_dir_all(dir.0.join("img_cache"))?;
    for file in ["home_cache.json", "library_cache.json", "lyrics_cache.json", "client_version.json"] {
        let _ = std::fs::remove_file(dir.0.join(file));
    }
    Ok(())
}

/// On logout: what the listener played and searched goes too.
pub fn forget_listener(dir: &DataDir) {
    for name in ["session", "search_history", "local_history"] {
        if let Ok(path) = dir.store(name) {
            let _ = std::fs::remove_file(path);
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct NowPlaying {
    title: String,
    artist: String,
    album: String,
    cover: String,
    duration: f64,
    position: f64,
    playing: bool,
}

pub fn send_media(app: &AppHandle, action: &str) {
    let _ = app.emit("media", action);
}

#[cfg(target_os = "macos")]
mod media {
    use super::{send_media, NowPlaying};
    use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig};
    use std::cell::RefCell;
    use std::time::Duration;
    use tauri::AppHandle;

    thread_local! {
        // macOS wants these used from the main thread only.
        static CONTROLS: RefCell<Option<MediaControls>> = const { RefCell::new(None) };
    }

    pub fn start(app: &AppHandle) {
        let config = PlatformConfig { dbus_name: "vitra", display_name: "Vitra", hwnd: None };
        let Ok(mut controls) = MediaControls::new(config) else { return };
        let handle = app.clone();
        let attached = controls.attach(move |event| {
            let action = match event {
                MediaControlEvent::Play => "play",
                MediaControlEvent::Pause => "pause",
                MediaControlEvent::Toggle => "toggle",
                MediaControlEvent::Next => "next",
                MediaControlEvent::Previous => "prev",
                _ => return,
            };
            send_media(&handle, action);
        });
        if attached.is_ok() {
            CONTROLS.with(|c| *c.borrow_mut() = Some(controls));
        }
    }

    pub fn update(now: &NowPlaying) {
        CONTROLS.with(|c| {
            let mut slot = c.borrow_mut();
            let Some(controls) = slot.as_mut() else { return };
            let _ = controls.set_metadata(MediaMetadata {
                title: Some(&now.title),
                artist: Some(&now.artist),
                album: Some(&now.album),
                cover_url: Some(now.cover.as_str()).filter(|u| u.starts_with("https://")),
                duration: Duration::try_from_secs_f64(now.duration).ok().filter(|d| !d.is_zero()),
            });
            let progress = Duration::try_from_secs_f64(now.position).ok().map(MediaPosition);
            let _ = controls.set_playback(if now.playing {
                MediaPlayback::Playing { progress }
            } else {
                MediaPlayback::Paused { progress }
            });
        });
    }
}

#[tauri::command]
pub fn now_playing(app: AppHandle, now: NowPlaying) {
    #[cfg(target_os = "macos")]
    let _ = app.run_on_main_thread(move || media::update(&now));
    #[cfg(not(target_os = "macos"))]
    let _ = (app, now.title, now.artist, now.album, now.cover, now.duration, now.position, now.playing);
}

/// Tray menu and media keys. Not used while taking a screenshot.
pub fn install(app: &AppHandle) -> tauri::Result<()> {
    use tauri::menu::{Menu, MenuItem};
    use tauri::tray::TrayIconBuilder;

    #[cfg(target_os = "macos")]
    media::start(app);

    let item = |id: &str, label: &str| MenuItem::with_id(app, id, label, true, None::<&str>);
    let menu = Menu::with_items(
        app,
        &[
            &item("toggle", "Putar / Jeda")?,
            &item("next", "Berikutnya")?,
            &item("prev", "Sebelumnya")?,
            &item("show", "Tampilkan Vitra")?,
            &item("quit", "Keluar")?,
        ],
    )?;
    let mut tray = TrayIconBuilder::new().menu(&menu).tooltip("Vitra").on_menu_event(|app, event| {
        match event.id().as_ref() {
            "show" => show_main(app),
            "quit" => app.exit(0),
            action => send_media(app, action),
        }
    });
    // Black on transparent: macOS colours it for the light or dark menu bar.
    tray = tray
        .icon_templated(tauri::image::Image::from_bytes(include_bytes!("../icons/tray.png"))?);
    tray.build(app)?;
    Ok(())
}

pub fn show_main(app: &AppHandle) {
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// A small window that stays on top; pressing again closes it.
#[tauri::command]
pub async fn toggle_mini(app: AppHandle) -> VitraResult<()> {
    if let Some(mini) = app.get_webview_window("mini") {
        let _ = mini.close();
        return Ok(());
    }
    WebviewWindowBuilder::new(&app, "mini", WebviewUrl::App("mini.html".into()))
        .title("Vitra Mini")
        .inner_size(340.0, 132.0)
        .resizable(false)
        .always_on_top(true)
        .build()
        .map_err(|e| VitraError::InnerTube(format!("Mini player gagal dibuka: {e}")))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_profile_store() {
        let dir = DataDir(PathBuf::from("/tmp/vitra-test"));
        assert!(dir.store("profile").is_ok());
    }

    #[test]
    fn rejects_unknown_store_names() {
        let dir = DataDir(PathBuf::from("/tmp/vitra-test"));
        assert!(dir.store("../profile").is_err());
        assert!(dir.store("unknown").is_err());
    }
}
