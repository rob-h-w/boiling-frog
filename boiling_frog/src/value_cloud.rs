use gtk::prelude::*;
use gtk::{Box as GtkBox, Fixed, Justification, Label, Orientation};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::particle_arrangement::{ParticleArrangement, ParticleSpec, Point};
use layout::finite_value_range;
use layout::layout_cloud;

mod layout;

pub use layout::{CLOUD_HEIGHT, CLOUD_WIDTH, CloudValue};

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
}

pub struct ValueCloud {
    fixed: Fixed,
    values: Rc<RefCell<Vec<CloudValue>>>,
    animation: Rc<RefCell<AnimationState>>,
    animation_active: Rc<Cell<bool>>,
}

impl ValueCloud {
    pub fn new(update_period: Duration) -> ValueCloud {
        let fixed = Fixed::builder()
            .width_request(CLOUD_WIDTH)
            .height_request(CLOUD_HEIGHT)
            .build();
        let values = Rc::new(RefCell::new(Vec::new()));
        let animation = Rc::new(RefCell::new(AnimationState {
            arrangement: ParticleArrangement::new(CLOUD_WIDTH, CLOUD_HEIGHT, update_period),
            tags: Vec::new(),
        }));
        let animation_active = Rc::new(Cell::new(false));

        ValueCloud {
            fixed,
            values,
            animation,
            animation_active,
        }
    }

    pub fn area(&self) -> &Fixed {
        &self.fixed
    }

    pub fn set_values(&self, values: Vec<CloudValue>) {
        if *self.values.borrow() == values {
            return;
        }
        *self.values.borrow_mut() = values;
        self.render();
        self.start_animation_if_needed();
    }

    fn start_animation_if_needed(&self) {
        if self.animation_active.get() || !self.animation.borrow().arrangement.is_animating() {
            return;
        }

        self.animation_active.set(true);
        let animation_state = Rc::clone(&self.animation);
        let animation_active = Rc::clone(&self.animation_active);
        let started_at = Instant::now();
        let last_frame_time = Cell::new(None);
        self.fixed.add_tick_callback(move |fixed, frame_clock| {
            let frame_time = frame_clock.frame_time();
            let elapsed = last_frame_time.get().map_or_else(
                || started_at.elapsed(),
                |last_frame_time| {
                    Duration::from_micros(frame_time.saturating_sub(last_frame_time).max(0) as u64)
                },
            );
            last_frame_time.set(Some(frame_time));
            let mut state = animation_state.borrow_mut();
            state.arrangement.advance_in_place(elapsed);
            for (index, tag) in state.tags.iter().enumerate() {
                if let Some((center, radius)) = state.arrangement.position_at(index) {
                    tag.render(fixed, center, radius);
                }
            }
            if state.arrangement.is_animating() {
                glib::ControlFlow::Continue
            } else {
                animation_active.set(false);
                glib::ControlFlow::Break
            }
        });
    }

    fn render(&self) {
        let mut child = self.fixed.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            self.fixed.remove(&widget);
        }

        let values = self.values.borrow();
        let placed_tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let value_range = finite_value_range(&values);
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
        let mut animation = self.animation.borrow_mut();
        animation.arrangement.set_targets(&specs);
        animation.tags.clear();

        for (index, tag) in placed_tags.into_iter().enumerate() {
            let tag_box = GtkBox::builder()
                .orientation(Orientation::Vertical)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .build();

            let name = Label::builder()
                .wrap(true)
                .justify(Justification::Center)
                .build();

            let value = Label::builder().justify(Justification::Center).build();

            tag_box.append(&name);
            tag_box.append(&value);
            let (center, radius) = animation.arrangement.position_at(index).unwrap_or((
                Point {
                    x: tag.x + tag.width / 2.0,
                    y: tag.y + tag.height / 2.0,
                },
                tag.perimeter_radius,
            ));
            self.fixed.put(&tag_box, center.x, center.y);
            let cloud_tag = CloudTag {
                widget: tag_box,
                name_label: name,
                value_label: value,
                name_text: tag.name_text,
                value_text: tag.value_text,
                width: tag.width,
                height: tag.height,
                name_font_size: tag.name_font_size,
                value_font_size: tag.value_font_size,
                perimeter_radius: tag.perimeter_radius,
                last_name_size: Cell::new(None),
                last_value_size: Cell::new(None),
                last_center: Cell::new(None),
                last_scale: Cell::new(None),
            };
            cloud_tag.render(&self.fixed, center, radius);
            animation.tags.push(cloud_tag);
        }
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
