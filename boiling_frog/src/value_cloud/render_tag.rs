use gtk::prelude::*;

use super::canvas::CloudCanvas;
use super::cloud_model::particle_arrangement::Point;
use super::cloud_model::types::{Fpixels, Pixels, Points, Relative};
use super::layout::{MAX_FONT_SIZE, PlacedTag};

fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn pango_size(font_size: Points) -> i32 {
    (font_size.get() * 2.0).round() as i32 * 512
}

fn perimeter_scale(radius: Fpixels, perimeter_radius: Fpixels) -> Relative {
    if perimeter_radius <= Fpixels::new(f64::EPSILON) {
        Relative::new(1.0)
    } else {
        (radius / perimeter_radius)
            .max(Relative::new(0.0))
            .min(Relative::new(1.0))
    }
}

// Text is rasterized once per content change at the maximum layout size.
// Animation can only scale it down, never above its rasterized size.
const BASE_FONT_SIZE_PT: Points = MAX_FONT_SIZE;

pub(super) fn rendered_font_scale(font_size: Points, scale: Relative) -> Relative {
    (font_size / BASE_FONT_SIZE_PT * scale).min(Relative::new(1.0))
}

#[derive(Clone)]
pub(super) struct RenderTag {
    pub(super) id: String,
    pub(super) name_text: String,
    pub(super) value_text: String,
    pub(super) name_texture: Option<gtk::gdk::Texture>,
    pub(super) value_texture: Option<gtk::gdk::Texture>,
    pub(super) base_name_size: (Pixels, Pixels),
    pub(super) base_value_size: (Pixels, Pixels),
    pub(super) width: Fpixels,
    pub(super) height: Fpixels,
    pub(super) name_font_size: Points,
    pub(super) value_font_size: Points,
    pub(super) perimeter_radius: Fpixels,
    pub(super) center: Point,
    pub(super) scale: Relative,
}

impl RenderTag {
    pub(super) fn new(tag: &PlacedTag) -> RenderTag {
        RenderTag {
            id: tag.id.clone(),
            name_text: String::new(),
            value_text: String::new(),
            name_texture: None,
            value_texture: None,
            base_name_size: (Pixels::ZERO, Pixels::ZERO),
            base_value_size: (Pixels::ZERO, Pixels::ZERO),
            width: tag.width,
            height: tag.height,
            name_font_size: tag.name_font_size,
            value_font_size: tag.value_font_size,
            perimeter_radius: tag.perimeter_radius,
            center: Point {
                x: tag.x + tag.width * Relative::new(0.5),
                y: tag.y + tag.height * Relative::new(0.5),
            },
            scale: Relative::new(1.0),
        }
    }

    fn render_text(
        widget: &CloudCanvas,
        renderer: &gtk::gsk::CairoRenderer,
        text: &str,
    ) -> (Option<gtk::gdk::Texture>, (Pixels, Pixels)) {
        let context = widget.pango_context();
        let layout = gtk::pango::Layout::new(&context);
        layout.set_markup(&format!(
            "<span size=\"{}\" weight=\"bold\">{}</span>",
            pango_size(BASE_FONT_SIZE_PT),
            escape_markup(text)
        ));
        let snapshot = gtk::Snapshot::new();
        snapshot.append_layout(&layout, &widget.style_context().color());
        let texture = snapshot
            .to_node()
            .map(|node| renderer.render_texture(&node, None));
        let (width, height) = layout.pixel_size();
        (texture, (Pixels::new(width), Pixels::new(height)))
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

    pub(super) fn update_layout(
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

    pub(super) fn update_pose(&mut self, center: Point, radius: Fpixels) {
        self.center = center;
        self.scale = perimeter_scale(radius, self.perimeter_radius);
    }

    pub(super) fn text_rect(
        &self,
        base_size: (Pixels, Pixels),
        font_size: Points,
    ) -> (Fpixels, Fpixels, Fpixels, Fpixels) {
        let text_scale = rendered_font_scale(font_size, self.scale);
        let text_width = base_size.0.to_fpixels() * text_scale;
        let text_height = base_size.1.to_fpixels() * text_scale;
        let block_top = self.center.y - self.height * self.scale * Relative::new(0.5);
        (
            self.center.x - text_width * Relative::new(0.5),
            block_top,
            text_width,
            text_height,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn animation_font_sizes_use_half_point_steps() {
        assert_eq!(pango_size(Points::new(10.0)), 10 * 1024);
        assert_eq!(
            pango_size(Points::new(10.24)),
            pango_size(Points::new(10.0))
        );
        assert_eq!(pango_size(Points::new(10.26)), 10 * 1024 + 512);
    }

    #[test]
    fn rendered_text_is_never_scaled_up_beyond_its_base_texture() {
        const MIN_FONT: Points = Points::new(10.0);
        const MAX_FONT: Points = Points::new(42.0);
        for i in 0..100 {
            let font = MIN_FONT + (MAX_FONT - MIN_FONT) * Relative::new(i as f64 / 99.0);
            for j in 0..100 {
                let scale = Relative::new(0.05 + 1.45 * j as f64 / 99.0);
                assert!(
                    rendered_font_scale(font, scale) <= Relative::new(1.0),
                    "font {font} scale {scale} would scale up to {}",
                    rendered_font_scale(font, scale)
                );
            }
        }
    }

    #[test]
    fn rendered_font_scale_is_exactly_proportional_to_font_and_particle_scale() {
        let font = Points::new(21.13);
        for i in 0..200 {
            let scale = Relative::new(0.4 + i as f64 * 0.001);
            assert_eq!(
                rendered_font_scale(font, scale),
                font / BASE_FONT_SIZE_PT * scale
            );
        }
    }

    #[test]
    fn label_scale_matches_particle_perimeter_scale() {
        let radius = Fpixels::new(30.0);
        let perimeter_radius = Fpixels::new(60.0);
        let scale = perimeter_scale(radius, perimeter_radius);
        assert_eq!(scale, Relative::new(0.5));
        assert_eq!(perimeter_radius * scale, radius);
    }

    #[test]
    fn particle_scale_never_exceeds_its_maximum_size() {
        assert_eq!(
            perimeter_scale(Fpixels::new(120.0), Fpixels::new(60.0)),
            Relative::new(1.0)
        );
    }

    #[test]
    fn rendered_font_scale_never_exceeds_the_rasterized_size() {
        assert_eq!(
            rendered_font_scale(MAX_FONT_SIZE, Relative::new(1.5)),
            Relative::new(1.0)
        );
        assert!(rendered_font_scale(Points::new(21.0), Relative::new(0.5)) < Relative::new(1.0));
    }

    #[test]
    fn markup_text_is_escaped() {
        assert_eq!(
            escape_markup("sensor & <core>"),
            "sensor &amp; &lt;core&gt;"
        );
    }
}
