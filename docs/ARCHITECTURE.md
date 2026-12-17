# Vitra Architecture

- **Shell:** Rust + Tauri v2 (`Cargo.toml`, `tauri.conf.json` at the repo
  root), static frontend in `ui/` (HTML/CSS/JS with no build step),
  `window-vibrancy` for the native macOS glass effect.
- **Sign-in:** the Google sign-in button opens a separate WebView
  window to `accounts.google.com`, then `music.youtube.com`. Cookies for
  the `.youtube.com` domain are taken from Vitra's own WebView, stored in
  the operating system keychain via the `keyring` crate, and never sent to
  JavaScript. Logout deletes the keychain entry and clears WebView data.
- **InnerTube client** (`src/innertube/`): POSTs to
  `music.youtube.com/youtubei/v1/{endpoint}` with a `WEB_REMIX` context and
  `SAPISIDHASH` authorization. Supports home feed, collection, search,
  queue/radio, like/dislike, and account info for the profile page. Disk
  cache: home feed 30 minutes, collection 6 hours.
- **Playback:** the official YouTube IFrame Player API through a local
  bridge, with videoIds from InnerTube. No audio file downloads and no
  signature decryption.
- **Lyrics** (`src/lyrics.rs`): timestamped YouTube Music lyrics when
  available, otherwise [LRCLIB](https://lrclib.net/) with duration
  tolerance, position sync, click-to-seek, and a disk cache.
- **Autoplay** (`src/queue/`): related-track radio mixed with the user's
  collection, with artist-spacing rules and cooldowns; local statistics
  only.
- **Profile and logout:** profile page in `ui/pages.js`, account state and
  the confirmation-first logout flow in `ui/app.js`, local profile editing
  in `ui/features.js`, account info parser in
  `src/innertube/parser.rs`.
