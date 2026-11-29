#[cfg(test)]
use super::super::types::Fpixels;
#[cfg(test)]
use super::point::Point;

#[cfg(test)]
#[derive(Clone, Debug, PartialEq)]
pub struct ParticlePosition {
    pub id: String,
    pub center: Point,
    pub radius: Fpixels,
}
