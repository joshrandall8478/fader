//! Themes: a small, semantic palette that is mapped onto egui's style.
//!
//! A theme is deliberately tiny — a dozen named colours plus a corner radius —
//! so that writing one by hand is easy. Theme files are TOML:
//!
//! ```toml
//! name = "My Theme"
//! mode = "dark"            # "dark" or "light"
//! extends = "Rust Dark"    # optional: inherit every colour you don't set
//! corner_radius = 8        # optional
//!
//! [colors]
//! accent = "#e8834e"
//! background = "#161311"
//! ```
//!
//! Drop the file into the `themes/` folder of the config directory and it
//! shows up in Settings → Appearance. Fader watches that folder, so saved
//! edits apply live. `fader --dump-theme "Rust Dark"` prints a complete
//! starting point.

mod builtin;
mod color;
mod registry;

pub use builtin::{DEFAULT_DARK, DEFAULT_LIGHT, builtin_themes};
pub use color::Hex;
pub use registry::{ThemeOrigin, ThemeRegistry};

use egui::{Color32, CornerRadius, Stroke, Style, Visuals};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ThemeMode {
    Light,
    #[default]
    Dark,
}

impl ThemeMode {
    pub fn is_dark(self) -> bool {
        self == Self::Dark
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Light => "Light",
            Self::Dark => "Dark",
        }
    }
}

impl From<egui::Theme> for ThemeMode {
    fn from(t: egui::Theme) -> Self {
        match t {
            egui::Theme::Light => Self::Light,
            egui::Theme::Dark => Self::Dark,
        }
    }
}

/// Declares the palette once and derives the full struct, a "partial" struct
/// (for theme files that only override some colours), and editor metadata.
macro_rules! palette {
    ($( $field:ident => $label:literal, $help:literal; )*) => {
        /// The complete set of colours a theme defines.
        #[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
        pub struct Palette {
            $( #[doc = $help] pub $field: Hex, )*
        }

        /// Same fields as [`Palette`], all optional. Used when parsing theme files.
        #[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
        #[serde(deny_unknown_fields)]
        pub struct PartialPalette {
            $( #[serde(default, skip_serializing_if = "Option::is_none")] pub $field: Option<Hex>, )*
        }

        impl Palette {
            /// Overlay the colours that `partial` sets.
            pub fn merged(mut self, partial: &PartialPalette) -> Self {
                $( if let Some(c) = partial.$field { self.$field = c; } )*
                self
            }

            pub fn to_partial(self) -> PartialPalette {
                PartialPalette { $( $field: Some(self.$field), )* }
            }

            /// `(toml key, label, help, colour)` for each entry, for the theme editor.
            pub fn fields_mut(&mut self) -> Vec<(&'static str, &'static str, &'static str, &mut Hex)> {
                vec![$( (stringify!($field), $label, $help, &mut self.$field), )*]
            }
        }
    };
}

palette! {
    accent => "Accent", "Primary brand colour: play button, progress, selection.";
    accent_text => "Text on accent", "Text and icons drawn on top of the accent colour.";
    background => "Background", "Main content area.";
    surface => "Surface", "Sidebars, transport bar and windows.";
    raised => "Raised", "Cards, inputs and hovered rows.";
    border => "Border", "Separators and outlines.";
    text => "Text", "Primary text.";
    text_muted => "Muted text", "Secondary text such as artist names and durations.";
    viz_low => "Visualizer low", "Visualizer gradient: quiet end.";
    viz_mid => "Visualizer mid", "Visualizer gradient: middle.";
    viz_high => "Visualizer high", "Visualizer gradient: loud end.";
    danger => "Error", "Errors and destructive actions.";
}

/// A fully resolved theme.
#[derive(Clone, Debug, PartialEq)]
pub struct Theme {
    pub name: String,
    pub author: Option<String>,
    pub mode: ThemeMode,
    pub corner_radius: u8,
    pub colors: Palette,
}

/// On-disk representation of a theme. Every field except `name` is optional
/// when `extends` is given (or falls back to the default theme for `mode`).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ThemeFile {
    pub name: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub author: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ThemeMode>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extends: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub corner_radius: Option<u8>,
    #[serde(default)]
    pub colors: PartialPalette,
}

impl Theme {
    pub fn is_dark(&self) -> bool {
        self.mode.is_dark()
    }

    /// Keep accent marks visible on the theme background, and choose the
    /// higher-contrast foreground for buttons filled with the accent.
    pub fn apply_accent(&mut self, accent: Hex) {
        fn luminance(color: Color32) -> f32 {
            let [r, g, b, _] = egui::Rgba::from(color).to_array();
            0.2126 * r + 0.7152 * g + 0.0722 * b
        }

        let bg = luminance(self.colors.background.0) + 0.05;
        let requested = accent.0.to_opaque();
        for step in 0..=20 {
            let color = lerp_color(requested, self.colors.text.0, step as f32 / 20.0);
            let light = luminance(color) + 0.05;
            if light.max(bg) / light.min(bg) >= 3.0 || step == 20 {
                self.colors.accent = Hex(color);
                // Use the contrast-adjusted accent for every visualizer.
                self.colors.viz_low = Hex(lerp_color(self.colors.background.0, color, 0.55));
                self.colors.viz_mid = Hex(color);
                self.colors.viz_high = Hex(lerp_color(color, self.colors.text.0, 0.45));
                self.colors.accent_text = Hex(if light / 0.05 >= 1.05 / light {
                    Color32::BLACK
                } else {
                    Color32::WHITE
                });
                break;
            }
        }
    }

    /// Serialises this theme as a complete, standalone theme file.
    pub fn to_toml(&self) -> String {
        let file = ThemeFile {
            name: self.name.clone(),
            author: self.author.clone(),
            mode: Some(self.mode),
            extends: None,
            corner_radius: Some(self.corner_radius),
            colors: self.colors.to_partial(),
        };
        let body = toml::to_string_pretty(&file).unwrap_or_default();
        format!(
            "# Fader theme. Save as <config>/themes/<name>.toml\n\
             # Colours are #rrggbb or #rrggbbaa. Remove any line to inherit it.\n\n{body}"
        )
    }

    /// Samples the visualizer gradient at `t` in `0..=1`.
    pub fn viz_gradient(&self, t: f32) -> Color32 {
        let c = &self.colors;
        let t = t.clamp(0.0, 1.0);
        if t < 0.5 {
            lerp_color(c.viz_low.0, c.viz_mid.0, t * 2.0)
        } else {
            lerp_color(c.viz_mid.0, c.viz_high.0, (t - 0.5) * 2.0)
        }
    }

    /// Builds a complete egui [`Style`] from this theme.
    pub fn style(&self, base: &Style) -> Style {
        let mut style = base.clone();
        self.apply(&mut style);
        style
    }

    /// Maps the palette onto egui's visuals and tunes spacing for a calmer look.
    pub fn apply(&self, style: &mut Style) {
        let c = &self.colors;
        let r = CornerRadius::same(self.corner_radius);
        let mut v = if self.is_dark() {
            Visuals::dark()
        } else {
            Visuals::light()
        };

        let hover_fill = lerp_color(c.raised.0, c.accent.0, 0.14);
        let active_fill = lerp_color(c.raised.0, c.accent.0, 0.28);

        v.dark_mode = self.is_dark();
        v.override_text_color = None;
        v.weak_text_color = Some(c.text_muted.0);
        v.hyperlink_color = c.accent.0;
        v.faint_bg_color = lerp_color(c.background.0, c.raised.0, 0.45);
        v.extreme_bg_color = lerp_color(c.background.0, c.raised.0, 0.35);
        v.text_edit_bg_color = Some(c.raised.0);
        v.panel_fill = c.surface.0;
        v.window_fill = c.surface.0;
        v.window_stroke = Stroke::new(1.0, c.border.0);
        v.window_corner_radius = CornerRadius::same(self.corner_radius.saturating_add(4));
        v.menu_corner_radius = r;
        v.error_fg_color = c.danger.0;
        v.warn_fg_color = lerp_color(c.accent.0, c.danger.0, 0.35);
        v.slider_trailing_fill = true;
        v.selection.bg_fill = c
            .accent
            .0
            .gamma_multiply(if self.is_dark() { 0.38 } else { 0.30 });
        v.selection.stroke = Stroke::new(1.0, c.accent.0);

        let w = &mut v.widgets;
        w.noninteractive.bg_fill = c.surface.0;
        w.noninteractive.weak_bg_fill = c.surface.0;
        w.noninteractive.bg_stroke = Stroke::new(1.0, c.border.0);
        w.noninteractive.fg_stroke = Stroke::new(1.0, c.text.0);
        w.noninteractive.corner_radius = r;

        w.inactive.bg_fill = c.raised.0;
        w.inactive.weak_bg_fill = c.raised.0;
        w.inactive.bg_stroke = Stroke::NONE;
        w.inactive.fg_stroke = Stroke::new(1.0, c.text.0);
        w.inactive.corner_radius = r;

        w.hovered.bg_fill = hover_fill;
        w.hovered.weak_bg_fill = hover_fill;
        w.hovered.bg_stroke = Stroke::new(1.0, c.accent.0.gamma_multiply(0.6));
        w.hovered.fg_stroke = Stroke::new(1.5, c.text.0);
        w.hovered.corner_radius = r;
        w.hovered.expansion = 0.0;

        w.active.bg_fill = active_fill;
        w.active.weak_bg_fill = active_fill;
        w.active.bg_stroke = Stroke::new(1.0, c.accent.0);
        w.active.fg_stroke = Stroke::new(2.0, c.text.0);
        w.active.corner_radius = r;
        w.active.expansion = 0.0;

        w.open.bg_fill = hover_fill;
        w.open.weak_bg_fill = hover_fill;
        w.open.bg_stroke = Stroke::new(1.0, c.border.0);
        w.open.fg_stroke = Stroke::new(1.0, c.text.0);
        w.open.corner_radius = r;

        style.visuals = v;

        let s = &mut style.spacing;
        s.item_spacing = egui::vec2(8.0, 6.0);
        s.button_padding = egui::vec2(10.0, 5.0);
        s.interact_size.y = 26.0;
        s.window_margin = egui::Margin::same(14);
        s.menu_margin = egui::Margin::same(6);
        s.slider_rail_height = 4.0;
        s.scroll.floating = true;
        s.scroll.bar_width = 8.0;
    }
}

pub fn lerp_color(a: Color32, b: Color32, t: f32) -> Color32 {
    let t = t.clamp(0.0, 1.0);
    let l = |x: u8, y: u8| (x as f32 + (y as f32 - x as f32) * t).round() as u8;
    Color32::from_rgba_premultiplied(
        l(a.r(), b.r()),
        l(a.g(), b.g()),
        l(a.b(), b.b()),
        l(a.a(), b.a()),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn builtin_themes_round_trip_through_toml() {
        for theme in builtin_themes() {
            let text = theme.to_toml();
            let file: ThemeFile = toml::from_str(&text).expect("builtin theme serialises");
            assert_eq!(file.name, theme.name);
            let resolved = Palette::merged(theme.colors, &file.colors);
            assert_eq!(resolved, theme.colors);
        }
    }

    #[test]
    fn palette_fields_cover_every_colour() {
        let mut p = builtin_themes()[0].colors;
        let serialized = toml::to_string(&p.to_partial()).unwrap();
        assert_eq!(p.fields_mut().len(), serialized.lines().count());
        for (key, ..) in p.fields_mut() {
            assert!(serialized.contains(&format!("{key} = ")), "{key} missing");
        }
    }

    #[test]
    fn unknown_colour_keys_are_rejected() {
        let err = toml::from_str::<ThemeFile>("name = \"x\"\n[colors]\naccnet = \"#fff\"\n");
        assert!(err.is_err(), "typos in colour names should be reported");
    }

    #[test]
    fn accent_adapts_to_both_modes_and_tints_visualizers() {
        for mut theme in builtin_themes() {
            let original = theme.colors;
            theme.apply_accent(original.background);
            assert_ne!(theme.colors.accent, original.background);
            assert_eq!(theme.colors.viz_mid, theme.colors.accent);
            theme.apply_accent(Hex(if theme.is_dark() {
                Color32::WHITE
            } else {
                Color32::BLACK
            }));
            assert_eq!(
                theme.colors.accent_text.0,
                if theme.is_dark() {
                    Color32::BLACK
                } else {
                    Color32::WHITE
                }
            );
            theme.apply_accent(Hex(Color32::from_rgb(57, 132, 246)));
            let accent = theme.colors.accent.0;
            assert_eq!(
                theme.viz_gradient(0.0),
                lerp_color(original.background.0, accent, 0.55)
            );
            assert_eq!(theme.viz_gradient(0.5), accent);
            assert_eq!(
                theme.viz_gradient(1.0),
                lerp_color(accent, original.text.0, 0.45)
            );
        }
    }

    #[test]
    fn lerp_endpoints() {
        let a = Color32::from_rgb(0, 0, 0);
        let b = Color32::from_rgb(200, 100, 50);
        assert_eq!(lerp_color(a, b, 0.0), a);
        assert_eq!(lerp_color(a, b, 1.0), b);
        assert_eq!(lerp_color(a, b, 0.5), Color32::from_rgb(100, 50, 25));
    }
}
