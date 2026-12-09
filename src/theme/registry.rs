//! Loads built-in and user themes and watches the themes folder for edits.

use std::{
    path::{Path, PathBuf},
    time::{Duration, Instant, SystemTime},
};

use anyhow::Context as _;

use super::{Theme, ThemeFile, ThemeMode, builtin_themes};
use crate::config::write_atomic;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ThemeOrigin {
    Builtin,
    User(PathBuf),
}

#[derive(Clone, Debug)]
pub struct ThemeEntry {
    pub theme: Theme,
    pub origin: ThemeOrigin,
}

/// All known themes. User themes with the same name as a built-in replace it.
pub struct ThemeRegistry {
    dir: PathBuf,
    entries: Vec<ThemeEntry>,
    /// Problems found while loading user themes, shown in Settings.
    pub errors: Vec<(PathBuf, String)>,
    fingerprint: Vec<(PathBuf, Option<SystemTime>)>,
    last_poll: Instant,
}

const POLL_INTERVAL: Duration = Duration::from_millis(800);

impl ThemeRegistry {
    pub fn load(dir: &Path) -> Self {
        let mut reg = Self {
            dir: dir.to_path_buf(),
            entries: Vec::new(),
            errors: Vec::new(),
            fingerprint: Vec::new(),
            last_poll: Instant::now(),
        };
        reg.reload();
        reg
    }

    pub fn dir(&self) -> &Path {
        &self.dir
    }

    pub fn entries(&self) -> &[ThemeEntry] {
        &self.entries
    }

    pub fn names_for(&self, mode: ThemeMode) -> impl Iterator<Item = &ThemeEntry> {
        self.entries.iter().filter(move |e| e.theme.mode == mode)
    }

    pub fn get(&self, name: &str) -> Option<&ThemeEntry> {
        self.entries
            .iter()
            .find(|e| e.theme.name.eq_ignore_ascii_case(name))
    }

    /// The named theme if it exists and has the right mode, otherwise the default for `mode`.
    pub fn resolve(&self, name: &str, mode: ThemeMode) -> &Theme {
        self.get(name)
            .filter(|e| e.theme.mode == mode)
            .or_else(|| {
                let fallback = match mode {
                    ThemeMode::Dark => super::DEFAULT_DARK,
                    ThemeMode::Light => super::DEFAULT_LIGHT,
                };
                self.get(fallback)
            })
            .map(|e| &e.theme)
            .expect("built-in default themes are always present")
    }

    /// Re-reads every theme from disk.
    pub fn reload(&mut self) {
        let mut entries: Vec<ThemeEntry> = builtin_themes()
            .into_iter()
            .map(|theme| ThemeEntry {
                theme,
                origin: ThemeOrigin::Builtin,
            })
            .collect();
        self.errors.clear();

        let files = theme_files(&self.dir);
        self.fingerprint = fingerprint_of(&files);

        // Parse everything first, then resolve `extends` in passes so themes may
        // build on each other regardless of file name order.
        let mut pending: Vec<(PathBuf, ThemeFile)> = Vec::new();
        for path in files {
            match std::fs::read_to_string(&path)
                .map_err(anyhow::Error::from)
                .and_then(|t| toml::from_str::<ThemeFile>(&t).map_err(anyhow::Error::from))
            {
                Ok(file) if file.name.trim().is_empty() => {
                    self.errors.push((path, "theme is missing a `name`".into()));
                }
                Ok(file) => pending.push((path, file)),
                Err(e) => self.errors.push((path, format!("{e:#}"))),
            }
        }

        while !pending.is_empty() {
            let before = pending.len();
            pending.retain(|(path, file)| match resolve_file(file, &entries) {
                Some(theme) => {
                    let entry = ThemeEntry {
                        theme,
                        origin: ThemeOrigin::User(path.clone()),
                    };
                    match entries
                        .iter_mut()
                        .find(|e| e.theme.name.eq_ignore_ascii_case(&entry.theme.name))
                    {
                        Some(existing) => *existing = entry,
                        None => entries.push(entry),
                    }
                    false
                }
                None => true,
            });
            if pending.len() == before {
                for (path, file) in pending.drain(..) {
                    let parent = file.extends.unwrap_or_default();
                    self.errors.push((
                        path,
                        format!("`extends = \"{parent}\"`: no such theme, or a loop"),
                    ));
                }
            }
        }

        entries.sort_by_key(|e| {
            (
                e.theme.mode != ThemeMode::Dark,
                e.origin != ThemeOrigin::Builtin,
            )
        });
        self.entries = entries;
        for (path, err) in &self.errors {
            log::warn!("theme {}: {err}", path.display());
        }
    }

    /// Cheap check (at most every ~1s) for added, removed or modified theme
    /// files. Returns `true` when themes were reloaded.
    pub fn poll(&mut self) -> bool {
        if self.last_poll.elapsed() < POLL_INTERVAL {
            return false;
        }
        self.last_poll = Instant::now();
        let current = fingerprint_of(&theme_files(&self.dir));
        if current != self.fingerprint {
            log::info!("themes changed on disk, reloading");
            self.reload();
            true
        } else {
            false
        }
    }

    /// Writes `theme` to `<themes dir>/<slug>.toml` and reloads.
    pub fn save_user_theme(&mut self, theme: &Theme) -> anyhow::Result<PathBuf> {
        let path = match self.get(&theme.name).map(|e| &e.origin) {
            Some(ThemeOrigin::User(p)) => p.clone(),
            _ => self.dir.join(format!("{}.toml", slug(&theme.name))),
        };
        write_atomic(&path, theme.to_toml().as_bytes())
            .with_context(|| format!("saving theme to {}", path.display()))?;
        self.reload();
        Ok(path)
    }

    pub fn delete_user_theme(&mut self, name: &str) -> anyhow::Result<()> {
        if let Some(ThemeEntry {
            origin: ThemeOrigin::User(path),
            ..
        }) = self.get(name)
        {
            std::fs::remove_file(path)?;
            self.reload();
        }
        Ok(())
    }
}

fn resolve_file(file: &ThemeFile, known: &[ThemeEntry]) -> Option<Theme> {
    let base_name = match (&file.extends, file.mode) {
        (Some(parent), _) => parent.as_str(),
        (None, Some(ThemeMode::Light)) => super::DEFAULT_LIGHT,
        (None, _) => super::DEFAULT_DARK,
    };
    let base = known
        .iter()
        .find(|e| e.theme.name.eq_ignore_ascii_case(base_name))?;
    let base = &base.theme;
    Some(Theme {
        name: file.name.trim().to_owned(),
        author: file.author.clone(),
        mode: file.mode.unwrap_or(base.mode),
        corner_radius: file.corner_radius.unwrap_or(base.corner_radius).min(24),
        colors: base.colors.merged(&file.colors),
    })
}

fn theme_files(dir: &Path) -> Vec<PathBuf> {
    let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("toml"))
        })
        .collect();
    files.sort();
    files
}

fn fingerprint_of(files: &[PathBuf]) -> Vec<(PathBuf, Option<SystemTime>)> {
    files
        .iter()
        .map(|p| {
            (
                p.clone(),
                std::fs::metadata(p).and_then(|m| m.modified()).ok(),
            )
        })
        .collect()
}

/// File-name friendly version of a theme name: `"My Theme!"` → `"my-theme"`.
pub fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.chars() {
        if c.is_alphanumeric() {
            out.extend(c.to_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() { "theme".into() } else { out }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp_dir(tag: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("fader-test-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn slugs() {
        assert_eq!(slug("Rust Dark"), "rust-dark");
        assert_eq!(slug("  My  Theme!! "), "my-theme");
        assert_eq!(slug("???"), "theme");
    }

    #[test]
    fn user_themes_extend_and_override() {
        let dir = temp_dir("themes");
        std::fs::write(
            dir.join("a.toml"),
            "name = \"Child\"\nextends = \"Parent\"\n[colors]\ntext = \"#010203\"\n",
        )
        .unwrap();
        std::fs::write(
            dir.join("b.toml"),
            "name = \"Parent\"\nmode = \"light\"\n[colors]\naccent = \"#123456\"\n",
        )
        .unwrap();
        std::fs::write(dir.join("broken.toml"), "name = ").unwrap();

        let reg = ThemeRegistry::load(&dir);
        let child = &reg.get("child").expect("child theme loads").theme;
        assert_eq!(child.mode, ThemeMode::Light, "mode is inherited");
        assert_eq!(child.colors.accent, super::super::Hex::rgb(0x123456));
        assert_eq!(child.colors.text, super::super::Hex::rgb(0x010203));
        assert_eq!(reg.errors.len(), 1, "broken file is reported, not fatal");

        // Resolving a theme with the wrong mode falls back to the default.
        assert_eq!(
            reg.resolve("Child", ThemeMode::Dark).name,
            super::super::DEFAULT_DARK
        );
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn example_themes_load() {
        // The themes under examples/ are documentation; keep them valid.
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("examples/themes");
        let reg = ThemeRegistry::load(&dir);
        assert!(reg.errors.is_empty(), "{:?}", reg.errors);
        let users = reg
            .entries()
            .iter()
            .filter(|e| matches!(e.origin, ThemeOrigin::User(_)))
            .count();
        assert_eq!(users, std::fs::read_dir(&dir).unwrap().count());
    }

    #[test]
    fn save_and_delete() {
        let dir = temp_dir("save");
        let mut reg = ThemeRegistry::load(&dir);
        let mut theme = reg.resolve("Rust Dark", ThemeMode::Dark).clone();
        theme.name = "Saved One".into();
        let path = reg.save_user_theme(&theme).unwrap();
        assert!(path.ends_with("saved-one.toml"));
        assert_eq!(reg.get("saved one").unwrap().theme.colors, theme.colors);
        reg.delete_user_theme("Saved One").unwrap();
        assert!(reg.get("saved one").is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }
}
