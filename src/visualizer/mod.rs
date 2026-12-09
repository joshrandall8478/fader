//! Audio visualizers.
//!
//! The pipeline is: [`crate::audio::SampleTap`] → [`Analyzer`] (FFT, levels,
//! smoothing) → a painter in [`paint`]. Painters are plain functions that
//! draw into an `egui::Rect` with an `egui::Painter`, so adding one is:
//!
//! 1. add a variant to [`crate::config::VisualizerKind`] and to its `ALL`
//!    and `label()` (that is all the UI and the `V` shortcut need),
//! 2. write `fn my_viz(p: &Painter, rect: Rect, a: &Analyzer, theme: &Theme)`
//!    in `paint.rs`, using `theme.viz_gradient(t)` for colour,
//! 3. dispatch to it in [`paint()`].

mod analyzer;
mod paint;

pub use analyzer::{Analyzer, FFT_SIZE};
pub use paint::paint;
