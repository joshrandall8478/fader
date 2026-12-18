# Writing Fader themes

A Fader theme is a small TOML file: a name, a mode, an optional corner radius and up to twelve
colours. Every colour has a single job, so a theme stays consistent however many widgets Fader
grows.

## App accent

**Settings → Appearance → App accent** overrides `accent` and `accent_text` for both modes.
Fader adjusts the chosen colour for contrast against the background and picks black or white
for labels on accent buttons. All visualizers use the adjusted accent at the midpoint
of their gradient. Quiet levels blend toward the background and peaks toward the text colour.

The override lives in `config.toml` (for example, `accent = "#3984f6"`). Theme files, editor
previews and TOML exports retain their own palette. Choose **Theme default** to clear the override.

## Quick start

1. Find your themes folder:

   ```bash
   fader --print-paths
   ```

   It is `~/.config/fader/themes/` on Linux and
   `~/Library/Application Support/fader/themes/` on macOS.

2. Start from a built-in theme:

   ```bash
   fader --dump-theme "Rust Dark" > ~/.config/fader/themes/my-theme.toml
   ```

3. Change `name`, tweak some colours and save. Fader watches the folder, so the window updates
   as soon as the file changes. Pick the theme under **Settings → Appearance**.

You can also do all of this in the app: open **Settings → Appearance**, choose a theme and press
**Customize current theme**. Edit colours with the pickers, which preview live, then press
**Save theme** to write `<name>.toml` into the themes folder. **Copy as TOML** puts the theme on
the clipboard for sharing.

## File format

```toml
name = "Midnight Forge"        # required, shown in Settings; must be unique
author = "you"                 # optional
mode = "dark"                  # "dark" or "light"
extends = "Rust Dark"          # optional: inherit everything you don't set
corner_radius = 8              # optional, 0–24 (pixels)

[colors]
accent = "#e8834e"
background = "#0f1218"
# ...any of the keys below
```

Colours are written `#rgb`, `#rrggbb` or `#rrggbbaa`. Unknown keys are reported as errors
rather than silently ignored, so a typo like `acent` won't go unnoticed.

### Inheritance

With `extends`, a theme starts as a copy of the named theme, built-in or user. Only the keys
you write replace the inherited ones, and `mode` and `corner_radius` are inherited too. Without
`extends`, any colour you leave out comes from the default theme for the mode (Rust Dark or
Rust Light). Themes may extend other user themes, in any file order. Fader reports cycles and
missing parents.

A user theme with the same name as a built-in one replaces it, so you can adjust the defaults
too.

### Light and dark

Every theme is either light or dark. Fader keeps one choice for each: **Dark theme** and
**Light theme** in Settings. The **Mode** switch (System / Light / Dark) picks which one is
active, and **System** follows your OS. Press <kbd>T</kbd> to flip between them.

## Palette reference

| Key | Used for |
| --- | --- |
| `accent` | The brand colour: play button, progress and volume bars, selection, active nav item |
| `accent_text` | Text and icons drawn *on* the accent colour, such as the play/pause glyph |
| `background` | The main content area behind lists and grids |
| `surface` | Sidebar, now-playing panel, transport bar and windows |
| `raised` | Cards, inputs, hovered rows and the inactive part of sliders |
| `border` | Separators and outlines |
| `text` | Primary text |
| `text_muted` | Secondary text: artists, durations, labels, idle icons |
| `viz_low` | Visualizer gradient at the quiet end (bar bottoms, low meter levels) |
| `viz_mid` | Visualizer gradient in the middle |
| `viz_high` | Visualizer gradient at the loud end (bar tops, peak caps, meter peaks) |
| `danger` | Errors and destructive actions |

Hovered and pressed states, the selection tint and the playing-row highlight are all
derived from these, so you never have to specify them.

### Tips

- Keep `background`, `surface` and `raised` close in lightness: in dark themes, about 3–8 %
  apart. This gives depth without drawing hard boxes.
- `accent_text` should contrast strongly with `accent`. Use near-black on a bright accent and
  white on a deep one.
- `text_muted` should still pass about 4.5:1 contrast against `surface`. It carries a lot of
  information.
- The visualizer gradient reads best when `viz_high` is the lightest of the three on dark
  themes and the darkest on light themes.

## Examples

[`examples/themes/`](../examples/themes) has three examples, which the test suite checks still
load:

- `midnight-forge.toml` is the smallest useful theme: it extends Rust Dark and changes only the
  greys.
- `phosphor.toml` is a complete standalone dark theme with a square-ish look.
- `paper-copper.toml` is a light theme built on Rust Light.

Copy any of them into your themes folder to try them out.
