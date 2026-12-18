//! The central area: header with search, and the Songs / Albums / Artists /
//! Queue / Visualizer views.

use std::sync::Arc;

use egui::{
    Align, Align2, Color32, FontId, Id, Layout, Rect, Response, RichText, ScrollArea, Sense,
    Stroke, Ui, UiBuilder, pos2, vec2,
};

use super::{
    icons::{Icon, paint_icon},
    widgets::{accent_button, ghost_button, segmented, truncated},
};
use crate::{
    app::{Command, FaderApp, Sort, SortKey, View},
    audio::PlaybackState,
    config::VisualizerKind,
    covers::CoverSize,
    library::{Album, TrackId},
    theme::lerp_color,
    util::{format_duration, format_total, plural},
    visualizer,
};

const ROW_H: f32 = 34.0;

/// Where a track list is shown; changes the context menu and number column.
#[derive(Clone, Copy, PartialEq, Eq)]
enum ListKind {
    Library,
    Album,
    Queue,
}

struct Columns {
    num: f32,
    title: f32,
    artist: f32,
    album: f32,
    duration: f32,
}

impl Columns {
    fn for_width(w: f32) -> Self {
        let num = 44.0;
        let duration = 64.0;
        let rest = (w - num - duration - 24.0).max(100.0);
        if w < 620.0 {
            Self {
                num,
                title: rest * 0.6,
                artist: rest * 0.4,
                album: 0.0,
                duration,
            }
        } else {
            Self {
                num,
                title: rest * 0.42,
                artist: rest * 0.29,
                album: rest * 0.29,
                duration,
            }
        }
    }
}

impl FaderApp {
    pub(super) fn central(&mut self, ui: &mut Ui) {
        if self.view == View::Visualizer {
            self.visualizer_view(ui);
            return;
        }
        self.header(ui);
        ui.add_space(10.0);
        match self.view {
            View::Songs => {
                let ids = self.cache.songs.clone();
                if ids.is_empty() {
                    self.empty_state(ui);
                } else {
                    self.track_table(ui, &ids, ListKind::Library, true);
                }
            }
            View::Albums => match self.open_album.clone() {
                Some(key) => self.album_detail(ui, &key),
                None => self.album_grid(ui),
            },
            View::Artists => self.artists_view(ui),
            View::Queue => self.queue_view(ui),
            View::Visualizer => unreachable!(),
        }
    }

    fn header(&mut self, ui: &mut Ui) {
        let c = self.theme.colors;
        let (title, subtitle) = match self.view {
            View::Songs => {
                let ids = &self.cache.songs;
                let total = ids
                    .iter()
                    .filter_map(|&i| self.library.get(i))
                    .map(|t| t.duration)
                    .sum();
                (
                    "Songs",
                    format!("{} · {}", plural(ids.len(), "song"), format_total(total)),
                )
            }
            View::Albums => ("Albums", plural(self.cache.albums.len(), "album")),
            View::Artists => ("Artists", plural(self.cache.artists.len(), "artist")),
            View::Queue => ("Queue", plural(self.queue.len(), "track")),
            View::Visualizer => ("Visualizer", String::new()),
        };
        ui.horizontal(|ui| {
            ui.label(RichText::new(title).size(24.0).strong().color(c.text.0));
            ui.add_space(6.0);
            ui.label(RichText::new(subtitle).size(13.0).color(c.text_muted.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if matches!(self.view, View::Songs | View::Albums | View::Artists) {
                    self.search_box(ui);
                }
            });
        });
    }

    fn search_box(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        // Lay the box out by hand: one fixed-size pill, with the icon, the text
        // field and the clear button each placed at its vertical center. Nested
        // layouts inside the right-to-left header let these drift apart.
        const SIZE: egui::Vec2 = vec2(260.0, 28.0);
        const PAD_X: f32 = 12.0;
        const GAP: f32 = 6.0;
        const ICON: f32 = 15.0;
        const CLEAR: f32 = 16.0;

        let (rect, _) = ui.allocate_exact_size(SIZE, Sense::hover());
        ui.painter().rect_filled(rect, SIZE.y / 2.0, c.raised.0);
        let cy = rect.center().y;

        let icon_rect =
            Rect::from_center_size(pos2(rect.left() + PAD_X + ICON / 2.0, cy), vec2(ICON, ICON));
        paint_icon(ui.painter(), icon_rect, Icon::Search, c.text_muted.0);

        // The clear button's slot is always reserved, so the text field
        // keeps its width and the X sits flush right when it appears.
        let clear_rect = Rect::from_center_size(
            pos2(rect.right() - PAD_X - CLEAR / 2.0, cy),
            vec2(CLEAR, CLEAR),
        );
        let text_rect = Rect::from_min_max(
            pos2(icon_rect.right() + GAP, rect.top()),
            pos2(clear_rect.left() - GAP, rect.bottom()),
        );

        let edit = egui::TextEdit::singleline(&mut self.search)
            .hint_text("Search  /")
            .frame(egui::Frame::NONE)
            .margin(egui::Margin::ZERO)
            .align(Align2::LEFT_CENTER)
            .min_size(text_rect.size())
            .desired_width(text_rect.width());
        let resp = ui.put(text_rect, edit);
        if self.focus_search {
            resp.request_focus();
            self.focus_search = false;
        }

        if !self.search.is_empty() {
            let x = ui
                .interact(
                    clear_rect,
                    ui.scope_id().with("search_clear"),
                    Sense::click(),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand);
            let color = if x.hovered() {
                c.text.0
            } else {
                c.text_muted.0
            };
            paint_icon(ui.painter(), clear_rect, Icon::Close, color);
            if x.clicked() {
                self.search.clear();
            }
        }
    }

    fn empty_state(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        ui.add_space(ui.available_height() * 0.18);
        ui.vertical_centered(|ui| {
            let (r, _) = ui.allocate_exact_size(vec2(56.0, 56.0), Sense::hover());
            paint_icon(ui.painter(), r, Icon::Songs, c.text_muted.0);
            ui.add_space(8.0);
            if !self.search.is_empty() {
                ui.label(
                    RichText::new(format!("No matches for “{}”", self.search))
                        .size(16.0)
                        .color(c.text.0),
                );
                return;
            }
            if self.is_scanning() {
                ui.label(
                    RichText::new("Scanning your music…")
                        .size(16.0)
                        .color(c.text.0),
                );
                return;
            }
            ui.label(
                RichText::new("Your library is empty")
                    .size(18.0)
                    .strong()
                    .color(c.text.0),
            );
            ui.label(
                RichText::new("Add a folder of music, or drop files and folders onto this window.")
                    .color(c.text_muted.0),
            );
            ui.add_space(12.0);
            ui.horizontal(|ui| {
                let w = 260.0;
                ui.add_space(((ui.available_width() - w) / 2.0).max(0.0));
                if accent_button(ui, &theme, "  Add music folder  ").clicked() {
                    self.push(Command::PickFolder);
                }
                if ghost_button(ui, &theme, "  Open files…  ").clicked() {
                    self.push(Command::PickFiles);
                }
            });
        });
    }

    // ------------------------------------------------------------- table

    fn track_table(
        &mut self,
        ui: &mut Ui,
        ids: &Arc<Vec<TrackId>>,
        kind: ListKind,
        sortable: bool,
    ) {
        let c = self.theme.colors;
        let width = ui.available_width();
        let cols = Columns::for_width(width);

        // Header row.
        let (hrect, _) = ui.allocate_exact_size(vec2(width, 26.0), Sense::hover());
        let mut x = hrect.left() + 8.0;
        let headers = [
            ("#", cols.num, SortKey::Library, false),
            ("Title", cols.title, SortKey::Title, false),
            ("Artist", cols.artist, SortKey::Artist, false),
            ("Album", cols.album, SortKey::Album, false),
            ("Time", cols.duration, SortKey::Duration, true),
        ];
        for (label, w, key, right) in headers {
            if w <= 0.0 {
                continue;
            }
            let cell = Rect::from_min_size(pos2(x, hrect.top()), vec2(w, hrect.height()));
            let resp = ui.interact(
                cell,
                ui.scope_id().with(("hdr", label)),
                if sortable {
                    Sense::click()
                } else {
                    Sense::hover()
                },
            );
            let active = sortable && self.sort.key == key && key != SortKey::Library;
            let color = if active || resp.hovered() {
                c.text.0
            } else {
                c.text_muted.0
            };
            let mut text = label.to_uppercase();
            if active {
                text.push_str(if self.sort.descending { " ↓" } else { " ↑" });
            }
            let (pos, align) = if right {
                (
                    pos2(cell.right() - 8.0, cell.center().y),
                    Align2::RIGHT_CENTER,
                )
            } else {
                (pos2(cell.left(), cell.center().y), Align2::LEFT_CENTER)
            };
            ui.painter()
                .text(pos, align, text, FontId::proportional(11.0), color);
            if sortable && resp.clicked() {
                self.sort = if self.sort.key == key && key != SortKey::Library {
                    Sort {
                        key,
                        descending: !self.sort.descending,
                    }
                } else {
                    Sort {
                        key,
                        descending: false,
                    }
                };
            }
            x += w;
        }
        ui.painter().line_segment(
            [
                pos2(hrect.left(), hrect.bottom()),
                pos2(hrect.right(), hrect.bottom()),
            ],
            Stroke::new(1.0, c.border.0),
        );

        let playing_id = self.current_track().map(|(id, _)| id);
        let queue_pos = self.queue.position();
        let mut scroll = ScrollArea::vertical()
            .id_salt(("tracks", kind as u8, self.view as u8))
            .auto_shrink(false);
        if self.scroll_to_playing
            && let Some(row) = playing_id.and_then(|p| ids.iter().position(|&i| i == p))
        {
            let offset = (row as f32 * ROW_H - ui.available_height() / 3.0).max(0.0);
            scroll = scroll.vertical_scroll_offset(offset);
            self.scroll_to_playing = false;
        }
        scroll.show_rows(ui, ROW_H, ids.len(), |ui, range| {
            for i in range {
                let id = ids[i];
                let is_current = match kind {
                    ListKind::Queue => queue_pos == Some(i),
                    _ => playing_id == Some(id),
                };
                let resp = self.track_row(ui, id, i, &cols, is_current, kind);
                // Clicks in the number column hit the hover play icon (or the
                // playing bars, which toggle pause). Double-clicks there are
                // ignored so the second click doesn't restart the track.
                let num_right = resp.rect.left() + 8.0 + cols.num;
                let in_num_col = resp.interact_pointer_pos().is_some_and(|p| p.x < num_right);
                let on_play_icon = in_num_col && resp.clicked() && !resp.double_clicked();
                if on_play_icon && is_current {
                    self.push(Command::TogglePlay);
                } else if on_play_icon || (resp.double_clicked() && !in_num_col) {
                    let cmd = match kind {
                        ListKind::Queue => Command::JumpTo(i),
                        _ => Command::PlayList {
                            tracks: ids.as_ref().clone(),
                            start: i,
                        },
                    };
                    self.push(cmd);
                } else if resp.clicked() {
                    self.selected = Some(id);
                }
                self.track_context_menu(&resp, ids, i, kind);
            }
        });
    }

    fn track_row(
        &self,
        ui: &mut Ui,
        id: TrackId,
        index: usize,
        cols: &Columns,
        is_current: bool,
        kind: ListKind,
    ) -> Response {
        let c = &self.theme.colors;
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(width, ROW_H), Sense::click());
        if !ui.is_rect_visible(rect) {
            return resp;
        }
        let Some(t) = self.library.get(id) else {
            return resp;
        };
        let p = ui.painter();
        let selected = self.selected == Some(id) && kind != ListKind::Queue;
        if selected {
            p.rect_filled(rect, 6.0, c.accent.0.gamma_multiply(0.16));
        } else if resp.hovered() {
            p.rect_filled(rect, 6.0, c.raised.0);
        }

        let mid = rect.center().y;
        let mut x = rect.left() + 8.0;
        let title_color = if is_current { c.accent.0 } else { c.text.0 };

        // Number column: playing indicator, play icon on hover, or the number.
        let num_rect = Rect::from_min_size(pos2(x, rect.top()), vec2(cols.num, ROW_H));
        if is_current {
            let playing = self.engine.state() == PlaybackState::Playing;
            let time = ui.input(|i| i.time) as f32;
            for b in 0..3 {
                let h = if playing {
                    4.0 + 8.0 * (0.5 + 0.5 * (time * 7.0 + b as f32 * 1.7).sin())
                } else {
                    4.0
                };
                let bx = num_rect.left() + 2.0 + b as f32 * 5.0;
                p.rect_filled(
                    Rect::from_min_max(pos2(bx, mid + 6.0 - h), pos2(bx + 3.0, mid + 6.0)),
                    1.0,
                    c.accent.0,
                );
            }
        } else if resp.hovered() {
            paint_icon(
                p,
                Rect::from_min_size(pos2(num_rect.left(), mid - 7.0), vec2(14.0, 14.0)),
                Icon::Play,
                c.text.0,
            );
        } else {
            let n = match kind {
                ListKind::Album => t
                    .track_no
                    .map_or_else(|| (index + 1).to_string(), |n| n.to_string()),
                _ => (index + 1).to_string(),
            };
            p.text(
                pos2(num_rect.left(), mid),
                Align2::LEFT_CENTER,
                n,
                FontId::monospace(11.5),
                c.text_muted.0,
            );
        }
        x += cols.num;

        let font = FontId::proportional(14.0);
        let g = truncated(ui, &t.title, font.clone(), title_color, cols.title - 12.0);
        p.galley(pos2(x, mid - g.size().y / 2.0), g, title_color);
        x += cols.title;

        let g = truncated(
            ui,
            t.display_artist(),
            font.clone(),
            c.text_muted.0,
            cols.artist - 12.0,
        );
        p.galley(pos2(x, mid - g.size().y / 2.0), g, c.text_muted.0);
        x += cols.artist;

        if cols.album > 0.0 {
            let g = truncated(
                ui,
                t.display_album(),
                font,
                c.text_muted.0,
                cols.album - 12.0,
            );
            p.galley(pos2(x, mid - g.size().y / 2.0), g, c.text_muted.0);
            x += cols.album;
        }

        let dur = if t.duration.is_zero() {
            "–".to_owned()
        } else {
            format_duration(t.duration)
        };
        p.text(
            pos2(x + cols.duration - 8.0, mid),
            Align2::RIGHT_CENTER,
            dur,
            FontId::monospace(12.0),
            c.text_muted.0,
        );
        resp
    }

    fn track_context_menu(
        &mut self,
        resp: &Response,
        ids: &Arc<Vec<TrackId>>,
        index: usize,
        kind: ListKind,
    ) {
        let id = ids[index];
        let Some(t) = self.library.get(id).cloned() else {
            return;
        };
        let danger = self.theme.colors.danger.0;
        resp.context_menu(|ui| {
            ui.set_min_width(190.0);
            if ui.button("Play").clicked() {
                let cmd = match kind {
                    ListKind::Queue => Command::JumpTo(index),
                    _ => Command::PlayList {
                        tracks: ids.as_ref().clone(),
                        start: index,
                    },
                };
                self.push(cmd);
            }
            if kind != ListKind::Queue {
                if ui.button("Play next").clicked() {
                    self.push(Command::PlayNext(vec![id]));
                }
                if ui.button("Add to queue").clicked() {
                    self.push(Command::Enqueue(vec![id]));
                }
            }
            ui.separator();
            if ui.button("Go to album").clicked() {
                self.push(Command::OpenAlbum {
                    artist: t.album_owner().to_owned(),
                    title: t.display_album().to_owned(),
                });
            }
            if ui.button("Go to artist").clicked() {
                self.push(Command::OpenArtist(t.album_owner().to_owned()));
            }
            ui.separator();
            if ui.button("Show in file manager").clicked() {
                self.push(Command::Reveal(t.path.clone()));
            }
            if ui.button("Copy file path").clicked() {
                self.push(Command::CopyText(t.path.display().to_string()));
            }
            if kind == ListKind::Queue && self.queue.position() != Some(index) {
                ui.separator();
                if ui
                    .button(RichText::new("Remove from queue").color(danger))
                    .clicked()
                {
                    self.push(Command::RemoveFromQueue(index));
                }
            }
        });
    }

    // ------------------------------------------------------------ albums

    fn album_grid(&mut self, ui: &mut Ui) {
        let albums = self.cache.albums.clone();
        if albums.is_empty() {
            self.empty_state(ui);
            return;
        }
        let c = self.theme.colors;
        let gap = 18.0;
        let width = ui.available_width() - 8.0;
        let per_row = ((width + gap) / (170.0 + gap)).floor().max(1.0) as usize;
        let card_w = (width - gap * (per_row as f32 - 1.0)) / per_row as f32;
        let row_h = card_w + 56.0;
        let rows = albums.len().div_ceil(per_row);

        ScrollArea::vertical()
            .id_salt("albums")
            .auto_shrink(false)
            .show_rows(ui, row_h, rows, |ui, range| {
                for row in range {
                    let (row_rect, _) = ui.allocate_exact_size(vec2(width, row_h), Sense::hover());
                    for col in 0..per_row {
                        let Some(album) = albums.get(row * per_row + col) else {
                            break;
                        };
                        let rect = Rect::from_min_size(
                            pos2(
                                row_rect.left() + col as f32 * (card_w + gap),
                                row_rect.top(),
                            ),
                            vec2(card_w, row_h - 14.0),
                        );
                        let resp = ui.interact(
                            rect,
                            Id::unique(("album", &album.artist, &album.title)),
                            Sense::click(),
                        );
                        let cover = Rect::from_min_size(rect.min, vec2(card_w, card_w));
                        self.paint_cover(
                            ui,
                            cover,
                            album.tracks.first().copied(),
                            CoverSize::Thumb,
                            10.0,
                        );
                        if resp.hovered() {
                            ui.painter()
                                .rect_filled(cover, 10.0, Color32::from_black_alpha(40));
                            let btn = Rect::from_center_size(
                                cover.right_bottom() - vec2(26.0, 26.0),
                                vec2(38.0, 38.0),
                            );
                            ui.painter().circle_filled(btn.center(), 19.0, c.accent.0);
                            paint_icon(
                                ui.painter(),
                                btn.shrink(11.0).translate(vec2(1.5, 0.0)),
                                Icon::Play,
                                c.accent_text.0,
                            );
                            if resp.clicked()
                                && ui
                                    .input(|i| i.pointer.interact_pos())
                                    .is_some_and(|p| btn.contains(p))
                            {
                                self.push(Command::PlayList {
                                    tracks: album.tracks.clone(),
                                    start: 0,
                                });
                                continue;
                            }
                        }
                        let tx = rect.left() + 2.0;
                        let g = truncated(
                            ui,
                            &album.title,
                            FontId::proportional(14.0),
                            c.text.0,
                            card_w - 4.0,
                        );
                        ui.painter()
                            .galley(pos2(tx, cover.bottom() + 8.0), g, c.text.0);
                        let sub = match album.year {
                            Some(y) => format!("{} · {y}", album.artist),
                            None => album.artist.clone(),
                        };
                        let g = truncated(
                            ui,
                            &sub,
                            FontId::proportional(12.5),
                            c.text_muted.0,
                            card_w - 4.0,
                        );
                        ui.painter()
                            .galley(pos2(tx, cover.bottom() + 28.0), g, c.text_muted.0);

                        if resp.clicked() {
                            self.push(Command::OpenAlbum {
                                artist: album.artist.clone(),
                                title: album.title.clone(),
                            });
                        }
                        let tracks = album.tracks.clone();
                        resp.context_menu(|ui| {
                            if ui.button("Play").clicked() {
                                self.push(Command::PlayList {
                                    tracks: tracks.clone(),
                                    start: 0,
                                });
                            }
                            if ui.button("Play next").clicked() {
                                self.push(Command::PlayNext(tracks.clone()));
                            }
                            if ui.button("Add to queue").clicked() {
                                self.push(Command::Enqueue(tracks.clone()));
                            }
                        });
                    }
                }
            });
    }

    fn paint_cover(
        &mut self,
        ui: &Ui,
        rect: Rect,
        track: Option<TrackId>,
        size: CoverSize,
        radius: f32,
    ) {
        let c = self.theme.colors;
        let path = track
            .and_then(|id| self.library.get(id))
            .map(|t| t.path.clone());
        match path.and_then(|p| self.covers.get(&p, size)) {
            Some(tex) => {
                egui::Image::from_texture(&tex)
                    .corner_radius(radius)
                    .paint_at(ui, rect);
            }
            None => {
                ui.painter().rect_filled(rect, radius, c.raised.0);
                let icon = Rect::from_center_size(rect.center(), rect.size() * 0.36);
                paint_icon(
                    ui.painter(),
                    icon,
                    Icon::Album,
                    lerp_color(c.raised.0, c.text_muted.0, 0.6),
                );
            }
        }
    }

    fn album_detail(&mut self, ui: &mut Ui, key: &(String, String)) {
        let theme = self.theme.clone();
        let c = theme.colors;
        let album: Option<Album> = self.library.albums().into_iter().find(|a| {
            a.artist.eq_ignore_ascii_case(&key.0) && a.title.eq_ignore_ascii_case(&key.1)
        });
        let Some(album) = album else {
            self.open_album = None;
            return;
        };
        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(150.0, 150.0), Sense::hover());
            self.paint_cover(
                ui,
                rect,
                album.tracks.first().copied(),
                CoverSize::Large,
                10.0,
            );
            ui.add_space(12.0);
            ui.vertical(|ui| {
                ui.add_space(14.0);
                ui.label(
                    RichText::new("ALBUM")
                        .size(10.5)
                        .strong()
                        .extra_letter_spacing(1.2)
                        .color(c.text_muted.0),
                );
                ui.label(
                    RichText::new(&album.title)
                        .size(26.0)
                        .strong()
                        .color(c.text.0),
                );
                if ui
                    .add(
                        egui::Label::new(RichText::new(&album.artist).size(15.0).color(c.accent.0))
                            .sense(Sense::click()),
                    )
                    .clicked()
                {
                    self.push(Command::OpenArtist(album.artist.clone()));
                }
                let mut meta = vec![
                    plural(album.tracks.len(), "track"),
                    format_total(album.duration),
                ];
                if let Some(y) = album.year {
                    meta.insert(0, y.to_string());
                }
                ui.label(
                    RichText::new(meta.join(" · "))
                        .size(12.5)
                        .color(c.text_muted.0),
                );
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    if accent_button(ui, &theme, "  Play  ").clicked() {
                        self.push(Command::PlayList {
                            tracks: album.tracks.clone(),
                            start: 0,
                        });
                    }
                    if ghost_button(ui, &theme, "Add to queue").clicked() {
                        self.push(Command::Enqueue(album.tracks.clone()));
                    }
                    if ghost_button(ui, &theme, "← All albums").clicked() {
                        self.open_album = None;
                    }
                });
            });
        });
        ui.add_space(14.0);
        let ids = Arc::new(album.tracks);
        self.track_table(ui, &ids, ListKind::Album, false);
    }

    // ----------------------------------------------------------- artists

    fn artists_view(&mut self, ui: &mut Ui) {
        let artists = self.cache.artists.clone();
        if artists.is_empty() {
            self.empty_state(ui);
            return;
        }
        let c = self.theme.colors;
        if self
            .open_artist
            .as_ref()
            .is_none_or(|a| !artists.iter().any(|(n, _)| n == a))
        {
            self.open_artist = artists.first().map(|(n, _)| n.clone());
        }
        let list_w = 220.0f32.min(ui.available_width() * 0.35);
        let full = ui.available_rect_before_wrap();
        let list_rect = Rect::from_min_size(full.min, vec2(list_w, full.height()));
        let detail_rect =
            Rect::from_min_max(pos2(full.left() + list_w + 16.0, full.top()), full.max);

        ui.scope_builder(UiBuilder::new().max_rect(list_rect), |ui| {
            ScrollArea::vertical()
                .id_salt("artist_list")
                .auto_shrink(false)
                .show_rows(ui, 30.0, artists.len(), |ui, range| {
                    for i in range {
                        let (name, ids) = &artists[i];
                        let selected = self.open_artist.as_deref() == Some(name.as_str());
                        let (rect, resp) = ui
                            .allocate_exact_size(vec2(ui.available_width(), 30.0), Sense::click());
                        if selected {
                            ui.painter().rect_filled(rect, 6.0, c.raised.0);
                        } else if resp.hovered() {
                            ui.painter()
                                .rect_filled(rect, 6.0, c.raised.0.gamma_multiply(0.6));
                        }
                        let count = ui.painter().layout_no_wrap(
                            ids.len().to_string(),
                            FontId::monospace(11.0),
                            c.text_muted.0,
                        );
                        let count_x = rect.right() - 8.0 - count.size().x;
                        ui.painter().galley(
                            pos2(count_x, rect.center().y - count.size().y / 2.0),
                            count,
                            c.text_muted.0,
                        );
                        let color = if selected { c.accent.0 } else { c.text.0 };
                        let g = truncated(
                            ui,
                            name,
                            FontId::proportional(13.5),
                            color,
                            count_x - rect.left() - 18.0,
                        );
                        ui.painter().galley(
                            pos2(rect.left() + 8.0, rect.center().y - g.size().y / 2.0),
                            g,
                            color,
                        );
                        if resp.clicked() {
                            self.open_artist = Some(name.clone());
                        }
                        if resp.double_clicked() {
                            self.push(Command::PlayList {
                                tracks: ids.clone(),
                                start: 0,
                            });
                        }
                    }
                });
        });

        let theme = self.theme.clone();
        ui.scope_builder(UiBuilder::new().max_rect(detail_rect), |ui| {
            let Some((name, ids)) = artists
                .iter()
                .find(|(n, _)| Some(n) == self.open_artist.as_ref())
            else {
                return;
            };
            ui.horizontal(|ui| {
                ui.label(RichText::new(name).size(20.0).strong().color(c.text.0));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if accent_button(ui, &theme, "  Play  ").clicked() {
                        self.push(Command::PlayList {
                            tracks: ids.clone(),
                            start: 0,
                        });
                    }
                });
            });
            ui.add_space(6.0);
            let ids = Arc::new(ids.clone());
            self.track_table(ui, &ids, ListKind::Library, false);
        });
        ui.allocate_rect(full, Sense::hover());
    }

    // ------------------------------------------------------------- queue

    fn queue_view(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        if self.queue.is_empty() {
            ui.add_space(40.0);
            ui.vertical_centered(|ui| {
                ui.label(
                    RichText::new("The queue is empty")
                        .size(16.0)
                        .color(c.text.0),
                );
                ui.label(
                    RichText::new(
                        "Double-click a song to start playing, or right-click → Add to queue.",
                    )
                    .color(c.text_muted.0),
                );
            });
            return;
        }
        ui.horizontal(|ui| {
            let mode = match (self.config.shuffle, self.config.repeat) {
                (true, r) => format!("Shuffle · {}", r.label()),
                (false, r) => r.label().to_owned(),
            };
            ui.label(RichText::new(mode).color(c.text_muted.0));
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if ghost_button(ui, &theme, "Clear queue").clicked() {
                    self.push(Command::ClearQueue);
                }
            });
        });
        ui.add_space(4.0);
        let ids = Arc::new(self.queue.iter().map(|(_, id)| id).collect::<Vec<_>>());
        self.track_table(ui, &ids, ListKind::Queue, false);
    }

    // -------------------------------------------------------- visualizer

    fn visualizer_view(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Visualizer")
                    .size(24.0)
                    .strong()
                    .color(c.text.0),
            );
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let mut kind = self.config.visualizer.kind;
                let options: Vec<(VisualizerKind, &str)> = VisualizerKind::ALL
                    .iter()
                    .map(|k| (*k, k.label()))
                    .collect();
                if segmented(ui, &theme, &mut kind, &options) {
                    self.config.visualizer.kind = kind;
                    self.config.visualizer.enabled = true;
                    self.mark_config_dirty();
                }
            });
        });
        ui.add_space(12.0);
        let rect = ui.available_rect_before_wrap();
        let rect = Rect::from_min_max(rect.min, pos2(rect.right(), rect.bottom() - 16.0));
        ui.painter()
            .rect_filled(rect, 14.0, lerp_color(c.background.0, c.surface.0, 0.6));
        let inner = rect.shrink(28.0);
        if self.config.visualizer.enabled {
            visualizer::paint(
                ui.painter(),
                // Leave room for the title and artist, plus a clear gap.
                inner.with_max_y(inner.bottom() - 72.0),
                &self.analyzer,
                &theme,
                &self.config.visualizer,
            );
        } else {
            ui.painter().text(
                inner.center(),
                Align2::CENTER_CENTER,
                "Visualizers are off — press Shift + V",
                FontId::proportional(15.0),
                c.text_muted.0,
            );
        }
        if let Some((_, t)) = self.current_track() {
            let title = t.title.clone();
            let artist = t.display_artist().to_owned();
            let p = ui.painter();
            p.text(
                pos2(inner.left(), inner.bottom() - 26.0),
                Align2::LEFT_BOTTOM,
                title,
                FontId::proportional(20.0),
                c.text.0,
            );
            p.text(
                pos2(inner.left(), inner.bottom()),
                Align2::LEFT_BOTTOM,
                artist,
                FontId::proportional(14.0),
                c.text_muted.0,
            );
        }
        ui.allocate_rect(rect, Sense::hover());
    }
}
