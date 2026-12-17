# Contributing to Vitra

Thanks for your interest in Vitra! Bug reports, feature ideas, and pull
requests are all welcome.

## Building on macOS

Vitra is currently macOS-only (Apple Silicon and Intel). Prerequisites:

- Xcode Command Line Tools (`xcode-select --install`)
- Stable [Rust](https://rustup.rs/)
- [Tauri CLI v2](https://tauri.app/start/prerequisites/)
  (`cargo install tauri-cli --version "^2"`)

The frontend in `ui/` is static HTML/CSS/JS, so Node.js is not needed for a
regular build.

```bash
git clone https://github.com/satpou/vitra.git
cd vitra
cargo run              # run in development
cargo run -- --demo   # sample data, no sign-in needed
cargo tauri build      # installers land in target/release/bundle/
```

Before opening a pull request, please run:

```bash
cargo check
cargo clippy
cargo test
for f in ui/*.js; do node --check "$f"; done
```

## Project layout

- `src/` — Rust backend (Tauri v2): authentication and session handling,
  the YouTube Music client (`src/innertube/`), playback queue
  (`src/queue/`), lyrics, and desktop integration.
- `ui/` — static frontend: `index.html` shell, `app.js` core state and
  routing, `pages.js` page rendering, `features.js` / `features.css`
  extras (including the profile page), `fullscreen.js`, `mini.js`, and
  `demo.js` sample data for `--demo` mode.
- `docs/` — architecture notes and assets.
- `tests/` — test fixtures.

The app UI text is Indonesian; English strings live in `ui/boot.js`. If you
add or change UI text, please update both.

## Reporting bugs

Please use the [bug report template](https://github.com/satpou/vitra/issues/new?template=bug_report.md)
and include your macOS version, Mac model (Apple Silicon or Intel), Vitra
version, and steps to reproduce. Screenshots help a lot. Never include
session cookies or account credentials in an issue.

## Feature requests

Use the [feature request template](https://github.com/satpou/vitra/issues/new?template=feature_request.md)
and describe the problem you want solved, not just the solution you have in
mind.

## Pull requests

- Keep changes focused: one fix or feature per PR.
- Match the existing code style; run the checks above before submitting.
- Describe what changed and how you tested it. UI changes should include a
  screenshot or short recording.
- By contributing, you agree that your contribution is licensed under the
  [MIT License](LICENSE).
