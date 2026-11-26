//! Linux fan readings from `/sys/class/hwmon`.
//!
//! Each `hwmonN` directory has a `name` file (chip label) and, per fan,
//! `fanN_input` (RPM) plus an optional `fanN_label`.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::error::SensorReadError;
use crate::sensor_source::{FanSource, SensorReading, SharedError};
use crate::GenericError;

const HWMON_ROOT: &str = "/sys/class/hwmon";

pub(crate) struct HwmonFanSource {
    root: PathBuf,
}

impl HwmonFanSource {
    pub(crate) fn new() -> HwmonFanSource {
        HwmonFanSource {
            root: PathBuf::from(HWMON_ROOT),
        }
    }
}

impl FanSource for HwmonFanSource {
    fn poll(&mut self) -> Result<Vec<SensorReading>, SharedError> {
        read_hwmon_fans(&self.root).map_err(std::sync::Arc::from)
    }
}

/// Parse the contents of a `fanN_input` file into RPM.
///
/// Validates the RPM value is within reasonable bounds to prevent
/// potential malicious or erroneous data injection.
pub(crate) fn parse_fan_input(contents: &str) -> Option<f64> {
    contents
        .trim()
        .parse::<f64>()
        .ok()
        .filter(|rpm| *rpm >= 0.0)
        .filter(|rpm| *rpm <= 100_000.0) // Reasonable max for PC fans
}

fn read_hwmon_fans(root: &Path) -> Result<Vec<SensorReading>, GenericError> {
    // Validate we're reading from the expected hwmon root
    if !root.exists() {
        return Err(GenericError::from(SensorReadError {
            message: format!("hwmon root does not exist: {}", root.display()),
        }));
    }

    let entries = fs::read_dir(root).map_err(|e| -> GenericError {
        Box::new(SensorReadError {
            message: format!("could not read {}: {e}", root.display()),
        })
    })?;

    let mut readings = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        // Only process hwmon directories (hwmon0, hwmon1, etc.)
        let hwmon_prefix = "hwmon";
        if !dir
            .file_name()
            .and_then(|s| s.to_str())
            .is_some_and(|name| name.starts_with(hwmon_prefix))
        {
            continue;
        }

        if let Ok(readings_for_chip) = read_chip_fans(&dir) {
            readings.extend(readings_for_chip);
        }
    }
    Ok(readings)
}

fn read_chip_fans(dir: &Path) -> Result<Vec<SensorReading>, GenericError> {
    // Read chip name - fail if we can't get it, don't silently default
    let chip = fs::read_to_string(dir.join("name"))
        .map_err(|e| -> GenericError {
            Box::new(SensorReadError {
                message: format!("could not read chip name from {}: {e}", dir.display()),
            })
        })?
        .trim()
        .to_string();

    let mut fan_labels: HashMap<u32, String> = HashMap::new();
    let mut fan_values: HashMap<u32, f64> = HashMap::new();

    let entries = fs::read_dir(dir).map_err(|e| -> GenericError {
        Box::new(SensorReadError {
            message: format!("could not read {}: {e}", dir.display()),
        })
    })?;

    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(name) = file_name.to_str() else {
            continue;
        };
        if let Some((index, "label")) = parse_fan_file_name(name) {
            // Read label file - report errors instead of defaulting
            let label = fs::read_to_string(entry.path())
                .map_err(|e| -> GenericError {
                    Box::new(SensorReadError {
                        message: format!(
                            "could not read fan label {}: {e}",
                            entry.path().display()
                        ),
                    })
                })?
                .trim()
                .to_string();
            fan_labels.insert(index, label);
        } else if let Some((index, "input")) = parse_fan_file_name(name) {
            // Read input file - report errors instead of defaulting
            let contents = fs::read_to_string(entry.path()).map_err(|e| -> GenericError {
                Box::new(SensorReadError {
                    message: format!("could not read fan input {}: {e}", entry.path().display()),
                })
            })?;

            if let Some(rpm) = parse_fan_input(&contents) {
                fan_values.insert(index, rpm);
            }
        }
    }

    // Validate we got matching label and value entries
    let labels_count = fan_labels.len();
    let values_count = fan_values.len();

    if labels_count != values_count {
        return Err(GenericError::from(SensorReadError {
            message: format!(
                "fan sensor data mismatch in {}: {} labels, {} values",
                dir.display(),
                labels_count,
                values_count
            ),
        }));
    }

    Ok(fan_values
        .into_iter()
        .map(|(index, rpm)| {
            let fan_label = fan_labels.get(&index).cloned().unwrap_or_else(|| {
                // This should never happen if validation above passes
                eprintln!("Warning: missing fan label for index {index}");
                format!("{chip} fan{index}")
            });
            let label = if fan_label.is_empty() {
                format!("{chip} fan{index}")
            } else {
                format!("{chip} {fan_label}")
            };
            SensorReading { label, value: rpm }
        })
        .collect())
}

/// Split a hwmon file name like `fan1_input` into `(1, "input")`.
fn parse_fan_file_name(name: &str) -> Option<(u32, &str)> {
    let rest = name.strip_prefix("fan")?;
    let split = rest.find('_')?;
    let index = rest[..split].parse::<u32>().ok()?;
    Some((index, &rest[split + 1..]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_rpm_value() {
        assert_eq!(parse_fan_input("2500\n"), Some(2500.0));
    }

    #[test]
    fn rejects_garbage() {
        assert_eq!(parse_fan_input("garbage"), None);
    }

    #[test]
    fn rejects_negative() {
        assert_eq!(parse_fan_input("-1"), None);
    }

    #[test]
    fn rejects_too_high() {
        assert_eq!(parse_fan_input("200000"), None); // Above max bound
    }

    #[test]
    fn accepts_boundary_value() {
        assert_eq!(parse_fan_input("100000"), Some(100000.0)); // At max bound
    }

    #[test]
    fn parses_fan_file_names() {
        assert_eq!(parse_fan_file_name("fan1_input"), Some((1, "input")));
        assert_eq!(parse_fan_file_name("fan12_label"), Some((12, "label")));
        assert_eq!(parse_fan_file_name("temp1_input"), None);
        assert_eq!(parse_fan_file_name("fanx_input"), None);
    }
}
