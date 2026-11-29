use std::ops::{Add, Div, Mul, Sub};

use crate::macros::UnitType;
use crate::{reverse_multiplicands, unit_type};

use super::*;

unit_type! {
    /// Pixels.
    Pixels(i32)
}

reverse_multiplicands!(Relative, Pixels, Fpixels);

impl Div<Pixels> for Pixels {
    type Output = Relative;

    fn div(self, rhs: Pixels) -> Self::Output {
        Relative::new(self.get() as f64 / rhs.get() as f64)
    }
}

impl Div<Relative> for Pixels {
    type Output = Fpixels;

    fn div(self, rhs: Relative) -> Self::Output {
        Fpixels::new(self.get() as f64 / rhs.get())
    }
}

impl Mul<Relative> for Pixels {
    type Output = Fpixels;

    fn mul(self, rhs: Relative) -> Self::Output {
        Fpixels::new(self.get() as f64 * rhs.get())
    }
}

impl Mul<Pixels> for Pixels {
    type Output = Spixels;

    fn mul(self, rhs: Pixels) -> Self::Output {
        Spixels::new(self.get() as f64 * rhs.get() as f64)
    }
}

impl Pixels {
    pub const fn to_fpixels(self) -> Fpixels {
        Fpixels::new(self.get() as f64)
    }
}
