//! Turns the raw sample tap into display-ready data: log-spaced spectrum
//! bands, a triggered oscilloscope trace and stereo levels.
//!
//! Everything is normalised to `0..=1` so painters don't need to know about
//! decibels or sample rates.

use std::{sync::Arc, time::Duration};

use realfft::{RealFftPlanner, RealToComplex, num_complex::Complex};

use crate::{
    audio::{Frame, SampleTap},
    config::VisualizerConfig,
};

pub const FFT_SIZE: usize = 4096;
pub const WAVE_LEN: usize = 1024;

/// Data older than this is treated as silence (paused / stopped / stalled).
const STALE_AFTER: Duration = Duration::from_millis(120);
/// Display range for spectrum magnitudes.
const FLOOR_DB: f32 = -72.0;
const CEIL_DB: f32 = -8.0;
/// Display range for level meters.
pub const METER_FLOOR_DB: f32 = -48.0;
/// Pink-noise compensation so treble isn't drowned out (dB per octave around 1 kHz).
const TILT_DB_PER_OCTAVE: f32 = 3.0;

pub struct Analyzer {
    fft: Arc<dyn RealToComplex<f32>>,
    window: Vec<f32>,
    window_gain: f32,
    input: Vec<f32>,
    output: Vec<Complex<f32>>,
    scratch: Vec<Complex<f32>>,
    frames: Vec<Frame>,
    magnitudes: Vec<f32>,

    /// Smoothed spectrum bands, `0..=1`.
    pub bands: Vec<f32>,
    /// Falling peak markers per band, `0..=1`.
    pub peaks: Vec<f32>,
    peak_hold: Vec<f32>,
    /// Oscilloscope trace, `-1..=1`, zero-crossing aligned.
    pub wave: Vec<f32>,
    /// Smoothed RMS level per channel, `0..=1` over [`METER_FLOOR_DB`]..0 dB.
    pub level: [f32; 2],
    /// Held sample peak per channel, same scale as `level`.
    pub level_peak: [f32; 2],
    level_peak_hold: [f32; 2],
    /// Smoothed low-frequency energy, `0..=1`. Drives the radial pulse.
    pub bass: f32,
    /// `true` while fresh audio is arriving.
    pub active: bool,
    pub sample_rate: u32,
}

impl Default for Analyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl Analyzer {
    pub fn new() -> Self {
        let fft = RealFftPlanner::<f32>::new().plan_fft_forward(FFT_SIZE);
        let window: Vec<f32> = (0..FFT_SIZE)
            .map(|i| {
                let x = i as f32 / (FFT_SIZE - 1) as f32;
                0.5 - 0.5 * (std::f32::consts::TAU * x).cos() // Hann
            })
            .collect();
        let window_gain = window.iter().sum::<f32>() / 2.0;
        Self {
            input: fft.make_input_vec(),
            output: fft.make_output_vec(),
            scratch: fft.make_scratch_vec(),
            fft,
            window,
            window_gain,
            frames: Vec::with_capacity(FFT_SIZE),
            magnitudes: vec![0.0; FFT_SIZE / 2 + 1],
            bands: Vec::new(),
            peaks: Vec::new(),
            peak_hold: Vec::new(),
            wave: vec![0.0; WAVE_LEN],
            level: [0.0; 2],
            level_peak: [0.0; 2],
            level_peak_hold: [0.0; 2],
            bass: 0.0,
            active: false,
            sample_rate: 44_100,
        }
    }

    /// Pulls the latest audio from `tap` and advances all smoothed values by `dt` seconds.
    pub fn update(&mut self, tap: &SampleTap, cfg: &VisualizerConfig, dt: f32) {
        let info = tap.snapshot(&mut self.frames, FFT_SIZE);
        self.active = info.age.is_some_and(|a| a < STALE_AFTER);
        if !self.active {
            self.frames.fill([0.0; 2]);
        }
        if info.sample_rate > 0 {
            self.sample_rate = info.sample_rate;
        }
        let dt = dt.clamp(1.0 / 500.0, 0.25);
        self.update_spectrum(cfg, dt);
        self.update_wave();
        self.update_levels(dt);
    }

    fn update_spectrum(&mut self, cfg: &VisualizerConfig, dt: f32) {
        for ((dst, f), w) in self.input.iter_mut().zip(&self.frames).zip(&self.window) {
            *dst = (f[0] + f[1]) * 0.5 * w;
        }
        if self
            .fft
            .process_with_scratch(&mut self.input, &mut self.output, &mut self.scratch)
            .is_err()
        {
            return;
        }
        for (m, c) in self.magnitudes.iter_mut().zip(&self.output) {
            *m = c.norm() / self.window_gain;
        }

        let n = cfg.bands.max(1);
        if self.bands.len() != n {
            self.bands = vec![0.0; n];
            self.peaks = vec![0.0; n];
            self.peak_hold = vec![0.0; n];
        }

        let bin_hz = self.sample_rate as f32 / FFT_SIZE as f32;
        let nyquist = self.sample_rate as f32 / 2.0;
        let lo = cfg.min_freq.max(bin_hz);
        let hi = cfg.max_freq.min(nyquist * 0.98).max(lo * 2.0);
        let gain_db = 20.0 * cfg.sensitivity.max(1e-3).log10();
        let fall = cfg.smoothing.clamp(0.0, 0.95).powf(dt * 60.0);
        let rise = (cfg.smoothing * 0.35).powf(dt * 60.0);
        let mut bass_acc = 0.0;
        let mut bass_n = 0;

        for b in 0..n {
            let f0 = lo * (hi / lo).powf(b as f32 / n as f32);
            let f1 = lo * (hi / lo).powf((b + 1) as f32 / n as f32);
            let center = (f0 * f1).sqrt();
            let amp = self.band_amplitude(f0, f1, bin_hz);
            let db = 20.0 * (amp + 1e-9).log10()
                + gain_db
                + TILT_DB_PER_OCTAVE * (center / 1000.0).log2();
            let target = ((db - FLOOR_DB) / (CEIL_DB - FLOOR_DB)).clamp(0.0, 1.0);

            let cur = &mut self.bands[b];
            let k = if target > *cur { rise } else { fall };
            *cur = target + (*cur - target) * k;

            if *cur >= self.peaks[b] {
                self.peaks[b] = *cur;
                self.peak_hold[b] = 0.35;
            } else if self.peak_hold[b] > 0.0 {
                self.peak_hold[b] -= dt;
            } else {
                self.peaks[b] = (self.peaks[b] - dt * 0.8).max(*cur);
            }

            if center < 160.0 {
                bass_acc += *cur;
                bass_n += 1;
            }
        }
        let bass = if bass_n > 0 {
            bass_acc / bass_n as f32
        } else {
            0.0
        };
        self.bass += (bass - self.bass) * (1.0 - 0.6f32.powf(dt * 60.0));
    }

    /// Peak magnitude in `[f0, f1)`, interpolating when the band is narrower than a bin.
    fn band_amplitude(&self, f0: f32, f1: f32, bin_hz: f32) -> f32 {
        let last = self.magnitudes.len() - 1;
        let k0 = (f0 / bin_hz).floor() as usize;
        let k1 = (f1 / bin_hz).ceil() as usize;
        if k1 <= k0 + 1 {
            let x = ((f0 + f1) * 0.5 / bin_hz).min(last as f32);
            let i = x.floor() as usize;
            let t = x - i as f32;
            let a = self.magnitudes[i.min(last)];
            let b = self.magnitudes[(i + 1).min(last)];
            a + (b - a) * t
        } else {
            self.magnitudes[k0.min(last)..k1.min(last + 1)]
                .iter()
                .copied()
                .fold(0.0, f32::max)
        }
    }

    fn update_wave(&mut self) {
        let mono = |f: &Frame| (f[0] + f[1]) * 0.5;
        let start_search = FFT_SIZE - WAVE_LEN * 2;
        // Rising zero crossing gives a stable, non-scrolling trace.
        let trigger = (start_search + 1..FFT_SIZE - WAVE_LEN)
            .find(|&i| mono(&self.frames[i - 1]) <= 0.0 && mono(&self.frames[i]) > 0.0)
            .unwrap_or(FFT_SIZE - WAVE_LEN);
        for (dst, f) in self
            .wave
            .iter_mut()
            .zip(&self.frames[trigger..trigger + WAVE_LEN])
        {
            *dst = mono(f).clamp(-1.0, 1.0);
        }
    }

    fn update_levels(&mut self, dt: f32) {
        // ~50 ms integration window.
        let n = ((self.sample_rate as usize) / 20).clamp(256, FFT_SIZE);
        let recent = &self.frames[FFT_SIZE - n..];
        let fall = 0.80f32.powf(dt * 60.0);
        for ch in 0..2 {
            let (sum_sq, peak) = recent.iter().fold((0.0f32, 0.0f32), |(s, p), f| {
                (s + f[ch] * f[ch], p.max(f[ch].abs()))
            });
            let rms = (sum_sq / n as f32).sqrt();
            let to_meter = |v: f32| {
                ((20.0 * (v + 1e-9).log10() - METER_FLOOR_DB) / -METER_FLOOR_DB).clamp(0.0, 1.0)
            };
            let target = to_meter(rms);
            let l = &mut self.level[ch];
            *l = if target > *l {
                target
            } else {
                target + (*l - target) * fall
            };

            let p = to_meter(peak);
            if p >= self.level_peak[ch] {
                self.level_peak[ch] = p;
                self.level_peak_hold[ch] = 0.8;
            } else if self.level_peak_hold[ch] > 0.0 {
                self.level_peak_hold[ch] -= dt;
            } else {
                self.level_peak[ch] = (self.level_peak[ch] - dt * 0.5).max(p);
            }
        }
    }

    /// `true` once everything has decayed to (near) zero; lets the app stop repainting.
    pub fn is_settled(&self) -> bool {
        !self.active
            && self.bands.iter().chain(&self.peaks).all(|v| *v < 0.002)
            && self
                .level
                .iter()
                .chain(&self.level_peak)
                .all(|v| *v < 0.002)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Feeds a sine into the analyzer through a real tap.
    fn analyse_sine(freq: f32, amp: f32) -> Analyzer {
        let tap = SampleTap::new();
        let sr = 48_000u32;
        let frames: Vec<Frame> = (0..FFT_SIZE * 2)
            .map(|i| {
                let s = amp * (std::f32::consts::TAU * freq * i as f32 / sr as f32).sin();
                [s, s]
            })
            .collect();
        tap.push_for_test(&frames, sr);
        let mut a = Analyzer::new();
        let cfg = VisualizerConfig {
            smoothing: 0.0,
            ..Default::default()
        };
        for _ in 0..4 {
            a.update(&tap, &cfg, 1.0 / 60.0);
        }
        a
    }

    #[test]
    fn sine_lights_up_the_matching_band() {
        let a = analyse_sine(1000.0, 0.5);
        assert!(a.active);
        let (loudest, _) =
            a.bands.iter().enumerate().fold(
                (0, 0.0),
                |(bi, bv), (i, &v)| if v > bv { (i, v) } else { (bi, bv) },
            );
        // 1 kHz on a 30 Hz–16 kHz log scale sits a little past the middle.
        let expected = (1000f32 / 30.0).ln() / (16_000f32 / 30.0).ln() * a.bands.len() as f32;
        assert!(
            (loudest as f32 - expected).abs() <= 1.5,
            "loudest band {loudest}, expected about {expected}"
        );
        assert!(a.bands[0] < 0.2, "low bands stay quiet");
    }

    #[test]
    fn levels_track_amplitude() {
        let quiet = analyse_sine(440.0, 0.05);
        let loud = analyse_sine(440.0, 0.8);
        assert!(loud.level[0] > quiet.level[0] + 0.3);
        assert!(loud.level_peak[0] > 0.9);
    }

    #[test]
    fn silence_settles() {
        let tap = SampleTap::new();
        let mut a = Analyzer::new();
        for _ in 0..240 {
            a.update(&tap, &VisualizerConfig::default(), 1.0 / 60.0);
        }
        assert!(!a.active);
        assert!(a.is_settled());
    }
}
