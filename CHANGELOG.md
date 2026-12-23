# Changelog

All notable changes to Vitra are recorded here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions
follow [Semantic Versioning](https://semver.org/).

## [0.3.0] - 2026-12-23

### Added

- Playback speed control (0.5x-2x) in the player bar, remembered
  between sessions.
- A-B loop: mark a start and end point to repeat a section of a song.
- Keyboard shortcuts help (press `?`), plus new shortcuts: `M` mute,
  `S` shuffle, `R` repeat.
- Remaining-time badge on the sleep timer button.
- Clear-all for search history.

### Changed

- Settings dropdowns now use a custom glass menu that matches the
  app's interface, with full keyboard navigation, instead of the
  native macOS select control.

### Fixed

- Local profile edits (display name and bio) now actually persist
  across restarts, and the app only reports success when saving worked.
- Logout now fully removes search and listening history and the old
  session from disk, so nothing carries over to the next account.
- Slow search, detail, and sync results no longer overwrite newer
  ones or appear after logout.
- An expired session is now recognized as needing sign-in again
  instead of a generic error.
- Library and home caches no longer get poisoned by empty or partial
  responses; the last good copy is served while offline.
- Seeking no longer fights the position slider while dragging.
- Demo tracks no longer load the real player, and actions on an empty
  queue no longer act on a placeholder.

### Performance

- Lighter per-tick rendering, fewer redundant network calls when
  refilling the radio queue, and a more efficient image cache.

## [0.2.0] - 2026-12-17

First public release prepared for GitHub.

### Added

- A full profile page: photo, name, handle, collection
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
