use gtk::prelude::*;
use gtk::{Box as GtkBox, Fixed, Justification, Label, Orientation};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::particle_arrangement::{ParticleArrangement, ParticleSpec, Point};
use layout::finite_value_range;
use layout::layout_cloud;

mod layout;
mod transition;

use layout::PlacedTag;
pub use layout::{CLOUD_HEIGHT, CLOUD_WIDTH, CloudValue};
use transition::ReadingTransition;

fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn pango_size(font_size: f64) -> i32 {
    (font_size * 2.0).round() as i32 * 512
}

fn perimeter_scale(radius: f64, perimeter_radius: f64) -> f64 {
    if perimeter_radius <= f64::EPSILON {
        1.0
    } else {
        (radius / perimeter_radius).max(0.0)
    }
}

struct CloudTag {
    id: String,
    widget: GtkBox,
    name_label: Label,
    value_label: Label,
    name_text: String,
    value_text: String,
    width: f64,
    height: f64,
    name_font_size: f64,
    value_font_size: f64,
    perimeter_radius: f64,
    last_name_size: Cell<Option<i32>>,
    last_value_size: Cell<Option<i32>>,
    last_center: Cell<Option<Point>>,
    last_scale: Cell<Option<f64>>,
}

impl CloudTag {
    fn new(tag: &PlacedTag) -> CloudTag {
        let widget = GtkBox::builder()
            .orientation(Orientation::Vertical)
            .halign(gtk::Align::Center)
            .valign(gtk::Align::Center)
            .build();
        let name_label = Label::builder()
            .wrap(true)
            .justify(Justification::Center)
            .build();
        let value_label = Label::builder().justify(Justification::Center).build();
        widget.append(&name_label);
        widget.append(&value_label);
        CloudTag {
            id: tag.id.clone(),
            widget,
            name_label,
            value_label,
            name_text: tag.name_text.clone(),
            value_text: tag.value_text.clone(),
            width: tag.width,
            height: tag.height,
            name_font_size: tag.name_font_size,
            value_font_size: tag.value_font_size,
            perimeter_radius: tag.perimeter_radius,
            last_name_size: Cell::new(None),
            last_value_size: Cell::new(None),
            last_center: Cell::new(None),
            last_scale: Cell::new(None),
        }
    }

    fn update_layout(&mut self, tag: &PlacedTag) {
        if self.name_text != tag.name_text {
            self.name_text.clone_from(&tag.name_text);
            self.last_name_size.set(None);
        }
        if self.value_text != tag.value_text {
            self.value_text.clone_from(&tag.value_text);
            self.last_value_size.set(None);
        }
        if self.width != tag.width || self.height != tag.height {
            self.last_center.set(None);
        }
        self.width = tag.width;
        self.height = tag.height;
        self.name_font_size = tag.name_font_size;
        self.value_font_size = tag.value_font_size;
        self.perimeter_radius = tag.perimeter_radius;
    }

    fn render(&self, fixed: &Fixed, center: Point, radius: f64) {
        let scale = perimeter_scale(radius, self.perimeter_radius);
        let name_size = pango_size(self.name_font_size * scale);
        if self.last_name_size.get() != Some(name_size) {
            self.name_label.set_markup(&format!(
                "<span size=\"{name_size}\" weight=\"bold\">{}</span>",
                escape_markup(&self.name_text)
            ));
            self.last_name_size.set(Some(name_size));
        }
        let value_size = pango_size(self.value_font_size * scale);
        if self.last_value_size.get() != Some(value_size) {
            self.value_label.set_markup(&format!(
                "<span size=\"{value_size}\" weight=\"bold\">{}</span>",
                escape_markup(&self.value_text)
            ));
            self.last_value_size.set(Some(value_size));
        }
        if self.last_center.get() != Some(center) || self.last_scale.get() != Some(scale) {
            fixed.move_(
                &self.widget,
                center.x - self.width * scale / 2.0,
                center.y - self.height * scale / 2.0,
            );
            self.last_center.set(Some(center));
            self.last_scale.set(Some(scale));
        }
    }
}

struct AnimationState {
    arrangement: ParticleArrangement,
    tags: Vec<CloudTag>,
    values: Vec<CloudValue>,
    value_transition: Option<ReadingTransition>,
}

pub struct ValueCloud {
    fixed: Fixed,
    animation: Rc<RefCell<AnimationState>>,
    animation_active: Rc<Cell<bool>>,
    update_period: Duration,
    profile_frames: bool,
}

impl ValueCloud {
    pub fn new(update_period: Duration) -> ValueCloud {
        let fixed = Fixed::builder()
            .width_request(CLOUD_WIDTH)
            .height_request(CLOUD_HEIGHT)
            .build();
        let animation = Rc::new(RefCell::new(AnimationState {
            arrangement: ParticleArrangement::new(CLOUD_WIDTH, CLOUD_HEIGHT, update_period),
            tags: Vec::new(),
            values: Vec::new(),
            value_transition: None,
        }));
        let animation_active = Rc::new(Cell::new(false));

        ValueCloud {
            fixed,
            animation,
            animation_active,
            update_period,
            profile_frames: std::env::var_os("BOILING_FROG_PROFILE_FRAMES").is_some(),
        }
    }

    pub fn area(&self) -> &Fixed {
        &self.fixed
    }

    pub fn set_values(&self, values: Vec<CloudValue>) {
        let mut animation = self.animation.borrow_mut();
        if let Some(transition) = animation.value_transition.as_mut() {
            transition.retarget(values);
            drop(animation);
            self.start_animation_if_needed();
            return;
        }
        if animation.values == values {
            return;
        }
        if animation.values.is_empty() || self.update_period.is_zero() {
            animation.values = values;
            animation.update_layout(&self.fixed);
        } else {
            let transition =
                ReadingTransition::new(animation.values.clone(), values, self.update_period);
            animation.values = transition.current_values();
            animation.value_transition = Some(transition);
            animation.update_layout(&self.fixed);
        }
        drop(animation);
        self.start_animation_if_needed();
    }

    fn start_animation_if_needed(&self) {
        let should_animate = {
            let animation = self.animation.borrow();
            animation.arrangement.is_animating()
                || animation
                    .value_transition
                    .as_ref()
                    .is_some_and(|transition| !transition.is_complete())
        };
        if self.animation_active.get() || !should_animate {
            return;
        }

        self.animation_active.set(true);
        let animation_state = Rc::clone(&self.animation);
        let animation_active = Rc::clone(&self.animation_active);
        let started_at = Instant::now();
        let last_frame_time = Cell::new(None);
        let profile_frames = self.profile_frames;
        let profile_state = RefCell::new((Instant::now(), 0_u64, Duration::ZERO, Duration::ZERO));
        self.fixed.add_tick_callback(move |fixed, frame_clock| {
            let work_started_at = profile_frames.then(Instant::now);
            let frame_time = frame_clock.frame_time();
            let elapsed = last_frame_time.get().map_or_else(
                || started_at.elapsed(),
                |last_frame_time| {
                    Duration::from_micros(frame_time.saturating_sub(last_frame_time).max(0) as u64)
                },
            );
            last_frame_time.set(Some(frame_time));
            let mut state = animation_state.borrow_mut();
            let transition_update = state
                .value_transition
                .as_mut()
                .and_then(|transition| transition.advance(elapsed));
            if let Some(values) = transition_update {
                state.values = values;
                state.update_layout(fixed);
            }
            if state
                .value_transition
                .as_ref()
                .is_some_and(ReadingTransition::is_complete)
            {
                state.value_transition = None;
            }
            state.arrangement.advance_in_place(elapsed);
            for (index, tag) in state.tags.iter().enumerate() {
                if let Some((center, radius)) = state.arrangement.position_at(index) {
                    tag.render(fixed, center, radius);
                }
            }
            if let Some(work_started_at) = work_started_at {
                let work = work_started_at.elapsed();
                let mut profile = profile_state.borrow_mut();
                profile.1 += 1;
                profile.2 += work;
                profile.3 = profile.3.max(work);
                let report_elapsed = profile.0.elapsed();
                if report_elapsed >= Duration::from_secs(5) {
                    eprintln!(
                        "value-cloud animation: {:.1} ticks/s, {:.3} ms average tick work, {:.3} ms max tick work",
                        profile.1 as f64 / report_elapsed.as_secs_f64(),
                        profile.2.as_secs_f64() * 1_000.0 / profile.1 as f64,
                        profile.3.as_secs_f64() * 1_000.0
                    );
                    *profile = (Instant::now(), 0, Duration::ZERO, Duration::ZERO);
                }
            }
            let value_transition_active = state
                .value_transition
                .as_ref()
                .is_some_and(|transition| !transition.is_complete());
            if state.arrangement.is_animating() || value_transition_active {
                glib::ControlFlow::Continue
            } else {
                animation_active.set(false);
                glib::ControlFlow::Break
            }
        });
    }
}

impl AnimationState {
    fn update_layout(&mut self, fixed: &Fixed) {
        let placed_tags = layout_cloud(&self.values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let value_range = finite_value_range(&self.values);
        let specs: Vec<_> = placed_tags
            .iter()
            .map(|tag| ParticleSpec {
                id: tag.id.clone(),
                radius: tag.perimeter_radius,
                vertical_priority: value_range.map_or(0.5, |(minimum, maximum)| {
                    if (maximum - minimum).abs() <= f64::EPSILON {
                        0.5
                    } else {
                        ((tag.value - minimum) / (maximum - minimum)).clamp(0.0, 1.0)
                    }
                }),
            })
            .collect();
        self.arrangement.set_targets(&specs);

        let mut tags_by_id: HashMap<_, _> = std::mem::take(&mut self.tags)
            .into_iter()
            .map(|tag| (tag.id.clone(), tag))
            .collect();
        let next_ids: std::collections::HashSet<_> =
            placed_tags.iter().map(|tag| tag.id.as_str()).collect();
        for (id, tag) in &tags_by_id {
            if !next_ids.contains(id.as_str()) {
                fixed.remove(&tag.widget);
            }
        }
        let mut tags = Vec::with_capacity(placed_tags.len());

        for (index, tag) in placed_tags.into_iter().enumerate() {
            let mut cloud_tag = tags_by_id
                .remove(&tag.id)
                .unwrap_or_else(|| CloudTag::new(&tag));
            cloud_tag.update_layout(&tag);
            if cloud_tag.widget.parent().is_none() {
                fixed.put(&cloud_tag.widget, 0.0, 0.0);
            }
            let (center, radius) = self.arrangement.position_at(index).unwrap_or((
                Point {
                    x: tag.x + tag.width / 2.0,
                    y: tag.y + tag.height / 2.0,
                },
                tag.perimeter_radius,
            ));
            cloud_tag.render(fixed, center, radius);
            tags.push(cloud_tag);
        }
        self.tags = tags;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_font_sizes_use_half_point_steps() {
        assert_eq!(pango_size(10.0), 10 * 1024);
        assert_eq!(pango_size(10.24), pango_size(10.0));
        assert_eq!(pango_size(10.26), 10 * 1024 + 512);
    }

    #[test]
    fn label_scale_matches_particle_perimeter_scale() {
        let radius = 30.0;
        let perimeter_radius = 60.0;
        let scale = perimeter_scale(radius, perimeter_radius);
        assert_eq!(scale, 0.5);
        assert_eq!(perimeter_radius * scale, radius);
    }

    #[test]
    fn markup_text_is_escaped() {
        assert_eq!(
            escape_markup("sensor & <core>"),
            "sensor &amp; &lt;core&gt;"
        );
    }
}
