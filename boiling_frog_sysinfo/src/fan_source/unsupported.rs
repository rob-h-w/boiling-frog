use crate::error::FanUnsupportedError;
use crate::sensor_source::SensorReading;
use crate::sensor_source::{FanSource, SensorReading, SharedError};

/// Fan source for platforms where fan readings are not implemented yet.
pub(crate) struct UnsupportedFanSource {}

impl UnsupportedFanSource {
    pub(crate) fn new() -> UnsupportedFanSource {
        UnsupportedFanSource {}
    }
}

impl FanSource for UnsupportedFanSource {
    fn poll(&mut self) -> Result<Vec<SensorReading>, SharedError> {
        Err(std::sync::Arc::new(FanUnsupportedError {}))
    }
}
