//! Horizontal wheel handling for the grid's column viewport.
//!
//! Vertical-intent wheel events (including jittery trackpad dy) must never pan
//! columns; only a dominant horizontal delta or Shift+wheel does.

/// A wheel delta as reported by the platform.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WheelDelta {
    /// Precise pixel deltas (trackpads).
    Pixels { x: f32, y: f32 },
    /// Line deltas (mouse wheels), scaled by the line height.
    Lines { x: f32, y: f32 },
}

impl WheelDelta {
    /// The delta in pixels for a given line height.
    pub fn pixel_delta(self, line_height: f32) -> (f32, f32) {
        match self {
            Self::Pixels { x, y } => (x, y),
            Self::Lines { x, y } => (x * line_height, y * line_height),
        }
    }
}

/// Outcome of a wheel event on the column viewport.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct HorizontalWheel {
    /// Whether the event is consumed by the horizontal viewport.
    pub consumed: bool,
    /// Horizontal offset after the event.
    pub offset_x: f32,
}

/// Applies the horizontal component of a wheel event to `offset_x`.
pub fn apply_horizontal_wheel(
    offset_x: f32,
    delta: WheelDelta,
    shift: bool,
    line_height: f32,
) -> HorizontalWheel {
    let dx = horizontal_wheel_delta(delta.pixel_delta(line_height), shift);
    if !shift && dx == 0. {
        return HorizontalWheel {
            consumed: false,
            offset_x,
        };
    }
    HorizontalWheel {
        consumed: true,
        offset_x: offset_x + dx,
    }
}

/// The horizontal pan a pixel delta should produce.
pub fn horizontal_wheel_delta((x, y): (f32, f32), shift: bool) -> f32 {
    if x.abs() > y.abs() {
        x
    } else if shift {
        y
    } else {
        0.
    }
}

#[cfg(test)]
mod tests {
    use super::{apply_horizontal_wheel, horizontal_wheel_delta, HorizontalWheel, WheelDelta};

    fn apply(delta: WheelDelta, shift: bool) -> HorizontalWheel {
        apply_horizontal_wheel(0., delta, shift, 16.)
    }

    #[test]
    fn vertical_pixel_wheel_does_not_pan_columns() {
        let result = apply(WheelDelta::Pixels { x: 0., y: 40. }, false);
        assert!(!result.consumed);
        assert_eq!(result.offset_x, 0.);
    }

    #[test]
    fn jittery_trackpad_vertical_does_not_pan_columns() {
        let result = apply(WheelDelta::Pixels { x: 4., y: 40. }, false);
        assert!(!result.consumed);
        assert_eq!(result.offset_x, 0.);
    }

    #[test]
    fn equal_axes_count_as_vertical() {
        assert_eq!(horizontal_wheel_delta((10., 10.), false), 0.);
    }

    #[test]
    fn horizontal_pixel_pan_moves_columns() {
        let result = apply(WheelDelta::Pixels { x: 40., y: 4. }, false);
        assert!(result.consumed);
        assert_eq!(result.offset_x, 40.);
    }

    #[test]
    fn line_deltas_use_pixel_magnitude() {
        let result = apply(WheelDelta::Lines { x: 0., y: 3. }, false);
        assert!(!result.consumed);
        assert_eq!(result.offset_x, 0.);
        let result = apply(WheelDelta::Lines { x: 3., y: 0. }, false);
        assert!(result.consumed);
        assert_eq!(result.offset_x, 48.);
    }

    #[test]
    fn shift_wheel_pans_horizontally() {
        let result = apply(WheelDelta::Pixels { x: 0., y: 24. }, true);
        assert!(result.consumed);
        assert_eq!(result.offset_x, 24.);
    }

    #[test]
    fn shift_wheel_is_consumed_even_when_it_has_no_horizontal_delta() {
        let result = apply(WheelDelta::Pixels { x: 0., y: 0. }, true);
        assert!(result.consumed);
        assert_eq!(result.offset_x, 0.);
    }

    #[test]
    fn overflow_x_remap_would_pan_on_vertical_wheels() {
        let (x, y) = (0_f32, 40_f32);
        let remapped = if x.abs() > 0. { x } else { y };
        assert_eq!(remapped, 40.);
        assert_eq!(horizontal_wheel_delta((x, y), false), 0.);
    }
}
