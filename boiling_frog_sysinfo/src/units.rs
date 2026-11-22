//! Unit normalization. SI units appropriate to the sensor are exposed:
//! temperatures in °C, fan speeds in RPM.

pub const CELSIUS: &str = "°C";
pub const RPM: &str = "RPM";

/// Convert a Fahrenheit reading to Celsius.
pub fn fahrenheit_to_celsius(fahrenheit: f64) -> f64 {
    (fahrenheit - 32.0) * 5.0 / 9.0
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fahrenheit_freezing_point_is_zero_celsius() {
        assert!((fahrenheit_to_celsius(32.0)).abs() < f64::EPSILON);
    }

    #[test]
    fn fahrenheit_boiling_point_is_100_celsius() {
        assert!((fahrenheit_to_celsius(212.0) - 100.0).abs() < 1e-10);
    }

    #[test]
    fn fahrenheit_negative_values_convert() {
        assert!((fahrenheit_to_celsius(-40.0) - -40.0).abs() < 1e-10);
    }
}
