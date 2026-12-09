//! Album art: extracted from tags (front cover preferred) or a `cover.jpg`
//! style file next to the track, decoded and downscaled off the UI thread.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::mpsc::{self, Receiver, Sender},
    thread,
};

use egui::{ColorImage, TextureHandle, TextureOptions};
use lofty::{file::TaggedFileExt, picture::PictureType};

const FOLDER_IMAGES: &[&str] = &["cover", "folder", "front", "album", "albumart", "artwork"];
const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "webp", "bmp"];

/// Requested size class. Thumbnails are cheap enough to keep many of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum CoverSize {
    Thumb,
    Large,
}

impl CoverSize {
    fn pixels(self) -> u32 {
        match self {
            Self::Thumb => 192,
            Self::Large => 640,
        }
    }
}

enum Slot {
    Loading,
    Ready(TextureHandle),
    Missing,
}

struct Request {
    path: PathBuf,
    size: CoverSize,
}

struct Response {
    path: PathBuf,
    size: CoverSize,
    image: Option<ColorImage>,
}

/// Caches cover textures by `(track path, size)` and loads misses on a worker.
pub struct CoverCache {
    slots: HashMap<(PathBuf, CoverSize), Slot>,
    tx: Sender<Request>,
    rx: Receiver<Response>,
}

impl CoverCache {
    pub fn new(ctx: egui::Context) -> Self {
        let (req_tx, req_rx) = mpsc::channel::<Request>();
        let (res_tx, res_rx) = mpsc::channel::<Response>();
        thread::Builder::new()
            .name("fader-covers".into())
            .spawn(move || {
                while let Ok(mut req) = req_rx.recv() {
                    // Large covers (now playing) jump ahead of queued thumbnails.
                    let mut backlog: Vec<Request> = req_rx.try_iter().collect();
                    if let Some(i) = backlog.iter().position(|r| r.size == CoverSize::Large) {
                        let large = backlog.remove(i);
                        let displaced = std::mem::replace(&mut req, large);
                        backlog.insert(0, displaced);
                    }
                    for r in std::iter::once(req).chain(backlog) {
                        let image = load_cover(&r.path, r.size.pixels());
                        if res_tx
                            .send(Response {
                                path: r.path,
                                size: r.size,
                                image,
                            })
                            .is_err()
                        {
                            return;
                        }
                        ctx.request_repaint();
                    }
                }
            })
            .expect("failed to spawn cover thread");
        Self {
            slots: HashMap::new(),
            tx: req_tx,
            rx: res_rx,
        }
    }

    /// Uploads finished images. Call once per frame.
    pub fn poll(&mut self, ctx: &egui::Context) {
        for res in self.rx.try_iter() {
            let slot = match res.image {
                Some(img) => Slot::Ready(ctx.load_texture(
                    format!("cover:{}:{:?}", res.path.display(), res.size),
                    img,
                    TextureOptions::LINEAR,
                )),
                None => Slot::Missing,
            };
            self.slots.insert((res.path, res.size), slot);
        }
    }

    /// Returns the texture if loaded; otherwise schedules a load and returns `None`.
    pub fn get(&mut self, track_path: &Path, size: CoverSize) -> Option<TextureHandle> {
        let key = (track_path.to_path_buf(), size);
        match self.slots.get(&key) {
            Some(Slot::Ready(tex)) => Some(tex.clone()),
            Some(Slot::Loading | Slot::Missing) => None,
            None => {
                self.slots.insert(key, Slot::Loading);
                let _ = self.tx.send(Request {
                    path: track_path.to_path_buf(),
                    size,
                });
                None
            }
        }
    }

    pub fn loaded_count(&self) -> usize {
        self.slots
            .values()
            .filter(|s| matches!(s, Slot::Ready(_)))
            .count()
    }
}

fn load_cover(track: &Path, max: u32) -> Option<ColorImage> {
    let bytes = embedded_cover(track).or_else(|| folder_cover(track))?;
    let img = image::load_from_memory(&bytes)
        .map_err(|e| log::debug!("cover for {} not decodable: {e}", track.display()))
        .ok()?;
    let img = if img.width() > max || img.height() > max {
        img.thumbnail(max, max)
    } else {
        img
    };
    let rgba = img.to_rgba8();
    let size = [rgba.width() as usize, rgba.height() as usize];
    Some(ColorImage::from_rgba_unmultiplied(size, rgba.as_raw()))
}

fn embedded_cover(track: &Path) -> Option<Vec<u8>> {
    let tagged = lofty::read_from_path(track).ok()?;
    let pictures: Vec<_> = tagged.tags().iter().flat_map(|t| t.pictures()).collect();
    pictures
        .iter()
        .find(|p| p.pic_type() == PictureType::CoverFront)
        .or_else(|| pictures.first())
        .map(|p| p.data().to_vec())
}

fn folder_cover(track: &Path) -> Option<Vec<u8>> {
    let dir = track.parent()?;
    let mut candidates: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            let ext_ok = p
                .extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| IMAGE_EXTENSIONS.iter().any(|x| x.eq_ignore_ascii_case(e)));
            ext_ok && p.is_file()
        })
        .collect();
    candidates.sort_by_key(|p| {
        let stem = p
            .file_stem()
            .map(|s| s.to_string_lossy().to_lowercase())
            .unwrap_or_default();
        FOLDER_IMAGES
            .iter()
            .position(|n| *n == stem)
            .unwrap_or(FOLDER_IMAGES.len())
    });
    std::fs::read(candidates.first()?).ok()
}
