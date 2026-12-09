//! A pass-through [`Source`] that copies decoded audio into a ring buffer so
//! the UI thread can analyse what is currently playing.
//!
//! The audio thread never blocks on the UI: samples are batched locally and
//! handed over with `try_lock`. If the UI happens to hold the lock, the batch
//! is kept and retried on the next flush (and dropped if it grows too large).

use std::{
    sync::{Arc, Mutex},
    time::{Duration, Instant},
};

use rodio::{ChannelCount, Sample, SampleRate, Source, source::SeekError};

/// How many stereo frames the ring buffer keeps (~370 ms at 44.1 kHz).
pub const TAP_CAPACITY: usize = 16_384;
const FLUSH_FRAMES: usize = 256;
const MAX_PENDING: usize = 8_192;

/// A stereo frame: `[left, right]`. Mono sources are duplicated.
pub type Frame = [f32; 2];

#[derive(Clone)]
pub struct SampleTap {
    inner: Arc<Mutex<Ring>>,
}

struct Ring {
    frames: Vec<Frame>,
    head: usize,
    filled: usize,
    sample_rate: u32,
    last_write: Option<Instant>,
}

/// Metadata returned alongside a snapshot.
#[derive(Clone, Copy, Debug, Default)]
pub struct TapInfo {
    pub sample_rate: u32,
    /// Time since the audio thread last delivered samples. Large values mean
    /// playback is paused or stalled, and the data should be treated as silence.
    pub age: Option<Duration>,
}

impl Default for SampleTap {
    fn default() -> Self {
        Self::new()
    }
}

impl SampleTap {
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(Ring {
                frames: vec![[0.0; 2]; TAP_CAPACITY],
                head: 0,
                filled: 0,
                sample_rate: 44_100,
                last_write: None,
            })),
        }
    }

    /// Non-blocking write used by the audio thread. Returns `false` if the
    /// lock was busy and nothing was written.
    fn try_push(&self, frames: &[Frame], sample_rate: u32) -> bool {
        let Ok(mut ring) = self.inner.try_lock() else {
            return false;
        };
        ring.sample_rate = sample_rate;
        ring.last_write = Some(Instant::now());
        for &f in frames {
            let head = ring.head;
            ring.frames[head] = f;
            ring.head = (head + 1) % TAP_CAPACITY;
        }
        ring.filled = (ring.filled + frames.len()).min(TAP_CAPACITY);
        true
    }

    /// Test helper: push frames as if they came from the audio thread.
    #[cfg(test)]
    pub fn push_for_test(&self, frames: &[Frame], sample_rate: u32) {
        assert!(self.try_push(frames, sample_rate));
    }

    /// Forget everything (e.g. when a new track starts).
    pub fn clear(&self) {
        if let Ok(mut ring) = self.inner.lock() {
            ring.filled = 0;
            ring.last_write = None;
            ring.frames.fill([0.0; 2]);
        }
    }

    /// Copies the newest `n` frames into `out`, oldest first. Missing history
    /// is zero-padded at the front so `out.len() == n` always holds.
    pub fn snapshot(&self, out: &mut Vec<Frame>, n: usize) -> TapInfo {
        let n = n.min(TAP_CAPACITY);
        out.clear();
        out.resize(n, [0.0; 2]);
        let Ok(ring) = self.inner.lock() else {
            return TapInfo::default();
        };
        let available = ring.filled.min(n);
        let start = (ring.head + TAP_CAPACITY - available) % TAP_CAPACITY;
        for i in 0..available {
            out[n - available + i] = ring.frames[(start + i) % TAP_CAPACITY];
        }
        TapInfo {
            sample_rate: ring.sample_rate,
            age: ring.last_write.map(|t| t.elapsed()),
        }
    }
}

/// Wraps a source and mirrors its samples into a [`SampleTap`].
pub struct TapSource<S> {
    inner: S,
    tap: SampleTap,
    channels: u16,
    sample_rate: u32,
    channel_index: u16,
    frame: Frame,
    pending: Vec<Frame>,
}

impl<S: Source> TapSource<S> {
    pub fn new(inner: S, tap: SampleTap) -> Self {
        let channels = inner.channels().get();
        let sample_rate = inner.sample_rate().get();
        Self {
            inner,
            tap,
            channels,
            sample_rate,
            channel_index: 0,
            frame: [0.0; 2],
            pending: Vec::with_capacity(FLUSH_FRAMES * 2),
        }
    }

    #[inline]
    fn observe(&mut self, sample: f32) {
        if self.channel_index == 0 {
            // Channel layout can only change on frame boundaries.
            self.channels = self.inner.channels().get();
            self.sample_rate = self.inner.sample_rate().get();
        }
        match self.channel_index {
            0 => self.frame = [sample, sample],
            1 => self.frame[1] = sample,
            _ => {}
        }
        self.channel_index += 1;
        if self.channel_index >= self.channels {
            self.channel_index = 0;
            self.pending.push(self.frame);
            if self.pending.len() >= FLUSH_FRAMES {
                self.flush();
            }
        }
    }

    fn flush(&mut self) {
        if self.tap.try_push(&self.pending, self.sample_rate) || self.pending.len() > MAX_PENDING {
            self.pending.clear();
        }
    }
}

impl<S: Source> Iterator for TapSource<S> {
    type Item = Sample;

    #[inline]
    fn next(&mut self) -> Option<Sample> {
        let sample = self.inner.next()?;
        // `Sample` is f64 with rodio's `64bit` feature.
        #[allow(clippy::unnecessary_cast)]
        self.observe(sample as f32);
        Some(sample)
    }

    fn size_hint(&self) -> (usize, Option<usize>) {
        self.inner.size_hint()
    }
}

impl<S: Source> Source for TapSource<S> {
    fn current_span_len(&self) -> Option<usize> {
        self.inner.current_span_len()
    }

    fn channels(&self) -> ChannelCount {
        self.inner.channels()
    }

    fn sample_rate(&self) -> SampleRate {
        self.inner.sample_rate()
    }

    fn total_duration(&self) -> Option<Duration> {
        self.inner.total_duration()
    }

    fn try_seek(&mut self, pos: Duration) -> Result<(), SeekError> {
        self.channel_index = 0;
        self.pending.clear();
        self.inner.try_seek(pos)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rodio::buffer::SamplesBuffer;
    use std::num::NonZero;

    #[test]
    fn snapshot_is_zero_padded_and_ordered() {
        let tap = SampleTap::new();
        assert!(tap.try_push(&[[1.0, -1.0], [2.0, -2.0]], 48_000));
        let mut out = Vec::new();
        let info = tap.snapshot(&mut out, 4);
        assert_eq!(out, vec![[0.0, 0.0], [0.0, 0.0], [1.0, -1.0], [2.0, -2.0]]);
        assert_eq!(info.sample_rate, 48_000);
        assert!(info.age.is_some());
    }

    #[test]
    fn ring_wraps() {
        let tap = SampleTap::new();
        let frames: Vec<Frame> = (0..TAP_CAPACITY + 10).map(|i| [i as f32, 0.0]).collect();
        assert!(tap.try_push(&frames, 44_100));
        let mut out = Vec::new();
        tap.snapshot(&mut out, 3);
        let last = (TAP_CAPACITY + 9) as f32;
        assert_eq!(out, vec![[last - 2.0, 0.0], [last - 1.0, 0.0], [last, 0.0]]);
    }

    #[test]
    fn source_passes_samples_through_and_splits_channels() {
        let samples: Vec<f32> = (0..FLUSH_FRAMES * 2 * 2).map(|i| i as f32).collect();
        let buffer = SamplesBuffer::new(
            NonZero::new(2).unwrap(),
            NonZero::new(44_100).unwrap(),
            samples.clone(),
        );
        let tap = SampleTap::new();
        let out: Vec<f32> = TapSource::new(buffer, tap.clone()).collect();
        assert_eq!(out, samples, "tap must not alter audio");

        let mut snap = Vec::new();
        tap.snapshot(&mut snap, 1);
        let n = samples.len();
        assert_eq!(snap[0], [samples[n - 2], samples[n - 1]]);
    }
}
