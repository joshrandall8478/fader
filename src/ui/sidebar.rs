//! Left sidebar: logo, navigation, library folders, scan status.

use egui::{FontId, Rect, RichText, Sense, Ui, pos2, vec2};

use super::{
    icons::{Icon, icon_button, paint_icon, paint_logo},
    widgets::{section_label, truncated},
};
use crate::{
    app::{Command, FaderApp, View},
    theme::lerp_color,
    util::{format_total, plural},
};

impl FaderApp {
    pub(super) fn sidebar(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;

        ui.horizontal(|ui| {
            let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
            paint_logo(ui.painter(), rect, &theme);
            ui.add_space(4.0);
            ui.label(RichText::new("Fader").size(19.0).strong().color(c.text.0));
        });
        ui.add_space(14.0);

        section_label(ui, &theme, "Library");
        for view in View::ALL {
            let icon = match view {
                View::Songs => Icon::Songs,
                View::Albums => Icon::Album,
                View::Artists => Icon::Artist,
                View::Queue => Icon::Queue,
                View::Visualizer => Icon::Visualizer,
            };
            let badge = match view {
                View::Songs => Some(self.library.len_visible()),
                View::Queue if !self.queue.is_empty() => Some(self.queue.len()),
                _ => None,
            };
            if self
                .nav_item(ui, icon, view.label(), badge, self.view == view)
                .clicked()
            {
                self.push(Command::Navigate(view));
            }
        }

        ui.add_space(12.0);
        section_label(ui, &theme, "Folders");
        let folders = self.config.library_folders.clone();
        if folders.is_empty() {
            ui.label(
                RichText::new("No folders yet")
                    .color(c.text_muted.0)
                    .size(12.5),
            );
        }
        for folder in folders {
            let name = folder
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| folder.display().to_string());
            let resp = self.nav_item(ui, Icon::Folder, &name, None, false);
            let resp = resp.on_hover_text(folder.display().to_string());
            resp.context_menu(|ui| {
                if ui.button("Rescan").clicked() {
                    self.push(Command::Rescan);
                }
                if ui.button("Open in file manager").clicked() {
                    self.push(Command::Reveal(folder.clone()));
                }
                if ui.button("Copy path").clicked() {
                    self.push(Command::CopyText(folder.display().to_string()));
                }
                ui.separator();
                if ui
                    .button(RichText::new("Remove from library").color(c.danger.0))
                    .clicked()
                {
                    self.push(Command::RemoveFolder(folder.clone()));
                }
            });
        }
        if self
            .nav_item(ui, Icon::Plus, "Add folder…", None, false)
            .clicked()
        {
            self.push(Command::PickFolder);
        }

        // Pin the status block and tool buttons to the bottom.
        let bottom_h = 66.0;
        let remaining = ui.available_height() - bottom_h;
        if remaining > 0.0 {
            ui.add_space(remaining);
        }
        ui.separator();
        let status = match self.scan_progress {
            Some((done, total)) if total > 0 => format!("Scanning… {done} / {total}"),
            Some(_) => "Scanning…".to_owned(),
            None => format!(
                "{} · {}",
                plural(self.library.len_visible(), "track"),
                format_total(self.library.total_duration())
            ),
        };
        ui.horizontal(|ui| {
            if self.is_scanning() {
                ui.add(egui::Spinner::new().size(12.0).color(c.accent.0));
            }
            ui.label(RichText::new(status).size(11.5).color(c.text_muted.0));
            if !self.is_scanning() && !self.config.library_folders.is_empty() {
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if icon_button(ui, &theme, Icon::Refresh, 22.0, "Rescan library", false)
                        .clicked()
                    {
                        self.push(Command::Rescan);
                    }
                });
            }
        });
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            let dark = ui.ctx().theme() == egui::Theme::Dark;
            let (icon, tip) = if dark {
                (Icon::Sun, "Switch to light mode (T)")
            } else {
                (Icon::Moon, "Switch to dark mode (T)")
            };
            if icon_button(ui, &theme, icon, 30.0, tip, false).clicked() {
                self.push(Command::ToggleAppearance);
            }
            if icon_button(
                ui,
                &theme,
                Icon::Settings,
                30.0,
                "Settings (Ctrl/Cmd + ,)",
                self.show_settings,
            )
            .clicked()
            {
                self.push(Command::OpenSettings);
            }
            if icon_button(
                ui,
                &theme,
                Icon::Keyboard,
                30.0,
                "Keyboard shortcuts (?)",
                self.show_shortcuts,
            )
            .clicked()
            {
                self.push(Command::ToggleShortcuts);
            }
            if icon_button(
                ui,
                &theme,
                Icon::Code,
                30.0,
                "Developer panel (F12)",
                self.show_dev,
            )
            .clicked()
            {
                self.push(Command::ToggleDev);
            }
        });
    }

    /// One full-width navigation row: icon, label, optional count badge.
    fn nav_item(
        &self,
        ui: &mut Ui,
        icon: Icon,
        label: &str,
        badge: Option<usize>,
        selected: bool,
    ) -> egui::Response {
        let c = &self.theme.colors;
        let width = ui.available_width();
        let (rect, resp) = ui.allocate_exact_size(vec2(width, 32.0), Sense::click());
        if ui.is_rect_visible(rect) {
            let p = ui.painter();
            if selected {
                p.rect_filled(rect, 8.0, c.raised.0);
                let bar = Rect::from_min_size(
                    pos2(rect.left(), rect.top() + 8.0),
                    vec2(3.0, rect.height() - 16.0),
                );
                p.rect_filled(bar, 2.0, c.accent.0);
            } else if resp.hovered() {
                p.rect_filled(rect, 8.0, lerp_color(c.surface.0, c.raised.0, 0.6));
            }
            let icon_rect =
                Rect::from_center_size(pos2(rect.left() + 22.0, rect.center().y), vec2(18.0, 18.0));
            let icon_color = if selected { c.accent.0 } else { c.text_muted.0 };
            paint_icon(p, icon_rect, icon, icon_color);

            let mut text_right = rect.right() - 8.0;
            if let Some(n) = badge {
                let g = p.layout_no_wrap(n.to_string(), FontId::monospace(11.0), c.text_muted.0);
                let pos = pos2(
                    rect.right() - 10.0 - g.size().x,
                    rect.center().y - g.size().y / 2.0,
                );
                text_right = pos.x - 6.0;
                p.galley(pos, g, c.text_muted.0);
            }
            let text_color = if selected {
                c.text.0
            } else {
                lerp_color(c.text_muted.0, c.text.0, 0.6)
            };
            let x = rect.left() + 40.0;
            let g = truncated(
                ui,
                label,
                FontId::proportional(14.0),
                text_color,
                text_right - x,
            );
            p.galley(pos2(x, rect.center().y - g.size().y / 2.0), g, text_color);
        }
        resp
    }
}
