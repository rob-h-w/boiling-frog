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
    /// The radius the particle currently occupies visually: while a radius
    /// is easing towards its target, the target bounds the particle so that
    /// no overlap can appear before the animation finishes.
    pub(super) fn effective_radius(&self) -> Fpixels {
        self.radius.max(self.target_radius)
    }
}
