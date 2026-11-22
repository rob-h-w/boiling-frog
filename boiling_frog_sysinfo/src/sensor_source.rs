use std::sync::Arc;

use crate::GenericError;

/// One sensor reading. Temperatures are always °C, fan speeds always RPM.
#[derive(Clone, Debug, PartialEq)]
pub struct SensorReading {
    pub label: String,
    pub value: f64,
}

/// Shared, cloneable error type for fan readings.
pub type SharedError = Arc<dyn std::error::Error + Send + Sync>;

/// The result of one sensor poll.
#[derive(Clone, Debug)]
pub struct SensorSnapshot {
    pub temperatures: Vec<SensorReading>,
    /// `Err` when fans cannot be read on this platform (e.g. Windows/macOS,
    /// where support is not implemented yet).
    pub fans: Result<Vec<SensorReading>, SharedError>,
}

impl Default for SensorSnapshot {
    fn default() -> Self {
        SensorSnapshot {
            temperatures: Vec::new(),
            fans: Ok(Vec::new()),
        }
    }
}

/// Source of sensor readings. Implementations must be `Send` because polling
/// happens on a background worker thread.
pub trait SensorSource: Send + 'static {
    fn poll(&mut self) -> Result<SensorSnapshot, GenericError>;
}

/// Source of fan readings (RPM). Separate from `SensorSource` because fans are
/// platform-specific and not available everywhere.
pub trait FanSource: Send + 'static {
    fn poll(&mut self) -> Result<Vec<SensorReading>, SharedError>;
}
