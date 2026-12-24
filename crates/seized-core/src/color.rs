//! Colours of page content (T2.13; spec UI-039, GED-049): an index into a 256-colour
//! palette, as CAD programs store them.
//!
//! - 0–31 depend on the background: colour 0 is the drawing ink, black on white and green on
//!   black, and the others keep their contrast on every background.
//! - 32–239 are 26 hues in 8 shades, 240–245 six greys, 246–253 the eight colours with each
//!   channel fully on or off; none of these depend on the background.
//! - 254 is the inverse of the background and 255 the background itself.

use serde::{Deserialize, Serialize};

/// The editor background (GED-049 colour scheme).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Background {
    #[default]
    White,
    Black,
    Gray,
}

impl Background {
    pub const ALL: [Background; 3] = [Background::White, Background::Black, Background::Gray];

    /// Setting value and English name.
    pub fn key(self) -> &'static str {
        match self {
            Background::White => "white",
            Background::Black => "black",
            Background::Gray => "gray",
        }
    }

    pub fn from_key(key: &str) -> Background {
        Background::ALL
            .into_iter()
            .find(|b| b.key() == key)
            .unwrap_or_default()
    }

    /// The paper colour.
    pub fn rgb(self) -> [u8; 3] {
        match self {
            Background::White => [255, 255, 255],
            Background::Black => [0, 0, 0],
            Background::Gray => [128, 128, 128],
        }
    }
}

/// The drawing ink (colour 0): what an element without a colour of its own is drawn in.
pub const INK: u8 = 0;
/// The colours offered first (UI-039: a reduced selection of 32).
pub const REDUCED: std::ops::Range<u8> = 0..32;
/// The inverse of the background.
pub const INVERSE: u8 = 254;
/// The background colour.
pub const BACKGROUND: u8 = 255;
/// The light grey of watermarks.
pub const WATERMARK: u8 = 244;

/// The palette colour (on white) nearest to `to`; the inverse and background colours are
/// not drawing colours.
pub fn nearest_index(to: [u8; 3]) -> u8 {
    let d = |c: [u8; 3]| {
        (0..3)
            .map(|k| (i32::from(c[k]) - i32::from(to[k])).pow(2))
            .sum::<i32>()
    };
    (0..=u8::MAX)
        .filter(|i| *i != INVERSE && *i != BACKGROUND)
        .min_by_key(|i| d(rgb(*i, Background::White)))
        .unwrap_or(INK)
}

/// The RGB of colour `index` on `bg`.
pub fn rgb(index: u8, bg: Background) -> [u8; 3] {
    match index {
        0 => match bg {
            Background::White => [0, 0, 0],
            Background::Black => [0, 200, 0],
            Background::Gray => [0, 0, 0],
        },
        // The background-dependent hues: darker on white, brighter on black.
        1..=31 => {
            let (s, v) = match bg {
                Background::White => (0.9, 0.55),
                Background::Black => (0.7, 1.0),
                Background::Gray => (0.9, 0.35),
            };
            hsv(f64::from(index - 1) * 360.0 / 31.0, s, v)
        }
        32..=239 => {
            let k = index - 32;
            let (hue, shade) = (f64::from(k / 8) * 360.0 / 26.0, f64::from(k % 8));
            // Shades from dark to light: value rises, then saturation falls.
            let v = (0.3 + shade * 0.1).min(1.0);
            let s = if shade < 7.0 { 1.0 } else { 0.5 };
            hsv(hue, s, v)
        }
        240..=245 => {
            let g = (f64::from(index - 240) * 255.0 / 5.0).round() as u8;
            [g, g, g]
        }
        246..=253 => {
            let k = index - 246;
            let on = |bit: u8| if k & bit != 0 { 255 } else { 0 };
            [on(1), on(2), on(4)]
        }
        INVERSE => bg.rgb().map(|c| 255 - c),
        BACKGROUND => bg.rgb(),
    }
}

fn hsv(h: f64, s: f64, v: f64) -> [u8; 3] {
    let c = v * s;
    let hp = h.rem_euclid(360.0) / 60.0;
    let x = c * (1.0 - (hp % 2.0 - 1.0).abs());
    let (r, g, b) = match hp as u32 {
        0 => (c, x, 0.0),
        1 => (x, c, 0.0),
        2 => (0.0, c, x),
        3 => (0.0, x, c),
        4 => (x, 0.0, c),
        _ => (c, 0.0, x),
    };
    let m = v - c;
    [r, g, b].map(|ch| ((ch + m) * 255.0).round() as u8)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colour_zero_follows_the_background() {
        // UI-039 acceptance: from white to black, a rectangle of colour 0 changes colour.
        assert_eq!(rgb(0, Background::White), [0, 0, 0]);
        assert_eq!(rgb(0, Background::Black), [0, 200, 0]);
        assert_ne!(rgb(5, Background::White), rgb(5, Background::Black));
        assert_eq!(
            rgb(100, Background::White),
            rgb(100, Background::Black),
            "the extended palette does not depend on the background"
        );
        assert_eq!(rgb(INVERSE, Background::White), [0, 0, 0]);
        assert_eq!(rgb(BACKGROUND, Background::Black), [0, 0, 0]);
        assert_eq!(rgb(247, Background::White), [255, 0, 0]);
    }
}
