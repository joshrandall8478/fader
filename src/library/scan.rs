//! Background library scanning.
//!
//! A scan walks the given roots (plus any explicit files), skips files whose
//! size and mtime match the cache, and reads tags for the rest on a small
//! pool of threads. Results stream back over a channel in batches.

use std::{
    collections::{HashMap, HashSet},
    path::{Path, PathBuf},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicUsize, Ordering},
        mpsc::{self, Receiver, Sender},
    },
    thread,
    time::{Duration, Instant, UNIX_EPOCH},
};

use super::{Track, is_audio_file, read_track};

pub enum ScanEvent {
    /// Files found so far / files whose tags have been read so far.
    Progress { discovered: usize, processed: usize },
    /// Newly read or changed tracks.
    Tracks(Vec<Track>),
    /// Files that were unchanged since the last scan.
    Unchanged(Vec<PathBuf>),
    Finished {
        roots: Vec<PathBuf>,
        seen: HashSet<PathBuf>,
        elapsed: Duration,
    },
}

pub struct ScanHandle {
    pub rx: Receiver<ScanEvent>,
    cancel: Arc<AtomicBool>,
    /// `true` if this scan covers the configured library folders (and so may
    /// mark vanished files as missing when it finishes).
    pub is_library_scan: bool,
}

impl ScanHandle {
    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

impl Drop for ScanHandle {
    fn drop(&mut self) {
        self.cancel();
    }
}

/// Recursively lists audio files under `root` (or `root` itself if it is a file),
/// sorted by path.
pub fn collect_audio_files(root: &Path) -> Vec<PathBuf> {
    if root.is_file() {
        return if is_audio_file(root) {
            vec![root.to_path_buf()]
        } else {
            Vec::new()
        };
    }
    let mut files: Vec<PathBuf> = walkdir::WalkDir::new(root)
        .follow_links(true)
        .into_iter()
        .filter_map(Result::ok)
        .filter(|e| e.file_type().is_file() && is_audio_file(e.path()))
        .map(|e| e.into_path())
        .collect();
    files.sort();
    files
}

/// Starts a scan. `on_event` is called (from the scan threads) after every
/// message, typically to request a UI repaint.
pub fn spawn_scan(
    roots: Vec<PathBuf>,
    extra_files: Vec<PathBuf>,
    known: HashMap<PathBuf, (u64, u64)>,
    is_library_scan: bool,
    on_event: impl Fn() + Send + Sync + 'static,
) -> ScanHandle {
    let (tx, rx) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancel2 = cancel.clone();
    let notify: Arc<dyn Fn() + Send + Sync> = Arc::new(on_event);
    thread::Builder::new()
        .name("fader-scan".into())
        .spawn(move || run_scan(roots, extra_files, known, tx, cancel2, notify))
        .expect("failed to spawn scan thread");
    ScanHandle {
        rx,
        cancel,
        is_library_scan,
    }
}

fn run_scan(
    roots: Vec<PathBuf>,
    extra_files: Vec<PathBuf>,
    known: HashMap<PathBuf, (u64, u64)>,
    tx: Sender<ScanEvent>,
    cancel: Arc<AtomicBool>,
    notify: Arc<dyn Fn() + Send + Sync>,
) {
    let started = Instant::now();
    let send = |ev: ScanEvent| {
        let ok = tx.send(ev).is_ok();
        notify();
        ok
    };

    let mut seen = HashSet::new();
    let mut files = Vec::new();
    for root in &roots {
        for f in collect_audio_files(root) {
            if seen.insert(f.clone()) {
                files.push(f);
            }
        }
        if cancel.load(Ordering::Relaxed) {
            return;
        }
    }
    for f in extra_files {
        if seen.insert(f.clone()) {
            files.push(f);
        }
    }
    let discovered = files.len();

    // Split into unchanged and to-read.
    let mut unchanged = Vec::new();
    let mut to_read = Vec::new();
    for f in files {
        match (known.get(&f), fingerprint(&f)) {
            (Some(old), Some(new)) if *old == new => unchanged.push(f),
            _ => to_read.push(f),
        }
    }
    if !unchanged.is_empty() && !send(ScanEvent::Unchanged(unchanged)) {
        return;
    }
    send(ScanEvent::Progress {
        discovered,
        processed: discovered - to_read.len(),
    });

    let processed = AtomicUsize::new(discovered - to_read.len());
    let workers = thread::available_parallelism()
        .map_or(2, |n| n.get())
        .clamp(1, 8);
    let chunk = to_read.len().div_ceil(workers).max(1);
    thread::scope(|s| {
        for part in to_read.chunks(chunk) {
            let tx = tx.clone();
            let (cancel, processed, notify) = (&cancel, &processed, &notify);
            s.spawn(move || {
                let mut batch = Vec::new();
                let mut last_send = Instant::now();
                for path in part {
                    if cancel.load(Ordering::Relaxed) {
                        return;
                    }
                    batch.push(read_track(path));
                    let done = processed.fetch_add(1, Ordering::Relaxed) + 1;
                    if batch.len() >= 64 || last_send.elapsed() > Duration::from_millis(150) {
                        let _ = tx.send(ScanEvent::Tracks(std::mem::take(&mut batch)));
                        let _ = tx.send(ScanEvent::Progress {
                            discovered,
                            processed: done,
                        });
                        notify();
                        last_send = Instant::now();
                    }
                }
                if !batch.is_empty() {
                    let _ = tx.send(ScanEvent::Tracks(batch));
                    notify();
                }
            });
        }
    });

    if !cancel.load(Ordering::Relaxed) {
        send(ScanEvent::Finished {
            roots,
            seen,
            elapsed: started.elapsed(),
        });
    }
}

fn fingerprint(path: &Path) -> Option<(u64, u64)> {
    let meta = std::fs::metadata(path).ok()?;
    let mtime = meta
        .modified()
        .ok()?
        .duration_since(UNIX_EPOCH)
        .ok()?
        .as_secs();
    Some((mtime, meta.len()))
}
