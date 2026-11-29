use std::collections::HashMap;
use std::time::Duration;

use gtk::prelude::*;
use gtk::subclass::prelude::ObjectSubclassIsExt;

use super::canvas::CloudCanvas;
use super::cloud_model::CloudModel;
use super::cloud_model::particle_arrangement::Point;
use super::cloud_model::types::Relative;
use super::render_tag::RenderTag;

pub(super) struct AnimationState {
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
    pub(super) fn new(update_period: Duration) -> Self {
        let renderer = gtk::gsk::CairoRenderer::new();
        renderer.realize(None).expect("realize cairo renderer");
        Self {
            model: CloudModel::new(update_period),
            tags: Vec::new(),
            renderer,
        }
    }

    pub(super) fn set_values(&mut self, values: Vec<super::CloudValue>, canvas: &CloudCanvas) {
        self.model.set_values(values);
        self.sync(canvas);
    }

    pub(super) fn advance(&mut self, elapsed: Duration, canvas: &CloudCanvas) -> bool {
        self.model.advance(elapsed);
        self.sync(canvas);
        self.is_active()
    }

    pub(super) fn is_active(&self) -> bool {
        self.model.is_active()
    }

    pub(super) fn sync(&mut self, canvas: &CloudCanvas) {
        let Self {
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
                    x: tag.x + tag.width * Relative::new(0.5),
                    y: tag.y + tag.height * Relative::new(0.5),
                },
                tag.perimeter_radius,
            ));
            render_tag.update_pose(center, radius);
            next_tags.push(render_tag);
        }
        *tags = next_tags;
        canvas.imp().tags.borrow_mut().clone_from(tags);
    }
}
