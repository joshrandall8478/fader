//! Right panel: cover art, track details, the visualizer and "up next".

use egui::{FontId, Rect, RichText, Sense, Ui, pos2, vec2};

use super::{
    icons::{Icon, icon_button, paint_icon, paint_logo},
    widgets::{section_label, truncated},
};
use crate::{
    app::{Command, FaderApp},
    config::VisualizerKind,
    covers::CoverSize,
    theme::lerp_color,
    visualizer,
};

impl FaderApp {
    pub(super) fn now_playing(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        let width = ui.available_width();
        let current = self.current_track().map(|(id, t)| (id, t.clone()));

        egui::ScrollArea::vertical()
            .id_salt("now_playing")
            .auto_shrink(false)
            .show(ui, |ui| {
                // Cover art (square, full width).
                let side = width.min(ui.available_height() * 0.45).max(120.0);
                let (rect, _) = ui.allocate_exact_size(vec2(width, side), Sense::hover());
                let cover = Rect::from_center_size(rect.center(), vec2(side, side));
                match current
                    .as_ref()
                    .and_then(|(_, t)| self.covers.get(&t.path, CoverSize::Large))
                {
                    Some(tex) => {
                        egui::Image::from_texture(&tex)
                            .corner_radius(12)
                            .paint_at(ui, cover);
                    }
                    None => {
                        ui.painter().rect_filled(cover, 12.0, c.raised.0);
                        if current.is_some() {
                            let icon = Rect::from_center_size(cover.center(), cover.size() * 0.3);
                            paint_icon(
                                ui.painter(),
                                icon,
                                Icon::Album,
                                lerp_color(c.raised.0, c.text_muted.0, 0.6),
                            );
                        } else {
                            let logo = Rect::from_center_size(cover.center(), vec2(64.0, 64.0));
                            paint_logo(ui.painter(), logo, &theme);
                        }
                    }
                }
                ui.add_space(12.0);

                match &current {
                    Some((_, t)) => {
                        let g =
                            truncated(ui, &t.title, FontId::proportional(19.0), c.text.0, width);
                        ui.label(g).on_hover_text(&t.title);
                        let artist = truncated(
                            ui,
                            t.display_artist(),
                            FontId::proportional(14.0),
                            c.accent.0,
                            width,
                        );
                        if ui
                            .add(egui::Label::new(artist).sense(Sense::click()))
                            .clicked()
                        {
                            self.push(Command::OpenArtist(t.album_owner().to_owned()));
                        }
                        let album = match t.year {
                            Some(y) => format!("{} · {y}", t.display_album()),
                            None => t.display_album().to_owned(),
                        };
                        let g = truncated(
                            ui,
                            &album,
                            FontId::proportional(12.5),
                            c.text_muted.0,
                            width,
                        );
                        if ui.add(egui::Label::new(g).sense(Sense::click())).clicked() {
                            self.push(Command::OpenAlbum {
                                artist: t.album_owner().to_owned(),
                                title: t.display_album().to_owned(),
                            });
                        }
                        ui.add_space(2.0);
                        let tech = t.tech_summary();
                        ui.label(
                            RichText::new(tech)
                                .font(FontId::monospace(10.5))
                                .color(c.text_muted.0),
                        );
                    }
                    None => {
                        ui.label(
                            RichText::new("Nothing playing")
                                .size(17.0)
                                .strong()
                                .color(c.text.0),
                        );
                        ui.label(
                            RichText::new("Double-click a song, or drop files onto the window.")
                                .size(12.5)
                                .color(c.text_muted.0),
                        );
                    }
                }

                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    section_label(ui, &theme, "Visualizer");
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let on = self.config.visualizer.enabled;
                        if icon_button(
                            ui,
                            &theme,
                            Icon::Visualizer,
                            24.0,
                            if on {
                                "Turn off (Shift + V)"
                            } else {
                                "Turn on (Shift + V)"
                            },
                            on,
                        )
                        .clicked()
                        {
                            self.push(Command::ToggleVisualizer);
                        }
                        if on {
                            let mut kind = self.config.visualizer.kind;
                            egui::ComboBox::from_id_salt("viz_kind")
                                .selected_text(kind.label())
                                .width(90.0)
                                .show_ui(ui, |ui| {
                                    for k in VisualizerKind::ALL {
                                        ui.selectable_value(&mut kind, k, k.label());
                                    }
                                });
                            if kind != self.config.visualizer.kind {
                                self.config.visualizer.kind = kind;
                                self.mark_config_dirty();
                            }
                        }
                    });
                });
                if self.config.visualizer.enabled {
                    let (rect, resp) = ui.allocate_exact_size(vec2(width, 150.0), Sense::click());
                    ui.painter().rect_filled(rect, 10.0, c.background.0);
                    visualizer::paint(
                        ui.painter(),
                        rect.shrink(10.0),
                        &self.analyzer,
                        &theme,
                        &self.config.visualizer,
                    );
                    let resp = resp.on_hover_text("Click: next style · Double-click: full size");
                    if resp.double_clicked() {
                        self.push(Command::Navigate(crate::app::View::Visualizer));
                    } else if resp.clicked() {
                        self.push(Command::CycleVisualizer);
                    }
                }

                // Up next.
                // Show only rows that fit whole; a half-clipped row looks broken.
                const ROW_H: f32 = 40.0;
                let header_h = 14.0 + 24.0;
                if self.queue.upcoming().next().is_some()
                    && ui.available_height() >= header_h + ROW_H
                {
                    ui.add_space(14.0);
                    section_label(ui, &theme, "Up next");
                    let stride = ROW_H + ui.spacing().item_spacing.y;
                    let room = ((ui.available_height() + ui.spacing().item_spacing.y) / stride)
                        .floor()
                        .max(1.0) as usize;
                    let upcoming: Vec<(usize, usize)> =
                        self.queue.upcoming().take(room.min(8)).collect();
                    for (pos, id) in upcoming {
                        let Some(t) = self.library.get(id) else {
                            continue;
                        };
                        let (rect, resp) =
                            ui.allocate_exact_size(vec2(width, ROW_H), Sense::click());
                        if resp.hovered() {
                            ui.painter().rect_filled(rect, 6.0, c.raised.0);
                        }
                        let x = rect.left() + 8.0;
                        let g = truncated(
                            ui,
                            &t.title,
                            FontId::proportional(13.5),
                            c.text.0,
                            width - 16.0,
                        );
                        ui.painter().galley(pos2(x, rect.top() + 4.0), g, c.text.0);
                        let g = truncated(
                            ui,
                            t.display_artist(),
                            FontId::proportional(12.0),
                            c.text_muted.0,
                            width - 16.0,
                        );
                        ui.painter()
                            .galley(pos2(x, rect.top() + 22.0), g, c.text_muted.0);
                        if resp.double_clicked() || resp.clicked() {
                            self.push(Command::JumpTo(pos));
                        }
                    }
                }
            });
    }
}
