use std::collections::{HashMap, HashSet};
use std::time::Duration;

use crate::particle_arrangement::{ParticleArrangement, ParticleSpec, Point};

use super::layout::{
    CLOUD_HEIGHT, CLOUD_WIDTH, CloudValue, NAME_FONT_RATIO, PlacedTag, layout_cloud,
};
use super::smoothing::{GeometrySmoother, SecondOrderChannel, ValueSmoother};

/// How far back each metric's moving average reaches; with the default
/// 500 ms update period this covers four updates.
const VALUE_AVERAGE_SPAN: Duration = Duration::from_secs(2);
/// Number of animation-frame samples in each tag's geometry moving average;
/// at 60 fps this spans one second.
const GEOMETRY_AVERAGE_SAMPLES: usize = 60;

/// Pure (GTK-free) model of one value cloud: the reported values, the
/// smoothed tag geometry, and the particle arrangement. `ValueCloud` wraps
/// this and renders it.
pub(super) struct CloudModel {
    arrangement: ParticleArrangement,
    values: Vec<CloudValue>,
    keys: Vec<String>,
    channels: HashMap<String, SecondOrderChannel>,
    font_channels: HashMap<String, SecondOrderChannel>,
    placed_tags: Vec<PlacedTag>,
    last_layout_values: Vec<f64>,
    value_smoother: ValueSmoother,
    geometry_smoother: GeometrySmoother,
    #[cfg(test)]
    layout_calls: std::cell::Cell<usize>,
}

impl CloudModel {
    pub(super) fn new(update_period: Duration) -> Self {
        let value_window = if update_period.is_zero() {
            1
        } else {
            (VALUE_AVERAGE_SPAN.as_millis() / update_period.as_millis()).max(1) as usize
        };
        Self {
            arrangement: ParticleArrangement::new(CLOUD_WIDTH, CLOUD_HEIGHT, update_period),
            values: Vec::new(),
            keys: Vec::new(),
            channels: HashMap::new(),
            font_channels: HashMap::new(),
            placed_tags: Vec::new(),
            last_layout_values: Vec::new(),
            value_smoother: ValueSmoother::new(value_window),
            geometry_smoother: GeometrySmoother::new(GEOMETRY_AVERAGE_SAMPLES),
            #[cfg(test)]
            layout_calls: std::cell::Cell::new(0),
        }
    }

    pub(super) fn set_values(&mut self, values: Vec<CloudValue>) {
        // Each update only moves the moving-average target of its metric's
        // second-order channel; the reported value itself keeps evolving
        // continuously from tick to tick.
        let targets = self.value_smoother.smooth(values);
        let mut seen = HashSet::with_capacity(targets.len());
        let mut new_values = Vec::with_capacity(targets.len());
        let mut new_keys = Vec::with_capacity(targets.len());
        for target in targets {
            let key = format!("{}\0{}", target.label, target.units);
            seen.insert(key.clone());
            let channel = self
                .channels
                .entry(key.clone())
                .or_insert_with(|| SecondOrderChannel::at(target.value));
            channel.set_target(target.value);
            new_keys.push(key);
            new_values.push(CloudValue {
                label: target.label,
                value: channel.value(),
                units: target.units,
            });
        }
        self.channels.retain(|key, _| seen.contains(key));
        self.keys = new_keys;
        self.values = new_values;
        self.relayout();
    }

    pub(super) fn advance(&mut self, elapsed: Duration) {
        let dt = elapsed.as_secs_f64();
        let mut values_moved = false;
        if dt > 0.0 {
            let Self {
                keys,
                values,
                channels,
                last_layout_values,
                ..
            } = self;
            for (index, (key, value)) in keys.iter().zip(values.iter_mut()).enumerate() {
                if let Some(channel) = channels.get_mut(key) {
                    channel.integrate(dt);
                    value.value = channel.value();
                }
                if last_layout_values
                    .get(index)
                    .is_none_or(|previous| (value.value - previous).abs() > 1.0e-9)
                {
                    values_moved = true;
                }
            }
        }
        self.arrangement.advance_in_place(elapsed);
        // Only redo the layout (and trigger redraws) when a characteristic
        // actually moved; once settled, ticks do no layout work at all.
        let fonts_moving = self
            .font_channels
            .values()
            .any(|channel| !channel.settled());
        if values_moved || fonts_moving || self.last_layout_values.len() != self.values.len() {
            self.relayout();
        }
        if dt > 0.0 {
            for channel in self.font_channels.values_mut() {
                channel.integrate(dt);
            }
        }
    }

    fn relayout(&mut self) {
        #[cfg(test)]
        {
            self.layout_calls.set(self.layout_calls.get() + 1);
        }
        let Self {
            values,
            font_channels,
            geometry_smoother,
            arrangement,
            placed_tags,
            last_layout_values,
            ..
        } = self;
        let mut tags = layout_cloud(values, CLOUD_WIDTH, CLOUD_HEIGHT);
        // The layout's font size is only a target: each tag's text size is
        // integrated through a second-order channel so rank swaps and
        // min/max shifts never snap the rendered size.
        let mut seen = HashSet::with_capacity(tags.len());
        for tag in &mut tags {
            seen.insert(tag.id.clone());
            let channel = font_channels
                .entry(tag.id.clone())
                .or_insert_with(|| SecondOrderChannel::at(tag.value_font_size));
            channel.set_target(tag.value_font_size);
            tag.value_font_size = channel.value();
            // The name font derives from the *smoothed* value font; using the
            // raw layout font here would let the packing loop's 0.88 shrink
            // steps snap every name in the pane between two scales at once.
            tag.name_font_size = tag.value_font_size * NAME_FONT_RATIO;
        }
        font_channels.retain(|id, _| seen.contains(id));
        geometry_smoother.smooth(&mut tags);
        let specs: Vec<_> = tags
            .iter()
            .map(|tag| ParticleSpec {
                id: tag.id.clone(),
                radius: tag.perimeter_radius,
            })
            .collect();
        arrangement.set_targets(&specs);
        *last_layout_values = values.iter().map(|value| value.value).collect();
        *placed_tags = tags;
    }

    #[cfg(test)]
    pub(super) fn values(&self) -> &[CloudValue] {
        &self.values
    }

    #[cfg(test)]
    pub(super) fn layout_calls(&self) -> usize {
        self.layout_calls.get()
    }

    pub(super) fn placed_tags(&self) -> &[PlacedTag] {
        &self.placed_tags
    }

    pub(super) fn position_at(&self, index: usize) -> Option<(Point, f64)> {
        self.arrangement.position_at(index)
    }

    /// True while any characteristic is still moving, so the tick callback
    /// must keep running.
    pub(super) fn is_active(&self) -> bool {
        self.arrangement.is_animating()
            || self.channels.values().any(|channel| !channel.settled())
            || self
                .font_channels
                .values()
                .any(|channel| !channel.settled())
    }
}

#[cfg(test)]
mod tests;
