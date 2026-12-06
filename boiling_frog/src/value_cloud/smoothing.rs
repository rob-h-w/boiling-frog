use std::collections::{HashMap, HashSet};

use super::cloud_model::types::{Fpixels, Relative};
use super::layout::{CloudValue, PlacedTag};

/// Ring buffer of the most recent samples with a running sum, so both push
/// and average are O(1) regardless of the window size.
pub(super) struct MovingAverage {
    samples: Vec<f64>,
    capacity: usize,
    next: usize,
    sum: f64,
}

impl MovingAverage {
    pub(super) fn new(capacity: usize) -> Self {
        let capacity = capacity.max(1);
        Self {
            samples: Vec::with_capacity(capacity),
            capacity,
            next: 0,
            sum: 0.0,
        }
    }

    pub(super) fn push(&mut self, sample: f64) {
        if self.samples.len() < self.capacity {
            self.samples.push(sample);
            self.sum += sample;
        } else {
            self.sum += sample - self.samples[self.next];
            self.samples[self.next] = sample;
            self.next = (self.next + 1) % self.capacity;
        }
    }

    pub(super) fn average(&self) -> f64 {
        if self.samples.is_empty() {
            0.0
        } else {
            self.sum / self.samples.len() as f64
        }
    }
}

/// Averages each metric's value over the last `window` updates, so the
/// transition target moves gradually instead of jumping to the latest
/// reading. Metrics are keyed by label and units.
pub(super) struct ValueSmoother {
    window: usize,
    samples: HashMap<String, MovingAverage>,
}

impl ValueSmoother {
    pub(super) fn new(window: usize) -> Self {
        Self {
            window,
            samples: HashMap::new(),
        }
    }

    pub(super) fn smooth(&mut self, values: Vec<CloudValue>) -> Vec<CloudValue> {
        let window = self.window;
        let mut seen = HashSet::with_capacity(values.len());
        let smoothed = values
            .into_iter()
            .map(|value| {
                let key = format!("{}\0{}", value.label, value.units);
                seen.insert(key.clone());
                let average = self
                    .samples
                    .entry(key)
                    .or_insert_with(|| MovingAverage::new(window));
                average.push(value.value);
                CloudValue {
                    label: value.label,
                    value: average.average(),
                    units: value.units,
                }
            })
            .collect();
        self.samples.retain(|key, _| seen.contains(key));
        smoothed
    }
}

/// Second-order channel for one characteristic: an update only moves the
/// target (and with it the acceleration), so the value and its velocity
/// never jump — per tick, acceleration integrates into velocity and
/// velocity into value. Critically damped with omega = 6 rad/s, so a
/// target change settles in about a second.
pub(super) struct SecondOrderChannel {
    value: f64,
    velocity: f64,
    target: f64,
}

const SECOND_ORDER_OMEGA: f64 = 6.0;
/// Largest integration step; keeps explicit Euler stable for the chosen
/// omega even after a long frame gap.
const MAX_INTEGRATION_STEP: f64 = 0.05;

impl SecondOrderChannel {
    pub(super) fn at(value: f64) -> Self {
        Self {
            value,
            velocity: 0.0,
            target: value,
        }
    }

    pub(super) fn set_target(&mut self, target: f64) {
        self.target = target;
    }

    pub(super) fn value(&self) -> f64 {
        self.value
    }

    pub(super) fn settled(&self) -> bool {
        (self.target - self.value).abs() <= 1.0e-6 && self.velocity.abs() <= 1.0e-6
    }

    pub(super) fn integrate(&mut self, dt: f64) {
        // Clamp the step: a long frame gap must not make the explicit
        // integration unstable.
        let dt = dt.min(MAX_INTEGRATION_STEP);
        let stiffness = SECOND_ORDER_OMEGA * SECOND_ORDER_OMEGA;
        let damping = 2.0 * SECOND_ORDER_OMEGA;
        let acceleration = stiffness * (self.target - self.value) - damping * self.velocity;
        self.velocity += acceleration * dt;
        self.value += self.velocity * dt;
    }
}

struct GeometryAverage {
    width: FpixelsMovingAverage,
    perimeter_radius: FpixelsMovingAverage,
}

struct FpixelsMovingAverage {
    samples: Vec<Fpixels>,
    capacity: usize,
    next: usize,
    sum: Fpixels,
}

impl FpixelsMovingAverage {
    fn splat(capacity: usize, sample: Fpixels) -> Self {
        let capacity = capacity.max(1);
        Self {
            samples: vec![sample; capacity],
            capacity,
            next: 0,
            sum: sample * Relative::new(capacity as f64),
        }
    }

    fn push(&mut self, sample: Fpixels) {
        self.sum = self.sum + sample - self.samples[self.next];
        self.samples[self.next] = sample;
        self.next = (self.next + 1) % self.capacity;
    }

    fn average(&self) -> Fpixels {
        self.sum / Relative::new(self.samples.len() as f64)
    }
}

/// Averages each tag's text width and perimeter radius over the last
/// `capacity` layout samples (animation frames), so single-digit text
/// changes move the particle size gradually instead of jumping. The radius
/// is averaged directly rather than derived from the smoothed width, which
/// avoids a square root per tag per frame.
pub(super) struct GeometrySmoother {
    capacity: usize,
    samples: HashMap<String, GeometryAverage>,
}

impl GeometrySmoother {
    pub(super) fn new(capacity: usize) -> Self {
        Self {
            capacity,
            samples: HashMap::new(),
        }
    }

    pub(super) fn smooth(&mut self, tags: &mut [PlacedTag]) {
        let capacity = self.capacity;
        let mut seen = HashSet::with_capacity(tags.len());
        for tag in tags.iter_mut() {
            let id = tag.id.clone();
            let width = tag.width;
            let perimeter_radius = tag.perimeter_radius;
            seen.insert(id.clone());
            let sample = self.samples.entry(id).or_insert_with(|| GeometryAverage {
                width: FpixelsMovingAverage::splat(capacity, width),
                perimeter_radius: FpixelsMovingAverage::splat(capacity, perimeter_radius),
            });
            sample.width.push(width);
            sample.perimeter_radius.push(perimeter_radius);
            tag.width = sample.width.average();
            tag.perimeter_radius = sample.perimeter_radius.average();
        }
        self.samples.retain(|id, _| seen.contains(id));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(label: &str, value: f64) -> CloudValue {
        CloudValue {
            label: label.to_string(),
            value,
            units: "°C".to_string(),
        }
    }

    fn tag(id: &str, width: f64, perimeter_radius: f64) -> PlacedTag {
        PlacedTag {
            id: id.to_string(),
            value: 50.0,
            name_text: "sensor".to_string(),
            value_text: "50.0°C".to_string(),
            name_font_size: super::super::cloud_model::types::Points::new(10.0),
            name_line_count: 1,
            value_font_size: super::super::cloud_model::types::Points::new(20.0),
            perimeter_radius: Fpixels::new(perimeter_radius),
            scale: Relative::new(1.0),
            x: Fpixels::ZERO,
            y: Fpixels::ZERO,
            width: Fpixels::new(width),
            height: Fpixels::new(30.0),
        }
    }

    #[test]
    fn moving_average_averages_all_samples_until_the_window_is_full() {
        let mut average = MovingAverage::new(4);
        assert_eq!(average.average(), 0.0);
        average.push(10.0);
        assert_eq!(average.average(), 10.0);
        average.push(20.0);
        average.push(30.0);
        assert_eq!(average.average(), 20.0);
    }

    #[test]
    fn moving_average_forgets_samples_that_leave_the_window() {
        let mut average = MovingAverage::new(3);
        for sample in [1.0, 2.0, 3.0, 4.0, 5.0] {
            average.push(sample);
        }
        assert_eq!(average.average(), 4.0);
        average.push(6.0);
        assert_eq!(average.average(), 5.0);
    }

    #[test]
    fn value_smoother_averages_the_last_four_updates() {
        let mut smoother = ValueSmoother::new(4);
        assert_eq!(smoother.smooth(vec![value("CPU", 40.0)])[0].value, 40.0);
        assert_eq!(smoother.smooth(vec![value("CPU", 44.0)])[0].value, 42.0);
        assert_eq!(smoother.smooth(vec![value("CPU", 48.0)])[0].value, 44.0);
        assert_eq!(smoother.smooth(vec![value("CPU", 52.0)])[0].value, 46.0);
        // The window is full: the oldest update (40.0) drops out.
        assert_eq!(smoother.smooth(vec![value("CPU", 56.0)])[0].value, 50.0);
    }

    #[test]
    fn value_smoother_tracks_each_metric_independently() {
        let mut smoother = ValueSmoother::new(2);
        let first = smoother.smooth(vec![value("CPU", 40.0), value("GPU", 60.0)]);
        assert_eq!(first[0].value, 40.0);
        assert_eq!(first[1].value, 60.0);
        let second = smoother.smooth(vec![value("CPU", 42.0), value("GPU", 64.0)]);
        assert_eq!(second[0].value, 41.0);
        assert_eq!(second[1].value, 62.0);
    }

    #[test]
    fn value_smoother_forgets_metrics_that_disappear() {
        let mut smoother = ValueSmoother::new(2);
        smoother.smooth(vec![value("CPU", 40.0), value("GPU", 60.0)]);
        let only_cpu = smoother.smooth(vec![value("CPU", 42.0)]);
        assert_eq!(only_cpu.len(), 1);
        // GPU history was pruned, so it starts fresh when it returns.
        let gpu_returns = smoother.smooth(vec![value("GPU", 70.0)]);
        assert_eq!(gpu_returns[0].value, 70.0);
    }

    #[test]
    fn geometry_smoother_replaces_width_and_radius_with_their_averages() {
        let mut smoother = GeometrySmoother::new(60);
        let mut tags = vec![tag("a", 100.0, 60.0)];
        smoother.smooth(&mut tags);
        assert_eq!(tags[0].width, Fpixels::new(100.0));
        assert_eq!(tags[0].perimeter_radius, Fpixels::new(60.0));

        // A single new sample moves a full 60-sample window by 1/60.
        tags[0].width = Fpixels::new(160.0);
        tags[0].perimeter_radius = Fpixels::new(90.0);
        smoother.smooth(&mut tags);
        assert!((tags[0].width - Fpixels::new(101.0)).abs() < Fpixels::new(1.0e-9));
        assert!((tags[0].perimeter_radius - Fpixels::new(60.5)).abs() < Fpixels::new(1.0e-9));
    }

    #[test]
    fn geometry_smoother_converges_to_a_steady_value() {
        let mut smoother = GeometrySmoother::new(4);
        let mut tags = vec![tag("a", 100.0, 60.0)];
        for _ in 0..4 {
            smoother.smooth(&mut tags);
        }
        for _ in 0..4 {
            tags[0].width = Fpixels::new(140.0);
            tags[0].perimeter_radius = Fpixels::new(80.0);
            smoother.smooth(&mut tags);
        }
        assert!((tags[0].width - Fpixels::new(140.0)).abs() < Fpixels::new(1.0e-9));
        assert!((tags[0].perimeter_radius - Fpixels::new(80.0)).abs() < Fpixels::new(1.0e-9));
    }

    #[test]
    fn second_order_channel_stays_bounded_after_a_long_frame_gap() {
        let mut channel = SecondOrderChannel::at(40.0);
        channel.set_target(80.0);
        channel.integrate(2.0);
        assert!(channel.value().is_finite() && channel.value() < 1.0e6);
        for _ in 0..600 {
            channel.integrate(1.0 / 60.0);
        }
        assert!((channel.value() - 80.0).abs() < 1.0e-3);
    }

    #[test]
    fn second_order_channel_never_jumps_when_the_target_changes() {
        let mut channel = SecondOrderChannel::at(40.0);
        let dt = 1.0 / 60.0;
        for _ in 0..30 {
            channel.integrate(dt);
        }
        let before = channel.value();
        // An update only moves the target; the next tick must not snap to it.
        channel.set_target(50.0);
        channel.integrate(dt);
        let step = (channel.value() - before).abs();
        let gap = (50.0 - before).abs();
        assert!(step < gap, "snapped towards target: step {step}, gap {gap}");
        // It converges on the new target.
        for _ in 0..300 {
            channel.integrate(dt);
        }
        assert!((channel.value() - 50.0).abs() < 1.0e-3);
        assert!(channel.velocity.abs() < 1.0e-3);
    }

    #[test]
    fn geometry_smoother_forgets_tags_that_disappear() {
        let mut smoother = GeometrySmoother::new(2);
        smoother.smooth(&mut [tag("a", 100.0, 60.0), tag("b", 120.0, 70.0)]);
        smoother.smooth(&mut [tag("a", 100.0, 60.0)]);
        assert_eq!(smoother.samples.len(), 1);
        // "b" starts fresh when it reappears rather than resuming old history.
        let mut returning = vec![tag("b", 200.0, 110.0)];
        smoother.smooth(&mut returning);
        assert_eq!(returning[0].width, Fpixels::new(200.0));
    }
}
