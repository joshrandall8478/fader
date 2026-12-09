//! Floating UI: settings/shortcuts/developer windows, toasts, drop target.

use egui::{Align2, Color32, FontId, Id, Order, RichText, Stroke, vec2};

use super::{settings::shortcuts_list, widgets::card};
use crate::{
    app::{Command, FaderApp, ToastKind},
    audio::PlaybackState,
    theme::ThemeOrigin,
    util::format_duration,
    visualizer::FFT_SIZE,
};

impl FaderApp {
    pub(super) fn windows(&mut self, ctx: &egui::Context) {
        if self.show_settings {
            self.settings_window(ctx);
        }
        if self.show_shortcuts {
            let theme = self.theme.clone();
            let mut open = true;
            egui::Window::new(RichText::new("Keyboard shortcuts").strong())
                .id(Id::unique("shortcuts"))
                .open(&mut open)
                .collapsible(false)
                .resizable(false)
                .anchor(Align2::CENTER_CENTER, vec2(0.0, 0.0))
                .show(ctx, |ui| shortcuts_list(ui, &theme));
            self.show_shortcuts = open;
        }
        if self.show_dev {
            self.dev_window(ctx);
        }
        self.toasts_ui(ctx);
        self.drop_overlay(ctx);
    }

    fn dev_window(&mut self, ctx: &egui::Context) {
        let theme = self.theme.clone();
        let c = theme.colors;
        let mono = FontId::monospace(12.0);
        let mut open = true;
        egui::Window::new(RichText::new("Developer").strong())
            .id(Id::unique("dev"))
            .open(&mut open)
            .default_pos(ctx.content_rect().right_top() + vec2(-380.0, 40.0))
            .default_width(340.0)
            .resizable(true)
            .show(ctx, |ui| {
                let row = |ui: &mut egui::Ui, k: &str, v: String| {
                    ui.label(RichText::new(k).color(c.text_muted.0));
                    ui.label(RichText::new(v).font(mono.clone()));
                    ui.end_row();
                };
                egui::Grid::new("dev_grid")
                    .num_columns(2)
                    .spacing([14.0, 4.0])
                    .show(ui, |ui| {
                        let ms = self.stats.average_ms();
                        row(
                            ui,
                            "frame",
                            format!(
                                "{ms:.2} ms  ({:.0} fps)",
                                if ms > 0.0 { 1000.0 / ms } else { 0.0 }
                            ),
                        );
                        row(
                            ui,
                            "zoom",
                            format!(
                                "{:.2} · ppp {:.2}",
                                ctx.zoom_factor(),
                                ctx.pixels_per_point()
                            ),
                        );
                        let state = match self.engine.state() {
                            PlaybackState::Playing => "playing",
                            PlaybackState::Paused => "paused",
                            PlaybackState::Stopped => "stopped",
                        };
                        row(
                            ui,
                            "state",
                            format!("{state} @ {}", format_duration(self.engine.position())),
                        );
                        if let Some(out) = self.engine.output_info() {
                            row(
                                ui,
                                "output",
                                format!(
                                    "{} Hz · {} ch · {}",
                                    out.sample_rate, out.channels, out.sample_format
                                ),
                            );
                            row(ui, "buffer", out.buffer_size.clone());
                        } else {
                            row(ui, "output", "none".into());
                        }
                        if let Some(l) = self.engine.loaded() {
                            row(
                                ui,
                                "stream",
                                format!("{} Hz · {} ch", l.sample_rate, l.channels),
                            );
                            row(
                                ui,
                                "file",
                                l.path
                                    .file_name()
                                    .unwrap_or_default()
                                    .to_string_lossy()
                                    .into_owned(),
                            );
                        }
                        row(
                            ui,
                            "analyzer",
                            format!(
                                "fft {FFT_SIZE} · {} bands · {}",
                                self.analyzer.bands.len(),
                                if self.analyzer.active { "live" } else { "idle" }
                            ),
                        );
                        row(
                            ui,
                            "library",
                            format!(
                                "{} tracks · gen {}",
                                self.library.len_visible(),
                                self.library.generation()
                            ),
                        );
                        row(
                            ui,
                            "queue",
                            match self.queue.position() {
                                Some(p) => format!("{} · at {}", self.queue.len(), p + 1),
                                None => format!("{} · idle", self.queue.len()),
                            },
                        );
                        row(
                            ui,
                            "covers",
                            format!("{} textures", self.covers.loaded_count()),
                        );
                        let origin = match self.themes.get(&theme.name).map(|e| &e.origin) {
                            Some(ThemeOrigin::User(p)) => p.display().to_string(),
                            _ => "built-in".into(),
                        };
                        row(ui, "theme", format!("{} ({origin})", theme.name));
                    });
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    if ui.button("Copy theme TOML").clicked() {
                        self.push(Command::CopyText(theme.to_toml()));
                    }
                    if ui.button("Reload themes").clicked() {
                        self.themes.reload();
                        self.restyle();
                    }
                    if ui.button("Rescan library").clicked() {
                        self.push(Command::Rescan);
                    }
                    if ui.button("Reconnect audio").clicked() {
                        self.push(Command::ReconnectAudio);
                    }
                });
                // egui only has its debug-on-hover overlay in debug builds.
                #[cfg(debug_assertions)]
                {
                    let mut debug = ctx.global_style().debug.debug_on_hover;
                    if ui
                        .checkbox(&mut debug, "Show widget info on hover")
                        .changed()
                    {
                        ctx.all_styles_mut(|s| s.debug.debug_on_hover = debug);
                    }
                }
                egui::CollapsingHeader::new("egui inspection").show(ui, |ui| ctx.inspection_ui(ui));
            });
        self.show_dev = open;
    }

    fn toasts_ui(&mut self, ctx: &egui::Context) {
        if self.toasts.is_empty() {
            return;
        }
        let theme = self.theme.clone();
        let c = theme.colors;
        let mut dismiss = None;
        egui::Area::new(Id::unique("toasts"))
            .order(Order::Foreground)
            .anchor(Align2::RIGHT_BOTTOM, vec2(-16.0, -100.0))
            .interactable(true)
            .show(ctx, |ui| {
                ui.set_max_width(380.0);
                for (i, toast) in self.toasts.iter().enumerate() {
                    let accent = match toast.kind {
                        ToastKind::Info => c.accent.0,
                        ToastKind::Error => c.danger.0,
                    };
                    let resp = card(&theme)
                        .fill(c.surface.0)
                        .stroke(Stroke::new(1.0, accent.gamma_multiply(0.7)))
                        .shadow(egui::Shadow {
                            offset: [0, 4],
                            blur: 16,
                            spread: 0,
                            color: Color32::from_black_alpha(60),
                        })
                        .show(ui, |ui| {
                            ui.label(RichText::new(&toast.text).color(c.text.0));
                        })
                        .response;
                    if ui
                        .interact(resp.rect, Id::unique(("toast", i)), egui::Sense::click())
                        .clicked()
                    {
                        dismiss = Some(i);
                    }
                    ui.add_space(6.0);
                }
            });
        if let Some(i) = dismiss {
            self.toasts.remove(i);
        }
    }

    fn drop_overlay(&self, ctx: &egui::Context) {
        if ctx.input(|i| i.raw.hovered_files.is_empty()) {
            return;
        }
        let c = self.theme.colors;
        let rect = ctx.content_rect();
        let painter = ctx.layer_painter(egui::LayerId::new(Order::Foreground, Id::unique("drop")));
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(150));
        let target = rect.shrink(40.0);
        painter.rect_stroke(
            target,
            18.0,
            Stroke::new(2.0, c.accent.0),
            egui::StrokeKind::Inside,
        );
        painter.text(
            target.center(),
            Align2::CENTER_CENTER,
            "Drop to play",
            FontId::proportional(28.0),
            c.accent.0,
        );
    }
}
