use std::cell::RefCell;

use gtk::glib;
use gtk::glib::subclass::types::ObjectSubclassExt;
use gtk::prelude::*;
use gtk::subclass::prelude::{ObjectImpl, ObjectSubclass, WidgetImpl};

use super::cloud_model::types::{Fpixels, Pixels, Points};
use super::render_tag::{RenderTag, rendered_font_scale};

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
        let style = widget.style_context();
        let background = style
            .lookup_color("theme_bg_color")
            .unwrap_or_else(|| style.color());
        snapshot.append_color(&background, &bounds);
        for tag in self.tags.borrow().iter() {
            let name_height = tag.base_name_size.1.to_fpixels()
                * rendered_font_scale(tag.name_font_size, tag.scale);
            let paint_text = |snapshot: &gtk::Snapshot,
                              texture: &Option<gtk::gdk::Texture>,
                              base_size: (Pixels, Pixels),
                              font_size: Points,
                              y_offset: Fpixels| {
                let Some(texture) = texture else { return };
                let (x, y, w, h) = tag.text_rect(base_size, font_size);
                snapshot.save();
                snapshot.translate(&gtk::graphene::Point::new(
                    x.get() as f32,
                    (y + y_offset).get() as f32,
                ));
                texture.snapshot(snapshot, w.get(), h.get());
                snapshot.restore();
            };
            paint_text(
                snapshot,
                &tag.name_texture,
                tag.base_name_size,
                tag.name_font_size,
                Fpixels::ZERO,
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
    pub(super) fn new() -> Self {
        glib::Object::new()
    }
}

impl Default for CloudCanvas {
    fn default() -> Self {
        Self::new()
    }
}
