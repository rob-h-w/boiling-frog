use std::ops::{Add, Div, Mul, Sub};

use crate::macros::UnitType;
use crate::{reverse_addends, reverse_multiplicands, unit_type};

use super::*;

unit_type! {
    /// Fractional Pixels.
    Fpixels(f64)
}
unit_type! { float Fpixels }

impl Fpixels {
    pub fn to_pixels(self) -> Pixels {
        Pixels::new(self.get().round() as i32)
    }

    pub fn abs(self) -> Self {
        Self::new(self.get().abs())
    }

    pub fn hypot(self, other: Self) -> Self {
        Self::new(self.get().hypot(other.get()))
    }

    pub fn clamp(self, minimum: Self, maximum: Self) -> Self {
        Self::new(self.get().clamp(minimum.get(), maximum.get()))
    }

    pub fn sqrt_area(area: Spixels) -> Self {
        Self::new(area.get().sqrt())
    }
}

impl Add<Pixels> for Fpixels {
    type Output = Self;

    fn add(self, rhs: Pixels) -> Self::Output {
        Self::new(self.get() + rhs.get() as f64)
    }
}

reverse_addends!(Pixels, Fpixels, Fpixels);

impl Sub<Pixels> for Fpixels {
    type Output = Self;

    fn sub(self, rhs: Pixels) -> Self::Output {
        Self::new(self.get() - rhs.get() as f64)
    }
}

impl Sub<Fpixels> for Pixels {
    type Output = Fpixels;

    fn sub(self, rhs: Fpixels) -> Self::Output {
        Fpixels::new(self.get() as f64 - rhs.get())
    }
}

impl Mul<Fpixels> for Pixels {
    type Output = Spixels;

    fn mul(self, rhs: Fpixels) -> Self::Output {
        Spixels::new(self.get() as f64 * rhs.get())
    }
}

reverse_multiplicands!(Fpixels, Pixels, Spixels);

impl Mul<Fpixels> for Fpixels {
    type Output = Spixels;

    fn mul(self, rhs: Fpixels) -> Self::Output {
        Spixels::new(self.get() * rhs.get())
    }
}
