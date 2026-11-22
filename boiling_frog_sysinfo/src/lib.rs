use std::error::Error;

pub mod engine;
pub mod sensor_source;
pub mod simple_types;
pub mod units;

mod error;
mod fan_source;
mod sysinfo_source;

pub use error::{
    FanUnsupportedError, NoSensorDataError, SensorReadError,
};

pub type GenericError = Box<dyn Error + Send + Sync>;
