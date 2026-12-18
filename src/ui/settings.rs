//! Settings window: appearance & themes (with a live theme editor), library,
//! visualizer, shortcuts and developer-oriented "advanced" info.

use egui::{FontId, Rect, RichText, Sense, Stroke, Ui, pos2, vec2};

use super::widgets::{accent_button, card, ghost_button, key_caps, section_label, segmented};
use crate::{
    app::{Command, FaderApp, SHORTCUTS, SettingsTab, ThemeEditor},
    config::{Appearance, VisualizerKind},
    theme::{Hex, Theme, ThemeMode, ThemeOrigin},
};

impl FaderApp {
    pub(super) fn settings_window(&mut self, ctx: &egui::Context) {
        let mut open = self.show_settings;
        egui::Window::new(RichText::new("Settings").strong())
            .id(egui::Id::unique("settings"))
            .open(&mut open)
            .collapsible(false)
            .resizable(true)
            .default_size([640.0, 560.0])
            .min_width(480.0)
            .show(ctx, |ui| {
                let theme = self.theme.clone();
                let mut tab = self.settings_tab;
                segmented(
                    ui,
                    &theme,
                    &mut tab,
                    &[
                        (SettingsTab::Appearance, "Appearance"),
                        (SettingsTab::Library, "Library"),
                        (SettingsTab::Visualizer, "Visualizer"),
                        (SettingsTab::Shortcuts, "Shortcuts"),
                        (SettingsTab::Advanced, "Advanced"),
                    ],
                );
                self.settings_tab = tab;
                ui.add_space(10.0);
                egui::ScrollArea::vertical()
                    .auto_shrink(false)
                    .show(ui, |ui| match tab {
                        SettingsTab::Appearance => self.appearance_tab(ui),
                        SettingsTab::Library => self.library_tab(ui),
                        SettingsTab::Visualizer => self.visualizer_tab(ui),
                        SettingsTab::Shortcuts => shortcuts_list(ui, &theme),
                        SettingsTab::Advanced => self.advanced_tab(ui),
                    });
            });
        self.show_settings = open;
    }

    fn appearance_tab(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;

        section_label(ui, &theme, "Mode");
        let mut appearance = self.config.appearance;
        let opts: Vec<(Appearance, &str)> =
            Appearance::ALL.iter().map(|a| (*a, a.label())).collect();
        if segmented(ui, &theme, &mut appearance, &opts) {
            self.config.appearance = appearance;
            self.restyle();
            self.mark_config_dirty();
        }
        ui.label(
            RichText::new("System follows your OS setting. Pick a theme for each mode below.")
                .size(12.0)
                .color(c.text_muted.0),
        );

        self.accent_picker(ui, &theme);

        for mode in [ThemeMode::Dark, ThemeMode::Light] {
            ui.add_space(12.0);
            section_label(ui, &theme, &format!("{} theme", mode.label()));
            let entries: Vec<(Theme, bool)> = self
                .themes
                .names_for(mode)
                .map(|e| (e.theme.clone(), e.origin != ThemeOrigin::Builtin))
                .collect();
            let selected = match mode {
                ThemeMode::Dark => self.config.dark_theme.clone(),
                ThemeMode::Light => self.config.light_theme.clone(),
            };
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
                for (t, custom) in entries {
                    let is_sel = t.name.eq_ignore_ascii_case(&selected);
                    if theme_swatch(ui, &theme, &t, is_sel, custom).clicked() {
                        match mode {
                            ThemeMode::Dark => self.config.dark_theme = t.name.clone(),
                            ThemeMode::Light => self.config.light_theme = t.name.clone(),
                        }
                        self.restyle();
                        self.mark_config_dirty();
                    }
                }
            });
        }

        ui.add_space(12.0);
        section_label(ui, &theme, "Interface scale");
        let mut scale = self.config.ui_scale;
        if ui
            .add(
                egui::Slider::new(&mut scale, 0.75..=2.0)
                    .step_by(0.05)
                    .custom_formatter(|v, _| format!("{:.0}%", v * 100.0)),
            )
            .changed()
        {
            self.config.ui_scale = scale;
            ui.ctx().set_zoom_factor(scale);
            self.mark_config_dirty();
        }

        ui.add_space(14.0);
        section_label(ui, &theme, "Custom themes");
        self.theme_editor_ui(ui);
    }

    fn accent_picker(&mut self, ui: &mut Ui, theme: &Theme) {
        let c = theme.colors;
        ui.add_space(12.0);
        section_label(ui, theme, "App accent");
        if self.theme_editor.is_some() {
            ui.label(
                "Finish editing to restore the app accent. Previewing the theme’s own colours.",
            );
        } else {
            let mut accent = self.config.accent;
            ui.horizontal_wrapped(|ui| {
                if ui
                    .selectable_label(accent.is_none(), "Theme default")
                    .clicked()
                {
                    accent = None;
                }
                for (name, rgb) in [
                    ("Orange", 0xf17b41),
                    ("Gold", 0xeab308),
                    ("Green", 0x22c55e),
                    ("Teal", 0x14b8a6),
                    ("Blue", 0x3984f6),
                    ("Violet", 0x9461f5),
                    ("Rose", 0xf05283),
                ] {
                    let color = Hex::rgb(rgb);
                    let (rect, response) = ui.allocate_exact_size(vec2(24.0, 24.0), Sense::click());
                    ui.painter().circle_filled(rect.center(), 9.0, color.0);
                    let selected = accent == Some(color);
                    response.widget_info(|| {
                        egui::WidgetInfo::selected(
                            egui::Role::RadioButton,
                            ui.is_enabled(),
                            selected,
                            name,
                        )
                    });
                    if selected || response.hovered() || response.has_focus() {
                        ui.painter()
                            .circle_stroke(rect.center(), 11.5, Stroke::new(1.5, c.text.0));
                    }
                    if response.on_hover_text(name).clicked() {
                        accent = Some(color);
                    }
                }
                ui.label("Custom");
                let [r, g, b, _] = accent.unwrap_or(c.accent).0.to_srgba_unmultiplied();
                let mut rgb = [r, g, b];
                if ui.color_edit_button_srgb(&mut rgb).changed() {
                    let [r, g, b] = rgb;
                    accent = Some(Hex(egui::Color32::from_rgb(r, g, b)));
                }
            });
            ui.label(
                RichText::new(
                    "Applies to all themes. Lightness adjusts for contrast in each mode.",
                )
                .size(12.0)
                .color(c.text_muted.0),
            );
            if accent != self.config.accent {
                self.config.accent = accent;
                self.restyle();
                self.mark_config_dirty();
            }
        }
    }

    fn theme_editor_ui(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        let themes_dir = self.themes.dir().to_path_buf();

        if self.theme_editor.is_none() {
            ui.label(
                RichText::new(format!(
                    "Themes are TOML files in {}. Edits saved there apply instantly. \
                     Start from the current theme:",
                    themes_dir.display()
                ))
                .size(12.5)
                .color(c.text_muted.0),
            );
            ui.horizontal(|ui| {
                if accent_button(ui, &theme, "Customize current theme").clicked() {
                    let mut draft = self.themes.resolve(&theme.name, theme.mode).clone();
                    if self
                        .themes
                        .get(&draft.name)
                        .is_some_and(|e| e.origin == ThemeOrigin::Builtin)
                    {
                        draft.name = format!("{} (custom)", draft.name);
                    }
                    draft.author = None;
                    self.theme_editor = Some(ThemeEditor { draft });
                }
                if ghost_button(ui, &theme, "Open themes folder").clicked() {
                    self.push(Command::Reveal(themes_dir.join(".")));
                }
                if ghost_button(ui, &theme, "Copy as TOML").clicked() {
                    self.push(Command::CopyText(
                        self.themes.resolve(&theme.name, theme.mode).to_toml(),
                    ));
                }
            });
            if let Some(e) = self.themes.get(&theme.name)
                && let ThemeOrigin::User(path) = &e.origin
            {
                let path = path.clone();
                let name = theme.name.clone();
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("Active theme file: {}", path.display()))
                            .size(12.0)
                            .color(c.text_muted.0),
                    );
                    if ui
                        .small_button(RichText::new("Delete").color(c.danger.0))
                        .clicked()
                    {
                        if let Err(e) = self.themes.delete_user_theme(&name) {
                            self.toast_error(format!("{e:#}"));
                        }
                        self.restyle();
                    }
                });
            }
        } else {
            let mut save = false;
            let mut cancel = false;
            card(&theme).show(ui, |ui| {
                let editor = self.theme_editor.as_mut().expect("checked above");
                let draft = &mut editor.draft;
                ui.horizontal(|ui| {
                    ui.label("Name");
                    ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(220.0));
                    ui.label(
                        RichText::new(format!("{} · previewing live", draft.mode.label()))
                            .color(c.text_muted.0),
                    );
                });
                ui.horizontal(|ui| {
                    ui.label("Corner radius");
                    ui.add(egui::Slider::new(&mut draft.corner_radius, 0..=16));
                });
                ui.add_space(6.0);
                egui::Grid::new("palette")
                    .num_columns(3)
                    .spacing([14.0, 8.0])
                    .show(ui, |ui| {
                        for (key, label, help, color) in draft.colors.fields_mut() {
                            ui.label(label)
                                .on_hover_text(format!("{help}\nTOML key: colors.{key}"));
                            ui.color_edit_button_srgba(&mut color.0);
                            let hex = color.to_string();
                            if ui
                                .add(
                                    egui::Label::new(
                                        RichText::new(&hex)
                                            .font(FontId::monospace(12.0))
                                            .color(c.text_muted.0),
                                    )
                                    .sense(Sense::click()),
                                )
                                .on_hover_text("Click to copy")
                                .clicked()
                            {
                                ui.ctx().copy_text(hex);
                            }
                            ui.end_row();
                        }
                    });
                ui.add_space(8.0);
                ui.horizontal(|ui| {
                    save = accent_button(ui, &theme, "Save theme").clicked();
                    cancel = ghost_button(ui, &theme, "Discard").clicked();
                    if ghost_button(ui, &theme, "Copy as TOML").clicked() {
                        ui.ctx().copy_text(draft.to_toml());
                    }
                });
            });
            if save {
                let draft = self.theme_editor.take().expect("editing").draft;
                if draft.name.trim().is_empty() {
                    self.toast_error("Give the theme a name first");
                    self.theme_editor = Some(ThemeEditor { draft });
                } else {
                    match self.themes.save_user_theme(&draft) {
                        Ok(path) => {
                            match draft.mode {
                                ThemeMode::Dark => self.config.dark_theme = draft.name.clone(),
                                ThemeMode::Light => self.config.light_theme = draft.name.clone(),
                            }
                            self.mark_config_dirty();
                            self.toast(format!("Saved {}", path.display()));
                        }
                        Err(e) => {
                            self.toast_error(format!("{e:#}"));
                            self.theme_editor = Some(ThemeEditor { draft });
                        }
                    }
                }
                self.restyle();
            }
            if cancel {
                self.theme_editor = None;
                self.restyle();
            }
        }

        if !self.themes.errors.is_empty() {
            ui.add_space(8.0);
            for (path, err) in &self.themes.errors {
                ui.label(
                    RichText::new(format!(
                        "⚠ {}: {err}",
                        path.file_name().unwrap_or_default().to_string_lossy()
                    ))
                    .size(12.0)
                    .color(c.danger.0),
                );
            }
        }
    }

    fn library_tab(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        section_label(ui, &theme, "Music folders");
        let folders = self.config.library_folders.clone();
        if folders.is_empty() {
            ui.label(RichText::new("No folders yet.").color(c.text_muted.0));
        }
        for folder in folders {
            ui.horizontal(|ui| {
                ui.label(RichText::new(folder.display().to_string()).font(FontId::monospace(12.5)));
                if ui.small_button("Remove").clicked() {
                    self.push(Command::RemoveFolder(folder.clone()));
                }
            });
        }
        ui.add_space(6.0);
        ui.horizontal(|ui| {
            if accent_button(ui, &theme, "Add folder…").clicked() {
                self.push(Command::PickFolder);
            }
            if ghost_button(ui, &theme, "Rescan now").clicked() {
                self.push(Command::Rescan);
            }
        });
        ui.add_space(4.0);
        ui.horizontal(|ui| {
            ui.label(
                RichText::new("Or type a path:")
                    .size(12.0)
                    .color(c.text_muted.0),
            );
            let resp = ui.add(
                egui::TextEdit::singleline(&mut self.new_folder_text)
                    .hint_text("~/Music")
                    .desired_width(260.0),
            );
            let enter = resp.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            if (ui.small_button("Add").clicked() || enter)
                && !self.new_folder_text.trim().is_empty()
            {
                let path = expand_tilde(self.new_folder_text.trim());
                self.push(Command::AddFolder(path));
                self.new_folder_text.clear();
            }
        });

        ui.add_space(12.0);
        if ui
            .checkbox(
                &mut self.config.scan_on_startup,
                "Rescan folders on startup (only changed files are re-read)",
            )
            .changed()
        {
            self.mark_config_dirty();
        }
        ui.add_space(8.0);
        let stats = format!(
            "{} tracks · {} albums · {} artists{}",
            self.library.len_visible(),
            self.cache.albums.len(),
            self.cache.artists.len(),
            self.last_scan
                .map(|d| format!(" · last scan {d:.1?}"))
                .unwrap_or_default(),
        );
        ui.label(RichText::new(stats).color(c.text_muted.0));
        ui.label(
            RichText::new(format!(
                "Supported: {}",
                crate::library::AUDIO_EXTENSIONS.join(", ")
            ))
            .size(12.0)
            .color(c.text_muted.0),
        );
    }

    fn visualizer_tab(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        let mut changed = false;
        let v = &mut self.config.visualizer;
        changed |= ui.checkbox(&mut v.enabled, "Show visualizers").changed();
        ui.label(
            RichText::new("When off, no audio analysis runs at all.")
                .size(12.0)
                .color(c.text_muted.0),
        );
        ui.add_space(8.0);
        section_label(ui, &theme, "Style");
        let opts: Vec<(VisualizerKind, &str)> = VisualizerKind::ALL
            .iter()
            .map(|k| (*k, k.label()))
            .collect();
        changed |= segmented(ui, &theme, &mut v.kind, &opts);
        ui.add_space(10.0);
        egui::Grid::new("viz_grid")
            .num_columns(2)
            .spacing([16.0, 10.0])
            .show(ui, |ui| {
                ui.label("Bands");
                changed |= ui.add(egui::Slider::new(&mut v.bands, 8..=128)).changed();
                ui.end_row();
                ui.label("Smoothing");
                changed |= ui
                    .add(egui::Slider::new(&mut v.smoothing, 0.0..=0.95))
                    .changed();
                ui.end_row();
                ui.label("Sensitivity");
                changed |= ui
                    .add(egui::Slider::new(&mut v.sensitivity, 0.25..=4.0).logarithmic(true))
                    .changed();
                ui.end_row();
                ui.label("Frequency range");
                ui.horizontal(|ui| {
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut v.min_freq)
                                .range(10.0..=1000.0)
                                .suffix(" Hz")
                                .speed(1.0),
                        )
                        .changed();
                    ui.label("–");
                    changed |= ui
                        .add(
                            egui::DragValue::new(&mut v.max_freq)
                                .range(2000.0..=24_000.0)
                                .suffix(" Hz")
                                .speed(50.0),
                        )
                        .changed();
                });
                ui.end_row();
                ui.label("Peak markers");
                changed |= ui.checkbox(&mut v.peaks, "").changed();
                ui.end_row();
            });
        ui.add_space(10.0);
        ui.label(
            RichText::new("Colours come from the theme's Visualizer low / mid / high entries.")
                .size(12.0)
                .color(c.text_muted.0),
        );
        if changed {
            self.config.sanitize();
            self.mark_config_dirty();
        }
    }

    fn advanced_tab(&mut self, ui: &mut Ui) {
        let theme = self.theme.clone();
        let c = theme.colors;
        section_label(ui, &theme, "Files");
        let paths = [
            ("Config", self.paths.config_file.clone()),
            ("Themes", self.paths.themes_dir.clone()),
            ("Library cache", self.paths.library_cache()),
        ];
        egui::Grid::new("paths")
            .num_columns(3)
            .spacing([12.0, 6.0])
            .show(ui, |ui| {
                for (label, path) in paths {
                    ui.label(label);
                    ui.label(
                        RichText::new(path.display().to_string())
                            .font(FontId::monospace(12.0))
                            .color(c.text_muted.0),
                    );
                    ui.horizontal(|ui| {
                        if ui.small_button("Copy").clicked() {
                            self.push(Command::CopyText(path.display().to_string()));
                        }
                        if ui.small_button("Open").clicked() {
                            self.push(Command::Reveal(path.clone()));
                        }
                    });
                    ui.end_row();
                }
            });
        if let Some(err) = &self.config_error {
            ui.label(
                RichText::new(format!(
                    "config.toml has errors and is not being saved:\n{err}"
                ))
                .color(c.danger.0),
            );
        }

        ui.add_space(12.0);
        section_label(ui, &theme, "Audio output");
        match (self.engine.output_info(), self.engine.output_error()) {
            (Some(info), _) => {
                ui.label(
                    RichText::new(format!(
                        "{} Hz · {} ch · {} · buffer {}",
                        info.sample_rate, info.channels, info.sample_format, info.buffer_size
                    ))
                    .font(FontId::monospace(12.0)),
                );
            }
            (None, Some(err)) => {
                ui.label(RichText::new(format!("Not connected: {err}")).color(c.danger.0));
            }
            (None, None) => {
                ui.label("Not connected");
            }
        }
        if ghost_button(ui, &theme, "Reconnect default output").clicked() {
            self.push(Command::ReconnectAudio);
        }

        ui.add_space(12.0);
        section_label(ui, &theme, "Environment");
        ui.label(
            RichText::new(
                "RUST_LOG=fader=debug   verbose logging\n\
                 FADER_CONFIG_DIR       override the config directory\n\
                 FADER_CACHE_DIR        override the cache directory",
            )
            .font(FontId::monospace(12.0))
            .color(c.text_muted.0),
        );
        ui.add_space(8.0);
        ui.label(
            RichText::new(format!(
                "Fader {} · egui {}",
                env!("CARGO_PKG_VERSION"),
                "0.38"
            ))
            .size(12.0)
            .color(c.text_muted.0),
        );
    }
}

pub(super) fn shortcuts_list(ui: &mut Ui, theme: &Theme) {
    egui::Grid::new("shortcuts")
        .num_columns(2)
        .spacing([24.0, 6.0])
        .striped(false)
        .show(ui, |ui| {
            for (keys, what) in SHORTCUTS {
                key_caps(ui, theme, keys);
                ui.label(*what);
                ui.end_row();
            }
        });
}

/// A small preview card for a theme. Click to select.
fn theme_swatch(
    ui: &mut Ui,
    current: &Theme,
    t: &Theme,
    selected: bool,
    custom: bool,
) -> egui::Response {
    let (outer, resp) = ui.allocate_exact_size(vec2(150.0, 112.0), Sense::click());
    if !ui.is_rect_visible(outer) {
        return resp;
    }
    let rect = Rect::from_min_size(outer.min, vec2(150.0, 92.0));
    let p = ui.painter();
    let c = &t.colors;
    let r = 10.0;
    p.rect_filled(rect, r, c.background.0);
    // Sidebar strip and a "transport" bar.
    let side = Rect::from_min_size(rect.min, vec2(36.0, rect.height() - 20.0));
    p.rect_filled(
        side,
        egui::CornerRadius {
            nw: 10,
            ..Default::default()
        },
        c.surface.0,
    );
    let bar = Rect::from_min_max(pos2(rect.left(), rect.bottom() - 20.0), rect.max);
    p.rect_filled(
        bar,
        egui::CornerRadius {
            sw: 10,
            se: 10,
            ..Default::default()
        },
        c.surface.0,
    );
    p.circle_filled(bar.center(), 6.0, c.accent.0);
    // Text lines.
    for (i, w) in [70.0, 52.0, 60.0].into_iter().enumerate() {
        let y = rect.top() + 14.0 + i as f32 * 12.0;
        let color = if i == 0 { c.text.0 } else { c.text_muted.0 };
        p.rect_filled(
            Rect::from_min_size(pos2(side.right() + 10.0, y), vec2(w, 4.0)),
            2.0,
            color,
        );
    }
    // Visualizer gradient chips.
    for (i, col) in [c.viz_low, c.viz_mid, c.viz_high].into_iter().enumerate() {
        let x = rect.right() - 40.0 + i as f32 * 10.0;
        p.rect_filled(
            Rect::from_min_size(
                pos2(x, rect.top() + 46.0 - i as f32 * 6.0),
                vec2(6.0, 10.0 + i as f32 * 6.0),
            ),
            1.0,
            col.0,
        );
    }
    let border = if selected {
        Stroke::new(2.5, current.colors.accent.0)
    } else if resp.hovered() {
        Stroke::new(1.5, current.colors.text_muted.0)
    } else {
        Stroke::new(1.0, current.colors.border.0)
    };
    p.rect_stroke(rect, r, border, egui::StrokeKind::Outside);
    let label = if custom {
        format!("{} ✎", t.name)
    } else {
        t.name.clone()
    };
    let resp = resp.on_hover_text(if custom {
        "Custom theme"
    } else {
        "Built-in theme"
    });
    ui.painter().text(
        pos2(rect.left() + 2.0, rect.bottom() + 4.0),
        egui::Align2::LEFT_TOP,
        label,
        FontId::proportional(12.0),
        if selected {
            current.colors.text.0
        } else {
            current.colors.text_muted.0
        },
    );
    resp
}

fn expand_tilde(s: &str) -> std::path::PathBuf {
    if let Some(rest) = s.strip_prefix("~/")
        && let Some(home) = directories::UserDirs::new()
    {
        return home.home_dir().join(rest);
    }
    std::path::PathBuf::from(s)
}
