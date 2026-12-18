//! User configuration (`config.toml`) and well-known paths.
//!
//! Everything here is plain TOML so it can be read, diffed and hand-edited.
//! Unknown keys are ignored and missing keys fall back to their defaults, so
//! old config files keep working as new options are added.

use std::path::{Path, PathBuf};

use anyhow::Context as _;
use serde::{Deserialize, Serialize};

pub const APP_ID: &str = "fader";
pub const APP_NAME: &str = "Fader";

/// Filesystem locations used by Fader.
///
/// Resolution order for the config directory:
/// 1. `--config-dir` on the command line
/// 2. `$FADER_CONFIG_DIR`
/// 3. `$XDG_CONFIG_HOME/fader` (honoured on macOS too, for dotfile users)
/// 4. The platform default (`~/.config/fader`, `~/Library/Application Support/fader`)
///
/// The cache directory follows the same pattern with `$FADER_CACHE_DIR` and
/// `$XDG_CACHE_HOME`.
#[derive(Clone, Debug)]
pub struct Paths {
    pub config_dir: PathBuf,
    pub config_file: PathBuf,
    pub themes_dir: PathBuf,
    pub cache_dir: PathBuf,
}

impl Paths {
    pub fn resolve(config_override: Option<PathBuf>) -> anyhow::Result<Self> {
        let dirs = directories::ProjectDirs::from("", "", APP_ID);

        let config_dir = match config_override.or_else(|| env_dir("FADER_CONFIG_DIR")) {
            Some(dir) => dir,
            None => match env_dir("XDG_CONFIG_HOME") {
                Some(xdg) => xdg.join(APP_ID),
                None => dirs
                    .as_ref()
                    .map(|d| d.config_dir().to_path_buf())
                    .context("could not determine a config directory; set FADER_CONFIG_DIR")?,
            },
        };
        let cache_dir = match env_dir("FADER_CACHE_DIR") {
            Some(dir) => dir,
            None => match env_dir("XDG_CACHE_HOME") {
                Some(xdg) => xdg.join(APP_ID),
                None => dirs
                    .as_ref()
                    .map(|d| d.cache_dir().to_path_buf())
                    .unwrap_or_else(|| config_dir.join("cache")),
            },
        };

        Ok(Self {
            config_file: config_dir.join("config.toml"),
            themes_dir: config_dir.join("themes"),
            config_dir,
            cache_dir,
        })
    }

    /// Creates the directories if they don't exist yet.
    pub fn ensure(&self) -> std::io::Result<()> {
        std::fs::create_dir_all(&self.themes_dir)?;
        std::fs::create_dir_all(&self.cache_dir)?;
        Ok(())
    }

    pub fn library_cache(&self) -> PathBuf {
        self.cache_dir.join("library.json")
    }
}

fn env_dir(var: &str) -> Option<PathBuf> {
    std::env::var_os(var)
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
}

/// Light/dark selection. `System` follows the OS setting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Self; 3] = [Self::System, Self::Light, Self::Dark];

    pub fn label(self) -> &'static str {
        match self {
            Self::System => "System",
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

impl RepeatMode {
    pub fn cycle(self) -> Self {
        match self {
            Self::Off => Self::All,
            Self::All => Self::One,
            Self::One => Self::Off,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Off => "Repeat off",
            Self::All => "Repeat all",
            Self::One => "Repeat one",
        }
    }
}

/// Which visualizer to draw. See [`crate::visualizer`] for the implementations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum VisualizerKind {
    #[default]
    Bars,
    Mirror,
    Wave,
    Radial,
    Levels,
    Ribbon,
    Halo,
    Leds,
}

impl VisualizerKind {
    pub const ALL: [Self; 8] = [
        Self::Bars,
        Self::Mirror,
        Self::Wave,
        Self::Radial,
        Self::Levels,
        Self::Ribbon,
        Self::Halo,
        Self::Leds,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Bars => "Bars",
            Self::Mirror => "Mirror",
            Self::Wave => "Scope",
            Self::Radial => "Radial",
            Self::Levels => "Meters",
            Self::Ribbon => "Ribbon",
            Self::Halo => "Halo",
            Self::Leds => "LEDs",
        }
    }

    pub fn next(self) -> Self {
        let i = Self::ALL.iter().position(|k| *k == self).unwrap_or(0);
        Self::ALL[(i + 1) % Self::ALL.len()]
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct VisualizerConfig {
    /// Master switch. When off, no audio analysis runs at all.
    pub enabled: bool,
    pub kind: VisualizerKind,
    /// Number of frequency bands for the spectrum visualizers.
    pub bands: usize,
    /// 0 = jumpy, 0.95 = very smooth.
    pub smoothing: f32,
    /// Linear gain applied before display.
    pub sensitivity: f32,
    /// Draw falling peak markers.
    pub peaks: bool,
    pub min_freq: f32,
    pub max_freq: f32,
}

impl Default for VisualizerConfig {
    fn default() -> Self {
        Self {
            enabled: true,
            kind: VisualizerKind::Bars,
            bands: 48,
            smoothing: 0.55,
            sensitivity: 1.0,
            peaks: true,
            min_freq: 30.0,
            max_freq: 16_000.0,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Folders scanned (recursively) for music.
    pub library_folders: Vec<PathBuf>,
    /// Rescan library folders in the background on startup (incremental).
    pub scan_on_startup: bool,

    pub appearance: Appearance,
    /// Theme used when the effective appearance is light.
    pub light_theme: String,
    /// Theme used when the effective appearance is dark.
    pub dark_theme: String,
    /// Shared by both modes. None keeps each theme’s own accent.
    pub accent: Option<crate::theme::Hex>,
    /// Global UI zoom (1.0 = 100%).
    pub ui_scale: f32,

    /// Linear slider position 0..=1 (a perceptual curve is applied on output).
    pub volume: f32,
    pub muted: bool,
    pub shuffle: bool,
    pub repeat: RepeatMode,

    pub show_now_playing: bool,
    pub visualizer: VisualizerConfig,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            library_folders: default_music_dir().into_iter().collect(),
            scan_on_startup: true,
            appearance: Appearance::System,
            light_theme: crate::theme::DEFAULT_LIGHT.to_owned(),
            dark_theme: crate::theme::DEFAULT_DARK.to_owned(),
            accent: None,
            ui_scale: 1.0,
            volume: 0.8,
            muted: false,
            shuffle: false,
            repeat: RepeatMode::Off,
            show_now_playing: true,
            visualizer: VisualizerConfig::default(),
        }
    }
}

fn default_music_dir() -> Option<PathBuf> {
    directories::UserDirs::new()
        .and_then(|u| u.audio_dir().map(Path::to_path_buf))
        .filter(|p| p.is_dir())
}

const HEADER: &str = "\
# Fader configuration.
# Written by Fader whenever a setting changes. Hand edits are welcome while
# Fader is closed; unknown keys are ignored and missing keys use defaults.
# Custom themes live in the `themes/` folder next to this file.

";

impl Config {
    /// Loads the config file. A missing file yields the defaults; a malformed
    /// file is an error (so callers can avoid overwriting the user's edits).
    pub fn load(path: &Path) -> anyhow::Result<Self> {
        match std::fs::read_to_string(path) {
            Ok(text) => {
                let mut cfg: Config = toml::from_str(&text)
                    .with_context(|| format!("failed to parse {}", path.display()))?;
                cfg.sanitize();
                Ok(cfg)
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| format!("failed to read {}", path.display())),
        }
    }

    /// Writes the config atomically (write to a temp file, then rename).
    pub fn save(&self, path: &Path) -> anyhow::Result<()> {
        let body = toml::to_string_pretty(self)?;
        write_atomic(path, format!("{HEADER}{body}").as_bytes())
    }

    /// Clamps values that would otherwise break the UI.
    pub fn sanitize(&mut self) {
        self.volume = self.volume.clamp(0.0, 1.0);
        self.ui_scale = self.ui_scale.clamp(0.5, 3.0);
        let v = &mut self.visualizer;
        v.bands = v.bands.clamp(8, 160);
        v.smoothing = v.smoothing.clamp(0.0, 0.95);
        v.sensitivity = v.sensitivity.clamp(0.1, 8.0);
        v.min_freq = v.min_freq.clamp(10.0, 1000.0);
        v.max_freq = v.max_freq.clamp(v.min_freq * 4.0, 24_000.0);
    }
}

/// Writes `bytes` to `path` via a sibling temp file so readers never observe a
/// half-written file.
pub fn write_atomic(path: &Path, bytes: &[u8]) -> anyhow::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).with_context(|| format!("failed to write {}", tmp.display()))?;
    std::fs::rename(&tmp, path).with_context(|| format!("failed to replace {}", path.display()))?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_through_toml() {
        let mut cfg = Config {
            library_folders: vec!["/music".into()],
            repeat: RepeatMode::One,
            accent: Some(crate::theme::Hex::rgb(0x42aaff)),
            ..Config::default()
        };
        cfg.visualizer.kind = VisualizerKind::Radial;
        let text = toml::to_string_pretty(&cfg).unwrap();
        let back: Config = toml::from_str(&text).unwrap();
        assert_eq!(cfg, back);
    }

    #[test]
    fn partial_files_use_defaults() {
        let cfg: Config = toml::from_str("volume = 0.3\n[visualizer]\nkind = \"wave\"\n").unwrap();
        assert_eq!(cfg.accent, None);
        assert_eq!(cfg.volume, 0.3);
        assert_eq!(cfg.visualizer.kind, VisualizerKind::Wave);
        assert_eq!(cfg.visualizer.bands, VisualizerConfig::default().bands);
        assert_eq!(cfg.appearance, Appearance::System);
    }

    #[test]
    fn cycle_visits_every_saved_style_once() {
        let mut kind = VisualizerKind::default();
        for expected in VisualizerKind::ALL {
            assert_eq!(kind, expected);
            let saved = serde_json::to_string(&kind).unwrap();
            assert_eq!(
                serde_json::from_str::<VisualizerKind>(&saved).unwrap(),
                kind
            );
            kind = kind.next();
        }
        assert_eq!(kind, VisualizerKind::default());
    }

    #[test]
    fn sanitize_clamps() {
        let mut cfg = Config {
            volume: 4.0,
            ..Config::default()
        };
        cfg.visualizer.bands = 1;
        cfg.sanitize();
        assert_eq!(cfg.volume, 1.0);
        assert_eq!(cfg.visualizer.bands, 8);
    }

    #[test]
    fn repeat_cycles() {
        assert_eq!(RepeatMode::Off.cycle(), RepeatMode::All);
        assert_eq!(RepeatMode::All.cycle(), RepeatMode::One);
        assert_eq!(RepeatMode::One.cycle(), RepeatMode::Off);
    }
}
