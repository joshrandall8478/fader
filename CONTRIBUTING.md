# Contributing to Fader

Thanks for helping! Fader aims to stay small, fast and easy to read. Here's how to get going.

## Setup

- Rust 1.96 or newer (`rustup update stable`)
- Linux: ALSA headers (`alsa-lib` / `libasound2-dev` / `alsa-lib-devel`) and `pkg-config`
- macOS: Xcode command-line tools

```bash
cargo run -- -v
```

Dependencies are built with optimisations even in debug builds (see `Cargo.toml`), so decoding
and the FFT run at full speed while your own code stays quick to compile.

### A throwaway profile

Point Fader at scratch directories so experiments don't touch your real library or settings:

```bash
FADER_CONFIG_DIR=/tmp/fader-dev FADER_CACHE_DIR=/tmp/fader-dev/cache cargo run -- ~/Music/SomeAlbum
```

### Debugging aids

- <kbd>F12</kbd> opens the developer panel: frame timing, audio stream and device info,
  analyzer state, queue and cover cache counters, a widget-on-hover inspector and egui's
  memory and style inspection.
- `RUST_LOG=fader=debug` (or `-vv`) logs scanning, audio and theme events.
- `fader --print-paths` shows exactly which files are in play.

## Before you open a pull request

```bash
cargo fmt --all
cargo clippy --all-targets -- -D warnings
cargo test
```

CI runs the same commands on Linux and macOS (Apple Silicon), with and without default
features.

## Where things go

[docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) has the full map. In short:

- **A new user action:** add a `Command` variant in `src/app.rs`, handle it in
  `FaderApp::dispatch`, and push it from the UI. If it deserves a key, add it to
  `handle_keys` and to the `SHORTCUTS` table (the in-app shortcuts window reads it), and
  update the table in the README.
- **A new visualizer:** follow the three steps at the top of `src/visualizer/mod.rs`.
- **A new built-in theme:** add it to `src/theme/builtin.rs`. Tests check that names are
  unique and that the default light and dark themes exist.
- **A new config option:** add a field with a default to `Config` in `src/config.rs`.
  `#[serde(default)]` keeps older config files loading, and `sanitize()` should clamp
  anything numeric.

## Style

- UI code reads state and pushes commands; it doesn't mutate the app directly.
- No blocking work on the UI thread. Use a thread plus a channel, as `library/scan.rs` and
  `covers.rs` do.
- No panics on bad input: unreadable files, broken themes and missing devices become
  toasts or log lines.
- Prefer theme colours (`theme.colors.*`) over hard-coded ones, so every theme works.
- Keep comments for the *why*.

## Icons and packaging

- The app icon is `assets/icons/fader.svg`, plus `fader-small.svg` for 16–32 px and
  `fader-macos.svg` for the macOS grid. After editing, run `scripts/render-icons.sh`,
  which needs `resvg` or `rsvg-convert`.
- Linux desktop entry: `packaging/linux/fader.desktop`.
- Arch: `packaging/arch/{fader,fader-git}/PKGBUILD`.
- macOS: `scripts/bundle-macos.sh` builds `Fader.app` (and optionally a `.dmg`).

## License

By contributing you agree that your contributions are licensed under the GPL-3.0-or-later,
like the rest of Fader.
