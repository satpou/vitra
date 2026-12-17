# Vitra

[![Latest release](https://img.shields.io/github/v/release/satpou/vitra?style=flat-square&color=4C8BF5)](https://github.com/satpou/vitra/releases/latest)
[![Downloads](https://img.shields.io/github/downloads/satpou/vitra/total?style=flat-square&color=4C8BF5)](https://github.com/satpou/vitra/releases)
[![License: MIT](https://img.shields.io/badge/license-MIT-4C8BF5?style=flat-square)](LICENSE)
[![Platform: macOS](https://img.shields.io/badge/platform-macOS-4C8BF5?style=flat-square)](#download)

Vitra is a desktop music player based on YouTube Music, built with
[Rust](https://www.rust-lang.org/) and [Tauri v2](https://tauri.app/).
**Vitra is currently macOS-only** (Apple Silicon and Intel); there are no
Windows or Linux builds yet. It has a dark glass (glassmorphism) interface
with blue accents, an Indonesian-language UI, and a simple focus: listen to
your YouTube Music collection from a lightweight desktop app. Highlights
include a full profile page, synced lyrics, autoplay radio, and a
confirmation-first logout. See the notes below before use.

![Music player mockup: lyrics screen, now playing, and artist page](docs/assets/mockup.png)

## Features

- Sign in with your Google/YouTube Music account, or continue without
  signing in (offline mode).
- Home, Explore (new releases, charts, moods & genres), search, and your
  collection: liked songs, playlists, followed artists, and history.
- A full profile page: photo, name, handle, collection
  stats, top artists and tracks, public playlists, recently played, and
  local profile editing (display name and bio).
- Log out with a confirmation dialog, from the avatar menu, the profile
  page, or Settings. Logging out removes the session from the system
  keychain and clears WebView data.
- Playback through the official YouTube IFrame Player, queue, autoplay
  radio, mini player, and a full-screen Now Playing view.
- Synced lyrics (YouTube Music and [LRCLIB](https://lrclib.net/)); click a
  line to jump to that position.
- Sleep timer, keyboard shortcuts, tray icon, media keys, and macOS Now
  Playing integration.
- Optional and off by default: [Last.fm](https://www.last.fm/) scrobbling
  and Discord "listening to" status, using your own API keys.

## Download and install

Download the latest installer from this repo's **Releases** page:

| System | File |
| --- | --- |
| macOS (Apple Silicon) | `Vitra_*_aarch64.dmg` |
| macOS (Intel) | `Vitra_*_x64.dmg` |

Note for unsigned builds:

- **macOS:** Gatekeeper may refuse an app that has not been notarized by
  Apple. If you see a warning, open **System Settings → Privacy &
  Security**, then choose **Open Anyway** for Vitra. Only do this for files
  you downloaded from this repo's Releases page.

## Build from source

Prerequisites on a Mac: Xcode Command Line Tools
(`xcode-select --install`), stable [Rust](https://rustup.rs/), and
[Tauri CLI v2](https://tauri.app/start/prerequisites/)
(`cargo install tauri-cli --version "^2"`). The frontend in `ui/` is
static, so Node.js is not needed for a regular build.

Then:

```bash
git clone <this-repo-url>
cd vitra
cargo tauri build   # installers land in target/release/bundle/
# or for development:
cargo run
cargo run -- --demo   # sample data, no sign-in
```

## Privacy

Vitra has no server and sends no telemetry. Login session cookies are
stored in the operating system keychain, and settings and profile edits are
stored locally on your computer. See [PRIVACY.md](PRIVACY.md) for details.

## Notes

Sign-in works by opening the Google sign-in page in the app's WebView and
using the YouTube Music session cookies stored in the macOS keychain. If
Google changes its service, sign-in may need adjusting from time to time.
Use your own account and collection, and follow the Google/YouTube terms of
service that apply to you.

## License

[MIT](LICENSE). Interface icons from [Lucide](https://lucide.dev/)
(ISC license, see `vendor/lucide/LICENSE`).
