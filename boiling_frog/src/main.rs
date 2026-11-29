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

use gtk::Application;
use gtk::prelude::*;

mod config;
pub mod macros;
mod ui;
mod value_cloud;

pub(crate) use value_cloud::cloud_model::types::Pixels;

const APP_ID: &str = "com.robwilliamson.boiling_frog";
const EXPERIMENT_APP_ID: &str = "com.robwilliamson.boiling_frog.experiment";

fn main() -> glib::ExitCode {
    let experiment_mode = std::env::var_os("BOILING_FROG_EXPERIMENT").is_some()
        || std::env::var_os("BOILING_FROG_PERF_SCENARIO").is_some();
    let application_id = if experiment_mode {
        EXPERIMENT_APP_ID
    } else {
        APP_ID
    };
    let app = Application::builder()
        .application_id(application_id)
        .build();

    app.connect_activate(ui::build_ui);
    app.run()
}
