//! Bottom transport bar: current track, playback controls, seek bar, volume.

use egui::{Align, FontId, Layout, Rect, RichText, Sense, Ui, UiBuilder, pos2, vec2};

use super::{
    icons::{Icon, icon_button, paint_icon, primary_button},
    widgets::{track_slider, truncated},
};
use crate::{
    app::{Command, FaderApp},
    audio::PlaybackState,
    config::RepeatMode,
    covers::CoverSize,
    util::format_duration,
};

impl FaderApp {
    pub(super) fn transport(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        let full = ui.available_rect_before_wrap();
        let left_w = (full.width() * 0.28).clamp(160.0, 340.0);
        let right_w = (full.width() * 0.22).clamp(150.0, 260.0);
        let left = Rect::from_min_size(full.min, vec2(left_w, full.height()));
        let right = Rect::from_min_max(pos2(full.right() - right_w, full.top()), full.max);
        let center = Rect::from_min_max(
            pos2(left.right() + 16.0, full.top()),
            pos2(right.left() - 16.0, full.bottom()),
        );

        // ── Now playing summary ──────────────────────────────────────────
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(left)
                .layout(Layout::left_to_right(Align::Center)),
            |ui| {
                let current = self.current_track().map(|(id, t)| (id, t.clone()));
                let size = 56.0;
                let (rect, resp) = ui.allocate_exact_size(vec2(size, size), Sense::click());
                match current
                    .as_ref()
                    .and_then(|(_, t)| self.covers.get(&t.path, CoverSize::Thumb))
                {
                    Some(tex) => {
                        egui::Image::from_texture(&tex)
                            .corner_radius(8)
                            .paint_at(ui, rect);
                    }
                    None => {
                        ui.painter().rect_filled(rect, 8.0, c.raised.0);
                        paint_icon(ui.painter(), rect.shrink(16.0), Icon::Songs, c.text_muted.0);
                    }
                }
                if let Some((_, t)) = &current {
                    if resp.on_hover_text("Go to album").clicked() {
                        self.push(Command::OpenAlbum {
                            artist: t.album_owner().to_owned(),
                            title: t.display_album().to_owned(),
                        });
                    }
                    ui.add_space(4.0);
                    let text_w = ui.available_width();
                    ui.vertical(|ui| {
                        ui.add_space(10.0);
                        let g =
                            truncated(ui, &t.title, FontId::proportional(14.5), c.text.0, text_w);
                        ui.label(g);
                        let artist = truncated(
                            ui,
                            t.display_artist(),
                            FontId::proportional(12.5),
                            c.text_muted.0,
                            text_w,
                        );
                        if ui
                            .add(egui::Label::new(artist).sense(Sense::click()))
                            .clicked()
                        {
                            self.push(Command::OpenArtist(t.album_owner().to_owned()));
                        }
                    });
                } else {
                    ui.add_space(4.0);
                    ui.label(RichText::new("Not playing").color(c.text_muted.0));
                }
            },
        );

        // ── Controls + seek bar ──────────────────────────────────────────
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(center)
                .layout(Layout::top_down(Align::Center)),
            |ui| {
                // Controls row + gap + seek row must fit the panel's inner height:
                // when a panel's content overflows, egui shifts the panel's
                // allocation and the central panel paints over its top edge.
                const CONTROLS_H: f32 = 44.0;
                const GAP: f32 = 4.0;
                const SEEK_H: f32 = 18.0;
                ui.spacing_mut().item_spacing.y = GAP;
                let spare = ui.available_height() - (CONTROLS_H + GAP + SEEK_H);
                ui.add_space((spare / 2.0).max(0.0));

                let state = self.engine.state();
                // A fixed-height row: `ui.horizontal` centres each widget on the
                // row height *so far*, so the smaller buttons placed before the
                // 44 px play button would sit a few pixels high.
                let row = vec2(ui.available_width(), CONTROLS_H);
                ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
                    ui.set_height(row.y);
                    ui.spacing_mut().item_spacing.x = 10.0;
                    let controls_w = 30.0 + 34.0 + 44.0 + 34.0 + 30.0 + 10.0 * 4.0;
                    ui.add_space(((ui.available_width() - controls_w) / 2.0).max(0.0));
                    let shuffle_tip = if self.config.shuffle {
                        "Shuffle on (S)"
                    } else {
                        "Shuffle off (S)"
                    };
                    if icon_button(
                        ui,
                        &theme,
                        Icon::Shuffle,
                        30.0,
                        shuffle_tip,
                        self.config.shuffle,
                    )
                    .clicked()
                    {
                        self.push(Command::ToggleShuffle);
                    }
                    if icon_button(ui, &theme, Icon::Previous, 34.0, "Previous (P)", false)
                        .clicked()
                    {
                        self.push(Command::Previous);
                    }
                    let (icon, tip) = if state == PlaybackState::Playing {
                        (Icon::Pause, "Pause (Space)")
                    } else {
                        (Icon::Play, "Play (Space)")
                    };
                    if primary_button(ui, &theme, icon, 44.0, tip).clicked() {
                        self.push(Command::TogglePlay);
                    }
                    if icon_button(ui, &theme, Icon::Next, 34.0, "Next (N)", false).clicked() {
                        self.push(Command::Next);
                    }
                    let repeat = self.config.repeat;
                    let icon = if repeat == RepeatMode::One {
                        Icon::RepeatOne
                    } else {
                        Icon::Repeat
                    };
                    let tip = format!("{} (R)", repeat.label());
                    if icon_button(ui, &theme, icon, 30.0, &tip, repeat != RepeatMode::Off)
                        .clicked()
                    {
                        self.push(Command::CycleRepeat);
                    }
                });

                let row = vec2(ui.available_width(), SEEK_H);
                ui.allocate_ui_with_layout(row, Layout::left_to_right(Align::Center), |ui| {
                    ui.set_height(row.y);
                    let duration = self
                        .engine
                        .loaded()
                        .and_then(|l| l.duration)
                        .or_else(|| self.current_track().map(|(_, t)| t.duration))
                        .unwrap_or_default();
                    let pos = self
                        .engine
                        .position()
                        .min(duration.max(self.engine.position()));
                    let time_font = FontId::monospace(11.5);
                    let label_w = 48.0;
                    let enabled = state != PlaybackState::Stopped && !duration.is_zero();
                    let frac = if duration.is_zero() {
                        0.0
                    } else {
                        pos.as_secs_f32() / duration.as_secs_f32()
                    };

                    let id = ui.scope_id().with("seek");
                    let dragging = ui.data(|d| d.get_temp::<f32>(id.with("drag")));
                    let shown = dragging.map_or(pos, |f| duration.mul_f32(f));

                    ui.allocate_ui_with_layout(
                        vec2(label_w, SEEK_H),
                        Layout::right_to_left(Align::Center),
                        |ui| {
                            ui.label(
                                RichText::new(format_duration(shown))
                                    .font(time_font.clone())
                                    .color(c.text_muted.0),
                            );
                        },
                    );
                    let width = ui.available_width() - label_w - 8.0;
                    let out = track_slider(ui, &theme, id, frac, width, enabled);
                    if let (Some(h), Some(resp)) = (out.hover, &out.response)
                        && enabled
                    {
                        resp.clone()
                            .on_hover_text_at_pointer(format_duration(duration.mul_f32(h)));
                    }
                    if let Some(f) = out.committed {
                        self.push(Command::SeekTo(duration.as_secs_f32() * f));
                    }
                    ui.label(
                        RichText::new(format_duration(duration))
                            .font(time_font)
                            .color(c.text_muted.0),
                    );
                });
            },
        );

        // ── Volume and panel toggles ─────────────────────────────────────
        ui.scope_builder(
            UiBuilder::new()
                .max_rect(right)
                .layout(Layout::right_to_left(Align::Center)),
            |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                let id = ui.scope_id().with("volume");
                let out = track_slider(ui, &theme, id, self.config.volume, 96.0, true);
                if let Some(v) = out.dragging.or(out.committed) {
                    self.push(Command::SetVolume(v));
                }
                if let Some(resp) = &out.response {
                    let scroll = ui.input(|i| i.smooth_scroll_delta.y);
                    if resp.hovered() && scroll.abs() > 0.0 {
                        self.push(Command::VolumeBy(scroll / 800.0));
                    }
                    resp.clone()
                        .on_hover_text(format!("Volume {:.0}%", self.config.volume * 100.0));
                }
                let vol_icon = if self.config.muted || self.config.volume <= 0.001 {
                    Icon::Mute
                } else if self.config.volume < 0.5 {
                    Icon::Volume(1)
                } else {
                    Icon::Volume(2)
                };
                if icon_button(ui, &theme, vol_icon, 30.0, "Mute (M)", false).clicked() {
                    self.push(Command::ToggleMute);
                }
                ui.add_space(6.0);
                if icon_button(
                    ui,
                    &theme,
                    Icon::PanelRight,
                    30.0,
                    "Now playing panel",
                    self.config.show_now_playing,
                )
                .clicked()
                {
                    self.push(Command::ToggleNowPlaying);
                }
                if icon_button(
                    ui,
                    &theme,
                    Icon::Visualizer,
                    30.0,
                    "Visualizer on/off (Shift + V)",
                    self.config.visualizer.enabled,
                )
                .clicked()
                {
                    self.push(Command::ToggleVisualizer);
                }
            },
        );
    }
}
