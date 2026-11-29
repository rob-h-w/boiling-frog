use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::prelude::*;

use super::CloudValue;
use super::animation::AnimationState;
use super::canvas::CloudCanvas;
use super::layout::{CLOUD_HEIGHT, CLOUD_WIDTH};

pub struct ValueCloud {
    canvas: CloudCanvas,
    animation: Rc<RefCell<AnimationState>>,
    animation_active: Rc<Cell<bool>>,
    profile_frames: bool,
}

impl ValueCloud {
    pub fn new(update_period: Duration) -> ValueCloud {
        let canvas = CloudCanvas::new();
        canvas.set_size_request(CLOUD_WIDTH.into(), CLOUD_HEIGHT.into());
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
        self.animation.borrow_mut().set_values(values, &self.canvas);
        if self.animation.borrow().is_active() {
            self.canvas.queue_draw();
        }
        self.start_animation_if_needed();
    }

    fn start_animation_if_needed(&self) {
        let should_animate = self.animation.borrow().is_active();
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
            let active = animation_state.borrow_mut().advance(elapsed, &canvas);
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
