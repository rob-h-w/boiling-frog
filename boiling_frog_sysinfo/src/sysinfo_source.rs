use sysinfo::Components;

use crate::fan_source::platform_fan_source;
use crate::sensor_source::{FanSource, SensorReading, SensorSnapshot, SensorSource};
use crate::GenericError;

/// Temperature source backed by the `sysinfo` crate (works on Linux, Windows
/// and macOS). Fan readings come from the platform fan source (Linux only
/// for now).
pub(crate) struct SysinfoSource {
    components: Components,
    fan_source: Box<dyn FanSource>,
}

impl SysinfoSource {
    pub(crate) fn new() -> Result<SysinfoSource, GenericError> {
        let components = Components::new().map_err(|e| -> GenericError {
            Box::new(crate::SensorReadError {
                message: format!("could not enumerate temperature sensors: {e}"),
            })
        })?;
        Ok(SysinfoSource {
            components,
            fan_source: platform_fan_source(),
        })
    }
}

impl SensorSource for SysinfoSource {
    fn poll(&mut self) -> Result<SensorSnapshot, GenericError> {
        self.components.refresh(true);
        let temperatures = self
            .components
            .iter()
            .filter_map(|component| {
                component.temperature().map(|t| SensorReading {
                    // sysinfo reports temperatures in °C already (SI); the unit
                    // is attached by the engine, not baked into the label.
                    label: component.label().to_string(),
                    value: f64::from(t),
                })
            })
            .collect();
        let fans = self.fan_source.poll();
        Ok(SensorSnapshot { temperatures, fans })
    }
}
