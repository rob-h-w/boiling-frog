//! Tests that render the actual widgets onto a canvas (via a GSK render
//! node rasterized to a texture) and measure the painted text per particle,
//! so that discontinuities in the *rendered* output — not just in the
//! model — are caught. Exactly one `#[test]` lives here: GTK must only be
//! touched from a single test thread.

use super::*;
use gtk::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Once;
use std::time::{Duration, Instant};

fn init_gtk_once() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        gtk::init().expect("gtk init for render tests");
    });
}

/// Rasterize `child` (snapshot by its parent) and return the bounding box of
/// all painted (non-transparent) pixels as (min_x, max_x, min_y, max_y).
fn painted_bbox(
    parent: &impl IsA<gtk::Widget>,
    child: &impl IsA<gtk::Widget>,
    renderer: &gtk::gsk::CairoRenderer,
) -> Option<(i32, i32, i32, i32)> {
    let snap = gtk::Snapshot::new();
    parent.snapshot_child(child, &snap);
    let node = snap.to_node()?;
    let tex = renderer.render_texture(&node, None);
    let (w, h) = (tex.width() as usize, tex.height() as usize);
    if w == 0 || h == 0 {
        return None;
    }
    let stride = w * 4;
    let mut buf = vec![0u8; stride * h];
    tex.download(&mut buf, stride);
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    let mut min_y = i32::MAX;
    let mut max_y = i32::MIN;
    for y in 0..h {
        for x in 0..w {
            if buf[y * stride + x * 4 + 3] > 16 {
                min_x = min_x.min(x as i32);
                max_x = max_x.max(x as i32);
                min_y = min_y.min(y as i32);
                max_y = max_y.max(y as i32);
            }
        }
    }
    if min_x > max_x {
        return None;
    }
    Some((min_x, max_x, min_y, max_y))
}

fn drifted_values(update: u64) -> Vec<CloudValue> {
    // The experimental temperature list, driven like the performance
    // scenario: each update adds direction * (index + 1), with the direction
    // reversing every four updates.
    let direction = if (update / 4) % 2 == 0 { 1.0 } else { -1.0 };
    let base = [
        ("CPU package", 82.0),
        ("CPU core 1", 74.0),
        ("GPU hotspot", 68.0),
        ("NVMe composite", 56.0),
        ("Ambient", 31.0),
    ];
    base.iter()
        .enumerate()
        .map(|(index, (label, value))| CloudValue {
            label: label.to_string(),
            value: value + direction * (index + 1) as f64,
            units: "°C".to_string(),
        })
        .collect()
}

#[derive(Clone, Debug)]
struct TextSample {
    scale: f64,
    painted_width: i32,
    intrinsic_width: i32,
    allocated_width: i32,
    text: String,
}

/// Run the real widget tree on the real frame clock for several seconds
/// (with sensor updates every 500 ms), rasterize every particle's name and
/// value text after each painted frame (from an idle callback, so
/// allocations are current), and assert that no particle's rendered scale
/// (painted width / intrinsic width) ever changes discontinuously from one
/// frame to the next. Rasterization quantizes the painted width to whole
/// pixels, so at ~130 px intrinsic width one pixel is ~0.8%; allow 2.5% per
/// frame. The reported ~10% scale jumps are far above this.
#[test]
fn rendered_text_scale_never_jumps_between_frames() {
    init_gtk_once();
    const MARGIN: i32 = 12;
    // Replicate the app's window structure: a fixed-size, non-resizable
    // window holding two framed panes, each with a title label and a cloud.
    let temp_cloud = Rc::new(ValueCloud::new(Duration::from_millis(500)));
    let fan_cloud = Rc::new(ValueCloud::new(Duration::from_millis(500)));
    let panel = |title: &str, cloud: &Rc<ValueCloud>| {
        let title_label = gtk::Label::builder()
            .label(title)
            .margin_top(MARGIN)
            .margin_bottom(MARGIN)
            .margin_start(MARGIN)
            .margin_end(MARGIN)
            .build();
        let container = gtk::Box::builder()
            .orientation(gtk::Orientation::Vertical)
            .margin_top(MARGIN)
            .margin_bottom(MARGIN)
            .margin_start(MARGIN)
            .margin_end(MARGIN)
            .build();
        container.append(&title_label);
        container.append(cloud.area());
        gtk::Frame::builder()
            .child(&container)
            .margin_top(MARGIN)
            .margin_bottom(MARGIN)
            .margin_start(MARGIN)
            .margin_end(MARGIN)
            .build()
    };
    let metrics = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .margin_top(MARGIN)
        .margin_bottom(MARGIN)
        .margin_start(MARGIN)
        .margin_end(MARGIN)
        .build();
    metrics.append(&panel("Temperatures", &temp_cloud));
    metrics.append(&panel("Fan Speeds", &fan_cloud));
    let container = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_top(MARGIN)
        .margin_bottom(MARGIN)
        .margin_start(MARGIN)
        .margin_end(MARGIN)
        .build();
    container.append(&metrics);
    let window = gtk::Window::builder()
        .default_width(CLOUD_WIDTH * 2 + MARGIN * 2)
        .default_height(CLOUD_HEIGHT + MARGIN * 4 + 24)
        .resizable(false)
        .child(&container)
        .build();
    temp_cloud.set_values(drifted_values(0));
    fan_cloud.set_values(vec![
        CloudValue {
            label: "Fan 1".into(),
            value: 1200.0,
            units: "RPM".into(),
        },
        CloudValue {
            label: "Fan 2".into(),
            value: 980.0,
            units: "RPM".into(),
        },
    ]);
    window.present();

    let update_tick = Rc::new(Cell::new(0_u64));
    {
        let temp_cloud = Rc::clone(&temp_cloud);
        let update_tick = Rc::clone(&update_tick);
        gtk::glib::timeout_add_local(Duration::from_millis(500), move || {
            let tick = {
                let next = update_tick.get() + 1;
                update_tick.set(next);
                next
            };
            temp_cloud.set_values(drifted_values(tick));
            gtk::glib::ControlFlow::Continue
        });
    }

    let renderer = gtk::gsk::CairoRenderer::new();
    renderer.realize(None).expect("realize cairo renderer");
    let frames: Rc<RefCell<Vec<Vec<TextSample>>>> = Rc::new(RefCell::new(Vec::new()));
    {
        let area = temp_cloud.area().clone();
        let renderer = renderer.clone();
        let frames = Rc::clone(&frames);
        // Measure exactly once per presented frame: the tick callback runs
        // in the frame's layout phase, and the idle scheduled from it runs
        // after the frame has been painted, so allocations are current and
        // we sample what was actually presented.
        area.add_tick_callback(move |fixed, _clock| {
            if fixed.allocated_width() > 0 {
                let temp_cloud = Rc::clone(&temp_cloud);
                let renderer = renderer.clone();
                let frames = Rc::clone(&frames);
                gtk::glib::idle_add_local_once(move || {
                    let mut frame = Vec::new();
                    for tag in &temp_cloud.animation.borrow().tags {
                        for (picture, text) in [
                            (&tag.name_picture, &tag.name_text),
                            (&tag.value_picture, &tag.value_text),
                        ] {
                            let parent = picture.parent().expect("picture has a parent");
                            let intrinsic_width = picture
                                .paintable()
                                .map(|p| p.intrinsic_width())
                                .unwrap_or(0);
                            let painted_width = painted_bbox(&parent, picture, &renderer)
                                .map(|(min_x, max_x, _, _)| max_x - min_x + 1)
                                .unwrap_or(0);
                            let scale = if intrinsic_width > 0 {
                                painted_width as f64 / intrinsic_width as f64
                            } else {
                                0.0
                            };
                            frame.push(TextSample {
                                scale,
                                painted_width,
                                intrinsic_width,
                                allocated_width: picture.allocated_width(),
                                text: text.clone(),
                            });
                        }
                    }
                    frames.borrow_mut().push(frame);
                });
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    let context = gtk::glib::MainContext::default();
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        context.iteration(true);
    }
    window.close();
    renderer.unrealize();

    let frames = frames.borrow();
    assert!(
        frames.len() > 100,
        "expected many rendered frames, got {}",
        frames.len()
    );
    let particle_count = frames[0].len() / 2;
    assert!(particle_count > 0, "no particles rendered");
    // A sample with painted == 0 is a mid-frame snapshot artifact (the
    // widget's allocation is momentarily invalid right after a resize), not
    // a presented frame; skip those when checking continuity, but fail if
    // they are frequent, since a real vanish episode would produce long runs
    // of them.
    let zero_samples = frames
        .iter()
        .flat_map(|frame| frame.iter())
        .filter(|sample| sample.painted_width <= 0)
        .count();
    let total_samples = frames.len() * frames[0].len();
    assert!(
        zero_samples * 20 < total_samples,
        "{zero_samples} of {total_samples} rendered samples painted nothing"
    );
    let mut failures = Vec::new();
    for text_index in 0..frames[0].len() {
        let mut max_jump = 0_f64;
        let mut max_jump_at = 0_usize;
        for (frame_index, pair) in frames.windows(2).enumerate() {
            if pair[0][text_index].painted_width <= 0 || pair[1][text_index].painted_width <= 0 {
                continue;
            }
            let jump = (pair[1][text_index].scale - pair[0][text_index].scale).abs();
            if jump > max_jump {
                max_jump = jump;
                max_jump_at = frame_index;
            }
        }
        if max_jump > 0.025 {
            let before = &frames[max_jump_at][text_index];
            let after = &frames[max_jump_at + 1][text_index];
            failures.push(format!(
                "text #{} (particle {}, {:?} -> {:?}) scale jumped {:.1}% between frames {} and {} (painted {}->{} px, intrinsic {}->{} px, allocated {}->{} px)",
                text_index,
                text_index / 2,
                before.text,
                after.text,
                max_jump * 100.0,
                max_jump_at,
                max_jump_at + 1,
                before.painted_width,
                after.painted_width,
                before.intrinsic_width,
                after.intrinsic_width,
                before.allocated_width,
                after.allocated_width
            ));
        }
    }
    assert!(
        failures.is_empty(),
        "discontinuous rendered text scale over {} frames: {}",
        frames.len(),
        failures.join("; ")
    );
}
