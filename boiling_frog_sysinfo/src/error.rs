use thiserror::Error;

/// A sensor poll succeeded but produced no usable readings.
#[derive(Error, Debug)]
#[error("no sensor data is currently available")]
pub struct NoSensorDataError {}

/// Reading sensors failed; the message is user-facing (Display only, no call stack).
#[derive(Error, Debug)]
#[error("could not read sensor data: {message}")]
pub struct SensorReadError {
    pub message: String,
}

/// Fan readings are not implemented on this platform yet.
#[derive(Error, Debug)]
#[error("fan monitoring is not supported on this platform yet")]
pub struct FanUnsupportedError {}
