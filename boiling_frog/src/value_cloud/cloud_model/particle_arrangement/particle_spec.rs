use super::super::types::Fpixels;

#[derive(Clone, Debug, PartialEq)]
pub struct ParticleSpec {
    pub id: String,
    pub radius: Fpixels,
}
