//! OS media integration: media keys, MPRIS on Linux (works with `playerctl`
//! and desktop widgets) and Now Playing on macOS. Compiled only with the
//! `media-controls` feature (on by default); otherwise a no-op stub.

use std::time::Duration;

/// What the OS asked us to do, translated to app terms.
#[derive(Clone, Debug, PartialEq)]
// The stub backend never produces requests; the app still matches on them.
#[cfg_attr(not(feature = "media-controls"), allow(dead_code))]
pub enum MediaRequest {
    Play,
    Pause,
    Toggle,
    Next,
    Previous,
    Stop,
    SeekBy(f32),
    SetPosition(Duration),
    SetVolume(f32),
    Raise,
    Quit,
}

/// Snapshot of what is playing, pushed to the OS when it changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    pub title: String,
    pub artist: String,
    pub album: String,
    pub duration: Option<Duration>,
    pub playing: bool,
    pub paused: bool,
    /// Rounded to whole seconds so we don't spam D-Bus every frame.
    pub position_secs: u64,
}

#[cfg(feature = "media-controls")]
mod imp {
    use std::sync::mpsc::{Receiver, channel};

    use souvlaki::{
        MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition,
        PlatformConfig, SeekDirection,
    };

    use super::{MediaRequest, NowPlaying};

    /// souvlaki's MPRIS thread panics if it cannot reach the session bus, so
    /// check first. Always true on non-Linux platforms.
    fn session_bus_available() -> bool {
        #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios"))))]
        {
            if std::env::var_os("DBUS_SESSION_BUS_ADDRESS").is_some_and(|v| !v.is_empty()) {
                return true;
            }
            std::env::var_os("XDG_RUNTIME_DIR")
                .map(|dir| std::path::Path::new(&dir).join("bus").exists())
                .unwrap_or(false)
        }
        #[cfg(not(all(unix, not(any(target_os = "macos", target_os = "ios")))))]
        {
            true
        }
    }

    pub struct MediaSession {
        controls: MediaControls,
        rx: Receiver<MediaRequest>,
        last: Option<NowPlaying>,
    }

    impl MediaSession {
        pub fn new(ctx: egui::Context) -> Option<Self> {
            if !session_bus_available() {
                log::info!("no D-Bus session bus; media keys / MPRIS disabled");
                return None;
            }
            let config = PlatformConfig {
                display_name: crate::config::APP_NAME,
                dbus_name: crate::config::APP_ID,
                hwnd: None,
            };
            let mut controls = MediaControls::new(config)
                .map_err(|e| log::warn!("media controls unavailable: {e:?}"))
                .ok()?;
            let (tx, rx) = channel();
            controls
                .attach(move |event: MediaControlEvent| {
                    let req = match event {
                        MediaControlEvent::Play => MediaRequest::Play,
                        MediaControlEvent::Pause => MediaRequest::Pause,
                        MediaControlEvent::Toggle => MediaRequest::Toggle,
                        MediaControlEvent::Next => MediaRequest::Next,
                        MediaControlEvent::Previous => MediaRequest::Previous,
                        MediaControlEvent::Stop => MediaRequest::Stop,
                        MediaControlEvent::Seek(SeekDirection::Forward) => {
                            MediaRequest::SeekBy(10.0)
                        }
                        MediaControlEvent::Seek(SeekDirection::Backward) => {
                            MediaRequest::SeekBy(-10.0)
                        }
                        MediaControlEvent::SeekBy(dir, d) => MediaRequest::SeekBy(match dir {
                            SeekDirection::Forward => d.as_secs_f32(),
                            SeekDirection::Backward => -d.as_secs_f32(),
                        }),
                        MediaControlEvent::SetPosition(MediaPosition(d)) => {
                            MediaRequest::SetPosition(d)
                        }
                        MediaControlEvent::SetVolume(v) => MediaRequest::SetVolume(v as f32),
                        MediaControlEvent::Raise => MediaRequest::Raise,
                        MediaControlEvent::Quit => MediaRequest::Quit,
                        _ => return,
                    };
                    let _ = tx.send(req);
                    ctx.request_repaint();
                })
                .map_err(|e| log::warn!("could not attach media controls: {e:?}"))
                .ok()?;
            log::info!("media controls attached");
            Some(Self {
                controls,
                rx,
                last: None,
            })
        }

        pub fn poll(&mut self) -> Vec<MediaRequest> {
            self.rx.try_iter().collect()
        }

        pub fn update(&mut self, now: &NowPlaying) {
            let last = self.last.as_ref();
            if last.map(|l| (&l.title, &l.artist, &l.album, l.duration))
                != Some((&now.title, &now.artist, &now.album, now.duration))
            {
                let _ = self.controls.set_metadata(MediaMetadata {
                    title: Some(&now.title),
                    artist: Some(&now.artist),
                    album: Some(&now.album),
                    duration: now.duration,
                    cover_url: None,
                });
            }
            if last.map(|l| (l.playing, l.paused, l.position_secs))
                != Some((now.playing, now.paused, now.position_secs))
            {
                let progress = Some(MediaPosition(std::time::Duration::from_secs(
                    now.position_secs,
                )));
                let playback = if now.playing {
                    MediaPlayback::Playing { progress }
                } else if now.paused {
                    MediaPlayback::Paused { progress }
                } else {
                    MediaPlayback::Stopped
                };
                let _ = self.controls.set_playback(playback);
            }
            self.last = Some(now.clone());
        }

        #[allow(unused_variables)]
        pub fn set_volume(&mut self, volume: f32) {
            #[cfg(all(unix, not(any(target_os = "macos", target_os = "ios"))))]
            let _ = self.controls.set_volume(volume as f64);
        }
    }
}

#[cfg(not(feature = "media-controls"))]
mod imp {
    use super::{MediaRequest, NowPlaying};

    pub struct MediaSession;

    impl MediaSession {
        pub fn new(_ctx: egui::Context) -> Option<Self> {
            None
        }
        pub fn poll(&mut self) -> Vec<MediaRequest> {
            Vec::new()
        }
        pub fn update(&mut self, _now: &NowPlaying) {}
        pub fn set_volume(&mut self, _volume: f32) {}
    }
}

pub use imp::MediaSession;
