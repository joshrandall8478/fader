//! The music library: an in-memory list of tracks, cached to disk as JSON.
//!
//! Track ids are indices into `Library::tracks` and are stable for the
//! lifetime of the process (tracks that disappear are flagged `missing`
//! rather than removed), so the queue and views can hold on to them.

mod meta;
mod scan;

pub use meta::{AUDIO_EXTENSIONS, is_audio_file, read_track};
pub use scan::{ScanEvent, ScanHandle, collect_audio_files, spawn_scan};

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    time::Duration,
};

use serde::{Deserialize, Serialize};

pub type TrackId = usize;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Track {
    pub path: PathBuf,
    pub title: String,
    pub artist: String,
    pub album: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub album_artist: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub genre: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub track_no: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub disc_no: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub year: Option<u16>,
    #[serde(default)]
    pub duration: Duration,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sample_rate: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bit_depth: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub channels: Option<u8>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bitrate_kbps: Option<u32>,
    /// File modification time (seconds since the epoch) and size, used to
    /// skip unchanged files when rescanning.
    #[serde(default)]
    pub mtime: u64,
    #[serde(default)]
    pub size: u64,

    /// Opened ad hoc (CLI / drag-and-drop) rather than found in a library
    /// folder. Not written to the cache.
    #[serde(skip)]
    pub transient: bool,
    /// The file vanished during a rescan. Hidden from views.
    #[serde(skip)]
    pub missing: bool,
    /// Lower-cased concatenation of searchable fields.
    #[serde(skip)]
    pub search_key: String,
}

impl Track {
    /// A track with only file-derived information, used until tags are read.
    pub fn placeholder(path: &Path) -> Self {
        let title = path
            .file_stem()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_else(|| path.display().to_string());
        let mut t = Self {
            path: path.to_path_buf(),
            title,
            artist: String::new(),
            album: String::new(),
            album_artist: None,
            genre: None,
            track_no: None,
            disc_no: None,
            year: None,
            duration: Duration::ZERO,
            sample_rate: None,
            bit_depth: None,
            channels: None,
            bitrate_kbps: None,
            mtime: 0,
            size: 0,
            transient: false,
            missing: false,
            search_key: String::new(),
        };
        t.refresh_search_key();
        t
    }

    pub fn refresh_search_key(&mut self) {
        let file = self
            .path
            .file_name()
            .map(|s| s.to_string_lossy())
            .unwrap_or_default();
        self.search_key = [
            self.title.as_str(),
            self.artist.as_str(),
            self.album.as_str(),
            self.album_artist.as_deref().unwrap_or(""),
            self.genre.as_deref().unwrap_or(""),
            &file,
        ]
        .join("\u{1}")
        .to_lowercase();
    }

    pub fn display_artist(&self) -> &str {
        if self.artist.is_empty() {
            "Unknown Artist"
        } else {
            &self.artist
        }
    }

    pub fn display_album(&self) -> &str {
        if self.album.is_empty() {
            "Unknown Album"
        } else {
            &self.album
        }
    }

    /// The artist an album is filed under.
    pub fn album_owner(&self) -> &str {
        self.album_artist
            .as_deref()
            .filter(|a| !a.is_empty())
            .unwrap_or_else(|| self.display_artist())
    }

    /// Short format description, e.g. `FLAC`.
    pub fn format(&self) -> String {
        self.path
            .extension()
            .map(|e| e.to_string_lossy().to_uppercase())
            .unwrap_or_default()
    }

    /// Developer-flavoured one-liner: `FLAC · 44.1 kHz · 16-bit · 2 ch · 912 kbps`.
    pub fn tech_summary(&self) -> String {
        let mut parts = vec![self.format()];
        if let Some(sr) = self.sample_rate {
            parts.push(format!("{:.1} kHz", sr as f32 / 1000.0));
        }
        if let Some(b) = self.bit_depth {
            parts.push(format!("{b}-bit"));
        }
        if let Some(c) = self.channels {
            parts.push(format!("{c} ch"));
        }
        if let Some(k) = self.bitrate_kbps {
            parts.push(format!("{k} kbps"));
        }
        parts.retain(|p| !p.is_empty());
        parts.join(" · ")
    }

    /// Sort key for "library order": artist → year → album → disc → track → title.
    pub fn library_order_key(&self) -> (String, u16, String, u32, u32, String) {
        (
            self.album_owner().to_lowercase(),
            self.year.unwrap_or(0),
            self.album.to_lowercase(),
            self.disc_no.unwrap_or(0),
            self.track_no.unwrap_or(0),
            self.title.to_lowercase(),
        )
    }
}

/// A group of tracks sharing album artist + album title.
#[derive(Clone, Debug)]
pub struct Album {
    pub title: String,
    pub artist: String,
    pub year: Option<u16>,
    pub tracks: Vec<TrackId>,
    pub duration: Duration,
}

#[derive(Serialize, Deserialize)]
struct CacheFile {
    version: u32,
    tracks: Vec<Track>,
}

const CACHE_VERSION: u32 = 1;

#[derive(Default)]
pub struct Library {
    tracks: Vec<Track>,
    by_path: HashMap<PathBuf, TrackId>,
    generation: u64,
}

impl Library {
    pub fn get(&self, id: TrackId) -> Option<&Track> {
        self.tracks.get(id)
    }

    pub fn id_of(&self, path: &Path) -> Option<TrackId> {
        self.by_path.get(path).copied()
    }

    /// Bumped whenever tracks change; views use it to invalidate caches.
    pub fn generation(&self) -> u64 {
        self.generation
    }

    /// Ids of all tracks that are currently present on disk.
    pub fn visible_ids(&self) -> impl Iterator<Item = TrackId> + '_ {
        self.tracks
            .iter()
            .enumerate()
            .filter(|(_, t)| !t.missing)
            .map(|(i, _)| i)
    }

    pub fn len_visible(&self) -> usize {
        self.tracks.iter().filter(|t| !t.missing).count()
    }

    pub fn total_duration(&self) -> Duration {
        self.tracks
            .iter()
            .filter(|t| !t.missing)
            .map(|t| t.duration)
            .sum()
    }

    /// Path → (mtime, size) for every known track, used for incremental scans.
    pub fn fingerprints(&self) -> HashMap<PathBuf, (u64, u64)> {
        self.tracks
            .iter()
            .filter(|t| !t.transient)
            .map(|t| (t.path.clone(), (t.mtime, t.size)))
            .collect()
    }

    /// Inserts a new track or replaces the one with the same path, keeping its id.
    pub fn upsert(&mut self, mut track: Track) -> TrackId {
        track.refresh_search_key();
        self.generation += 1;
        match self.by_path.get(&track.path) {
            Some(&id) => {
                // A library scan "adopts" a track that was opened ad hoc.
                track.transient &= self.tracks[id].transient;
                self.tracks[id] = track;
                id
            }
            None => {
                let id = self.tracks.len();
                self.by_path.insert(track.path.clone(), id);
                self.tracks.push(track);
                id
            }
        }
    }

    /// Marks a file as still present (after an unchanged-file scan hit).
    pub fn mark_present(&mut self, path: &Path) {
        if let Some(&id) = self.by_path.get(path) {
            let t = &mut self.tracks[id];
            if t.missing {
                t.missing = false;
                self.generation += 1;
            }
            t.transient = false;
        }
    }

    /// After a full scan of `roots`, flag non-transient tracks under those
    /// roots that weren't seen, and tracks outside every root, as missing.
    pub fn reconcile(&mut self, roots: &[PathBuf], seen: &HashSet<PathBuf>) {
        let mut changed = false;
        for t in &mut self.tracks {
            if t.transient {
                continue;
            }
            let in_roots = roots.iter().any(|r| t.path.starts_with(r));
            let missing = !in_roots || !seen.contains(&t.path);
            if t.missing != missing {
                t.missing = missing;
                changed = true;
            }
        }
        if changed {
            self.generation += 1;
        }
    }

    /// All visible tracks in library order.
    pub fn sorted_ids(&self) -> Vec<TrackId> {
        let mut ids: Vec<TrackId> = self.visible_ids().collect();
        ids.sort_by_cached_key(|&id| self.tracks[id].library_order_key());
        ids
    }

    pub fn albums(&self) -> Vec<Album> {
        let mut map: HashMap<(String, String), Album> = HashMap::new();
        for id in self.sorted_ids() {
            let t = &self.tracks[id];
            let key = (t.album_owner().to_lowercase(), t.album.to_lowercase());
            let album = map.entry(key).or_insert_with(|| Album {
                title: t.display_album().to_owned(),
                artist: t.album_owner().to_owned(),
                year: t.year,
                tracks: Vec::new(),
                duration: Duration::ZERO,
            });
            album.tracks.push(id);
            album.duration += t.duration;
            album.year = album.year.or(t.year);
        }
        let mut albums: Vec<Album> = map.into_values().collect();
        albums.sort_by_cached_key(|a| {
            (
                a.artist.to_lowercase(),
                a.year.unwrap_or(0),
                a.title.to_lowercase(),
            )
        });
        albums
    }

    /// `(artist, track ids)` in alphabetical order.
    pub fn artists(&self) -> Vec<(String, Vec<TrackId>)> {
        let mut map: HashMap<String, (String, Vec<TrackId>)> = HashMap::new();
        for id in self.sorted_ids() {
            let name = self.tracks[id].album_owner();
            map.entry(name.to_lowercase())
                .or_insert_with(|| (name.to_owned(), Vec::new()))
                .1
                .push(id);
        }
        let mut artists: Vec<_> = map.into_values().collect();
        artists.sort_by_cached_key(|(name, _)| name.to_lowercase());
        artists
    }

    pub fn load_cache(path: &Path) -> Self {
        let mut lib = Self::default();
        let Ok(bytes) = std::fs::read(path) else {
            return lib;
        };
        match serde_json::from_slice::<CacheFile>(&bytes) {
            Ok(cache) if cache.version == CACHE_VERSION => {
                for t in cache.tracks {
                    lib.upsert(t);
                }
                log::info!("loaded {} tracks from {}", lib.tracks.len(), path.display());
            }
            Ok(_) => log::info!("library cache format changed; rescanning"),
            Err(e) => log::warn!("ignoring unreadable library cache {}: {e}", path.display()),
        }
        lib
    }

    pub fn save_cache(&self, path: &Path) -> anyhow::Result<()> {
        let cache = CacheFile {
            version: CACHE_VERSION,
            tracks: self
                .tracks
                .iter()
                .filter(|t| !t.transient && !t.missing)
                .cloned()
                .collect(),
        };
        crate::config::write_atomic(path, &serde_json::to_vec(&cache)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn track(path: &str, artist: &str, album: &str, no: u32) -> Track {
        let mut t = Track::placeholder(Path::new(path));
        t.artist = artist.into();
        t.album = album.into();
        t.track_no = Some(no);
        t.duration = Duration::from_secs(100);
        t
    }

    #[test]
    fn upsert_keeps_ids_stable() {
        let mut lib = Library::default();
        let a = lib.upsert(track("/m/a.flac", "A", "X", 1));
        let b = lib.upsert(track("/m/b.flac", "B", "Y", 1));
        let a2 = lib.upsert(track("/m/a.flac", "A2", "X", 1));
        assert_eq!(a, a2);
        assert_ne!(a, b);
        assert_eq!(lib.get(a).unwrap().artist, "A2");
    }

    #[test]
    fn reconcile_marks_missing() {
        let mut lib = Library::default();
        let a = lib.upsert(track("/m/a.flac", "A", "X", 1));
        let b = lib.upsert(track("/m/b.flac", "A", "X", 2));
        let seen: HashSet<PathBuf> = [PathBuf::from("/m/a.flac")].into();
        lib.reconcile(&[PathBuf::from("/m")], &seen);
        assert!(!lib.get(a).unwrap().missing);
        assert!(lib.get(b).unwrap().missing);
        assert_eq!(lib.visible_ids().collect::<Vec<_>>(), vec![a]);
    }

    #[test]
    fn groups_albums_in_track_order() {
        let mut lib = Library::default();
        lib.upsert(track("/m/2.flac", "Band", "Record", 2));
        lib.upsert(track("/m/1.flac", "Band", "Record", 1));
        lib.upsert(track("/m/x.flac", "Other", "Single", 1));
        let albums = lib.albums();
        assert_eq!(albums.len(), 2);
        let record = albums.iter().find(|a| a.title == "Record").unwrap();
        let order: Vec<u32> = record
            .tracks
            .iter()
            .map(|&id| lib.get(id).unwrap().track_no.unwrap())
            .collect();
        assert_eq!(order, vec![1, 2]);
        assert_eq!(record.duration, Duration::from_secs(200));
    }

    #[test]
    fn cache_round_trip_skips_transient() {
        let dir = std::env::temp_dir().join(format!("fader-libcache-{}", std::process::id()));
        let path = dir.join("library.json");
        let mut lib = Library::default();
        lib.upsert(track("/m/a.flac", "A", "X", 1));
        let mut t = track("/tmp/b.mp3", "B", "Y", 1);
        t.transient = true;
        lib.upsert(t);
        lib.save_cache(&path).unwrap();
        let loaded = Library::load_cache(&path);
        assert_eq!(loaded.len_visible(), 1);
        assert!(loaded.id_of(Path::new("/m/a.flac")).is_some());
        let _ = std::fs::remove_dir_all(dir);
    }
}
