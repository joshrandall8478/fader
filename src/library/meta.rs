//! Reading tags and stream properties with `lofty`.

use std::{path::Path, time::UNIX_EPOCH};

use lofty::{
    file::{AudioFile, TaggedFileExt},
    tag::{Accessor, ItemKey},
};

use super::Track;

/// File extensions Fader will try to play. Decoding is done by symphonia.
pub const AUDIO_EXTENSIONS: &[&str] = &[
    "mp3", "flac", "ogg", "oga", "wav", "wave", "m4a", "m4b", "mp4", "aac", "aif", "aiff", "aifc",
    "caf", "mka",
];

pub fn is_audio_file(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .is_some_and(|e| AUDIO_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)))
}

/// Reads everything Fader needs to know about a file. Never fails: files with
/// unreadable tags fall back to file-name based information.
pub fn read_track(path: &Path) -> Track {
    let mut t = Track::placeholder(path);
    if let Ok(meta) = std::fs::metadata(path) {
        t.size = meta.len();
        t.mtime = meta
            .modified()
            .ok()
            .and_then(|m| m.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs());
    }

    let tagged = match lofty::read_from_path(path) {
        Ok(f) => f,
        Err(e) => {
            log::debug!("no tags for {}: {e}", path.display());
            return t;
        }
    };

    let props = tagged.properties();
    t.duration = props.duration();
    t.sample_rate = props.sample_rate();
    t.bit_depth = props.bit_depth();
    t.channels = props.channels();
    t.bitrate_kbps = props.audio_bitrate().or(props.overall_bitrate());

    if let Some(tag) = tagged.primary_tag().or_else(|| tagged.first_tag()) {
        let clean = |s: Option<std::borrow::Cow<'_, str>>| {
            s.map(|s| s.trim().to_owned()).filter(|s| !s.is_empty())
        };
        if let Some(title) = clean(tag.title()) {
            t.title = title;
        }
        t.artist = clean(tag.artist()).unwrap_or_default();
        t.album = clean(tag.album()).unwrap_or_default();
        t.genre = clean(tag.genre());
        t.album_artist = tag
            .get_string(ItemKey::AlbumArtist)
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty());
        t.track_no = tag.track();
        t.disc_no = tag.disk();
        t.year = tag.date().map(|d| d.year).filter(|y| *y > 0);
    }
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognises_extensions_case_insensitively() {
        assert!(is_audio_file(Path::new("/a/b.FLAC")));
        assert!(is_audio_file(Path::new("song.mp3")));
        assert!(!is_audio_file(Path::new("cover.jpg")));
        assert!(!is_audio_file(Path::new("noext")));
    }

    #[test]
    fn unreadable_files_get_placeholder_metadata() {
        let t = read_track(Path::new("/definitely/not/here/My Song.mp3"));
        assert_eq!(t.title, "My Song");
        assert_eq!(t.display_artist(), "Unknown Artist");
    }
}
