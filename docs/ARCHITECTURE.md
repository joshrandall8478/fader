# Architecture

Fader is a single binary built on [eframe/egui](https://github.com/emilk/egui) (immediate-mode
UI), [rodio](https://github.com/RustAudio/rodio) (playback via Symphonia decoders and cpal
output), [lofty](https://github.com/Serial-ATA/lofty-rs) (tags) and
[realfft](https://github.com/HEnquist/realfft) (spectrum analysis). The code base is about 8 k
lines with no `unsafe`. This page is the map.

## The frame loop

egui redraws the whole UI every frame, so the app is organised around one rule: **the UI
never mutates state directly. It pushes a `Command`.**

```
┌──────────── each frame ─────────────────────────────────────────────────┐
│ App::logic   poll background work: library scan, cover loader, file     │
│              dialog, theme folder, media keys; auto-advance at track    │
│              end; feed the visualizer analyzer                          │
│ App::ui      handle_keys → handle_drops → ui::draw(…)                   │
│                 every widget that wants something calls app.push(cmd)  │
│ end_frame    dispatch all pending Commands → save config (debounced) →  │
│              decide how soon the next frame is needed                   │
└─────────────────────────────────────────────────────────────────────────┘
```

`Command` (in `src/app.rs`) is the complete vocabulary of user intent: `TogglePlay`,
`PlayList { tracks, start }`, `SeekBy(f32)`, `CycleVisualizer`, `Navigate(View)` and so on.
Buttons, keyboard shortcuts, MPRIS/Now Playing requests and drag-and-drop all produce the
same commands, and `FaderApp::dispatch` is the one place that applies them. To add a
feature, you usually add a variant, handle it in `dispatch`, and push it from wherever the
UI needs it.

**Repainting is demand-driven.** At the end of each frame Fader picks the next deadline:

- every frame while a visible visualizer is animating;
- 4 times a second while playing or scanning (for the clock);
- once a second when idle (so theme edits on disk are noticed).

The dev panel (<kbd>F12</kbd>) shows the frame time it currently gets.

## Modules

```
src/
├── main.rs            CLI handling, logging, window/renderer options
├── cli.rs             clap definitions (--list-themes, --renderer, …)
├── app.rs             FaderApp state, Command + dispatch, shortcuts, scan/dialog plumbing
├── config.rs          config.toml schema + sanitising, platform paths, atomic writes
├── queue.rs           play order, shuffle (keeps the current track), repeat modes
├── covers.rs          background cover-art loader → egui textures
├── media_controls.rs  MPRIS (Linux, over zbus) / Now Playing (macOS) via souvlaki
├── util.rs            duration formatting, search query matching
├── audio/
│   ├── engine.rs      AudioEngine: device, Player, load/seek/volume, device errors
│   └── tap.rs         SampleTap: lock-free-ish ring of recent stereo frames
├── library/
│   ├── mod.rs         Track/Album model, Library store, sorting, JSON cache
│   ├── meta.rs        lofty tag + properties reader (never fails; falls back to file name)
│   └── scan.rs        parallel, cancellable, incremental folder scanner
├── theme/
│   ├── mod.rs         Palette (12 semantic colours) → egui Visuals/Style
│   ├── color.rs       Hex colour type (#rgb / #rrggbb / #rrggbbaa)
│   ├── builtin.rs     the eight built-in themes
│   └── registry.rs    user theme files: extends-resolution, hot reload, save/delete
├── visualizer/
│   ├── analyzer.rs    FFT → log-spaced bands, smoothing, peaks, scope trace, levels
│   └── paint.rs       one function per visualizer style
└── ui/
    ├── mod.rs         panel layout
    ├── sidebar.rs     navigation, folders, scan status
    ├── transport.rs   bottom bar: track, controls, seek, volume
    ├── library_view.rs  songs table, album grid/detail, artists, queue, full-size visualizer
    ├── now_playing.rs right panel: cover, details, mini visualizer, up next
    ├── settings.rs    settings window, theme editor
    ├── overlays.rs    developer panel, shortcuts window, toasts, drop overlay
    ├── widgets.rs     small shared widgets (sliders, segmented control, buttons)
    └── icons.rs       vector icons drawn with the painter (no icon font or image assets)
```

## Threads

| Thread | Owner | Talks to the UI via |
| --- | --- | --- |
| UI / main | eframe | — |
| Audio output | cpal (inside rodio) | `SampleTap` (`Arc<Mutex<Ring>>`, `try_lock` only), atomics in rodio's `Player` |
| Library scan | `library::scan::spawn_scan` (plus `thread::scope` workers) | `mpsc` channel of `ScanEvent`s; dropping the `ScanHandle` cancels |
| Cover loader | `CoverCache` | channel of decoded RGBA images, uploaded as textures on the UI thread |
| Media session | souvlaki | channel of `MediaRequest`s |
| File dialog (Linux) | `rfd` in a short-lived thread | `mpsc` channel (on macOS the dialog must run on the main thread) |

The audio callback never blocks on the UI. `TapSource` wraps the decoder and pushes samples
with `try_lock`. If the visualizer holds the lock at that moment, those samples are skipped,
because a dropped frame of visualizer data is better than an audio glitch.

## Audio path

```
file ─► rodio::Decoder (Symphonia, gapless, seekable)
     ─► TapSource ──(copies frames)──► SampleTap ring ──► Analyzer (UI thread)
     ─► rodio::Player (volume³ gain, pause, seek) ─► mixer ─► cpal device
```

- `AudioEngine::load` builds a fresh `Player` per track and drops the old one, so stopping is
  instant and never waits on the device.
- Seeking calls `try_seek` all the way down through `TapSource`. The engine then clears the
  tap's ring, so the visualizer doesn't show audio from before the jump.
- The device is opened with an error callback. If it disappears (headphones unplugged, a
  sample-rate change), the error is shown as a toast. **Settings → Advanced → Reconnect**,
  or the dev panel, reopens the default device and resumes at the same position.

## Visualizer path

`Analyzer::update` runs once per frame, and only while a visualizer is visible. It:

1. snapshots the newest 4096 frames from the tap (older than ~120 ms counts as silence);
2. applies a Hann window, runs a real FFT and converts the result to dB;
3. groups bins into N log-spaced bands between `min_freq` and `max_freq`, with a
   +3 dB/octave tilt so music looks level instead of bass-heavy;
4. smooths with a fast rise and a slower, configurable fall, then tracks falling peak caps;
5. computes RMS/peak levels per channel and a zero-crossing-triggered scope trace.

Painters in `visualizer/paint.rs` only read the `Analyzer` and the theme, and draw with
egui's `Painter` (meshes for gradients). The steps for adding a style are in the comment at
the top of `src/visualizer/mod.rs`. There are three, and the settings UI and the
<kbd>V</kbd> shortcut pick the new style up automatically.

## Library

- `scan::spawn_scan` walks the roots (`walkdir`), skips non-audio extensions, and compares
  each file's `(mtime, size)` with the cached `Track`. Only changed files are re-read, in
  parallel. Results arrive in batches so the list fills in as you watch.
- The `Library` assigns stable integer ids. Views hold ids, never references, so a rescan
  can't invalidate anything that is on screen.
- `ViewCache` holds the sorted and filtered id lists and album/artist groupings, keyed by
  `(library generation, search, sort)`. Rebuilding happens only when one of those changes,
  so ordinary frames (scrolling, hover, playback) never re-sort anything. The songs table is
  virtualised and lays out only the visible rows.
- The cache is `library.json` in the cache dir. It's versioned and safe to delete
  (`fader --rescan`).

## Themes

A theme is 12 semantic colours plus a corner radius (`theme/mod.rs`). `Theme::apply` maps them
onto every relevant field of egui's `Visuals`, so plain egui widgets (combo boxes, text edits,
windows) match the custom-drawn ones.

`ThemeRegistry` merges built-ins with `*.toml` files from the themes dir, resolves `extends`
chains in passes, and records per-file errors instead of failing. `poll()` fingerprints the
folder's mtimes, which drives hot reload. See [THEMES.md](THEMES.md) for the file format.

## Platform notes

- **Renderer:** Glow (OpenGL) is the default on Linux because it works almost everywhere,
  including VMs and older GPUs. wgpu (Metal) is the default on macOS. Override with
  `--renderer` or `FADER_RENDERER`.
- **Paths:** XDG on Linux, `~/Library/...` on macOS, with `XDG_*` honoured on both (see
  `config::Paths`).
- **Media keys:** souvlaki over D-Bus (zbus, pure Rust) on Linux. Fader checks for a session
  bus first, so it starts cleanly in containers and SSH sessions. On macOS it uses
  MPRemoteCommandCenter. The integration sits behind the `media-controls` cargo feature
  (on by default).

## Testing

`cargo test` covers the pure parts: queue ordering, config round-trips, theme parsing and
inheritance (including the example themes), colour parsing, search, the sample ring, and the
analyzer (a sine wave lands in the right band; silence settles). UI code is kept thin enough
that it mostly needs eyeballing. The dev panel and `debug_on_hover` help with that.
