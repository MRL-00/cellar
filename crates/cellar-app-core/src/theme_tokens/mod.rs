//! Theme tokens: colour math and the dark/light palettes, independent of any
//! UI toolkit. Front ends convert [`Rgba`] into their own colour type.

pub mod color;
pub mod palette;

pub use color::{
    contrast, hover_bright, luminance, opaque_over, parse_hex, rgb, rgba, visible_accent, Rgba,
};
pub use palette::*;
