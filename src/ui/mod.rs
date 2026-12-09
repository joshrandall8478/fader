//! All drawing code. Each submodule adds `impl FaderApp` methods for one
//! region of the window; [`draw`] lays the regions out.
//!
//! ```text
//! ┌──────────┬──────────────────────────────┬─────────────┐
//! │ sidebar  │ header (title · search)      │ now playing │
//! │          │ central view                 │ + visualizer│
//! ├──────────┴──────────────────────────────┴─────────────┤
//! │ transport (track · controls · seek · volume)          │
//! └───────────────────────────────────────────────────────┘
//! ```

pub mod icons;
mod library_view;
mod now_playing;
mod overlays;
mod settings;
mod sidebar;
mod transport;
pub mod widgets;

use egui::{Frame, Margin, Stroke};

use crate::app::{FaderApp, View};

pub fn draw(app: &mut FaderApp, ui: &mut egui::Ui) {
    let c = app.theme.colors;

    egui::Panel::bottom("transport")
        .exact_size(88.0)
        .resizable(false)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(c.surface.0)
                .stroke(Stroke::new(1.0, c.border.0))
                // 88 - 2 * (8 margin + 1 stroke) = 70 px inside; see `transport`.
                .inner_margin(Margin::symmetric(16, 8)),
        )
        .show(ui, |ui| app.transport(ui));

    egui::Panel::left("sidebar")
        .resizable(true)
        .default_size(220.0)
        .size_range(180.0..=320.0)
        .show_separator_line(false)
        .frame(
            Frame::new()
                .fill(c.surface.0)
                .inner_margin(Margin::symmetric(12, 14)),
        )
        .show(ui, |ui| app.sidebar(ui));

    if app.config.show_now_playing && app.view != View::Visualizer {
        egui::Panel::right("now_playing")
            .resizable(true)
            .default_size(300.0)
            .size_range(240.0..=460.0)
            .show_separator_line(false)
            .frame(
                Frame::new()
                    .fill(c.surface.0)
                    .inner_margin(Margin::symmetric(16, 16)),
            )
            .show(ui, |ui| app.now_playing(ui));
    }

    egui::CentralPanel::default()
        .frame(Frame::new().fill(c.background.0).inner_margin(Margin {
            left: 24,
            right: 24,
            top: 18,
            bottom: 0,
        }))
        .show(ui, |ui| app.central(ui));

    app.windows(ui.ctx());
}
