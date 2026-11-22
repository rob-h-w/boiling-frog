use crate::sensor_source::FanSource;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(not(target_os = "linux"))]
mod unsupported;

/// Fan readings per platform. Linux reads `/sys/class/hwmon`; other platforms
/// are not supported yet and return a user-facing error.
pub(crate) fn platform_fan_source() -> Box<dyn FanSource> {
    #[cfg(target_os = "linux")]
    {
        Box::new(linux::HwmonFanSource::new())
    }
    #[cfg(not(target_os = "linux"))]
    {
        Box::new(unsupported::UnsupportedFanSource::new())
    }
}
