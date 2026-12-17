# Vitra Privacy

Vitra runs entirely on your computer. It has no server of its own and sends
no telemetry or analytics of any kind.

## Data stored locally

- **Login session cookies** for YouTube Music, stored in the macOS
  Keychain via the `keyring` crate. These cookies are never sent to the
  interface JavaScript, and they are deleted when you log out, together
  with the login WebView data.
- **Settings and profile edits** (display name, bio, accent color,
  language, and similar) in the app data folder on your computer.
- **Local cache**: home feed, collection, lyrics, cover art, and
  queue/play statistics on your computer, so the app opens quickly again.
- **Your optional API keys** (Last.fm, Discord Application ID) if you enter
  them yourself in Settings. These features are off by default.

## Third-party services the app contacts

- **Google / YouTube Music** (`accounts.google.com`, `music.youtube.com`,
  `www.youtube.com`): sign-in, collection, search, and playback through
  the YouTube IFrame Player.
- **LRCLIB** (`lrclib.net`): lyrics lookup by title, artist, and duration
  of the currently playing song.
- **Last.fm** (`ws.audioscrobbler.com`): only if you enable scrobbling
  with your own API key.
- **Discord** (local IPC on your computer): only if you enable Discord
  status with your own Application ID.

No data is sent to the Vitra developer. Deleting the app together with its
data folder, after logging out, removes all of the above data from your
computer.
