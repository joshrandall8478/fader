//! Audio playback (rodio/cpal) and the sample tap that feeds the visualizers.

mod engine;
mod tap;

pub use engine::{AudioEngine, PlaybackState};
pub use tap::{Frame, SampleTap};
