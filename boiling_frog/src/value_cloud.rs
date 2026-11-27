use gtk::prelude::*;
use gtk::subclass::prelude::*;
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

/// Text is rasterized once per content change into a texture at this fixed
/// base size, then only ever scaled *down* by the canvas (the base exceeds
/// any drawn size, so glyphs stay crisp — scaling up would show large
/// antialiased pixels). The text layout is never redone per tick, so the
/// rendered size is continuous and no pango re-layout happens per frame.
const BASE_FONT_SIZE: f64 = 64.0;

/// The vector scale multiplier applied to text rendered at `BASE_FONT_SIZE`:
/// exactly proportional to the animated font size and particle scale, with
/// no half-point quantization.
fn rendered_font_scale(font_size: f64, scale: f64) -> f64 {
    font_size * scale / BASE_FONT_SIZE
}

/// Everything one particle needs to draw itself: its two texts as
/// once-rendered paintables plus the animated geometry. No widgets involved.
#[derive(Clone)]
struct RenderTag {
    id: String,
    name_text: String,
    value_text: String,
    name_texture: Option<gtk::gdk::Texture>,
    value_texture: Option<gtk::gdk::Texture>,
    base_name_size: (i32, i32),
    base_value_size: (i32, i32),
    width: f64,
    height: f64,
    name_font_size: f64,
    value_font_size: f64,
    perimeter_radius: f64,
    center: Point,
    scale: f64,
}

impl RenderTag {
    fn new(tag: &PlacedTag) -> RenderTag {
        RenderTag {
            id: tag.id.clone(),
            // Empty texts force update_layout to render the paintables.
            name_text: String::new(),
            value_text: String::new(),
            name_texture: None,
            value_texture: None,
            base_name_size: (0, 0),
            base_value_size: (0, 0),
            width: tag.width,
            height: tag.height,
            name_font_size: tag.name_font_size,
            value_font_size: tag.value_font_size,
            perimeter_radius: tag.perimeter_radius,
            center: Point {
                x: tag.x + tag.width / 2.0,
                y: tag.y + tag.height / 2.0,
            },
            scale: 1.0,
        }
    }

    /// Render the text once into a paintable at the fixed base size and
    /// measure it exactly once.
    fn render_text(
        widget: &CloudCanvas,
        renderer: &gtk::gsk::CairoRenderer,
        text: &str,
    ) -> (Option<gtk::gdk::Texture>, (i32, i32)) {
        let context = widget.pango_context();
        let layout = gtk::pango::Layout::new(&context);
        layout.set_markup(&format!(
            "<span size=\"{}\" weight=\"bold\">{}</span>",
            pango_size(BASE_FONT_SIZE),
            escape_markup(text)
        ));
        let snapshot = gtk::Snapshot::new();
        snapshot.append_layout(&layout, &widget.style_context().color());
        let texture = snapshot
            .to_node()
            .map(|node| renderer.render_texture(&node, None));
        (texture, layout.pixel_size())
    }

    fn set_name_text(
        &mut self,
        widget: &CloudCanvas,
        renderer: &gtk::gsk::CairoRenderer,
        text: String,
    ) {
        let (texture, size) = Self::render_text(widget, renderer, &text);
        self.name_text = text;
        self.name_texture = texture;
        self.base_name_size = size;
    }

    fn set_value_text(
        &mut self,
        widget: &CloudCanvas,
        renderer: &gtk::gsk::CairoRenderer,
        text: String,
    ) {
        let (texture, size) = Self::render_text(widget, renderer, &text);
        self.value_text = text;
        self.value_texture = texture;
        self.base_value_size = size;
    }

    fn update_layout(
        &mut self,
        widget: &CloudCanvas,
        renderer: &gtk::gsk::CairoRenderer,
        tag: &PlacedTag,
    ) {
        if self.name_text != tag.name_text {
            self.set_name_text(widget, renderer, tag.name_text.clone());
        }
        if self.value_text != tag.value_text {
            self.set_value_text(widget, renderer, tag.value_text.clone());
        }
        self.width = tag.width;
        self.height = tag.height;
        self.name_font_size = tag.name_font_size;
        self.value_font_size = tag.value_font_size;
        self.perimeter_radius = tag.perimeter_radius;
    }

    fn update_pose(&mut self, tag: &PlacedTag, center: Point, radius: f64) {
        self.center = center;
        self.scale = perimeter_scale(radius, self.perimeter_radius);
        let _ = tag;
    }

    /// Destination rect of a text within the particle block: the block is
    /// `width * scale` by `height * scale` centred on `center`, the name sits
    /// at its top and the value directly below it, both centred horizontally.
    fn text_rect(&self, base_size: (i32, i32), font_size: f64) -> (f64, f64, f64, f64) {
        let text_scale = rendered_font_scale(font_size, self.scale);
        let text_width = base_size.0 as f64 * text_scale;
        let text_height = base_size.1 as f64 * text_scale;
        let block_top = self.center.y - self.height * self.scale / 2.0;
        (
            self.center.x - text_width / 2.0,
            block_top,
            text_width,
            text_height,
        )
    }
}

mod canvas {
    use super::*;
    use gtk::glib;
    use gtk::subclass::prelude::{ObjectImpl, ObjectSubclass, WidgetImpl};

    /// Single-widget canvas for a whole value cloud: one snapshot pass paints
    /// the background and every particle, so a frame costs one redraw of one
    /// widget instead of a relayout of a widget subtree.
    #[derive(Default)]
    pub struct CloudCanvasImp {
        pub(super) tags: RefCell<Vec<RenderTag>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for CloudCanvasImp {
        const NAME: &'static str = "BoilingFrogCloudCanvas";
        type ParentType = gtk::Widget;
        type Type = CloudCanvas;
    }

    impl ObjectImpl for CloudCanvasImp {}

    impl WidgetImpl for CloudCanvasImp {
        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let widget = self.obj();
            let (width, height) = (widget.allocated_width(), widget.allocated_height());
            if width <= 0 || height <= 0 {
                return;
            }
            let bounds = gtk::graphene::Rect::new(0.0, 0.0, width as f32, height as f32);
            // Paint over the background first: the whole widget is redrawn
            // every frame, so moved particles never leave trails.
            let style = widget.style_context();
            let background = style
                .lookup_color("theme_bg_color")
                .unwrap_or_else(|| style.color());
            snapshot.append_color(&background, &bounds);
            for tag in self.tags.borrow().iter() {
                let name_height = tag.base_name_size.1 as f64
                    * rendered_font_scale(tag.name_font_size, tag.scale);
                let paint_text = |snapshot: &gtk::Snapshot,
                                  texture: &Option<gtk::gdk::Texture>,
                                  base_size: (i32, i32),
                                  font_size: f64,
                                  y_offset: f64| {
                    let Some(texture) = texture else { return };
                    let (x, y, w, h) = tag.text_rect(base_size, font_size);
                    snapshot.save();
                    snapshot.translate(&gtk::graphene::Point::new(x as f32, (y + y_offset) as f32));
                    texture.snapshot(snapshot, w, h);
                    snapshot.restore();
                };
                paint_text(
                    snapshot,
                    &tag.name_texture,
                    tag.base_name_size,
                    tag.name_font_size,
                    0.0,
                );
                paint_text(
                    snapshot,
                    &tag.value_texture,
                    tag.base_value_size,
                    tag.value_font_size,
                    name_height,
                );
            }
        }
    }

    glib::wrapper! {
        pub struct CloudCanvas(ObjectSubclass<CloudCanvasImp>) @extends gtk::Widget, gtk::Buildable, gtk::ConstraintTarget;
    }

    impl CloudCanvas {
        pub fn new() -> Self {
            glib::Object::new()
        }
    }

    impl Default for CloudCanvas {
        fn default() -> Self {
            Self::new()
        }
    }
}

use canvas::CloudCanvas;

struct AnimationState {
    model: CloudModel,
    tags: Vec<RenderTag>,
    renderer: gtk::gsk::CairoRenderer,
}

impl Drop for AnimationState {
    fn drop(&mut self) {
        self.renderer.unrealize();
    }
}

impl AnimationState {
    fn new(update_period: Duration) -> AnimationState {
        let renderer = gtk::gsk::CairoRenderer::new();
        renderer.realize(None).expect("realize cairo renderer");
        AnimationState {
            model: CloudModel::new(update_period),
            tags: Vec::new(),
            renderer,
        }
    }
}

pub struct ValueCloud {
    canvas: CloudCanvas,
    animation: Rc<RefCell<AnimationState>>,
    animation_active: Rc<Cell<bool>>,
    profile_frames: bool,
}

impl ValueCloud {
    pub fn new(update_period: Duration) -> ValueCloud {
        let canvas = CloudCanvas::new();
        canvas.set_size_request(CLOUD_WIDTH, CLOUD_HEIGHT);
        let animation = Rc::new(RefCell::new(AnimationState::new(update_period)));
        let animation_active = Rc::new(Cell::new(false));

        ValueCloud {
            canvas,
            animation,
            animation_active,
            profile_frames: std::env::var_os("BOILING_FROG_PROFILE_FRAMES").is_some(),
        }
    }

    pub fn area(&self) -> &CloudCanvas {
        &self.canvas
    }

    pub fn set_values(&self, values: Vec<CloudValue>) {
        {
            let mut animation = self.animation.borrow_mut();
            animation.model.set_values(values);
            animation.sync(&self.canvas);
        }
        if self.animation.borrow().model.is_active() {
            self.canvas.queue_draw();
        }
        self.start_animation_if_needed();
    }

    #[cfg(test)]
    pub(crate) fn test_advance_only(&self, elapsed: Duration) {
        self.animation.borrow_mut().model.advance(elapsed);
    }

    #[cfg(test)]
    pub(crate) fn test_sync_only(&self) {
        let mut animation = self.animation.borrow_mut();
        animation.sync(&self.canvas);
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
        let canvas = self.canvas.clone();
        let started_at = Instant::now();
        let last_frame_time = Cell::new(None);
        let profile_frames = self.profile_frames;
        let profile_state = RefCell::new((Instant::now(), 0_u64, Duration::ZERO, Duration::ZERO));
        self.canvas.add_tick_callback(move |_widget, frame_clock| {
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
            state.sync(&canvas);
            // Full-widget redraw while anything is moving: the background is
            // repainted every frame, so no trails. When settled, the tick
            // callback stops and no redraws happen at all.
            let active = state.model.is_active();
            if active {
                canvas.queue_draw();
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
            if active {
                glib::ControlFlow::Continue
            } else {
                animation_active.set(false);
                glib::ControlFlow::Break
            }
        });
    }
}

impl AnimationState {
    fn sync(&mut self, canvas: &CloudCanvas) {
        let AnimationState {
            model,
            tags,
            renderer,
        } = self;
        let placed_tags = model.placed_tags();

        let mut tags_by_id: HashMap<_, _> = std::mem::take(tags)
            .into_iter()
            .map(|tag| (tag.id.clone(), tag))
            .collect();
        let mut next_tags = Vec::with_capacity(placed_tags.len());

        for (index, tag) in placed_tags.iter().enumerate() {
            let mut render_tag = tags_by_id
                .remove(&tag.id)
                .unwrap_or_else(|| RenderTag::new(tag));
            render_tag.update_layout(canvas, renderer, tag);
            let (center, radius) = model.position_at(index).unwrap_or((
                Point {
                    x: tag.x + tag.width / 2.0,
                    y: tag.y + tag.height / 2.0,
                },
                tag.perimeter_radius,
            ));
            render_tag.update_pose(tag, center, radius);
            next_tags.push(render_tag);
        }
        *tags = next_tags;
        canvas.imp().tags.borrow_mut().clone_from(tags);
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
    fn rendered_text_is_never_scaled_up_beyond_its_base_texture() {
        // The base texture must be at least as large as any drawn text:
        // scaling up would show large antialiased pixels.
        const MIN_FONT: f64 = 10.0;
        const MAX_FONT: f64 = 42.0;
        for i in 0..100 {
            let font = MIN_FONT + (MAX_FONT - MIN_FONT) * i as f64 / 99.0;
            for j in 0..100 {
                let scale = 0.05 + 1.45 * j as f64 / 99.0; // up to 1.5
                assert!(
                    rendered_font_scale(font, scale) <= 1.0,
                    "font {font} scale {scale} would scale up to {}",
                    rendered_font_scale(font, scale)
                );
            }
        }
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
