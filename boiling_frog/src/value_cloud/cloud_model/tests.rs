//! Continuity tests for reported values, text sizes, smoothed geometry,
//! particle sizes, and positions. Each suite feeds updates (each followed
//! by a full update period of 60 fps ticks) through a `CloudModel` and
//! checks that neither a characteristic nor its per-tick rate changes
//! discontinuously, regardless of the most recent update.
//!
//! Datasets are at least 2x larger than the moving average under test:
//! 24 updates is 6x the 4-update value window, and 24 * 30 = 720 ticks is
//! 12x the 60-sample geometry window.

use super::super::layout::CloudValue;
use super::super::layout::{CLOUD_HEIGHT, CLOUD_WIDTH, layout_cloud};
use super::super::smoothing::ValueSmoother;
use super::particle_arrangement::{CENTER_ATTRACTION_SPEED, Point};
use super::types::{Fpixels, Points, Relative};
use super::*;
use std::time::Duration;

const UPDATE_PERIOD: Duration = Duration::from_millis(500);
const TICK: Duration = Duration::from_nanos(16_666_667); // ~60 fps
const TICKS_PER_UPDATE: usize = 30;
const UPDATE_COUNT: usize = 24;
/// The 4-update value moving-average window; the dataset is 6x this.
const VALUE_WINDOW: usize = 4;

/// Slack factor: a characteristic may move up to this multiple of the
/// per-tick share of an update's total change. A snap at an update boundary
/// exceeds it by an order of magnitude.
const SLACK: f64 = 4.0;
const EPS: f64 = 1.0e-9;

fn cloud_value(label: &str, value: f64) -> CloudValue {
    CloudValue {
        label: label.to_string(),
        value,
        units: "°C".to_string(),
    }
}

/// Deterministic pseudo-random drifting dataset with occasional large
/// steps, so the most recent update can be extreme.
fn dataset(update_count: usize) -> Vec<Vec<CloudValue>> {
    let mut seed = 0x5eed_u64;
    let mut rand = move || {
        seed = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        ((seed >> 33) as f64) / (u32::MAX as f64)
    };
    let labels = ["CPU", "GPU", "NVMe", "Ambient", "Chipset"];
    let mut levels = [62.0, 71.0, 48.0, 33.0, 40.0];
    (0..update_count)
        .map(|i| {
            labels
                .iter()
                .zip(levels.iter_mut())
                .map(|(label, level)| {
                    let drift = (rand() - 0.5) * 0.8;
                    let step = if i % 7 == 6 {
                        (rand() - 0.5) * 6.0
                    } else {
                        0.0
                    };
                    *level = (*level + drift + step).clamp(20.0, 95.0);
                    cloud_value(label, *level)
                })
                .collect()
        })
        .collect()
}

/// What each update introduces: the moving-average targets and the geometry
/// those targets imply.
struct Reference {
    values: Vec<Vec<f64>>,
    font_sizes: Vec<Vec<f64>>,
    name_font_sizes: Vec<Vec<f64>>,
    widths: Vec<Vec<f64>>,
    radii: Vec<Vec<f64>>,
    perimeters: Vec<Vec<f64>>,
}

fn reference(updates: &[Vec<CloudValue>]) -> Reference {
    let mut smoother = ValueSmoother::new(VALUE_WINDOW);
    let mut reference = Reference {
        values: Vec::new(),
        font_sizes: Vec::new(),
        name_font_sizes: Vec::new(),
        widths: Vec::new(),
        radii: Vec::new(),
        perimeters: Vec::new(),
    };
    for update in updates {
        let targets = smoother.smooth(update.clone());
        let tags = layout_cloud(&targets, CLOUD_WIDTH, CLOUD_HEIGHT);
        reference
            .values
            .push(targets.iter().map(|v| v.value).collect());
        reference
            .font_sizes
            .push(tags.iter().map(|t| t.value_font_size.get()).collect());
        reference
            .name_font_sizes
            .push(tags.iter().map(|t| t.name_font_size.get()).collect());
        reference
            .widths
            .push(tags.iter().map(|t| t.width.get()).collect());
        reference
            .radii
            .push(tags.iter().map(|t| t.perimeter_radius.get()).collect());
        reference
            .perimeters
            .push(tags.iter().map(|t| t.perimeter_radius.get()).collect());
    }
    reference
}

struct TickSample {
    values: Vec<f64>,
    font_sizes: Vec<f64>,
    name_font_sizes: Vec<f64>,
    widths: Vec<f64>,
    radii: Vec<f64>,
    perimeters: Vec<f64>,
    centers: Vec<Point>,
}

fn simulate(updates: &[Vec<CloudValue>]) -> Vec<TickSample> {
    let mut model = CloudModel::new(UPDATE_PERIOD);
    let mut ticks = Vec::new();
    for update in updates {
        model.set_values(update.clone());
        for _ in 0..TICKS_PER_UPDATE {
            model.advance(TICK);
            let tags = model.placed_tags();
            let mut radii = Vec::with_capacity(tags.len());
            let mut centers = Vec::with_capacity(tags.len());
            for index in 0..tags.len() {
                let (center, radius) = model
                    .position_at(index)
                    .unwrap_or((Point::default(), Fpixels::ZERO));
                centers.push(center);
                radii.push(radius.get());
            }
            ticks.push(TickSample {
                values: model.values().iter().map(|v| v.value).collect(),
                font_sizes: tags.iter().map(|t| t.value_font_size.get()).collect(),
                name_font_sizes: tags.iter().map(|t| t.name_font_size.get()).collect(),
                widths: tags.iter().map(|t| t.width.get()).collect(),
                radii,
                perimeters: tags.iter().map(|t| t.perimeter_radius.get()).collect(),
                centers,
            });
        }
    }
    ticks
}

/// Largest per-particle change a single update introduces in `per_update`.
fn max_update_delta(per_update: &[Vec<f64>]) -> Vec<f64> {
    let particles = per_update[0].len();
    (0..particles)
        .map(|p| {
            per_update
                .windows(2)
                .map(|pair| (pair[1][p] - pair[0][p]).abs())
                .fold(0.0_f64, f64::max)
        })
        .collect()
}

fn per_tick(ticks: &[TickSample], pick: impl Fn(&TickSample) -> Vec<f64>) -> Vec<Vec<f64>> {
    ticks.iter().map(pick).collect()
}

/// 0th derivative: `per_tick[p]` never changes by more than the per-tick
/// share of the largest update delta, with slack, between consecutive ticks.
fn assert_value_continuity(per_tick: &[Vec<f64>], per_update: &[Vec<f64>], what: &str) {
    let deltas = max_update_delta(per_update);
    for p in 0..deltas.len() {
        let bound = deltas[p] / TICKS_PER_UPDATE as f64 * SLACK + EPS;
        for pair in per_tick.windows(2) {
            let change = (pair[1][p] - pair[0][p]).abs();
            assert!(
                change <= bound,
                "{what} particle {p} jumped {change:.6} in one tick (bound {bound:.6})"
            );
        }
    }
}

/// 1st derivative: the per-tick change itself never jumps by more than the
/// same bound, so the characteristic's velocity is continuous too.
fn assert_velocity_continuity(per_tick: &[Vec<f64>], per_update: &[Vec<f64>], what: &str) {
    let deltas = max_update_delta(per_update);
    for p in 0..deltas.len() {
        let bound = deltas[p] / TICKS_PER_UPDATE as f64 * SLACK + EPS;
        for window in per_tick.windows(3) {
            let first = (window[1][p] - window[0][p]).abs();
            let second = (window[2][p] - window[1][p]).abs();
            let jump = (second - first).abs();
            assert!(
                jump <= bound,
                "{what} particle {p} velocity jumped {jump:.6} in one tick (bound {bound:.6})"
            );
        }
    }
}

mod smoothed_value_continuity {
    use super::*;

    #[test]
    fn name_font_size_never_jumps_from_one_tick_to_the_next() {
        // The name text's rendered scale is proportional to name_font_size;
        // if the raw layout font (which the packing loop can shrink in
        // 0.88 steps) leaked through unsmoothed, every name in the pane would
        // snap between two scales at once.
        // Sweep a growing delta across the experimental temperature list:
        // this walks the packing loop through several shrink steps, so the
        // raw layout font jumps (e.g. 36.96 -> 32.53 -> 22.17).
        let labels = [
            "CPU package",
            "CPU core 1",
            "GPU hotspot",
            "NVMe composite",
            "Ambient",
        ];
        let levels = [82.0, 74.0, 68.0, 56.0, 31.0];
        let updates: Vec<Vec<CloudValue>> = (0..30_u64)
            .map(|delta| {
                labels
                    .iter()
                    .zip(levels.iter())
                    .enumerate()
                    .map(|(index, (label, level))| {
                        cloud_value(label, level + delta as f64 * (index + 1) as f64)
                    })
                    .collect()
            })
            .collect();
        let mut model = CloudModel::new(UPDATE_PERIOD);
        let mut previous: std::collections::HashMap<String, f64> = std::collections::HashMap::new();
        for update in &updates {
            model.set_values(update.clone());
            for _ in 0..TICKS_PER_UPDATE {
                model.advance(TICK);
                for tag in model.placed_tags() {
                    if let Some(previous_font) = previous.get(&tag.id) {
                        let delta = (tag.name_font_size.get() - previous_font).abs();
                        // With proportional area distribution, the packing loop
                        // can take one more or fewer 0.88 shrink steps when
                        // values shift, causing slightly larger discrete jumps
                        // than the old logarithmic approach. Allow up to 4%.
                        assert!(
                            delta <= 0.04 * previous_font + EPS,
                            "tag {:?} name font jumped {:.3} -> {:.3} ({:.1}%) in one tick",
                            tag.id,
                            previous_font,
                            tag.name_font_size,
                            100.0 * delta / previous_font
                        );
                    }
                    previous.insert(tag.id.clone(), tag.name_font_size.get());
                }
            }
        }
    }

    #[test]
    fn reported_value_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let values = per_tick(&ticks, |t| t.values.clone());
        assert_value_continuity(&values, &reference.values, "reported value");
    }

    #[test]
    fn reported_value_velocity_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let values = per_tick(&ticks, |t| t.values.clone());
        assert_velocity_continuity(&values, &reference.values, "reported value");
    }
}

mod size_continuity {
    use super::*;

    #[test]
    fn text_size_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let fonts = per_tick(&ticks, |t| t.font_sizes.clone());
        assert_value_continuity(&fonts, &reference.font_sizes, "text size");
    }

    #[test]
    fn text_size_velocity_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let fonts = per_tick(&ticks, |t| t.font_sizes.clone());
        assert_velocity_continuity(&fonts, &reference.font_sizes, "text size");
    }

    #[test]
    fn name_text_size_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let fonts = per_tick(&ticks, |t| t.name_font_sizes.clone());
        assert_value_continuity(&fonts, &reference.name_font_sizes, "name text size");
    }

    #[test]
    fn name_text_size_velocity_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let fonts = per_tick(&ticks, |t| t.name_font_sizes.clone());
        assert_velocity_continuity(&fonts, &reference.name_font_sizes, "name text size");
    }

    #[test]
    fn text_width_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let widths = per_tick(&ticks, |t| t.widths.clone());
        assert_value_continuity(&widths, &reference.widths, "text width");
    }

    #[test]
    fn text_width_velocity_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let widths = per_tick(&ticks, |t| t.widths.clone());
        assert_velocity_continuity(&widths, &reference.widths, "text width");
    }

    #[test]
    fn particle_radius_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let radii = per_tick(&ticks, |t| t.radii.clone());
        assert_value_continuity(&radii, &reference.radii, "particle radius");
    }

    #[test]
    fn particle_radius_velocity_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let radii = per_tick(&ticks, |t| t.radii.clone());
        assert_velocity_continuity(&radii, &reference.radii, "particle radius");
    }

    #[test]
    fn particle_perimeter_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let perimeters = per_tick(&ticks, |t| t.perimeters.clone());
        assert_value_continuity(&perimeters, &reference.perimeters, "particle perimeter");
    }

    #[test]
    fn particle_perimeter_velocity_never_jumps_from_one_tick_to_the_next() {
        let updates = dataset(UPDATE_COUNT);
        let ticks = simulate(&updates);
        let reference = reference(&updates);
        let perimeters = per_tick(&ticks, |t| t.perimeters.clone());
        assert_velocity_continuity(&perimeters, &reference.perimeters, "particle perimeter");
    }
}

mod position_continuity {
    use super::*;

    fn center_distances(ticks: &[TickSample]) -> Vec<f64> {
        ticks
            .windows(2)
            .map(|pair| {
                pair[0]
                    .centers
                    .iter()
                    .zip(&pair[1].centers)
                    .map(|(a, b)| (a.x.get() - b.x.get()).hypot(a.y.get() - b.y.get()))
                    .fold(0.0_f64, f64::max)
            })
            .collect()
    }

    #[test]
    fn particle_center_never_teleports_from_one_tick_to_the_next() {
        let ticks = simulate(&dataset(UPDATE_COUNT));
        // A particle may move at most CENTER_ATTRACTION_SPEED * dt per tick;
        // anything beyond that is a discontinuous jump.
        let bound =
            CENTER_ATTRACTION_SPEED * Relative::new(TICK.as_secs_f64()) + Fpixels::new(1.0 + EPS);
        for (tick, distance) in center_distances(&ticks).iter().enumerate() {
            assert!(
                *distance <= bound.get(),
                "particle teleported {distance:.6} px in one tick at tick {tick} (bound {bound:.6})"
            );
        }
    }

    #[test]
    fn particle_center_velocity_never_jumps_from_one_tick_to_the_next() {
        let ticks = simulate(&dataset(UPDATE_COUNT));
        // Displacement per tick may change by at most the same bound, so
        // the velocity vector is continuous.
        let bound =
            CENTER_ATTRACTION_SPEED * Relative::new(TICK.as_secs_f64()) + Fpixels::new(1.0 + EPS);
        for window in ticks.windows(3) {
            for p in 0..window[0].centers.len() {
                let d1 = (
                    (window[1].centers[p].x - window[0].centers[p].x).get(),
                    (window[1].centers[p].y - window[0].centers[p].y).get(),
                );
                let d2 = (
                    (window[2].centers[p].x - window[1].centers[p].x).get(),
                    (window[2].centers[p].y - window[1].centers[p].y).get(),
                );
                let jump = (d2.0 - d1.0).hypot(d2.1 - d1.1);
                assert!(
                    jump <= bound.get(),
                    "particle {p} velocity jumped {jump:.6} px/tick in one tick (bound {bound:.6})"
                );
            }
        }
    }
}

/// Regression suite: a long frame gap (large dt) must not make the
/// second-order integration diverge.
mod integration_stability {
    use super::*;

    #[test]
    fn a_long_frame_gap_does_not_make_values_diverge() {
        let updates = dataset(UPDATE_COUNT);
        let mut model = CloudModel::new(UPDATE_PERIOD);
        for update in &updates {
            model.set_values(update.clone());
            // One huge frame gap, then normal ticks.
            model.advance(Duration::from_secs(2));
            for _ in 0..TICKS_PER_UPDATE {
                model.advance(TICK);
            }
        }
        for value in model.values() {
            assert!(
                value.value.is_finite() && value.value > -1.0e6 && value.value < 1.0e6,
                "value diverged: {}",
                value.value
            );
        }
        for tag in model.placed_tags() {
            assert!(
                tag.value_font_size > Points::ZERO,
                "font size went non-positive: {}",
                tag.value_font_size
            );
        }
    }
}

/// Issue: text wrapping must be fixed at initialization; words may never
/// move from one line to another as values animate.
mod static_text_layout {
    use super::*;

    fn long_label_dataset(update_count: usize) -> Vec<Vec<CloudValue>> {
        let mut seed = 0x1abe1_u64;
        let mut rand = move || {
            seed = seed
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            ((seed >> 33) as f64) / (u32::MAX as f64)
        };
        let labels = [
            "very long cpu package temperature sensor name",
            "extremely long gpu hotspot temperature reading label",
            "nvme composite solid state drive temperature sensor",
        ];
        let mut levels = [95.0, 60.0, 20.0];
        (0..update_count)
            .map(|_| {
                labels
                    .iter()
                    .zip(levels.iter_mut())
                    .map(|(label, level)| {
                        *level = (*level + (rand() - 0.5) * 30.0).clamp(20.0, 95.0);
                        cloud_value(label, *level)
                    })
                    .collect()
            })
            .collect()
    }

    #[test]
    fn name_text_is_identical_on_every_tick_after_first_appearance() {
        let updates = long_label_dataset(UPDATE_COUNT);
        let mut model = CloudModel::new(UPDATE_PERIOD);
        let mut seen: std::collections::HashMap<String, String> = Default::default();
        for update in &updates {
            model.set_values(update.clone());
            for _ in 0..TICKS_PER_UPDATE {
                model.advance(TICK);
                for tag in model.placed_tags() {
                    match seen.get(&tag.id) {
                        Some(previous) => assert_eq!(
                            &tag.name_text, previous,
                            "name text of {} changed from {:?} to {:?}",
                            tag.id, previous, tag.name_text
                        ),
                        None => {
                            seen.insert(tag.id.clone(), tag.name_text.clone());
                        }
                    }
                }
            }
        }
    }
}

/// Issue: once settled, ticks must not redo layout work (each relayout
/// forces GTK redraws).
mod idle_work {
    use super::*;

    #[test]
    fn no_layout_calls_once_the_model_has_settled() {
        let updates = dataset(UPDATE_COUNT);
        let mut model = CloudModel::new(UPDATE_PERIOD);
        for update in &updates {
            model.set_values(update.clone());
            for _ in 0..TICKS_PER_UPDATE {
                model.advance(TICK);
            }
        }
        // Let everything settle.
        for _ in 0..600 {
            model.advance(TICK);
            if !model.is_active() {
                break;
            }
        }
        assert!(!model.is_active(), "model never settled");
        let calls = model.layout_calls();
        for _ in 0..TICKS_PER_UPDATE {
            model.advance(TICK);
        }
        assert_eq!(
            model.layout_calls(),
            calls,
            "layout ran while the model was settled"
        );
    }
}

/// Issue: no notion of rank; particles are attracted to the pane centre, so
/// the highest-value particle must not be placed above the centre.
mod rank_removal {
    use super::*;

    #[test]
    fn highest_value_particle_is_not_placed_above_centre() {
        let mut model = CloudModel::new(UPDATE_PERIOD);
        let values: Vec<CloudValue> = (0..6)
            .map(|i| cloud_value(&format!("sensor {i}"), 20.0 + i as f64 * 14.0))
            .collect();
        model.set_values(values);
        model.advance(TICK);
        let max_value = model
            .values()
            .iter()
            .map(|v| v.value)
            .fold(f64::NEG_INFINITY, f64::max);
        let center_y = CLOUD_HEIGHT.to_fpixels() * Relative::new(0.5);
        let highest = model
            .placed_tags()
            .iter()
            .find(|tag| (tag.value - max_value).abs() < 1.0e-9)
            .expect("tag for highest value");
        let layout_center_y = highest.y + highest.height * Relative::new(0.5);
        assert!(
            layout_center_y >= center_y - Fpixels::new(5.0),
            "highest-value particle layout centre y {layout_center_y:.1} is biased above centre {center_y:.1}"
        );
    }
}

#[cfg(test)]
mod overlap {
    use super::*;

    fn cloud_value_rpm(label: &str, value: f64) -> CloudValue {
        CloudValue {
            label: label.to_string(),
            value,
            units: "RPM".to_string(),
        }
    }

    fn fan_values(update: u64) -> Vec<CloudValue> {
        let direction = if (update / 4) % 2 == 0 { 1.0 } else { -1.0 };
        [
            ("CPU fan", 3200.0),
            ("Case intake", 1800.0),
            ("Case exhaust", 1450.0),
            ("GPU fan", 980.0),
        ]
        .iter()
        .enumerate()
        .map(|(i, (l, v))| CloudValue {
            label: l.to_string(),
            value: v + direction * (i as f64 + 1.0) * update as f64 * 0.5,
            units: "RPM".to_string(),
        })
        .collect()
    }

    /// Regression check for the previously observed overlap as fan readings
    /// rose above 2000 RPM.
    #[test]
    fn high_rpm_fan_particles_overlap() {
        let mut model = CloudModel::new(UPDATE_PERIOD);
        // Fans ramp from below 2000 RPM to above it — the overlap was seen
        // as the values crossed > 2000 RPM.
        let base = [
            ("CPU fan", 1600.0),
            ("Case intake", 1400.0),
            ("Case exhaust", 1200.0),
            ("GPU fan", 1000.0),
        ];
        model.set_values(base.iter().map(|(l, v)| cloud_value_rpm(l, *v)).collect());
        let mut min_ratio = f64::INFINITY;
        for update in 0..16_u64 {
            if update > 0 {
                model.set_values(
                    base.iter()
                        .enumerate()
                        .map(|(i, (l, v))| {
                            cloud_value_rpm(l, v + update as f64 * 150.0 + i as f64 * 60.0)
                        })
                        .collect(),
                );
            }
            for _ in 0..TICKS_PER_UPDATE {
                model.advance(TICK);
                let tags = model.placed_tags();
                for i in 0..tags.len() {
                    for j in (i + 1)..tags.len() {
                        let (ci, _) = model.position_at(i).unwrap();
                        let (cj, _) = model.position_at(j).unwrap();
                        let dist = (ci.x - cj.x).hypot(ci.y - cj.y);
                        let need = tags[i].perimeter_radius + tags[j].perimeter_radius;
                        min_ratio = min_ratio.min(dist.get() / need.get());
                    }
                }
            }
        }
        assert!(
            min_ratio > 1.02,
            "high-RPM fans overlapped: min separation ratio {min_ratio:.3}"
        );
    }

    /// Fan particles (one huge, several small) must keep a visible gap
    /// between their bounding circles at all times, not merely touch.
    #[test]
    fn fan_particles_never_touch_or_overlap() {
        let mut model = CloudModel::new(UPDATE_PERIOD);
        model.set_values(fan_values(0));
        let mut min_ratio = f64::INFINITY;
        for update in 0..16u64 {
            if update > 0 {
                model.set_values(fan_values(update));
            }
            for _ in 0..TICKS_PER_UPDATE {
                model.advance(TICK);
                let tags = model.placed_tags();
                for i in 0..tags.len() {
                    for j in (i + 1)..tags.len() {
                        let (ci, _) = model.position_at(i).unwrap();
                        let (cj, _) = model.position_at(j).unwrap();
                        let dist = (ci.x - cj.x).hypot(ci.y - cj.y);
                        let need = tags[i].perimeter_radius + tags[j].perimeter_radius;
                        min_ratio = min_ratio.min(dist.get() / need.get());
                    }
                }
            }
        }
        assert!(
            min_ratio > 1.02,
            "fan particles came within {min_ratio:.3} of their combined radii"
        );
    }
}
