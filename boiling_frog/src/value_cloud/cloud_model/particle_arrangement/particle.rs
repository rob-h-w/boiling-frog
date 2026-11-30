use std::time::Duration;

use super::super::types::{Fpixels, Spixels};
use super::point::Point;

#[derive(Clone, Debug)]
pub(super) struct Particle {
    pub(super) id: String,
    pub(super) center: Point,
    pub(super) radius: Fpixels,
    pub(super) start_radius: Fpixels,
    pub(super) target_radius: Fpixels,
    pub(super) radius_elapsed: Duration,
    pub(super) distance_at_frame_start: Fpixels,
    pub(super) distance_squared_at_frame_start: Spixels,
    pub(super) is_moving: bool,
}

impl Particle {
    /// The current visible radius. Collision spacing follows the eased radius
    /// so a target-size change cannot snap particle positions.
    pub(super) fn effective_radius(&self) -> Fpixels {
        self.radius
    }
}
