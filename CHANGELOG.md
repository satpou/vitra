# Changelog

All notable changes to Vitra are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/).

## [Unreleased]

## [0.2.0] - 2026-12-17

First public release prepared for GitHub.

### Added

- A full Spotify-style profile page: photo, name, handle, collection
  stats, top artists and tracks, public playlists, recently played.
- Local profile editing (display name and bio), stored on the computer and
  kept across logout/login.
- Logout with a confirmation dialog from the avatar menu, the profile
  page, and Settings; removes the session from the keychain and clears
  WebView data.
- Real account name, handle, and photo in the avatar menu and on the
  profile page.
- GitHub Actions workflows for macOS builds and releases (Apple Silicon
  and Intel). Vitra is currently macOS-only.

### Already present before

- Google/YouTube Music sign-in and offline mode.
- Home, Explore, search, collection, artist/album/playlist pages.
- YouTube IFrame Player playback, queue, autoplay radio, mini player,
  full-screen Now Playing.
- Synced lyrics from YouTube Music and LRCLIB.
- Sleep timer, keyboard shortcuts, tray icon, macOS media keys.
- Optional Last.fm scrobbling and Discord status (off by default).
