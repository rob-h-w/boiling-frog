use std::ops::{Add, Mul, Sub};

use super::super::types::{Fpixels, Relative, Spixels};

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: Fpixels,
    pub y: Fpixels,
}

impl Point {
    pub(super) fn length_squared(self) -> Spixels {
        self.x * self.x + self.y * self.y
    }

    pub(super) fn length(self) -> Fpixels {
        Fpixels::new(self.x.get().hypot(self.y.get()))
    }

    pub(super) fn dot(self, other: Self) -> Spixels {
        self.x * other.x + self.y * other.y
    }

    pub(super) fn direction(self) -> Direction {
        let length = self.length();
        Direction {
            x: self.x / length,
            y: self.y / length,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Direction {
    pub(super) x: Relative,
    pub(super) y: Relative,
}

impl Direction {
    pub(super) fn at_angle(angle: Relative) -> Self {
        Self {
            x: Relative::new(angle.get().cos()),
            y: Relative::new(angle.get().sin()),
        }
    }

    pub(super) fn rotate(self, angle: Relative) -> Self {
        let (sin, cos) = angle.get().sin_cos();
        Self {
            x: self.x * Relative::new(cos) - self.y * Relative::new(sin),
            y: self.x * Relative::new(sin) + self.y * Relative::new(cos),
        }
    }

    pub(super) fn dot(self, point: Point) -> Fpixels {
        point.x * self.x + point.y * self.y
    }

    pub(super) fn scaled(self, distance: Fpixels) -> Point {
        Point {
            x: distance * self.x,
            y: distance * self.y,
        }
    }
}

impl Add for Point {
    type Output = Self;

    fn add(self, rhs: Self) -> Self::Output {
        Self {
            x: self.x + rhs.x,
            y: self.y + rhs.y,
        }
    }
}

impl Sub for Point {
    type Output = Self;

    fn sub(self, rhs: Self) -> Self::Output {
        Self {
            x: self.x - rhs.x,
            y: self.y - rhs.y,
        }
    }
}

impl Mul<Relative> for Point {
    type Output = Self;

    fn mul(self, rhs: Relative) -> Self::Output {
        Self {
            x: self.x * rhs,
            y: self.y * rhs,
        }
    }
}
