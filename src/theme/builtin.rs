//! Built-in themes. The defaults are "Rust Dark" and "Rust Light": warm
//! charcoal / warm paper with a light rusty-orange accent.

use super::{Hex, Palette, Theme, ThemeMode};

pub const DEFAULT_DARK: &str = "Rust Dark";
pub const DEFAULT_LIGHT: &str = "Rust Light";

fn theme(name: &str, mode: ThemeMode, colors: Palette) -> Theme {
    Theme {
        name: name.to_owned(),
        author: Some("Fader".to_owned()),
        mode,
        corner_radius: 8,
        colors,
    }
}

/// All themes that ship with Fader, dark ones first.
pub fn builtin_themes() -> Vec<Theme> {
    use ThemeMode::{Dark, Light};
    vec![
        theme(
            DEFAULT_DARK,
            Dark,
            Palette {
                accent: Hex::rgb(0xe8834e),
                accent_text: Hex::rgb(0x1b120d),
                background: Hex::rgb(0x151211),
                surface: Hex::rgb(0x1c1816),
                raised: Hex::rgb(0x28221f),
                border: Hex::rgb(0x362e29),
                text: Hex::rgb(0xeee7e1),
                text_muted: Hex::rgb(0xa0958c),
                viz_low: Hex::rgb(0xa4441f),
                viz_mid: Hex::rgb(0xe8834e),
                viz_high: Hex::rgb(0xf7c99b),
                danger: Hex::rgb(0xe5534b),
            },
        ),
        theme(
            "Ember",
            Dark,
            Palette {
                accent: Hex::rgb(0xff6b3d),
                accent_text: Hex::rgb(0x1a0d08),
                background: Hex::rgb(0x100d0c),
                surface: Hex::rgb(0x171211),
                raised: Hex::rgb(0x241b18),
                border: Hex::rgb(0x33261f),
                text: Hex::rgb(0xf3e9e4),
                text_muted: Hex::rgb(0xa08f87),
                viz_low: Hex::rgb(0x7a1f0e),
                viz_mid: Hex::rgb(0xff6b3d),
                viz_high: Hex::rgb(0xffd36b),
                danger: Hex::rgb(0xff4d4d),
            },
        ),
        theme(
            "Patina",
            Dark,
            Palette {
                accent: Hex::rgb(0x5bc0a8),
                accent_text: Hex::rgb(0x0d1a17),
                background: Hex::rgb(0x111716),
                surface: Hex::rgb(0x16201e),
                raised: Hex::rgb(0x1f2c29),
                border: Hex::rgb(0x2b3b37),
                text: Hex::rgb(0xe3eeea),
                text_muted: Hex::rgb(0x8fa39d),
                viz_low: Hex::rgb(0x2e6e62),
                viz_mid: Hex::rgb(0x5bc0a8),
                viz_high: Hex::rgb(0xd9a066),
                danger: Hex::rgb(0xe36d5d),
            },
        ),
        theme(
            "Graphite",
            Dark,
            Palette {
                accent: Hex::rgb(0xe07b45),
                accent_text: Hex::rgb(0x18120e),
                background: Hex::rgb(0x141416),
                surface: Hex::rgb(0x1a1a1d),
                raised: Hex::rgb(0x252529),
                border: Hex::rgb(0x323238),
                text: Hex::rgb(0xe8e8ea),
                text_muted: Hex::rgb(0x9898a0),
                viz_low: Hex::rgb(0x6b6b75),
                viz_mid: Hex::rgb(0xe07b45),
                viz_high: Hex::rgb(0xffd0a8),
                danger: Hex::rgb(0xe5534b),
            },
        ),
        theme(
            "Rust High Contrast",
            Dark,
            Palette {
                accent: Hex::rgb(0xff9a57),
                accent_text: Hex::rgb(0x000000),
                background: Hex::rgb(0x000000),
                surface: Hex::rgb(0x0a0a0a),
                raised: Hex::rgb(0x1c1c1c),
                border: Hex::rgb(0x6e6e6e),
                text: Hex::rgb(0xffffff),
                text_muted: Hex::rgb(0xd0d0d0),
                viz_low: Hex::rgb(0xff6a1a),
                viz_mid: Hex::rgb(0xff9a57),
                viz_high: Hex::rgb(0xffffff),
                danger: Hex::rgb(0xff5c5c),
            },
        ),
        theme(
            DEFAULT_LIGHT,
            Light,
            Palette {
                accent: Hex::rgb(0xcf6a32),
                accent_text: Hex::rgb(0xffffff),
                background: Hex::rgb(0xfbf8f5),
                surface: Hex::rgb(0xf3eee9),
                raised: Hex::rgb(0xe9e2db),
                border: Hex::rgb(0xdcd2c9),
                text: Hex::rgb(0x2b221d),
                text_muted: Hex::rgb(0x78695f),
                viz_low: Hex::rgb(0xf0b48a),
                viz_mid: Hex::rgb(0xde7a43),
                viz_high: Hex::rgb(0xa8441b),
                danger: Hex::rgb(0xc93c32),
            },
        ),
        theme(
            "Sandstone",
            Light,
            Palette {
                accent: Hex::rgb(0xb5562a),
                accent_text: Hex::rgb(0xffffff),
                background: Hex::rgb(0xf7f0e6),
                surface: Hex::rgb(0xefe5d8),
                raised: Hex::rgb(0xe4d7c6),
                border: Hex::rgb(0xd5c5b1),
                text: Hex::rgb(0x33271e),
                text_muted: Hex::rgb(0x7d6b5c),
                viz_low: Hex::rgb(0xe9b98f),
                viz_mid: Hex::rgb(0xc9703f),
                viz_high: Hex::rgb(0x7e3415),
                danger: Hex::rgb(0xb83a2e),
            },
        ),
        theme(
            "Porcelain",
            Light,
            Palette {
                accent: Hex::rgb(0xd46a2e),
                accent_text: Hex::rgb(0xffffff),
                background: Hex::rgb(0xffffff),
                surface: Hex::rgb(0xf6f6f7),
                raised: Hex::rgb(0xececee),
                border: Hex::rgb(0xdedee2),
                text: Hex::rgb(0x1f1f23),
                text_muted: Hex::rgb(0x6e6e78),
                viz_low: Hex::rgb(0xf2b48c),
                viz_mid: Hex::rgb(0xd46a2e),
                viz_high: Hex::rgb(0x7a2e0e),
                danger: Hex::rgb(0xc8372d),
            },
        ),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_exist_with_the_right_mode() {
        let themes = builtin_themes();
        let find = |n: &str| themes.iter().find(|t| t.name == n).unwrap();
        assert!(find(DEFAULT_DARK).is_dark());
        assert!(!find(DEFAULT_LIGHT).is_dark());
    }

    #[test]
    fn names_are_unique() {
        let themes = builtin_themes();
        let mut names: Vec<_> = themes.iter().map(|t| t.name.to_lowercase()).collect();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), themes.len());
    }
}
