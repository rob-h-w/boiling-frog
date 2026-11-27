use std::hint::black_box;
use std::time::{Duration, Instant};

#[allow(dead_code)]
#[path = "../src/value_cloud/layout.rs"]
mod layout;
#[allow(dead_code)]
#[path = "../src/particle_arrangement.rs"]
mod particle_arrangement;

use layout::{CLOUD_HEIGHT, CLOUD_WIDTH, CloudValue, layout_cloud};
use particle_arrangement::{ParticleArrangement, ParticleSpec};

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
    let minimum = values
        .iter()
        .map(|value| value.value)
        .fold(f64::INFINITY, f64::min);
    let maximum = values
        .iter()
        .map(|value| value.value)
        .fold(f64::NEG_INFINITY, f64::max);
    layout_cloud(values, CLOUD_WIDTH, CLOUD_HEIGHT)
        .into_iter()
        .map(|tag| ParticleSpec {
            id: tag.id,
            radius: tag.perimeter_radius,
            vertical_priority: if maximum == minimum {
                0.5
            } else {
                (tag.value - minimum) / (maximum - minimum)
            },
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
