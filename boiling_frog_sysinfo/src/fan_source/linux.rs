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
pub(crate) fn parse_fan_input(contents: &str) -> Option<f64> {
    contents.trim().parse::<f64>().ok().filter(|rpm| *rpm >= 0.0)
}

fn read_hwmon_fans(root: &Path) -> Result<Vec<SensorReading>, GenericError> {
    let entries = fs::read_dir(root).map_err(|e| -> GenericError {
        Box::new(SensorReadError {
            message: format!("could not read {}: {e}", root.display()),
        })
    })?;

    let mut readings = Vec::new();
    for entry in entries.flatten() {
        let dir = entry.path();
        if let Ok(readings_for_chip) = read_chip_fans(&dir) {
            readings.extend(readings_for_chip);
        }
    }
    Ok(readings)
}

fn read_chip_fans(dir: &Path) -> Result<Vec<SensorReading>, GenericError> {
    let chip = fs::read_to_string(dir.join("name"))
        .unwrap_or_else(|_| "unknown".to_string())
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
            if let Ok(label) = fs::read_to_string(entry.path()) {
                fan_labels.insert(index, label.trim().to_string());
            }
        } else if let Some((index, "input")) = parse_fan_file_name(name) {
            if let Ok(contents) = fs::read_to_string(entry.path()) {
                if let Some(rpm) = parse_fan_input(&contents) {
                    fan_values.insert(index, rpm);
                }
            }
        }
    }

    Ok(fan_values
        .into_iter()
        .map(|(index, rpm)| {
            let fan_label = fan_labels.get(&index).cloned().unwrap_or_default();
            let label = if fan_label.is_empty() {
                format!("{chip} fan{index}")
            } else {
                format!("{chip} {fan_label}")
            };
            SensorReading {
                label,
                value: rpm,
            }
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
    fn parses_fan_file_names() {
        assert_eq!(parse_fan_file_name("fan1_input"), Some((1, "input")));
        assert_eq!(parse_fan_file_name("fan12_label"), Some((12, "label")));
        assert_eq!(parse_fan_file_name("temp1_input"), None);
        assert_eq!(parse_fan_file_name("fanx_input"), None);
    }
}
