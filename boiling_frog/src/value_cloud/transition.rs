use std::time::Duration;

use super::CloudValue;

pub(super) struct ReadingTransition {
    start: Vec<CloudValue>,
    target: Vec<CloudValue>,
    pending_target: Option<Vec<CloudValue>>,
    duration: Duration,
    elapsed: Duration,
}

impl ReadingTransition {
    pub(super) fn new(start: Vec<CloudValue>, target: Vec<CloudValue>, duration: Duration) -> Self {
        Self {
            start,
            target,
            pending_target: None,
            duration,
            elapsed: Duration::ZERO,
        }
    }

    #[cfg(test)]
    pub(super) fn target(&self) -> &[CloudValue] {
        &self.target
    }

    pub(super) fn retarget(&mut self, target: Vec<CloudValue>) {
        if self.target == target {
            self.pending_target = None;
        } else if self.is_complete() {
            self.start.clone_from(&self.target);
            self.target = target;
            self.elapsed = Duration::ZERO;
        } else {
            self.pending_target = Some(target);
        }
    }

    pub(super) fn current_values(&self) -> Vec<CloudValue> {
        let progress = if self.duration.is_zero() {
            1.0
        } else {
            self.elapsed.as_secs_f64() / self.duration.as_secs_f64()
        };
        self.values_at_progress(progress)
    }

    pub(super) fn advance(&mut self, elapsed: Duration) -> Option<Vec<CloudValue>> {
        self.elapsed = self.elapsed.saturating_add(elapsed).min(self.duration);
        let progress = if self.duration.is_zero() {
            1.0
        } else {
            self.elapsed.as_secs_f64() / self.duration.as_secs_f64()
        };
        let values = self.values_at_progress(progress);
        if self.is_complete()
            && let Some(target) = self.pending_target.take()
        {
            self.start.clone_from(&self.target);
            self.target = target;
            self.elapsed = Duration::ZERO;
        }
        Some(values)
    }

    pub(super) fn is_complete(&self) -> bool {
        self.elapsed >= self.duration
    }

    fn values_at_progress(&self, progress: f64) -> Vec<CloudValue> {
        let progress = progress.clamp(0.0, 1.0);
        let mut matched = vec![false; self.start.len()];
        self.target
            .iter()
            .map(|target| {
                let previous = self.start.iter().enumerate().find(|(index, previous)| {
                    !matched[*index]
                        && previous.label == target.label
                        && previous.units == target.units
                });
                let value = if progress >= 1.0 {
                    target.value
                } else if let Some((index, previous)) = previous {
                    matched[index] = true;
                    previous.value + (target.value - previous.value) * progress
                } else {
                    target.value
                };
                CloudValue {
                    label: target.label.clone(),
                    value,
                    units: target.units.clone(),
                }
            })
            .collect()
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

    #[test]
    fn values_follow_elapsed_time_at_each_render_tick() {
        let mut transition = ReadingTransition::new(
            vec![value("CPU", 40.0)],
            vec![value("CPU", 41.0)],
            Duration::from_millis(500),
        );

        assert_eq!(transition.current_values()[0].value, 40.0);
        let tick = Duration::from_secs_f64(1.0 / 60.0);
        for _ in 0..15 {
            transition.advance(tick);
        }
        assert!((transition.current_values()[0].value - 40.5).abs() < 1.0e-7);
        assert!(!transition.is_complete());

        for _ in 15..30 {
            transition.advance(tick);
        }
        assert_eq!(transition.current_values()[0].value, 41.0);
        assert!(transition.is_complete());
    }

    #[test]
    fn each_tick_uses_its_actual_elapsed_time() {
        let mut transition = ReadingTransition::new(
            vec![value("CPU", 40.0)],
            vec![value("CPU", 41.0)],
            Duration::from_millis(500),
        );

        let value = transition.advance(Duration::from_millis(25)).unwrap()[0].value;
        assert!((value - 40.05).abs() < 1.0e-10);
        let value = transition.advance(Duration::from_millis(75)).unwrap()[0].value;
        assert!((value - 40.2).abs() < 1.0e-10);
    }

    #[test]
    fn new_sensor_readings_are_added_at_their_latest_value() {
        let mut transition = ReadingTransition::new(
            vec![value("CPU", 40.0)],
            vec![value("CPU", 41.0), value("GPU", 60.0)],
            Duration::from_millis(500),
        );

        let values = transition.advance(Duration::from_millis(50)).unwrap();
        assert!((values[0].value - 40.1).abs() < 1.0e-10);
        assert_eq!(values[1].value, 60.0);
    }

    #[test]
    fn a_new_reading_starts_from_the_current_interpolated_value() {
        let mut transition = ReadingTransition::new(
            vec![value("CPU", 40.0)],
            vec![value("CPU", 41.0)],
            Duration::from_millis(500),
        );
        let current = transition.advance(Duration::from_millis(150)).unwrap();
        assert_eq!(current[0].value, 40.3);

        let mut retargeted = ReadingTransition::new(
            current,
            vec![value("CPU", 42.0)],
            Duration::from_millis(500),
        );
        assert_eq!(retargeted.current_values()[0].value, 40.3);
        let next = retargeted.advance(Duration::from_millis(50)).unwrap()[0].value;
        assert!((next - 40.47).abs() < 1.0e-10);
    }

    #[test]
    fn incoming_readings_do_not_interrupt_the_active_transition() {
        let mut transition = ReadingTransition::new(
            vec![value("CPU", 40.0)],
            vec![value("CPU", 41.0)],
            Duration::from_millis(500),
        );
        transition.advance(Duration::from_millis(450));
        transition.retarget(vec![value("CPU", 42.0)]);

        let completed = transition.advance(Duration::from_millis(50)).unwrap();
        assert_eq!(completed[0].value, 41.0);
        assert_eq!(transition.target()[0].value, 42.0);
        assert!(!transition.is_complete());

        let next = transition.advance(Duration::from_millis(50)).unwrap();
        assert_eq!(next[0].value, 41.1);
    }

    #[test]
    fn returning_to_the_active_target_cancels_a_queued_target() {
        let mut transition = ReadingTransition::new(
            vec![value("CPU", 40.0)],
            vec![value("CPU", 41.0)],
            Duration::from_millis(500),
        );
        transition.advance(Duration::from_millis(450));
        transition.retarget(vec![value("CPU", 42.0)]);
        transition.retarget(vec![value("CPU", 41.0)]);

        assert_eq!(
            transition.advance(Duration::from_millis(50)).unwrap()[0].value,
            41.0
        );
        assert!(transition.is_complete());
    }
}
