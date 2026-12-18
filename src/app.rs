//! Application state and the command dispatcher.
//!
//! The UI never mutates playback state directly. Widgets push a [`Command`]
//! (as do keyboard shortcuts, media keys and drag-and-drop), and
//! [`FaderApp::dispatch`] applies them in one place at the end of the frame.
//! That keeps behaviour consistent and makes it easy to find "what happens
//! when X is pressed".

use std::{
    collections::VecDeque,
    path::{Path, PathBuf},
    sync::{
        Arc,
        mpsc::{self, Receiver},
    },
    time::{Duration, Instant},
};

use egui::{Context, ThemePreference};

use crate::{
    audio::{AudioEngine, PlaybackState},
    config::{Appearance, Config, Paths},
    covers::CoverCache,
    library::{self, Album, Library, ScanEvent, ScanHandle, Track, TrackId},
    media_controls::{MediaRequest, MediaSession, NowPlaying},
    queue::Queue,
    theme::{Theme, ThemeMode, ThemeRegistry},
    util::SearchQuery,
    visualizer::Analyzer,
};

/// Everything the user can ask Fader to do.
#[derive(Clone, Debug, PartialEq)]
pub enum Command {
    TogglePlay,
    Play,
    Pause,
    Stop,
    Next,
    Previous,
    /// Replace the queue with `tracks` and start at `tracks[start]`.
    PlayList {
        tracks: Vec<TrackId>,
        start: usize,
    },
    /// Jump to a position in the queue's play order.
    JumpTo(usize),
    PlayNext(Vec<TrackId>),
    Enqueue(Vec<TrackId>),
    RemoveFromQueue(usize),
    ClearQueue,
    SeekTo(f32),
    SeekBy(f32),
    SetVolume(f32),
    VolumeBy(f32),
    ToggleMute,
    ToggleShuffle,
    CycleRepeat,
    ToggleVisualizer,
    CycleVisualizer,
    ToggleNowPlaying,
    ToggleAppearance,
    Navigate(View),
    OpenAlbum {
        artist: String,
        title: String,
    },
    OpenArtist(String),
    FocusSearch,
    OpenSettings,
    ToggleDev,
    ToggleShortcuts,
    PickFolder,
    PickFiles,
    AddFolder(PathBuf),
    RemoveFolder(PathBuf),
    Rescan,
    OpenPaths(Vec<PathBuf>),
    ReconnectAudio,
    Reveal(PathBuf),
    CopyText(String),
    Quit,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Songs,
    Albums,
    Artists,
    Queue,
    Visualizer,
}

impl View {
    pub const ALL: [Self; 5] = [
        Self::Songs,
        Self::Albums,
        Self::Artists,
        Self::Queue,
        Self::Visualizer,
    ];

    pub fn label(self) -> &'static str {
        match self {
            Self::Songs => "Songs",
            Self::Albums => "Albums",
            Self::Artists => "Artists",
            Self::Queue => "Queue",
            Self::Visualizer => "Visualizer",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Library,
    Title,
    Artist,
    Album,
    Duration,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sort {
    pub key: SortKey,
    pub descending: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SettingsTab {
    #[default]
    Appearance,
    Library,
    Visualizer,
    Shortcuts,
    Advanced,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToastKind {
    Info,
    Error,
}

pub struct Toast {
    pub text: String,
    pub kind: ToastKind,
    pub created: Instant,
}

impl Toast {
    pub fn lifetime(&self) -> Duration {
        match self.kind {
            ToastKind::Info => Duration::from_secs(4),
            ToastKind::Error => Duration::from_secs(8),
        }
    }
}

/// An in-progress edit of a theme (Settings → Appearance → Customize).
pub struct ThemeEditor {
    pub draft: Theme,
}

/// Rolling frame timing for the developer panel.
#[derive(Default)]
pub struct FrameStats {
    pub frame_times: VecDeque<f32>,
    last: Option<Instant>,
}

impl FrameStats {
    fn tick(&mut self) {
        let now = Instant::now();
        if let Some(last) = self.last.replace(now) {
            self.frame_times.push_back((now - last).as_secs_f32());
            if self.frame_times.len() > 120 {
                self.frame_times.pop_front();
            }
        }
    }

    pub fn average_ms(&self) -> f32 {
        if self.frame_times.is_empty() {
            return 0.0;
        }
        self.frame_times.iter().sum::<f32>() / self.frame_times.len() as f32 * 1000.0
    }
}

/// Filtered/sorted views of the library, recomputed only when inputs change.
#[derive(Default)]
pub struct ViewCache {
    key: Option<(u64, String, Option<Sort>)>,
    pub songs: Arc<Vec<TrackId>>,
    groups_gen: Option<(u64, String)>,
    pub albums: Arc<Vec<Album>>,
    pub artists: Arc<Vec<(String, Vec<TrackId>)>>,
}

/// Mirrors the keyboard handling in [`FaderApp::handle_keys`]; shown in the help window.
pub const SHORTCUTS: &[(&str, &str)] = &[
    ("Space", "Play / pause"),
    ("N", "Next track"),
    ("P", "Previous track"),
    ("Left / Right", "Seek 5 seconds"),
    ("Shift + Left / Right", "Previous / next track"),
    ("Up / Down", "Volume"),
    ("M", "Mute"),
    ("S", "Shuffle"),
    ("R", "Cycle repeat mode"),
    ("V", "Next visualizer style"),
    ("Shift + V", "Visualizers on / off"),
    ("F", "Full-size visualizer"),
    ("T", "Toggle light / dark"),
    ("1 … 5", "Songs, Albums, Artists, Queue, Visualizer"),
    ("/  or  Cmd/Ctrl + F", "Search"),
    ("Cmd/Ctrl + O", "Add a music folder"),
    ("Cmd/Ctrl + ,", "Settings"),
    ("Cmd/Ctrl + + / -", "Zoom in / out"),
    ("F12", "Developer panel"),
    ("?", "This list"),
    ("Esc", "Close dialog / go back"),
];

pub struct FaderApp {
    pub paths: Paths,
    pub config: Config,
    config_dirty: Option<Instant>,
    /// Set when config.toml failed to parse; we never overwrite it then.
    pub config_error: Option<String>,

    pub themes: ThemeRegistry,
    /// The theme in effect this frame (light or dark, per the OS/appearance).
    pub theme: Theme,
    pub theme_editor: Option<ThemeEditor>,
    styles_dirty: bool,

    pub engine: AudioEngine,
    pub library: Library,
    library_dirty: bool,
    pub queue: Queue,
    pub analyzer: Analyzer,
    pub covers: CoverCache,
    media: Option<MediaSession>,

    scan: Option<ScanHandle>,
    pub scan_progress: Option<(usize, usize)>,
    pub last_scan: Option<Duration>,
    /// Paths opened from the CLI or drag-and-drop, played once their scan finishes.
    play_after_scan: Option<Vec<PathBuf>>,
    dialog: Option<Receiver<Vec<PathBuf>>>,
    dialog_is_folder: bool,
    /// Handle used to wake the UI from background threads.
    ctx: Context,

    pub view: View,
    pub open_album: Option<(String, String)>,
    pub open_artist: Option<String>,
    pub search: String,
    pub sort: Sort,
    pub cache: ViewCache,
    pub selected: Option<TrackId>,
    pub scroll_to_playing: bool,

    pub show_settings: bool,
    pub settings_tab: SettingsTab,
    pub show_dev: bool,
    pub show_shortcuts: bool,
    pub focus_search: bool,
    pub new_folder_text: String,

    pub toasts: Vec<Toast>,
    pending: Vec<Command>,
    pub stats: FrameStats,
    last_title: String,
}

impl FaderApp {
    pub fn new(
        cc: &eframe::CreationContext<'_>,
        paths: Paths,
        config: anyhow::Result<Config>,
        open: Vec<PathBuf>,
    ) -> Self {
        let ctx = cc.egui_ctx.clone();
        let (config, config_error) = match config {
            Ok(c) => (c, None),
            Err(e) => (Config::default(), Some(format!("{e:#}"))),
        };
        if let Err(e) = paths.ensure() {
            log::warn!("could not create config/cache directories: {e}");
        }

        let themes = ThemeRegistry::load(&paths.themes_dir);
        let theme = themes.resolve(&config.dark_theme, ThemeMode::Dark).clone();
        let library = Library::load_cache(&paths.library_cache());
        let engine = AudioEngine::new(config.volume, config.muted);
        let queue = Queue::new(config.shuffle, config.repeat);
        let media = MediaSession::new(ctx.clone());

        let mut app = Self {
            covers: CoverCache::new(ctx.clone()),
            paths,
            config_dirty: None,
            config_error,
            themes,
            theme,
            theme_editor: None,
            styles_dirty: true,
            engine,
            library,
            library_dirty: false,
            queue,
            analyzer: Analyzer::new(),
            media,
            scan: None,
            scan_progress: None,
            last_scan: None,
            play_after_scan: None,
            dialog: None,
            dialog_is_folder: false,
            ctx: ctx.clone(),
            view: View::Songs,
            open_album: None,
            open_artist: None,
            search: String::new(),
            sort: Sort {
                key: SortKey::Library,
                descending: false,
            },
            cache: ViewCache::default(),
            selected: None,
            scroll_to_playing: false,
            show_settings: false,
            settings_tab: SettingsTab::default(),
            show_dev: false,
            show_shortcuts: false,
            focus_search: false,
            new_folder_text: String::new(),
            toasts: Vec::new(),
            pending: Vec::new(),
            stats: FrameStats::default(),
            last_title: String::new(),
            config,
        };

        ctx.set_zoom_factor(app.config.ui_scale);
        if let Some(err) = app.config_error.clone() {
            app.toast_error(format!(
                "{err}\nUsing defaults; your file will not be overwritten."
            ));
        }
        if let Some(err) = app.engine.output_error().map(str::to_owned) {
            app.toast_error(format!("No audio output: {err}"));
        }
        if app.config.scan_on_startup && !app.config.library_folders.is_empty() {
            app.start_library_scan(&ctx);
        }
        if !open.is_empty() {
            app.pending.push(Command::OpenPaths(open));
        }
        app
    }

    pub fn push(&mut self, cmd: Command) {
        self.pending.push(cmd);
    }

    pub fn toast(&mut self, text: impl Into<String>) {
        self.toasts.push(Toast {
            text: text.into(),
            kind: ToastKind::Info,
            created: Instant::now(),
        });
    }

    pub fn toast_error(&mut self, text: impl Into<String>) {
        let text = text.into();
        log::error!("{text}");
        self.toasts.push(Toast {
            text,
            kind: ToastKind::Error,
            created: Instant::now(),
        });
    }

    pub fn mark_config_dirty(&mut self) {
        self.config_dirty.get_or_insert_with(Instant::now);
    }

    pub fn current_track(&self) -> Option<(TrackId, &Track)> {
        let path = &self.engine.loaded()?.path;
        let id = self.library.id_of(path)?;
        Some((id, self.library.get(id)?))
    }

    pub fn is_scanning(&self) -> bool {
        self.scan.is_some()
    }

    /// Is a visualizer on screen this frame?
    pub fn visualizer_visible(&self) -> bool {
        self.config.visualizer.enabled
            && (self.view == View::Visualizer || self.config.show_now_playing)
    }

    // ---------------------------------------------------------------- frame

    /// Non-UI per-frame work: background results, end-of-track, OS media keys.
    pub fn logic(&mut self, ctx: &Context) {
        self.stats.tick();
        self.poll_scan();
        self.covers.poll(ctx);
        self.poll_dialog();

        if self.themes.poll() {
            self.styles_dirty = true;
            if !self.themes.errors.is_empty() {
                let n = self.themes.errors.len();
                self.toast_error(format!(
                    "{n} theme file(s) have errors — see Settings → Appearance"
                ));
            }
        }
        // Keep the config in sync with keyboard zoom (Cmd/Ctrl +/-).
        let zoom = ctx.zoom_factor();
        if (zoom - self.config.ui_scale).abs() > 0.001 {
            self.config.ui_scale = zoom;
            self.mark_config_dirty();
        }
        self.apply_theme(ctx);

        if self.engine.is_finished() {
            self.advance(true);
        }
        if let Some(err) = self.engine.take_device_error() {
            self.toast_error(format!(
                "Audio device error: {err}. Try Settings → Advanced → Reconnect."
            ));
        }

        let requests = self
            .media
            .as_mut()
            .map(MediaSession::poll)
            .unwrap_or_default();
        for req in requests {
            let cmd = match req {
                MediaRequest::Play => Command::Play,
                MediaRequest::Pause => Command::Pause,
                MediaRequest::Toggle => Command::TogglePlay,
                MediaRequest::Next => Command::Next,
                MediaRequest::Previous => Command::Previous,
                MediaRequest::Stop => Command::Stop,
                MediaRequest::SeekBy(s) => Command::SeekBy(s),
                MediaRequest::SetPosition(d) => Command::SeekTo(d.as_secs_f32()),
                MediaRequest::SetVolume(v) => Command::SetVolume(v),
                MediaRequest::Raise => {
                    ctx.send_viewport_cmd(egui::ViewportCommand::Focus);
                    continue;
                }
                MediaRequest::Quit => Command::Quit,
            };
            self.pending.push(cmd);
        }

        if self.visualizer_visible() {
            let dt = ctx.input(|i| i.unstable_dt);
            self.analyzer
                .update(self.engine.tap(), &self.config.visualizer, dt);
        }
        self.refresh_view_cache();
    }

    /// Applies queued commands, persists state and schedules the next repaint.
    pub fn end_frame(&mut self, ctx: &Context) {
        for cmd in std::mem::take(&mut self.pending) {
            self.dispatch(ctx, cmd);
        }

        self.toasts.retain(|t| t.created.elapsed() < t.lifetime());
        self.update_media_session();
        self.update_window_title(ctx);

        if let Some(since) = self.config_dirty
            && since.elapsed() > Duration::from_millis(800)
        {
            self.save_config();
        }

        // Repaint only as often as needed: continuous while a visualizer is
        // animating, a few times a second for the clock, otherwise idle.
        let playing = self.engine.state() == PlaybackState::Playing;
        if self.visualizer_visible() && (playing || !self.analyzer.is_settled()) {
            ctx.request_repaint();
        } else if playing
            || self.is_scanning()
            || !self.toasts.is_empty()
            || self.config_dirty.is_some()
        {
            ctx.request_repaint_after(Duration::from_millis(250));
        } else {
            // Slow tick so theme files edited on disk are picked up.
            ctx.request_repaint_after(Duration::from_secs(1));
        }
    }

    fn apply_theme(&mut self, ctx: &Context) {
        let mode: ThemeMode = ctx.theme().into();
        let light_name = self.config.light_theme.clone();
        let dark_name = self.config.dark_theme.clone();
        let mut light = self.themes.resolve(&light_name, ThemeMode::Light).clone();
        let mut dark = self.themes.resolve(&dark_name, ThemeMode::Dark).clone();
        if let Some(accent) = self.config.accent {
            light.apply_accent(accent);
            dark.apply_accent(accent);
        }
        // Preview the raw draft so its own accent remains editable.
        if let Some(editor) = &self.theme_editor {
            match editor.draft.mode {
                ThemeMode::Light => light = editor.draft.clone(),
                ThemeMode::Dark => dark = editor.draft.clone(),
            }
        }
        let active = if mode.is_dark() { &dark } else { &light };
        if self.styles_dirty || *active != self.theme {
            ctx.set_style_of(
                egui::Theme::Light,
                light.style(&ctx.style_of(egui::Theme::Light)),
            );
            ctx.set_style_of(
                egui::Theme::Dark,
                dark.style(&ctx.style_of(egui::Theme::Dark)),
            );
            ctx.set_theme(match self.config.appearance {
                Appearance::System => ThemePreference::System,
                Appearance::Light => ThemePreference::Light,
                Appearance::Dark => ThemePreference::Dark,
            });
            self.styles_dirty = false;
        }
        self.theme = active.clone();
    }

    pub fn restyle(&mut self) {
        self.styles_dirty = true;
    }

    fn refresh_view_cache(&mut self) {
        let generation = self.library.generation();
        let search = self.search.trim().to_lowercase();
        let sort = (self.view == View::Songs).then_some(self.sort);
        let key = (generation, search.clone(), sort);
        if self.cache.key.as_ref() != Some(&key) {
            let query = SearchQuery::new(&search);
            let mut ids = self.library.sorted_ids();
            if !query.is_empty() {
                ids.retain(|&id| query.matches(self.library.get(id).map_or("", |t| &t.search_key)));
            }
            if let Some(sort) = sort
                && sort.key != SortKey::Library
            {
                let lib = &self.library;
                let t = |id: TrackId| lib.get(id).expect("visible id");
                match sort.key {
                    SortKey::Title => ids.sort_by_cached_key(|&id| t(id).title.to_lowercase()),
                    SortKey::Artist => {
                        ids.sort_by_cached_key(|&id| t(id).display_artist().to_lowercase())
                    }
                    SortKey::Album => {
                        ids.sort_by_cached_key(|&id| t(id).display_album().to_lowercase())
                    }
                    SortKey::Duration => ids.sort_by_key(|&id| t(id).duration),
                    SortKey::Library => {}
                }
            }
            if sort.is_some_and(|s| s.descending) {
                ids.reverse();
            }
            self.cache.songs = Arc::new(ids);
            self.cache.key = Some(key);
        }

        let groups_key = (generation, search);
        if self.cache.groups_gen.as_ref() != Some(&groups_key) {
            let query = SearchQuery::new(&groups_key.1);
            let mut albums = self.library.albums();
            let mut artists = self.library.artists();
            if !query.is_empty() {
                albums.retain(|a| {
                    query.matches(&format!("{}\u{1}{}", a.title, a.artist).to_lowercase())
                });
                artists.retain(|(name, _)| query.matches(&name.to_lowercase()));
            }
            self.cache.albums = Arc::new(albums);
            self.cache.artists = Arc::new(artists);
            self.cache.groups_gen = Some(groups_key);
        }
    }

    // ------------------------------------------------------------ commands

    pub fn dispatch(&mut self, ctx: &Context, cmd: Command) {
        log::debug!("command: {cmd:?}");
        match cmd {
            Command::TogglePlay => match self.engine.state() {
                PlaybackState::Playing => self.engine.pause(),
                PlaybackState::Paused => self.engine.play(),
                PlaybackState::Stopped => {
                    if self.queue.current().is_some() {
                        self.play_current();
                    } else {
                        let all: Vec<TrackId> = self.cache.songs.as_ref().clone();
                        let start = self
                            .selected
                            .and_then(|s| all.iter().position(|&i| i == s))
                            .unwrap_or(0);
                        self.play_list(all, start);
                    }
                }
            },
            Command::Play => match self.engine.state() {
                PlaybackState::Paused => self.engine.play(),
                PlaybackState::Stopped => self.dispatch(ctx, Command::TogglePlay),
                PlaybackState::Playing => {}
            },
            Command::Pause => self.engine.pause(),
            Command::Stop => self.engine.stop(),
            Command::Next => self.advance(false),
            Command::Previous => {
                if self.engine.position() > Duration::from_secs(3) {
                    self.seek(0.0);
                } else if self.queue.previous().is_some() {
                    self.play_current();
                }
            }
            Command::PlayList { tracks, start } => self.play_list(tracks, start),
            Command::JumpTo(pos) => {
                if self.queue.jump_to(pos).is_some() {
                    self.play_current();
                }
            }
            Command::PlayNext(ids) => {
                let n = ids.len();
                self.queue.play_next(&ids);
                self.toast(format!("Playing next: {}", crate::util::plural(n, "track")));
            }
            Command::Enqueue(ids) => {
                let n = ids.len();
                self.queue.append(&ids);
                self.toast(format!(
                    "Added {} to the queue",
                    crate::util::plural(n, "track")
                ));
            }
            Command::RemoveFromQueue(pos) => self.queue.remove(pos),
            Command::ClearQueue => {
                self.queue.clear();
                self.engine.stop();
            }
            Command::SeekTo(secs) => self.seek(secs),
            Command::SeekBy(delta) => {
                let target = (self.engine.position().as_secs_f32() + delta).max(0.0);
                self.seek(target);
            }
            Command::SetVolume(v) => self.set_volume(v),
            Command::VolumeBy(d) => self.set_volume(self.config.volume + d),
            Command::ToggleMute => {
                self.config.muted = !self.config.muted;
                self.engine.set_muted(self.config.muted);
                self.mark_config_dirty();
            }
            Command::ToggleShuffle => {
                self.config.shuffle = !self.config.shuffle;
                self.queue.set_shuffle(self.config.shuffle);
                self.mark_config_dirty();
            }
            Command::CycleRepeat => {
                self.config.repeat = self.config.repeat.cycle();
                self.queue.set_repeat(self.config.repeat);
                self.mark_config_dirty();
            }
            Command::ToggleVisualizer => {
                self.config.visualizer.enabled = !self.config.visualizer.enabled;
                self.mark_config_dirty();
            }
            Command::CycleVisualizer => {
                self.config.visualizer.kind = self.config.visualizer.kind.next();
                self.config.visualizer.enabled = true;
                self.mark_config_dirty();
            }
            Command::ToggleNowPlaying => {
                self.config.show_now_playing = !self.config.show_now_playing;
                self.mark_config_dirty();
            }
            Command::ToggleAppearance => {
                let dark_now = ctx.theme() == egui::Theme::Dark;
                self.config.appearance = if dark_now {
                    Appearance::Light
                } else {
                    Appearance::Dark
                };
                self.styles_dirty = true;
                self.mark_config_dirty();
            }
            Command::Navigate(view) => {
                if self.view == view {
                    self.open_album = None;
                }
                self.view = view;
            }
            Command::OpenAlbum { artist, title } => {
                self.view = View::Albums;
                self.open_album = Some((artist, title));
            }
            Command::OpenArtist(name) => {
                self.view = View::Artists;
                self.open_artist = Some(name);
            }
            Command::FocusSearch => {
                if matches!(self.view, View::Queue | View::Visualizer) {
                    self.view = View::Songs;
                }
                self.focus_search = true;
            }
            Command::OpenSettings => self.show_settings = !self.show_settings,
            Command::ToggleDev => self.show_dev = !self.show_dev,
            Command::ToggleShortcuts => self.show_shortcuts = !self.show_shortcuts,
            Command::PickFolder => self.open_dialog(true),
            Command::PickFiles => self.open_dialog(false),
            Command::AddFolder(path) => self.add_folder(ctx, path),
            Command::RemoveFolder(path) => {
                self.config.library_folders.retain(|p| p != &path);
                self.mark_config_dirty();
                self.start_library_scan(ctx);
            }
            Command::Rescan => self.start_library_scan(ctx),
            Command::OpenPaths(paths) => self.open_paths(ctx, paths),
            Command::ReconnectAudio => match self.engine.reconnect() {
                Ok(()) => self.toast("Audio output reconnected"),
                Err(e) => self.toast_error(format!("{e:#}")),
            },
            Command::Reveal(path) => {
                let dir = if path.is_dir() {
                    path
                } else {
                    path.parent().map(Path::to_path_buf).unwrap_or(path)
                };
                ctx.open_url(egui::OpenUrl::new_tab(format!("file://{}", dir.display())));
            }
            Command::CopyText(text) => {
                ctx.copy_text(text);
                self.toast("Copied to clipboard");
            }
            Command::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
        }
    }

    fn play_list(&mut self, tracks: Vec<TrackId>, start: usize) {
        if self.queue.set(tracks, start).is_some() {
            self.play_current();
        }
    }

    /// Loads and plays the queue's current track, skipping unplayable files.
    fn play_current(&mut self) {
        for _ in 0..8 {
            let Some(id) = self.queue.current() else {
                return;
            };
            let Some(track) = self.library.get(id) else {
                return;
            };
            let path = track.path.clone();
            match self.engine.load(&path, false) {
                Ok(()) => {
                    self.selected = Some(id);
                    self.scroll_to_playing = true;
                    return;
                }
                Err(e) => {
                    self.toast_error(format!("{e:#}"));
                    if self.engine.output_error().is_some() || self.queue.next(false).is_none() {
                        self.engine.stop();
                        return;
                    }
                }
            }
        }
    }

    fn advance(&mut self, auto: bool) {
        match self.queue.next(auto) {
            Some(_) => self.play_current(),
            None => self.engine.stop(),
        }
    }

    fn seek(&mut self, secs: f32) {
        if let Err(e) = self.engine.seek(Duration::from_secs_f32(secs.max(0.0))) {
            self.toast_error(format!("{e:#}"));
        }
    }

    fn set_volume(&mut self, v: f32) {
        self.config.volume = v.clamp(0.0, 1.0);
        if self.config.muted && v > 0.0 {
            self.config.muted = false;
            self.engine.set_muted(false);
        }
        self.engine.set_volume(self.config.volume);
        if let Some(m) = &mut self.media {
            m.set_volume(self.config.volume);
        }
        self.mark_config_dirty();
    }

    // ------------------------------------------------------------- library

    fn add_folder(&mut self, ctx: &Context, path: PathBuf) {
        let path = std::fs::canonicalize(&path).unwrap_or(path);
        if !path.is_dir() {
            self.toast_error(format!("Not a folder: {}", path.display()));
            return;
        }
        if !self.config.library_folders.contains(&path) {
            self.config.library_folders.push(path.clone());
            self.mark_config_dirty();
        }
        self.toast(format!("Scanning {}", path.display()));
        self.start_library_scan(ctx);
    }

    pub fn start_library_scan(&mut self, ctx: &Context) {
        let ctx = ctx.clone();
        self.scan_progress = Some((0, 0));
        self.scan = Some(library::spawn_scan(
            self.config.library_folders.clone(),
            Vec::new(),
            self.library.fingerprints(),
            true,
            move || ctx.request_repaint(),
        ));
    }

    /// Plays files/folders given on the command line or dropped on the window.
    fn open_paths(&mut self, ctx: &Context, paths: Vec<PathBuf>) {
        let files: Vec<PathBuf> = paths
            .iter()
            .flat_map(|p| library::collect_audio_files(p))
            .map(|p| std::fs::canonicalize(&p).unwrap_or(p))
            .collect();
        if files.is_empty() {
            self.toast_error("Nothing playable in what was opened");
            return;
        }
        // Add placeholders immediately so playback can start; tags fill in shortly.
        let ids: Vec<TrackId> = files
            .iter()
            .map(|f| match self.library.id_of(f) {
                Some(id) => id,
                None => {
                    let mut t = Track::placeholder(f);
                    t.transient = true;
                    self.library.upsert(t)
                }
            })
            .collect();
        self.play_list(ids, 0);
        self.view = View::Queue;

        if self.scan.is_none() {
            let ctx = ctx.clone();
            self.scan = Some(library::spawn_scan(
                Vec::new(),
                files,
                Default::default(),
                false,
                move || ctx.request_repaint(),
            ));
        } else {
            // A library scan is running; read tags after it.
            self.play_after_scan = Some(files);
        }
    }

    fn poll_scan(&mut self) {
        let Some(scan) = &self.scan else { return };
        let is_library_scan = scan.is_library_scan;
        let events: Vec<ScanEvent> = scan.rx.try_iter().collect();
        let mut finished = false;
        for ev in events {
            match ev {
                ScanEvent::Progress {
                    discovered,
                    processed,
                } => {
                    self.scan_progress = Some((processed, discovered));
                }
                ScanEvent::Tracks(tracks) => {
                    for mut t in tracks {
                        t.transient = !is_library_scan;
                        self.library.upsert(t);
                    }
                    self.library_dirty |= is_library_scan;
                }
                ScanEvent::Unchanged(paths) => {
                    for p in paths {
                        self.library.mark_present(&p);
                    }
                }
                ScanEvent::Finished {
                    roots,
                    seen,
                    elapsed,
                } => {
                    if is_library_scan {
                        self.library.reconcile(&roots, &seen);
                        self.library_dirty = true;
                        self.last_scan = Some(elapsed);
                        log::info!("library scan: {} files in {elapsed:.2?}", seen.len());
                    }
                    finished = true;
                }
            }
        }
        if finished {
            self.scan = None;
            self.scan_progress = None;
            if self.library_dirty {
                if let Err(e) = self.library.save_cache(&self.paths.library_cache()) {
                    log::warn!("could not save library cache: {e:#}");
                }
                self.library_dirty = false;
            }
            if let Some(files) = self.play_after_scan.take() {
                let notify = self.ctx.clone();
                self.scan = Some(library::spawn_scan(
                    Vec::new(),
                    files,
                    Default::default(),
                    false,
                    move || notify.request_repaint(),
                ));
            }
        }
    }

    fn open_dialog(&mut self, folder: bool) {
        let (tx, rx) = mpsc::channel();
        let run = move || {
            let picked: Vec<PathBuf> = if folder {
                rfd::FileDialog::new()
                    .set_title("Add a music folder")
                    .pick_folder()
                    .into_iter()
                    .collect()
            } else {
                rfd::FileDialog::new()
                    .set_title("Open audio files")
                    .add_filter("Audio", library::AUDIO_EXTENSIONS)
                    .pick_files()
                    .unwrap_or_default()
            };
            let _ = tx.send(picked);
        };
        // macOS requires dialogs on the main thread; elsewhere keep the UI responsive.
        if cfg!(target_os = "macos") {
            run();
        } else {
            std::thread::spawn(run);
        }
        self.dialog = Some(rx);
        self.dialog_is_folder = folder;
    }

    fn poll_dialog(&mut self) {
        let Some(rx) = &self.dialog else { return };
        match rx.try_recv() {
            Ok(paths) => {
                self.dialog = None;
                if paths.is_empty() {
                    return;
                }
                if self.dialog_is_folder {
                    for p in paths {
                        self.pending.push(Command::AddFolder(p));
                    }
                } else {
                    self.pending.push(Command::OpenPaths(paths));
                }
            }
            Err(mpsc::TryRecvError::Empty) => {}
            Err(mpsc::TryRecvError::Disconnected) => self.dialog = None,
        }
    }

    // ------------------------------------------------------- persistence

    fn save_config(&mut self) {
        self.config_dirty = None;
        if self.config_error.is_some() {
            return;
        }
        self.config.sanitize();
        if let Err(e) = self.config.save(&self.paths.config_file) {
            self.toast_error(format!("Could not save settings: {e:#}"));
        }
    }

    pub fn on_exit(&mut self) {
        if self.config_dirty.is_some() {
            self.save_config();
        }
        if self.library_dirty {
            let _ = self.library.save_cache(&self.paths.library_cache());
        }
    }

    // ------------------------------------------------------------ outside

    fn update_media_session(&mut self) {
        let Some(media) = &mut self.media else { return };
        let state = self.engine.state();
        let now = match self
            .engine
            .loaded()
            .and_then(|l| self.library.id_of(&l.path))
            .and_then(|id| self.library.get(id))
        {
            Some(t) => NowPlaying {
                title: t.title.clone(),
                artist: t.display_artist().to_owned(),
                album: t.display_album().to_owned(),
                duration: self
                    .engine
                    .loaded()
                    .and_then(|l| l.duration)
                    .or(Some(t.duration)),
                playing: state == PlaybackState::Playing,
                paused: state == PlaybackState::Paused,
                position_secs: self.engine.position().as_secs(),
            },
            None => NowPlaying::default(),
        };
        media.update(&now);
    }

    fn update_window_title(&mut self, ctx: &Context) {
        let title = match self.current_track() {
            Some((_, t)) if self.engine.state() != PlaybackState::Stopped => {
                format!("{} — {} · Fader", t.title, t.display_artist())
            }
            _ => "Fader".to_owned(),
        };
        if title != self.last_title {
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title.clone()));
            self.last_title = title;
        }
    }

    // ------------------------------------------------------------ input

    pub fn handle_keys(&mut self, ctx: &Context) {
        use egui::{Key, KeyboardShortcut, Modifiers};
        let mut cmds = Vec::new();
        ctx.input_mut(|i| {
            let cmd = |i: &mut egui::InputState, key| {
                i.consume_shortcut(&KeyboardShortcut::new(Modifiers::COMMAND, key))
            };
            if cmd(i, Key::F) {
                cmds.push(Command::FocusSearch);
            }
            if cmd(i, Key::Comma) {
                cmds.push(Command::OpenSettings);
            }
            if cmd(i, Key::O) {
                cmds.push(Command::PickFolder);
            }
            if cmd(i, Key::Q) {
                cmds.push(Command::Quit);
            }
            if i.consume_key(Modifiers::NONE, Key::F12) {
                cmds.push(Command::ToggleDev);
            }
        });

        if ctx.egui_wants_keyboard_input() {
            if ctx.input(|i| i.key_pressed(Key::Escape)) {
                self.search.clear();
                ctx.memory_mut(|m| m.stop_text_input());
            }
            self.pending.extend(cmds);
            return;
        }

        ctx.input_mut(|i| {
            let mut key = |m: Modifiers, k: Key, c: Command| {
                if i.consume_key(m, k) {
                    cmds.push(c);
                }
            };
            use Command as C;
            key(Modifiers::SHIFT, Key::ArrowRight, C::Next);
            key(Modifiers::SHIFT, Key::ArrowLeft, C::Previous);
            key(Modifiers::SHIFT, Key::V, C::ToggleVisualizer);
            key(Modifiers::NONE, Key::Space, C::TogglePlay);
            key(Modifiers::NONE, Key::N, C::Next);
            key(Modifiers::NONE, Key::P, C::Previous);
            key(Modifiers::NONE, Key::ArrowRight, C::SeekBy(5.0));
            key(Modifiers::NONE, Key::ArrowLeft, C::SeekBy(-5.0));
            key(Modifiers::NONE, Key::ArrowUp, C::VolumeBy(0.05));
            key(Modifiers::NONE, Key::ArrowDown, C::VolumeBy(-0.05));
            key(Modifiers::NONE, Key::M, C::ToggleMute);
            key(Modifiers::NONE, Key::S, C::ToggleShuffle);
            key(Modifiers::NONE, Key::R, C::CycleRepeat);
            key(Modifiers::NONE, Key::V, C::CycleVisualizer);
            key(Modifiers::NONE, Key::T, C::ToggleAppearance);
            key(Modifiers::NONE, Key::Slash, C::FocusSearch);
            key(Modifiers::NONE, Key::Num1, C::Navigate(View::Songs));
            key(Modifiers::NONE, Key::Num2, C::Navigate(View::Albums));
            key(Modifiers::NONE, Key::Num3, C::Navigate(View::Artists));
            key(Modifiers::NONE, Key::Num4, C::Navigate(View::Queue));
            key(Modifiers::NONE, Key::Num5, C::Navigate(View::Visualizer));
            if i.consume_key(Modifiers::NONE, Key::F) {
                cmds.push(C::Navigate(if self.view == View::Visualizer {
                    View::Songs
                } else {
                    View::Visualizer
                }));
            }
            if i.consume_key(Modifiers::SHIFT, Key::Questionmark)
                || i.consume_key(Modifiers::NONE, Key::Questionmark)
            {
                cmds.push(C::ToggleShortcuts);
            }
            if i.consume_key(Modifiers::NONE, Key::Escape) {
                if self.show_settings || self.show_shortcuts || self.show_dev {
                    self.show_settings = false;
                    self.show_shortcuts = false;
                    self.show_dev = false;
                } else if self.open_album.is_some() {
                    self.open_album = None;
                } else if !self.search.is_empty() {
                    self.search.clear();
                }
            }
            if i.consume_key(Modifiers::NONE, Key::Enter)
                && let Some(sel) = self.selected
            {
                let list = self.cache.songs.as_ref().clone();
                if let Some(pos) = list.iter().position(|&id| id == sel) {
                    cmds.push(C::PlayList {
                        tracks: list,
                        start: pos,
                    });
                }
            }
        });
        self.pending.extend(cmds);
    }

    pub fn handle_drops(&mut self, ctx: &Context) {
        let dropped: Vec<PathBuf> = ctx.input(|i| {
            i.raw
                .dropped_files
                .iter()
                .map(|f| f.path().to_path_buf())
                .filter(|p| !p.as_os_str().is_empty())
                .collect()
        });
        if !dropped.is_empty() {
            self.pending.push(Command::OpenPaths(dropped));
        }
    }
}

impl eframe::App for FaderApp {
    fn logic(&mut self, ctx: &Context, _frame: &mut eframe::Frame) {
        FaderApp::logic(self, ctx);
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.handle_keys(&ctx);
        self.handle_drops(&ctx);
        crate::ui::draw(self, ui);
        self.end_frame(&ctx);
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        FaderApp::on_exit(self);
    }
}
