use std::ops::{Add, Div, Mul, Sub};

use crate::macros::UnitType;
use crate::{reverse_multiplicands, unit_type};

use super::*;

unit_type! {
    /// Font size in points (pango units).
    Points(f64)
}
unit_type! { float Points }

impl Points {
    pub fn abs(self) -> Self {
        Self::new(self.get().abs())
    }

    /// Rendering rasterizes text at `BASE_FONT_SIZE_PT` and the canvas draws it
    /// at `font / BASE_FONT_SIZE_PT`, so at layout scale 1.0 one point is one pixel.
    pub const fn to_fpixels(self, points_per_pixel: Relative) -> Fpixels {
        Fpixels::new(self.get() * points_per_pixel.get())
    }
}
