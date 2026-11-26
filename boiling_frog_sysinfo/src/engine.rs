use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use log::error;

use crate::error::{NoSensorDataError, SensorReadError};
use crate::sensor_source::{SensorSnapshot, SensorSource};
use crate::simple_types::{Fan, Temp};
use crate::sysinfo_source::SysinfoSource;
use crate::units::{CELSIUS, RPM};
use crate::GenericError;

/// How often the worker thread polls the sensors. `sysinfo` offers no change
/// notifications, so polling is required.
pub const DEFAULT_POLL_INTERVAL: Duration = Duration::from_millis(500);

/// Callback fired on the worker thread after every poll. UI code should use it
/// only to schedule a refresh on its own main loop (e.g. via a channel), never
/// to touch UI widgets directly.
pub type UpdateCallback = Arc<dyn Fn() + Send + Sync>;

#[derive(Debug, Default)]
struct Cache {
    temps: Vec<Temp>,
    fans: Vec<Fan>,
    temp_error: Option<String>,
    fan_error: Option<String>,
}

/// Sensor engine. Polls a `SensorSource` on a background thread and caches the
/// latest reading for every temperature sensor (in °C) and fan (in RPM).
/// `Send + Sync`, so it can be shared with the UI main loop.
pub struct Engine {
    cache: Arc<Mutex<Cache>>,
    on_update: Arc<Mutex<Option<UpdateCallback>>>,
    stop: Arc<AtomicBool>,
    worker: Mutex<Option<JoinHandle<()>>>,
}

impl Engine {
    /// Create an engine backed by the real system sensors (sysinfo +
    /// platform fan source).
    pub fn new() -> Result<Engine, GenericError> {
        let source = SysinfoSource::new()?;
        Ok(Engine::with_source(source, DEFAULT_POLL_INTERVAL))
    }

    /// Create an engine backed by a custom source. Public so integration tests
    /// can inject a fake source.
    pub fn with_source(source: impl SensorSource, poll_interval: Duration) -> Engine {
        let cache = Arc::new(Mutex::new(Cache::default()));
        let on_update: Arc<Mutex<Option<UpdateCallback>>> = Arc::new(Mutex::new(None));
        let stop = Arc::new(AtomicBool::new(false));
        let worker = {
            let cache = cache.clone();
            let on_update = on_update.clone();
            let stop = stop.clone();
            thread::spawn(move || worker_loop(source, poll_interval, cache, on_update, stop))
        };
        Engine {
            cache,
            on_update,
            stop,
            worker: Mutex::new(Some(worker)),
        }
    }

    /// Register a callback fired (on the worker thread) after every poll.
    pub fn set_on_update(&self, callback: UpdateCallback) {
        if let Ok(mut slot) = self.on_update.lock() {
            *slot = Some(callback);
        }
    }

    /// The current maximum temperature, or a user-facing error message.
    pub fn temp(&self) -> Result<Temp, GenericError> {
        let temps = self.temps()?;
        temps
            .into_iter()
            .max_by(|left, right| left.value.total_cmp(&right.value))
            .ok_or_else(|| -> GenericError { Box::new(NoSensorDataError {}) })
    }

    /// The latest reading from every temperature sensor.
    pub fn temps(&self) -> Result<Vec<Temp>, GenericError> {
        let cache = self.cache.lock().map_err(|_| -> GenericError {
            Box::new(SensorReadError {
                message: "sensor cache lock was poisoned".to_string(),
            })
        })?;
        if !cache.temps.is_empty() {
            return Ok(cache.temps.clone());
        }
        Err(cache
            .temp_error
            .clone()
            .map(|message| -> GenericError { Box::new(SensorReadError { message }) })
            .unwrap_or_else(|| Box::new(NoSensorDataError {})))
    }

    /// The current highest fan speed, or a user-facing error message (including
    /// "not supported on this platform yet" where applicable).
    pub fn fan(&self) -> Result<Fan, GenericError> {
        let fans = self.fans()?;
        fans.into_iter()
            .max_by(|left, right| left.value.total_cmp(&right.value))
            .ok_or_else(|| -> GenericError { Box::new(NoSensorDataError {}) })
    }

    /// The latest reading from every fan sensor.
    pub fn fans(&self) -> Result<Vec<Fan>, GenericError> {
        let cache = self.cache.lock().map_err(|_| -> GenericError {
            Box::new(SensorReadError {
                message: "sensor cache lock was poisoned".to_string(),
            })
        })?;
        if !cache.fans.is_empty() {
            return Ok(cache.fans.clone());
        }
        Err(cache
            .fan_error
            .clone()
            .map(|message| -> GenericError { Box::new(SensorReadError { message }) })
            .unwrap_or_else(|| Box::new(NoSensorDataError {})))
    }
}

impl std::fmt::Debug for Engine {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Engine").finish_non_exhaustive()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::SeqCst);
        if let Ok(mut handle) = self.worker.lock() {
            if let Some(handle) = handle.take() {
                let _ = handle.join();
            }
        }
    }
}

fn worker_loop(
    mut source: impl SensorSource,
    poll_interval: Duration,
    cache: Arc<Mutex<Cache>>,
    on_update: Arc<Mutex<Option<UpdateCallback>>>,
    stop: Arc<AtomicBool>,
) {
    while !stop.load(Ordering::SeqCst) {
        match source.poll() {
            Ok(snapshot) => apply_snapshot(&cache, &snapshot),
            Err(e) => {
                error!("sensor poll failed: {e}");
                store_errors(&cache, e.to_string());
            }
        }
        notify(&on_update);
        sleep_until_next_poll(poll_interval, &stop);
    }
}

fn apply_snapshot(cache: &Arc<Mutex<Cache>>, snapshot: &SensorSnapshot) {
    let Ok(mut cache) = cache.lock() else {
        return;
    };

    if snapshot.temperatures.is_empty() {
        cache.temps.clear();
        cache.temp_error = Some("no temperature sensors found".to_string());
    } else {
        cache.temps = snapshot
            .temperatures
            .iter()
            .cloned()
            .map(|reading| Temp {
                label: reading.label,
                value: reading.value,
                units: CELSIUS.to_string(),
            })
            .collect();
        cache.temp_error = None;
    }

    match &snapshot.fans {
        Ok(fans) if fans.is_empty() => {
            cache.fans.clear();
            cache.fan_error = Some("no fan sensors found".to_string());
        }
        Ok(fans) => {
            cache.fans = fans
                .iter()
                .cloned()
                .map(|reading| Fan {
                    label: reading.label,
                    value: reading.value,
                    units: RPM.to_string(),
                })
                .collect();
            cache.fan_error = None;
        }
        Err(e) => {
            cache.fans.clear();
            cache.fan_error = Some(e.to_string());
        }
    }
}

fn store_errors(cache: &Arc<Mutex<Cache>>, message: String) {
    if let Ok(mut cache) = cache.lock() {
        cache.temps.clear();
        cache.fans.clear();
        cache.temp_error = Some(message.clone());
        cache.fan_error = Some(message);
    }
}

fn notify(on_update: &Arc<Mutex<Option<UpdateCallback>>>) {
    if let Ok(slot) = on_update.lock() {
        if let Some(callback) = slot.as_ref() {
            callback();
        }
    }
}

fn sleep_until_next_poll(poll_interval: Duration, stop: &AtomicBool) {
    let deadline = Instant::now() + poll_interval;
    while !stop.load(Ordering::SeqCst) && Instant::now() < deadline {
        thread::sleep(
            Duration::from_millis(50).min(deadline.saturating_duration_since(Instant::now())),
        );
    }
}
