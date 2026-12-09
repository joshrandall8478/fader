//! `Hex`: an egui colour that (de)serialises as a CSS-style hex string.

use std::{fmt, str::FromStr};

use egui::Color32;
use serde::{Deserialize, Deserializer, Serialize, Serializer};

/// A colour written as `#rgb`, `#rrggbb` or `#rrggbbaa` (alpha is straight,
/// not premultiplied, like in CSS).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct Hex(pub Color32);

impl Hex {
    /// `const` constructor for opaque colours, e.g. `Hex::rgb(0xe8834e)`.
    pub const fn rgb(rgb: u32) -> Self {
        Self(Color32::from_rgb(
            ((rgb >> 16) & 0xff) as u8,
            ((rgb >> 8) & 0xff) as u8,
            (rgb & 0xff) as u8,
        ))
    }
}

impl From<Color32> for Hex {
    fn from(c: Color32) -> Self {
        Self(c)
    }
}

impl fmt::Display for Hex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [r, g, b, a] = self.0.to_srgba_unmultiplied();
        if a == 255 {
            write!(f, "#{r:02x}{g:02x}{b:02x}")
        } else {
            write!(f, "#{r:02x}{g:02x}{b:02x}{a:02x}")
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
pub struct ParseHexError(String);

impl fmt::Display for ParseHexError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid colour {:?}: expected #rgb, #rrggbb or #rrggbbaa",
            self.0
        )
    }
}

impl std::error::Error for ParseHexError {}

impl FromStr for Hex {
    type Err = ParseHexError;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        let err = || ParseHexError(s.to_owned());
        let digits = s.trim().trim_start_matches('#');
        if !digits.chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(err());
        }
        let byte = |i: usize| u8::from_str_radix(&digits[i..i + 2], 16).map_err(|_| err());
        let nibble = |i: usize| {
            u8::from_str_radix(&digits[i..=i], 16)
                .map(|n| n * 17)
                .map_err(|_| err())
        };
        let (r, g, b, a) = match digits.len() {
            3 => (nibble(0)?, nibble(1)?, nibble(2)?, 255),
            6 => (byte(0)?, byte(2)?, byte(4)?, 255),
            8 => (byte(0)?, byte(2)?, byte(4)?, byte(6)?),
            _ => return Err(err()),
        };
        Ok(Self(Color32::from_rgba_unmultiplied(r, g, b, a)))
    }
}

impl Serialize for Hex {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        s.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Hex {
    fn deserialize<D: Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        s.parse().map_err(serde::de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_all_forms() {
        assert_eq!("#e8834e".parse::<Hex>().unwrap(), Hex::rgb(0xe8834e));
        assert_eq!("E8834E".parse::<Hex>().unwrap(), Hex::rgb(0xe8834e));
        assert_eq!("#fff".parse::<Hex>().unwrap(), Hex::rgb(0xffffff));
        let translucent: Hex = "#ff000080".parse().unwrap();
        assert_eq!(translucent.0.to_srgba_unmultiplied()[3], 0x80);
    }

    #[test]
    fn rejects_garbage() {
        for bad in ["", "#", "#12", "#12345", "#gggggg", "#1234567", "rust"] {
            assert!(bad.parse::<Hex>().is_err(), "{bad:?} should not parse");
        }
    }

    #[test]
    fn display_round_trips() {
        for s in ["#e8834e", "#000000", "#ff000080"] {
            assert_eq!(s.parse::<Hex>().unwrap().to_string(), s);
        }
    }
}
