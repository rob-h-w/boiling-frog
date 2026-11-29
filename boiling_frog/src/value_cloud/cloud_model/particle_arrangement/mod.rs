mod arrangement;
mod particle;
mod particle_position;
mod particle_spec;
mod point;

#[cfg(test)]
pub(crate) use arrangement::CENTER_ATTRACTION_SPEED;
pub use arrangement::{ParticleArrangement, layout_targets};
pub use particle_spec::ParticleSpec;
pub use point::Point;
