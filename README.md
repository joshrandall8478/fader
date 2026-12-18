<p align="center">
  <img src="assets/icons/png/fader-128.png" width="96" alt="Fader icon">
</p>

<h1 align="center">Fader</h1>

<p align="center">
  A clean, themeable local music player for Linux and macOS, written in Rust,<br>
  with optional real-time audio visualizers.
</p>

<p align="center">
  <img src="docs/screenshots/albums-dark.png" width="820" alt="Fader's album view in the Rust Dark theme">
</p>

## Features

- **Your files, nothing else.** Point Fader at one or more folders. It reads tags and cover
  art from MP3, FLAC, Ogg Vorbis, WAV, AIFF, M4A/AAC/ALAC and MKA, and caches the library so
  later starts are instant. Rescans only re-read files whose size or modification time
  changed.
- **Songs, Albums, Artists and Queue views**, with instant multi-word search, sortable
  columns, shuffle, repeat (all / one), gapless decoding and drag-and-drop of files or folders.
- **Optional visualizers:** spectrum bars, mirrored bars, an oscilloscope, a radial spectrum,
  stereo level meters, a continuous spectrum ribbon, a waveform halo and LED columns.
  Show them in the side panel or full-size, or turn them off completely. When
  nothing is playing they stop costing CPU.
- **Rust-coloured by default**, with light and dark modes that can follow your OS.
  Choose a preset or custom accent in **Settings → Appearance** to use across all themes and visualizers.
  Select **Theme default** to restore each theme’s original accent and visualizer gradient.
- **Themes are plain TOML.** Eight built-in themes, a live theme editor in Settings, and
  hot-reload: edit a file in `themes/` and the window updates as you save.
  [Writing themes →](docs/THEMES.md)
- **Media keys and OS integration:** MPRIS on Linux (playerctl, GNOME/KDE media widgets) and
  Now Playing / media keys on macOS.
- **Built for developers:** a developer panel (<kbd>F12</kbd>) with frame timings, audio
  stream and device info, analyzer state and egui's inspector. Also a small, documented
  codebase ([architecture tour](docs/ARCHITECTURE.md)), a CLI for scripting, and
  everything keyboard driven.

<p align="center">
  <img src="docs/screenshots/visualizer.png" width="400" alt="Full-size spectrum visualizer">
  <img src="docs/screenshots/songs-light.png" width="400" alt="The song list in the Rust Light theme">
</p>

## Install

### Arch Linux

Two PKGBUILDs live in [`packaging/arch`](packaging/arch):

- `fader` builds a tagged release.
- `fader-git` builds the latest commit.

```bash
git clone https://github.com/joshrandall8478/fader.git
cd fader/packaging/arch/fader-git
makepkg -si
```

### macOS (Apple Silicon or Intel)

Fader needs macOS 11 or later and a Rust toolchain from [rustup](https://rustup.rs).

```bash
git clone https://github.com/joshrandall8478/fader.git && cd fader
scripts/bundle-macos.sh          # builds target/bundle/Fader.app
cp -R target/bundle/Fader.app /Applications/
```

Pass `--universal` for an arm64 + x86_64 binary and `--dmg` for a disk image. The bundle is
ad-hoc signed, which is fine for the machine that built it.

### From source (any Linux)

You need Rust 1.96 or newer and the ALSA development headers: `alsa-lib` on Arch,
`libasound2-dev` on Debian/Ubuntu, `alsa-lib-devel` on Fedora.

```bash
cargo install --locked --path .
```

To get a launcher entry and icon, copy `packaging/linux/fader.desktop` into
`~/.local/share/applications/` and `assets/icons/fader.svg` into
`~/.local/share/icons/hicolor/scalable/apps/`.

Fader works on both Wayland and X11. At runtime it loads `libxkbcommon`, `libEGL`/`libGL`
and, on X11, `libxkbcommon-x11`, `libX11`, `libXcursor`, `libXi` and `libXrandr`. Native
folder pickers go through `xdg-desktop-portal`. If no portal is available, you can type a path
in Settings → Library.

## Using it

Add a folder with the **+** in the sidebar or <kbd>Ctrl/Cmd</kbd>+<kbd>O</kbd>. You can also
drop folders or files onto the window. Double-click a song to play it and everything after
it. Right-click any row for *Play next*, *Add to queue*, *Go to album/artist*, *Show in file
manager* and *Copy file path*.

| Key | Action |
| --- | --- |
| <kbd>Space</kbd> | Play / pause |
| <kbd>N</kbd> / <kbd>P</kbd> | Next / previous track |
| <kbd>←</kbd> / <kbd>→</kbd> | Seek 5 seconds |
| <kbd>↑</kbd> / <kbd>↓</kbd> | Volume |
| <kbd>M</kbd> · <kbd>S</kbd> · <kbd>R</kbd> | Mute · shuffle · cycle repeat |
| <kbd>V</kbd> / <kbd>Shift</kbd>+<kbd>V</kbd> | Next visualizer style / visualizers on–off |
| <kbd>F</kbd> | Full-size visualizer |
| <kbd>T</kbd> | Toggle light / dark |
| <kbd>1</kbd> … <kbd>5</kbd> | Songs, Albums, Artists, Queue, Visualizer |
| <kbd>/</kbd> or <kbd>Ctrl/Cmd</kbd>+<kbd>F</kbd> | Search |
| <kbd>Ctrl/Cmd</kbd>+<kbd>,</kbd> | Settings |
| <kbd>Ctrl/Cmd</kbd>+<kbd>+</kbd> / <kbd>-</kbd> | Zoom |
| <kbd>F12</kbd> | Developer panel |
| <kbd>?</kbd> | Show all shortcuts |

### Command line

```text
fader [PATHS]...            play files or folders right away
fader --list-themes         list built-in and user themes
fader --dump-theme NAME     print a theme as TOML (a starting point for your own)
fader --print-paths         show the config, themes and cache locations
fader --rescan              ignore the library cache once
fader --renderer wgpu|glow  pick the graphics backend
fader -c DIR                use another config directory
fader -v / -vv              more logging (or set RUST_LOG)
```

## Configuration

Everything you change in the UI is saved to `config.toml`. The file is commented and safe to
edit by hand while Fader is closed.

| | Linux | macOS |
| --- | --- | --- |
| Config | `~/.config/fader/config.toml` | `~/Library/Application Support/fader/config.toml` |
| Themes | `~/.config/fader/themes/*.toml` | `~/Library/Application Support/fader/themes/*.toml` |
| Library cache | `~/.cache/fader/library.json` | `~/Library/Caches/fader/library.json` |

`$XDG_CONFIG_HOME` and `$XDG_CACHE_HOME` are honoured on both platforms, which suits shared
dotfiles. `$FADER_CONFIG_DIR` and `$FADER_CACHE_DIR` override everything; they're handy for a
throwaway profile while hacking on Fader.

| Variable | Effect |
| --- | --- |
| `FADER_RENDERER` | `glow` (OpenGL, the Linux default) or `wgpu` (Metal on macOS, the default there) |
| `FADER_CONFIG_DIR`, `FADER_CACHE_DIR` | Use these directories instead of the defaults |
| `RUST_LOG` | Standard `env_logger` filter, e.g. `fader=debug` |

## Development

```bash
cargo run -- -v                  # debug build; dependencies are optimised, so audio stays smooth
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt
```

Start with [docs/ARCHITECTURE.md](docs/ARCHITECTURE.md) and
[CONTRIBUTING.md](CONTRIBUTING.md). After editing the icon's SVG, run `scripts/render-icons.sh`.

## License

Fader is free software under the [GNU General Public License v3.0 or later](LICENSE).
