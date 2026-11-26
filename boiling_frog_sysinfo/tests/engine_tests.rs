//! Component tests for `Engine`, driving it with a fake sensor source.

use std::collections::VecDeque;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use boiling_frog_sysinfo::engine::Engine;
use boiling_frog_sysinfo::sensor_source::{SensorReading, SensorSnapshot, SensorSource};
use boiling_frog_sysinfo::{FanUnsupportedError, GenericError};

/// A `SensorSource` that returns scripted snapshots, repeating the last one
/// once the script is exhausted.
struct FakeSensorSource {
    snapshots: Mutex<VecDeque<SensorSnapshot>>,
}

impl FakeSensorSource {
    fn new(snapshots: Vec<SensorSnapshot>) -> FakeSensorSource {
        FakeSensorSource {
            snapshots: Mutex::new(snapshots.into()),
        }
    }
}

impl SensorSource for FakeSensorSource {
    fn poll(&mut self) -> Result<SensorSnapshot, GenericError> {
        let mut snapshots = self.snapshots.lock().unwrap();
        Ok(match snapshots.pop_front() {
            Some(snapshot) => {
                snapshots.push_back(snapshot.clone());
                snapshot
            }
            None => SensorSnapshot::default(),
        })
    }
}

fn reading(label: &str, value: f64) -> SensorReading {
    SensorReading {
        label: label.to_string(),
        value,
    }
}

fn snapshot(temperatures: Vec<SensorReading>, fans: Vec<SensorReading>) -> SensorSnapshot {
    SensorSnapshot {
        temperatures,
        fans: Ok(fans),
    }
}

/// Wait until `condition` holds, polling every 5 ms up to `timeout`.
fn wait_until(mut condition: impl FnMut() -> bool, timeout: Duration) -> bool {
    let deadline = Instant::now() + timeout;
    while Instant::now() < deadline {
        if condition() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    condition()
}

const FAST: Duration = Duration::from_millis(10);
const TIMEOUT: Duration = Duration::from_secs(5);

#[test]
fn picks_absolute_max_temperature_with_winning_label() {
    let source = FakeSensorSource::new(vec![snapshot(
        vec![
            reading("acpitz temp1", 40.0),
            reading("coretemp Package id 0", 55.5),
            reading("nvme Composite", 48.0),
        ],
        vec![],
    )]);
    let engine = Engine::with_source(source, FAST);

    assert!(
        wait_until(|| engine.temp().is_ok(), TIMEOUT),
        "engine should produce a temperature"
    );
    let temp = engine.temp().unwrap();
    assert_eq!(temp.label, "coretemp Package id 0");
    assert_eq!(temp.value, 55.5);
    assert_eq!(temp.units, "°C");
}

#[test]
fn exposes_all_latest_temperature_readings() {
    let source = FakeSensorSource::new(vec![snapshot(
        vec![
            reading("acpitz temp1", 40.0),
            reading("coretemp Package id 0", 55.5),
            reading("nvme Composite", 48.0),
        ],
        vec![],
    )]);
    let engine = Engine::with_source(source, FAST);

    assert!(
        wait_until(|| engine.temps().is_ok(), TIMEOUT),
        "engine should produce temperature readings"
    );
    let temps = engine.temps().unwrap();
    assert_eq!(temps.len(), 3);
    assert_eq!(temps[0].label, "acpitz temp1");
    assert_eq!(temps[1].value, 55.5);
    assert_eq!(temps[2].units, "°C");
}

#[test]
fn exposes_all_latest_fan_readings() {
    let source = FakeSensorSource::new(vec![snapshot(
        vec![],
        vec![reading("asus fan1", 1200.0), reading("asus fan2", 2600.0)],
    )]);
    let engine = Engine::with_source(source, FAST);

    assert!(
        wait_until(|| engine.fans().is_ok(), TIMEOUT),
        "engine should produce fan readings"
    );
    let fans = engine.fans().unwrap();
    assert_eq!(fans.len(), 2);
    assert_eq!(fans[0].value, 1200.0);
    assert_eq!(fans[1].label, "asus fan2");
    assert_eq!(fans[1].units, "RPM");
}

#[test]
fn picks_highest_fan_speed_in_rpm() {
    let source = FakeSensorSource::new(vec![snapshot(
        vec![],
        vec![reading("asus fan1", 1200.0), reading("asus fan2", 2600.0)],
    )]);
    let engine = Engine::with_source(source, FAST);

    assert!(
        wait_until(|| engine.fan().is_ok(), TIMEOUT),
        "engine should produce a fan reading"
    );
    let fan = engine.fan().unwrap();
    assert_eq!(fan.label, "asus fan2");
    assert_eq!(fan.value, 2600.0);
    assert_eq!(fan.units, "RPM");
}

#[test]
fn reports_unsupported_fans_as_a_message_not_a_panic() {
    let source = FakeSensorSource::new(vec![SensorSnapshot {
        temperatures: vec![reading("coretemp Package id 0", 42.0)],
        fans: Err(std::sync::Arc::new(FanUnsupportedError {})),
    }]);
    let engine = Engine::with_source(source, FAST);

    assert!(
        wait_until(|| engine.temp().is_ok(), TIMEOUT),
        "temperature should still work when fans are unsupported"
    );
    let fan_error = engine
        .fan()
        .expect_err("fans should be unsupported")
        .to_string();
    assert!(
        fan_error.contains("not supported on this platform yet"),
        "unexpected fan error message: {fan_error}"
    );
}

#[test]
fn empty_sensor_list_is_a_user_facing_error() {
    let source = FakeSensorSource::new(vec![SensorSnapshot {
        temperatures: vec![],
        fans: Ok(vec![]),
    }]);
    let engine = Engine::with_source(source, FAST);

    assert!(
        wait_until(|| engine.temp().is_err() && engine.fan().is_err(), TIMEOUT),
        "engine should report missing data"
    );
    let temp_error = engine.temp().unwrap_err().to_string();
    assert!(
        temp_error.contains("no sensor data") || temp_error.contains("no temperature sensors"),
        "unexpected temp error message: {temp_error}"
    );
}

#[test]
fn cache_updates_as_new_polls_arrive() {
    let source = FakeSensorSource::new(vec![
        snapshot(vec![reading("a", 30.0)], vec![]),
        snapshot(vec![reading("b", 61.0)], vec![]),
    ]);
    let engine = Engine::with_source(source, FAST);

    assert!(
        wait_until(
            || matches!(engine.temp(), Ok(t) if t.value == 61.0),
            TIMEOUT
        ),
        "engine should track the latest max temperature"
    );
}

#[test]
fn latest_snapshot_replaces_previous_sensor_lists() {
    let source = FakeSensorSource::new(vec![
        snapshot(
            vec![reading("old temperature", 30.0)],
            vec![reading("old fan", 1000.0)],
        ),
        snapshot(
            vec![reading("new temperature", 61.0)],
            vec![reading("new fan", 2200.0)],
        ),
    ]);
    let engine = Engine::with_source(source, FAST);

    assert!(
        wait_until(
            || matches!(engine.temps(), Ok(temps)
                if temps.len() == 1 && temps[0].label == "new temperature")
                && matches!(engine.fans(), Ok(fans)
                    if fans.len() == 1 && fans[0].label == "new fan"),
            TIMEOUT
        ),
        "engine should replace stale sensor lists"
    );
}

#[test]
fn fires_on_update_after_each_poll() {
    let source = FakeSensorSource::new(vec![snapshot(vec![reading("a", 30.0)], vec![])]);
    let engine = Engine::with_source(source, FAST);
    let calls = Arc::new(AtomicUsize::new(0));
    let calls_ref = calls.clone();
    engine.set_on_update(Arc::new(move || {
        calls_ref.fetch_add(1, Ordering::SeqCst);
    }));

    assert!(
        wait_until(|| calls.load(Ordering::SeqCst) >= 2, TIMEOUT),
        "on_update should fire repeatedly"
    );
}
