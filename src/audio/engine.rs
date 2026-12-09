//! Playback engine: owns the output device and a single rodio [`Player`].
//!
//! The engine is intentionally synchronous and UI-agnostic: the app calls
//! `load`/`play`/`pause`/`seek` and polls `position()` / `is_finished()`
//! once per frame. All real-time work happens on rodio's audio thread.

use std::{
    fs::File,
    io::BufReader,
    path::{Path, PathBuf},
    sync::{Arc, Mutex},
    time::Duration,
};

use anyhow::{Context as _, anyhow};
use rodio::{Decoder, DeviceSinkBuilder, MixerDeviceSink, Player, Source};

use super::tap::{SampleTap, TapSource};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackState {
    Stopped,
    Playing,
    Paused,
}

/// Facts about the stream that is currently loaded.
#[derive(Clone, Debug)]
pub struct LoadedStream {
    pub path: PathBuf,
    pub duration: Option<Duration>,
    pub sample_rate: u32,
    pub channels: u16,
}

/// Facts about the output device, for the developer panel.
#[derive(Clone, Debug)]
pub struct OutputInfo {
    pub sample_rate: u32,
    pub channels: u16,
    pub sample_format: String,
    pub buffer_size: String,
}

pub struct AudioEngine {
    output: Option<MixerDeviceSink>,
    output_info: Option<OutputInfo>,
    output_error: Option<String>,
    device_errors: Arc<Mutex<Option<String>>>,
    player: Option<Player>,
    loaded: Option<LoadedStream>,
    tap: SampleTap,
    volume: f32,
    muted: bool,
}

impl AudioEngine {
    /// Opens the default output device. Failure is not fatal: the UI keeps
    /// working and shows the error, and [`Self::reconnect`] can be retried.
    pub fn new(volume: f32, muted: bool) -> Self {
        let mut engine = Self {
            output: None,
            output_info: None,
            output_error: None,
            device_errors: Arc::new(Mutex::new(None)),
            player: None,
            loaded: None,
            tap: SampleTap::new(),
            volume,
            muted,
        };
        if let Err(e) = engine.reconnect() {
            log::error!("audio output unavailable: {e:#}");
        }
        engine
    }

    /// (Re)opens the default output device. Any loaded track is reloaded at
    /// its current position.
    pub fn reconnect(&mut self) -> anyhow::Result<()> {
        let resume = self
            .loaded
            .clone()
            .map(|l| (l.path, self.position(), self.state()));
        self.player = None;
        self.output = None;
        self.output_info = None;

        let errors = self.device_errors.clone();
        let on_error = move |e: rodio::cpal::Error| {
            log::warn!("audio device error: {e}");
            if let Ok(mut slot) = errors.lock() {
                *slot = Some(e.to_string());
            }
        };
        let opened = DeviceSinkBuilder::from_default_device()
            .and_then(|b| b.with_error_callback(on_error).open_sink_or_fallback())
            .or_else(|_| DeviceSinkBuilder::open_default_sink());

        match opened {
            Ok(mut sink) => {
                sink.log_on_drop(false);
                let cfg = sink.config();
                let info = OutputInfo {
                    sample_rate: cfg.sample_rate().get(),
                    channels: cfg.channel_count().get(),
                    sample_format: format!("{:?}", cfg.sample_format()),
                    buffer_size: format!("{:?}", cfg.buffer_size()),
                };
                log::info!(
                    "audio output: {} Hz, {} ch, {}, buffer {}",
                    info.sample_rate,
                    info.channels,
                    info.sample_format,
                    info.buffer_size
                );
                self.output_info = Some(info);
                self.output = Some(sink);
                self.output_error = None;
            }
            Err(e) => {
                self.output_error = Some(e.to_string());
                return Err(anyhow!(e)).context("could not open an audio output device");
            }
        }

        if let Some((path, pos, state)) = resume {
            self.load(&path, state != PlaybackState::Playing)?;
            let _ = self.seek(pos);
        }
        Ok(())
    }

    pub fn output_info(&self) -> Option<&OutputInfo> {
        self.output_info.as_ref()
    }

    /// Why the output device could not be opened, if it couldn't.
    pub fn output_error(&self) -> Option<&str> {
        self.output_error.as_deref()
    }

    /// Most recent asynchronous device error (e.g. device unplugged), taken once.
    pub fn take_device_error(&self) -> Option<String> {
        self.device_errors.lock().ok().and_then(|mut e| e.take())
    }

    pub fn tap(&self) -> &SampleTap {
        &self.tap
    }

    pub fn loaded(&self) -> Option<&LoadedStream> {
        self.loaded.as_ref()
    }

    /// Decodes `path` and makes it the current track. The previous track stops
    /// immediately.
    pub fn load(&mut self, path: &Path, start_paused: bool) -> anyhow::Result<()> {
        let output = self.output.as_ref().ok_or_else(|| {
            anyhow!(
                "no audio output device ({})",
                self.output_error.as_deref().unwrap_or("not connected")
            )
        })?;

        let file = File::open(path).with_context(|| format!("cannot open {}", path.display()))?;
        let byte_len = file.metadata().map(|m| m.len()).ok();
        let mut builder = Decoder::builder()
            .with_data(BufReader::new(file))
            .with_seekable(true)
            .with_gapless(true);
        if let Some(len) = byte_len {
            builder = builder.with_byte_len(len);
        }
        if let Some(ext) = path.extension().and_then(|e| e.to_str()) {
            builder = builder.with_hint(ext);
        }
        let decoder = builder
            .build()
            .with_context(|| format!("cannot decode {}", path.display()))?;

        let stream = LoadedStream {
            path: path.to_path_buf(),
            duration: decoder.total_duration(),
            sample_rate: decoder.sample_rate().get(),
            channels: decoder.channels().get(),
        };

        // Dropping the old player stops it without blocking on the audio thread.
        self.player = None;
        self.tap.clear();
        let player = Player::connect_new(output.mixer());
        player.set_volume(self.output_gain());
        if start_paused {
            player.pause();
        }
        player.append(TapSource::new(decoder, self.tap.clone()));
        self.player = Some(player);
        self.loaded = Some(stream);
        Ok(())
    }

    pub fn play(&mut self) {
        if let Some(p) = &self.player {
            p.play();
        }
    }

    pub fn pause(&mut self) {
        if let Some(p) = &self.player {
            p.pause();
        }
    }

    /// Unloads the current track.
    pub fn stop(&mut self) {
        self.player = None;
        self.loaded = None;
        self.tap.clear();
    }

    pub fn seek(&mut self, pos: Duration) -> anyhow::Result<()> {
        let Some(p) = &self.player else {
            return Ok(());
        };
        let max = self
            .loaded
            .as_ref()
            .and_then(|l| l.duration)
            .map(|d| d.saturating_sub(Duration::from_millis(250)));
        let pos = max.map_or(pos, |m| pos.min(m));
        p.try_seek(pos).map_err(|e| anyhow!("seek failed: {e}"))?;
        // Drop samples from before the jump so the visualizer doesn't show them.
        self.tap.clear();
        Ok(())
    }

    pub fn state(&self) -> PlaybackState {
        match &self.player {
            None => PlaybackState::Stopped,
            Some(_) if self.loaded.is_none() => PlaybackState::Stopped,
            Some(p) if p.is_paused() => PlaybackState::Paused,
            Some(_) => PlaybackState::Playing,
        }
    }

    pub fn position(&self) -> Duration {
        self.player.as_ref().map_or(Duration::ZERO, Player::get_pos)
    }

    /// `true` once the current track has played to its end.
    pub fn is_finished(&self) -> bool {
        self.loaded.is_some() && self.player.as_ref().is_some_and(Player::empty)
    }

    pub fn set_volume(&mut self, volume: f32) {
        self.volume = volume.clamp(0.0, 1.0);
        self.apply_gain();
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.apply_gain();
    }

    fn apply_gain(&self) {
        if let Some(p) = &self.player {
            p.set_volume(self.output_gain());
        }
    }

    /// Slider position → amplitude. A cubic curve feels linear to the ear.
    fn output_gain(&self) -> f32 {
        if self.muted { 0.0 } else { self.volume.powi(3) }
    }
}
