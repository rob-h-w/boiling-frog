use std::ops::{Add, Div, Mul, Sub};

use crate::macros::UnitType;
use crate::{reverse_multiplicands, unit_type};

use super::*;

unit_type! {
    /// Square Pixels.
    Spixels(f64)
}
unit_type! { float Spixels }
