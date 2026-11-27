use gtk::prelude::*;
use gtk::{Box as GtkBox, Fixed, Orientation, Picture};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::particle_arrangement::Point;

mod layout;
mod model;
#[cfg(test)]
mod render_tests;
mod smoothing;

use layout::PlacedTag;
pub use layout::{CLOUD_HEIGHT, CLOUD_WIDTH, CloudValue};
use model::CloudModel;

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

/// Text is rendered once per content change into a paintable at this fixed
/// base size, then scaled as a vector shape (via the picture's allocation);
/// the text layout is never redone per tick, so the rendered size is
/// continuous and no pango re-layout happens during animation.
const BASE_FONT_SIZE: f64 = 32.0;

/// The vector scale multiplier applied to text rendered at `BASE_FONT_SIZE`:
/// exactly proportional to the animated font size and particle scale, with
/// no half-point quantization.
fn rendered_font_scale(font_size: f64, scale: f64) -> f64 {
    font_size * scale / BASE_FONT_SIZE
}

struct CloudTag {
    id: String,
    widget: GtkBox,
    name_picture: Picture,
    value_picture: Picture,
    name_text: String,
    value_text: String,
    base_name_size: Cell<(i32, i32)>,
    base_value_size: Cell<(i32, i32)>,
    width: f64,
    height: f64,
    name_font_size: f64,
    value_font_size: f64,
    perimeter_radius: f64,
    last_name_scale: Cell<Option<f64>>,
    last_value_scale: Cell<Option<f64>>,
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
        let name_picture = Picture::new();
        let value_picture = Picture::new();
        widget.append(&name_picture);
        widget.append(&value_picture);
        let cloud_tag = CloudTag {
            id: tag.id.clone(),
            widget,
            name_picture,
            value_picture,
            name_text: tag.name_text.clone(),
            value_text: tag.value_text.clone(),
            base_name_size: Cell::new((0, 0)),
            base_value_size: Cell::new((0, 0)),
            width: tag.width,
            height: tag.height,
            name_font_size: tag.name_font_size,
            value_font_size: tag.value_font_size,
            perimeter_radius: tag.perimeter_radius,
            last_name_scale: Cell::new(None),
            last_value_scale: Cell::new(None),
            last_center: Cell::new(None),
            last_scale: Cell::new(None),
        };
        let mut cloud_tag = cloud_tag;
        cloud_tag.set_name_text(tag.name_text.clone());
        cloud_tag.set_value_text(tag.value_text.clone());
        cloud_tag
    }

    /// Render the text once into a paintable at the fixed base size and
    /// measure it exactly once.
    fn render_text(picture: &Picture, widget: &GtkBox, text: &str) -> (i32, i32) {
        let context = widget.pango_context();
        let layout = gtk::pango::Layout::new(&context);
        layout.set_markup(&format!(
            "<span size=\"{}\" weight=\"bold\">{}</span>",
            pango_size(BASE_FONT_SIZE),
            escape_markup(text)
        ));
        let snapshot = gtk::Snapshot::new();
        snapshot.append_layout(&layout, &widget.style_context().color());
        if let Some(paintable) = snapshot.to_paintable(None) {
            picture.set_paintable(Some(&paintable));
        }
        layout.pixel_size()
    }

    fn set_name_text(&mut self, text: String) {
        self.name_text = text;
        let size = Self::render_text(&self.name_picture, &self.widget, &self.name_text);
        self.base_name_size.set(size);
        self.last_name_scale.set(None);
    }

    fn set_value_text(&mut self, text: String) {
        self.value_text = text;
        let size = Self::render_text(&self.value_picture, &self.widget, &self.value_text);
        self.base_value_size.set(size);
        self.last_value_scale.set(None);
    }

    fn update_layout(&mut self, tag: &PlacedTag) {
        if self.name_text != tag.name_text {
            self.set_name_text(tag.name_text.clone());
        }
        if self.value_text != tag.value_text {
            self.set_value_text(tag.value_text.clone());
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
        // Scale the rendered text as a vector shape by resizing the picture;
        // the paintable's text layout is never touched here.
        let name_scale = rendered_font_scale(self.name_font_size, scale);
        if self.last_name_scale.get() != Some(name_scale) {
            let (width, height) = self.base_name_size.get();
            self.name_picture.set_size_request(
                (width as f64 * name_scale).round() as i32,
                (height as f64 * name_scale).round() as i32,
            );
            self.last_name_scale.set(Some(name_scale));
        }
        let value_scale = rendered_font_scale(self.value_font_size, scale);
        if self.last_value_scale.get() != Some(value_scale) {
            let (width, height) = self.base_value_size.get();
            self.value_picture.set_size_request(
                (width as f64 * value_scale).round() as i32,
                (height as f64 * value_scale).round() as i32,
            );
            self.last_value_scale.set(Some(value_scale));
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
    model: CloudModel,
    tags: Vec<CloudTag>,
}

pub struct ValueCloud {
    fixed: Fixed,
    animation: Rc<RefCell<AnimationState>>,
    animation_active: Rc<Cell<bool>>,
    profile_frames: bool,
}

impl ValueCloud {
    pub fn new(update_period: Duration) -> ValueCloud {
        let fixed = Fixed::builder()
            .width_request(CLOUD_WIDTH)
            .height_request(CLOUD_HEIGHT)
            .build();
        let animation = Rc::new(RefCell::new(AnimationState {
            model: CloudModel::new(update_period),
            tags: Vec::new(),
        }));
        let animation_active = Rc::new(Cell::new(false));

        ValueCloud {
            fixed,
            animation,
            animation_active,
            profile_frames: std::env::var_os("BOILING_FROG_PROFILE_FRAMES").is_some(),
        }
    }

    pub fn area(&self) -> &Fixed {
        &self.fixed
    }

    pub fn set_values(&self, values: Vec<CloudValue>) {
        let mut animation = self.animation.borrow_mut();
        animation.model.set_values(values);
        animation.sync_widgets(&self.fixed);
        drop(animation);
        self.start_animation_if_needed();
    }

    fn start_animation_if_needed(&self) {
        let should_animate = {
            let animation = self.animation.borrow();
            animation.model.is_active()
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
            state.model.advance(elapsed);
            state.sync_widgets(fixed);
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
            if state.model.is_active() {
                glib::ControlFlow::Continue
            } else {
                animation_active.set(false);
                glib::ControlFlow::Break
            }
        });
    }
}

impl AnimationState {
    fn sync_widgets(&mut self, fixed: &Fixed) {
        let AnimationState { model, tags } = self;
        let placed_tags = model.placed_tags();

        let mut tags_by_id: HashMap<_, _> = std::mem::take(tags)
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
        let mut next_tags = Vec::with_capacity(placed_tags.len());

        for (index, tag) in placed_tags.iter().enumerate() {
            let mut cloud_tag = tags_by_id
                .remove(&tag.id)
                .unwrap_or_else(|| CloudTag::new(tag));
            cloud_tag.update_layout(tag);
            if cloud_tag.widget.parent().is_none() {
                fixed.put(&cloud_tag.widget, 0.0, 0.0);
            }
            let (center, radius) = model.position_at(index).unwrap_or((
                Point {
                    x: tag.x + tag.width / 2.0,
                    y: tag.y + tag.height / 2.0,
                },
                tag.perimeter_radius,
            ));
            cloud_tag.render(fixed, center, radius);
            next_tags.push(cloud_tag);
        }
        *tags = next_tags;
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
    fn rendered_font_scale_is_exactly_proportional_to_font_and_particle_scale() {
        // The vector scale applied to the once-rendered text must track the
        // animated font size continuously — no half-point quantization.
        let font = 21.13_f64;
        for i in 0..200 {
            let scale = 0.4 + i as f64 * 0.001;
            assert_eq!(
                rendered_font_scale(font, scale),
                font * scale / BASE_FONT_SIZE
            );
        }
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
