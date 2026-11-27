/* main.rs
 *
 * Copyright 2022 Rob Williamson
 *
 * This program is free software: you can redistribute it and/or modify
 * it under the terms of the GNU General Public License as published by
 * the Free Software Foundation, either version 3 of the License, or
 * (at your option) any later version.
 *
 * This program is distributed in the hope that it will be useful,
 * but WITHOUT ANY WARRANTY; without even the implied warranty of
 * MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
 * GNU General Public License for more details.
 *
 * You should have received a copy of the GNU General Public License
 * along with this program.  If not, see <http://www.gnu.org/licenses/>.
 *
 * SPDX-License-Identifier: GPL-3.0-or-later
 */

use futures::StreamExt;
use gtk::Orientation::{Horizontal, Vertical};
use gtk::prelude::*;
use gtk::{Application, ApplicationWindow, Box, Frame, Label, Orientation, Widget};

use boiling_frog_sysinfo::GenericError;
use boiling_frog_sysinfo::engine::{DEFAULT_POLL_INTERVAL, Engine};
use boiling_frog_sysinfo::simple_types::{Fan, Temp};

use crate::config::MARGIN;
use crate::value_cloud::{CLOUD_HEIGHT, CLOUD_WIDTH, CloudValue, ValueCloud};

mod config;
mod particle_arrangement;
mod ui_format;
mod value_cloud;

const APP_ID: &str = "com.robwilliamson.boiling_frog";
const TITLE: &str = "Boiling Frog";
const EXPERIMENT_APP_ID: &str = "com.robwilliamson.boiling_frog.experiment";

fn main() -> glib::ExitCode {
    let experiment_mode = std::env::var_os("BOILING_FROG_EXPERIMENT").is_some();
    let application_id = if experiment_mode {
        EXPERIMENT_APP_ID
    } else {
        APP_ID
    };
    let app = Application::builder()
        .application_id(application_id)
        .build();

    // Connect to "activate" signal of `app`
    app.connect_activate(build_ui);

    // Run the application
    app.run()
}

fn build_ui(app: &Application) {
    // Present window
    match build_happy_path_ui(app) {
        Ok(window) => window.present(),
        Err(e) => {
            println!("{}", e);
            build_error_path_ui(app, &e.to_string()).present()
        }
    }
}

fn build_error_path_ui(app: &Application, message: &str) -> ApplicationWindow {
    let grid = set_margins!(Box::builder(), MARGIN)
        .orientation(Orientation::Vertical)
        .build();
    let label = set_margins!(Label::builder(), MARGIN)
        .label(format!("Could not read sensor data: {message}"))
        .selectable(true)
        .build();

    grid.append(&label);

    make_window(app, &grid)
}

fn build_happy_path_ui(app: &Application) -> Result<ApplicationWindow, GenericError> {
    let engine = Engine::new()?;
    let experiment_mode = std::env::var_os("BOILING_FROG_EXPERIMENT").is_some();

    // The engine polls sensors on a background thread and fires `on_update`
    // there. GTK is not thread-safe, so the callback only sends a message over
    // a channel; the receiver (attached to the main context) does the actual
    // label updates on the main thread.
    let (sender, mut receiver) = futures::channel::mpsc::unbounded::<()>();
    engine.set_on_update(std::sync::Arc::new(move || {
        let _ = sender.unbounded_send(());
    }));

    // Create temperature cloud
    let temperature_title_label = set_margins!(Label::builder(), MARGIN)
        .label("Temperatures")
        .build();

    let temperature_cloud = ValueCloud::new(DEFAULT_POLL_INTERVAL);
    temperature_cloud.set_values(if experiment_mode {
        experimental_temperature_values()
    } else {
        engine
            .temps()
            .map(temperatures_to_cloud_values)
            .unwrap_or_else(|error| vec![error_to_cloud_value(&error.to_string())])
    });

    let temperature_grid = set_margins!(Box::builder(), MARGIN)
        .orientation(Vertical)
        .build();

    temperature_grid.append(&temperature_title_label);
    temperature_grid.append(temperature_cloud.area());

    let temperature_frame = set_margins!(Frame::builder(), MARGIN)
        .child(&temperature_grid)
        .build();

    // Create fan cloud
    let fan_title = set_margins!(Label::builder(), MARGIN)
        .label("Fan Speeds")
        .build();

    let fan_cloud = ValueCloud::new(DEFAULT_POLL_INTERVAL);
    fan_cloud.set_values(if experiment_mode {
        experimental_fan_values()
    } else {
        engine
            .fans()
            .map(fans_to_cloud_values)
            .unwrap_or_else(|error| vec![error_to_cloud_value(&error.to_string())])
    });

    let fan_grid = set_margins!(Box::builder(), MARGIN)
        .orientation(Vertical)
        .build();

    fan_grid.append(&fan_title);
    fan_grid.append(fan_cloud.area());

    let fan_frame = set_margins!(Frame::builder(), MARGIN)
        .child(&fan_grid)
        .build();

    let metrics_grid = set_margins!(Box::builder(), MARGIN)
        .orientation(Horizontal)
        .build();

    metrics_grid.append(&temperature_frame);
    metrics_grid.append(&fan_frame);

    let gtk_box = Box::builder().orientation(Vertical).build();
    gtk_box.append(&metrics_grid);

    // Refresh the clouds on the main thread whenever the engine has new data.
    glib::MainContext::default().spawn_local(async move {
        while receiver.next().await.is_some() {
            fan_cloud.set_values(if experiment_mode {
                experimental_fan_values()
            } else {
                engine
                    .fans()
                    .map(fans_to_cloud_values)
                    .unwrap_or_else(|error| vec![error_to_cloud_value(&error.to_string())])
            });
            temperature_cloud.set_values(if experiment_mode {
                experimental_temperature_values()
            } else {
                engine
                    .temps()
                    .map(temperatures_to_cloud_values)
                    .unwrap_or_else(|error| vec![error_to_cloud_value(&error.to_string())])
            });
        }
    });

    let window = make_window(app, &gtk_box);
    if experiment_mode {
        window.set_title(Some("Boiling Frog - ValueCloud Experiment"));
    }
    Ok(window)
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
        .default_width(CLOUD_WIDTH * 2 + MARGIN * 2)
        .default_height(CLOUD_HEIGHT + MARGIN * 4 + 24)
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
}
