//! Toolkit-free colour type and contrast helpers.

/// Linear 0–1 RGBA colour.
#[derive(Clone, Copy, Debug, PartialEq, Default)]
pub struct Rgba {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Rgba {
    /// Packs the colour as `0xRRGGBBAA`, truncating each channel.
    pub fn to_u32(self) -> u32 {
        let channel = |value: f32| (value.clamp(0., 1.) * 255.) as u32;
        (channel(self.r) << 24) | (channel(self.g) << 16) | (channel(self.b) << 8) | channel(self.a)
    }

    /// The same colour with a different alpha.
    pub fn with_alpha(self, a: f32) -> Self {
        Self { a, ..self }
    }

    /// `#rrggbb` form of the colour, ignoring alpha.
    pub fn to_hex(self) -> String {
        format!("#{:06x}", self.to_u32() >> 8)
    }
}

impl From<Rgba> for u32 {
    fn from(value: Rgba) -> Self {
        value.to_u32()
    }
}

/// Opaque colour from a `0xRRGGBB` value.
pub const fn rgb(hex: u32) -> Rgba {
    rgba(hex, 1.)
}

/// Colour from a `0xRRGGBB` value and an alpha.
pub const fn rgba(hex: u32, a: f32) -> Rgba {
    Rgba {
        r: ((hex >> 16) & 0xff) as f32 / 255.,
        g: ((hex >> 8) & 0xff) as f32 / 255.,
        b: (hex & 0xff) as f32 / 255.,
        a,
    }
}

/// Parses `#rrggbb` or `rrggbb` into `0xRRGGBB`.
pub fn parse_hex(value: &str) -> Option<u32> {
    let value = value.strip_prefix('#').unwrap_or(value);
    (value.len() == 6)
        .then(|| u32::from_str_radix(value, 16).ok())
        .flatten()
}

/// Nudges an accent toward white (dark themes) or black (light themes) until
/// it reaches a minimum contrast against the app background.
pub fn visible_accent(mut value: u32, dark: bool) -> u32 {
    let background = if dark { 0.006 } else { 0.92 };
    let target = if dark { 255. } else { 0. };
    for _ in 0..12 {
        if contrast(luminance(value), background) >= 2.2 {
            break;
        }
        let [r, g, b] = channels(value);
        value = pack(
            r + (target - r) * 0.12,
            g + (target - g) * 0.12,
            b + (target - b) * 0.12,
        );
    }
    value
}

fn channels(value: u32) -> [f32; 3] {
    [
        ((value >> 16) & 0xff) as f32,
        ((value >> 8) & 0xff) as f32,
        (value & 0xff) as f32,
    ]
}

fn pack(r: f32, g: f32, b: f32) -> u32 {
    ((r.round().clamp(0., 255.) as u32) << 16)
        | ((g.round().clamp(0., 255.) as u32) << 8)
        | b.round().clamp(0., 255.) as u32
}

/// WCAG relative luminance of a `0xRRGGBB` value.
pub fn luminance(value: u32) -> f32 {
    let [r, g, b] = channels(value).map(|channel| {
        let channel = channel / 255.;
        if channel <= 0.03928 {
            channel / 12.92
        } else {
            ((channel + 0.055) / 1.055).powf(2.4)
        }
    });
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// WCAG contrast ratio between two luminances.
pub fn contrast(a: f32, b: f32) -> f32 {
    (a.max(b) + 0.05) / (a.min(b) + 0.05)
}

/// Slightly brightens a colour for hover states.
pub fn hover_bright(color: Rgba) -> Rgba {
    Rgba {
        r: (color.r * 1.07).min(1.),
        g: (color.g * 1.07).min(1.),
        b: (color.b * 1.07).min(1.),
        ..color
    }
}

/// Composites `tint` over `base` and returns an opaque color. Used where a
/// surface has to hide whatever was painted beneath it, such as the grid's
/// frozen pane covering the columns that scroll under it.
pub fn opaque_over(base: Rgba, tint: Rgba) -> Rgba {
    let alpha = tint.a;
    Rgba {
        r: tint.r * alpha + base.r * (1. - alpha),
        g: tint.g * alpha + base.g * (1. - alpha),
        b: tint.b * alpha + base.b * (1. - alpha),
        a: 1.,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_hex_and_packs_colours() {
        assert_eq!(parse_hex("#a78bfa"), Some(0xa78bfa));
        assert_eq!(parse_hex("a78bfa"), Some(0xa78bfa));
        assert_eq!(parse_hex("#fff"), None);
        assert_eq!(parse_hex("#zzzzzz"), None);
        assert_eq!(rgb(0x123456).to_u32(), 0x123456ff);
        assert_eq!(rgb(0x123456).to_hex(), "#123456");
        assert_eq!(hover_bright(rgb(0x808080)).to_u32(), 0x888888ff);
    }

    #[test]
    fn visible_accent_raises_low_contrast_colours() {
        assert_eq!(visible_accent(0xa78bfa, true), 0xa78bfa);
        let lifted = visible_accent(0x101010, true);
        assert!(contrast(luminance(lifted), 0.006) >= 2.2);
        let darkened = visible_accent(0xf0f0f0, false);
        assert!(contrast(luminance(darkened), 0.92) >= 2.2);
    }

    #[test]
    fn opaque_over_composites_to_opaque() {
        let out = opaque_over(rgb(0x000000), rgba(0xffffff, 0.5));
        assert!((out.r - 0.5).abs() < 1e-6);
        assert_eq!(out.a, 1.);
    }
}
