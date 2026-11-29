use std::hint::black_box;
use std::time::{Duration, Instant};

#[path = "../src/macros.rs"]
mod macros;

#[allow(dead_code)]
mod value_cloud {
    pub(crate) mod cloud_model {
        pub mod types {
            mod fpixels {
                include!("../src/value_cloud/cloud_model/types/fpixels.rs");
            }
            mod pixels {
                include!("../src/value_cloud/cloud_model/types/pixels.rs");
            }
            mod points {
                include!("../src/value_cloud/cloud_model/types/points.rs");
            }
            mod relative {
                include!("../src/value_cloud/cloud_model/types/relative.rs");
            }
            mod spixels {
                include!("../src/value_cloud/cloud_model/types/spixels.rs");
            }

            pub use fpixels::Fpixels;
            pub use pixels::Pixels;
            pub use points::Points;
            pub use relative::Relative;
            pub use spixels::Spixels;
        }

        pub(crate) mod particle_arrangement {
            mod arrangement {
                include!("../src/value_cloud/cloud_model/particle_arrangement/arrangement.rs");
            }
            mod particle {
                include!("../src/value_cloud/cloud_model/particle_arrangement/particle.rs");
            }
            mod particle_position {
                include!(
                    "../src/value_cloud/cloud_model/particle_arrangement/particle_position.rs"
                );
            }
            mod particle_spec {
                include!("../src/value_cloud/cloud_model/particle_arrangement/particle_spec.rs");
            }
            mod point {
                include!("../src/value_cloud/cloud_model/particle_arrangement/point.rs");
            }

            pub use arrangement::{ParticleArrangement, layout_targets};
            pub use particle_spec::ParticleSpec;
        }
    }

    pub(super) mod layout {
        include!("../src/value_cloud/layout.rs");
    }
}

use value_cloud::cloud_model::particle_arrangement::{ParticleArrangement, ParticleSpec};
use value_cloud::layout::{CLOUD_HEIGHT, CLOUD_WIDTH, CloudValue, layout_cloud};

const TICKS_PER_TRANSITION: usize = 30;
const TICK: Duration = Duration::from_nanos(16_666_667);

fn sensors(count: usize) -> Vec<CloudValue> {
    (0..count)
        .map(|index| CloudValue {
            label: format!("Sensor {index}"),
            value: 30.0 + index as f64 * 2.5,
            units: "°C".to_string(),
        })
        .collect()
}

fn specs(values: &[CloudValue]) -> Vec<ParticleSpec> {
    layout_cloud(values, CLOUD_WIDTH, CLOUD_HEIGHT)
        .into_iter()
        .map(|tag| ParticleSpec {
            id: tag.id,
            radius: tag.perimeter_radius,
        })
        .collect()
}

fn median(mut samples: Vec<Duration>) -> Duration {
    samples.sort_unstable();
    samples[samples.len() / 2]
}

fn measure(name: &str, iterations: usize, mut operation: impl FnMut()) {
    let samples = (0..5)
        .map(|_| {
            let started = Instant::now();
            for _ in 0..iterations {
                operation();
            }
            started.elapsed() / iterations as u32
        })
        .collect();
    println!(
        "{name}: median {:?}/operation over 5 rounds ({iterations} operations/round)",
        median(samples)
    );
}

fn main() {
    let ordinary = sensors(8);
    let dense = sensors(20);
    let particle_specs = specs(&ordinary);

    measure("layout_8_sensors", 500, || {
        black_box(layout_cloud(
            black_box(&ordinary),
            CLOUD_WIDTH,
            CLOUD_HEIGHT,
        ));
    });
    measure("layout_20_sensors", 50, || {
        black_box(layout_cloud(black_box(&dense), CLOUD_WIDTH, CLOUD_HEIGHT));
    });
    measure("particle_transition_30_ticks_8_sensors", 100, || {
        let mut arrangement =
            ParticleArrangement::new(CLOUD_WIDTH, CLOUD_HEIGHT, Duration::from_millis(500));
        arrangement.set_targets(black_box(&particle_specs));
        for _ in 0..TICKS_PER_TRANSITION {
            arrangement.advance_in_place(TICK);
        }
        for index in 0..particle_specs.len() {
            black_box(arrangement.position_at(index));
        }
        black_box(arrangement);
    });
    let mut stable_arrangement =
        ParticleArrangement::new(CLOUD_WIDTH, CLOUD_HEIGHT, Duration::from_millis(500));
    stable_arrangement.set_targets(&particle_specs);
    measure("unchanged_particle_targets_8_sensors", 1_000, || {
        stable_arrangement.set_targets(black_box(&particle_specs));
        black_box(stable_arrangement.position_at(0));
    });
}
