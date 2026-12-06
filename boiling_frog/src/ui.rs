use futures::StreamExt;
use gtk::Orientation::{Horizontal, Vertical};
use gtk::prelude::*;
use gtk::{Application, ApplicationWindow, Box, Frame, Label, Orientation, Widget};

use boiling_frog_sysinfo::GenericError;
use boiling_frog_sysinfo::engine::{DEFAULT_POLL_INTERVAL, Engine};
use boiling_frog_sysinfo::simple_types::{Fan, Temp};

use crate::config::MARGIN;
use crate::value_cloud::cloud_model::types::{Pixels, Relative};
use crate::value_cloud::{CLOUD_HEIGHT, CLOUD_WIDTH, CloudValue, ValueCloud};

const TITLE: &str = "Boiling Frog";

pub fn build_ui(app: &Application) {
    match build_happy_path_ui(app) {
        Ok(window) => window.present(),
        Err(error) => {
            println!("{error}");
            build_error_path_ui(app, &error.to_string()).present();
        }
    }
}

fn build_error_path_ui(app: &Application, message: &str) -> ApplicationWindow {
    let container = crate::set_margins!(Box::builder(), MARGIN)
        .orientation(Orientation::Vertical)
        .build();
    let label = crate::set_margins!(Label::builder(), MARGIN)
        .label(format!("Could not read sensor data: {message}"))
        .selectable(true)
        .build();

    container.append(&label);
    make_window(app, &container)
}

fn build_happy_path_ui(app: &Application) -> Result<ApplicationWindow, GenericError> {
    let performance_scenario = std::env::var_os("BOILING_FROG_PERF_SCENARIO").is_some();
    let experiment_mode =
        performance_scenario || std::env::var_os("BOILING_FROG_EXPERIMENT").is_some();
    let engine = if experiment_mode {
        None
    } else {
        Some(Engine::new()?)
    };
    let (sender, mut receiver) = futures::channel::mpsc::unbounded::<()>();
    if let Some(engine) = &engine {
        engine.set_on_update(std::sync::Arc::new(move || {
            let _ = sender.unbounded_send(());
        }));
    }

    let temperature_cloud = ValueCloud::new(DEFAULT_POLL_INTERVAL);
    temperature_cloud.set_values(
        engine
            .as_ref()
            .map_or_else(experimental_temperature_values, |engine| {
                temperature_values(engine, false)
            }),
    );
    let temperature_frame = build_sensor_panel("Temperatures", &temperature_cloud);

    let fan_cloud = ValueCloud::new(DEFAULT_POLL_INTERVAL);
    fan_cloud.set_values(
        engine
            .as_ref()
            .map_or_else(experimental_fan_values, |engine| fan_values(engine, false)),
    );
    let fan_frame = build_sensor_panel("Fan Speeds", &fan_cloud);

    let metrics = crate::set_margins!(Box::builder(), MARGIN)
        .orientation(Horizontal)
        .build();
    metrics.append(&temperature_frame);
    metrics.append(&fan_frame);

    let container = Box::builder().orientation(Vertical).build();
    container.append(&metrics);

    if performance_scenario {
        drop(receiver);
        glib::MainContext::default().spawn_local(async move {
            let mut tick = 0_u64;
            loop {
                glib::timeout_future(DEFAULT_POLL_INTERVAL).await;
                tick += 1;
                fan_cloud.set_values(performance_values(experimental_fan_values(), tick));
                temperature_cloud
                    .set_values(performance_values(experimental_temperature_values(), tick));
            }
        });
    } else if experiment_mode {
        drop(receiver);
    } else if let Some(engine) = engine {
        glib::MainContext::default().spawn_local(async move {
            while receiver.next().await.is_some() {
                fan_cloud.set_values(fan_values(&engine, false));
                temperature_cloud.set_values(temperature_values(&engine, false));
            }
        });
    }

    let window = make_window(app, &container);
    if performance_scenario {
        window.set_title(Some("Boiling Frog - Performance Scenario"));
    } else if experiment_mode {
        window.set_title(Some("Boiling Frog - ValueCloud Experiment"));
    }
    Ok(window)
}

fn performance_values(mut values: Vec<CloudValue>, tick: u64) -> Vec<CloudValue> {
    // Reverse every four updates (2 s): alternating every update would be
    // flattened to a constant by the value smoother's 2 s moving average and
    // the animation would stop.
    let direction = if (tick / 4).is_multiple_of(2) {
        1.0
    } else {
        -1.0
    };
    for (index, value) in values.iter_mut().enumerate() {
        value.value += direction * (index + 1) as f64;
    }
    values
}

fn build_sensor_panel(title: &str, cloud: &ValueCloud) -> Frame {
    let title_label = crate::set_margins!(Label::builder(), MARGIN)
        .label(title)
        .build();
    let container = crate::set_margins!(Box::builder(), MARGIN)
        .orientation(Vertical)
        .build();
    container.append(&title_label);
    container.append(cloud.area());

    crate::set_margins!(Frame::builder(), MARGIN)
        .child(&container)
        .build()
}

fn temperature_values(engine: &Engine, experiment_mode: bool) -> Vec<CloudValue> {
    if experiment_mode {
        experimental_temperature_values()
    } else {
        engine
            .temps()
            .map(temperatures_to_cloud_values)
            .unwrap_or_else(|error| vec![error_to_cloud_value(&error.to_string())])
    }
}

fn fan_values(engine: &Engine, experiment_mode: bool) -> Vec<CloudValue> {
    if experiment_mode {
        experimental_fan_values()
    } else {
        engine
            .fans()
            .map(fans_to_cloud_values)
            .unwrap_or_else(|error| vec![error_to_cloud_value(&error.to_string())])
    }
}

fn temperatures_to_cloud_values(readings: Vec<Temp>) -> Vec<CloudValue> {
    readings
        .into_iter()
        .map(|reading| CloudValue {
            label: reading.label,
            value: reading.value,
            units: reading.units,
        })
        .collect()
}

fn fans_to_cloud_values(readings: Vec<Fan>) -> Vec<CloudValue> {
    readings
        .into_iter()
        .map(|reading| CloudValue {
            label: reading.label,
            value: reading.value,
            units: reading.units,
        })
        .collect()
}

fn experimental_temperature_values() -> Vec<CloudValue> {
    vec![
        CloudValue {
            label: "CPU package".to_string(),
            value: 82.0,
            units: "°C".to_string(),
        },
        CloudValue {
            label: "CPU core 1".to_string(),
            value: 74.0,
            units: "°C".to_string(),
        },
        CloudValue {
            label: "GPU hotspot".to_string(),
            value: 68.0,
            units: "°C".to_string(),
        },
        CloudValue {
            label: "NVMe composite".to_string(),
            value: 56.0,
            units: "°C".to_string(),
        },
        CloudValue {
            label: "Ambient".to_string(),
            value: 31.0,
            units: "°C".to_string(),
        },
    ]
}

fn experimental_fan_values() -> Vec<CloudValue> {
    vec![
        CloudValue {
            label: "CPU fan".to_string(),
            value: 3200.0,
            units: "RPM".to_string(),
        },
        CloudValue {
            label: "Case intake".to_string(),
            value: 1800.0,
            units: "RPM".to_string(),
        },
        CloudValue {
            label: "Case exhaust".to_string(),
            value: 1450.0,
            units: "RPM".to_string(),
        },
        CloudValue {
            label: "GPU fan".to_string(),
            value: 980.0,
            units: "RPM".to_string(),
        },
    ]
}

fn error_to_cloud_value(message: &str) -> CloudValue {
    CloudValue {
        label: message.to_string(),
        value: 0.0,
        units: String::new(),
    }
}

fn make_window(app: &Application, child: &impl IsA<Widget>) -> ApplicationWindow {
    ApplicationWindow::builder()
        .application(app)
        .title(TITLE)
        .child(child)
        .default_width(
            (CLOUD_WIDTH * Relative::new(2.0) + MARGIN * Relative::new(2.0))
                .to_pixels()
                .into(),
        )
        .default_height(
            (CLOUD_HEIGHT * Relative::new(1.0)
                + MARGIN * Relative::new(4.0)
                + Pixels::new(24).to_fpixels())
            .to_pixels()
            .into(),
        )
        .resizable(false)
        .build()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(label: &str, value: f64) -> Temp {
        Temp {
            label: label.to_string(),
            value,
            units: "°C".to_string(),
        }
    }

    fn fan(label: &str, value: f64) -> Fan {
        Fan {
            label: label.to_string(),
            value,
            units: "RPM".to_string(),
        }
    }

    #[test]
    fn temperature_conversion_keeps_every_reading_as_a_cloud_value() {
        let readings = vec![temp("cpu", 40.0), temp("nvme", 55.0), temp("gpu", 70.0)];
        let values = temperatures_to_cloud_values(readings);
        assert_eq!(values.len(), 3);
        assert_eq!(values[0].label, "cpu");
        assert_eq!(values[1].value, 55.0);
        assert_eq!(values[2].units, "°C");
    }

    #[test]
    fn fan_conversion_keeps_every_reading_as_a_cloud_value() {
        let readings = vec![fan("intake", 1200.0), fan("cpu", 2600.0)];
        let values = fans_to_cloud_values(readings);
        assert_eq!(values.len(), 2);
        assert_eq!(values[0].label, "intake");
        assert_eq!(values[1].value, 2600.0);
        assert_eq!(values[1].units, "RPM");
    }

    #[test]
    fn performance_scenario_alternates_deterministic_sensor_values() {
        let initial = vec![
            CloudValue {
                label: "CPU".to_string(),
                value: 40.0,
                units: "°C".to_string(),
            },
            CloudValue {
                label: "GPU".to_string(),
                value: 50.0,
                units: "°C".to_string(),
            },
        ];

        // Direction reverses every four updates so the 2 s moving average
        // keeps moving instead of settling on a constant.
        assert_eq!(performance_values(initial.clone(), 1)[0].value, 41.0);
        assert_eq!(performance_values(initial.clone(), 1)[1].value, 52.0);
        assert_eq!(performance_values(initial.clone(), 4)[0].value, 39.0);
        assert_eq!(performance_values(initial.clone(), 5)[0].value, 39.0);
        assert_eq!(performance_values(initial, 8)[1].value, 52.0);
    }
}
