//! Tests that render the actual canvas widget (via a GSK render node
//! rasterized to a texture) and measure the painted text per particle, so
//! that discontinuities in the *rendered* output — not just in the model —
//! are caught. Exactly one non-ignored `#[test]` lives here: GTK must only be
//! touched from a single test thread. The performance diagnostics are
//! `#[ignore]`d and run explicitly with `-- --ignored`.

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

/// Rasterize `child` (snapshot by its parent) and return (pixels, width,
/// height) as RGBA bytes.
fn rasterize(
    parent: &impl IsA<gtk::Widget>,
    child: &impl IsA<gtk::Widget>,
    renderer: &gtk::gsk::CairoRenderer,
) -> Option<(Vec<u8>, usize, usize)> {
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
    Some((buf, w, h))
}

/// Bounding-box width of pixels in `buf` that differ from the background
/// (sampled at the top-left corner) within the square crop around (cx, cy).
fn painted_width_in_crop(buf: &[u8], w: usize, h: usize, cx: f64, cy: f64, radius: usize) -> i32 {
    let bg = &buf[0..4];
    let differs = |px: &[u8]| {
        px[0].abs_diff(bg[0]) > 30 || px[1].abs_diff(bg[1]) > 30 || px[2].abs_diff(bg[2]) > 30
    };
    let x0 = (cx as isize - radius as isize).max(0) as usize;
    let x1 = (cx as isize + radius as isize).clamp(0, w as isize - 1) as usize;
    let y0 = (cy as isize - radius as isize).max(0) as usize;
    let y1 = (cy as isize + radius as isize).clamp(0, h as isize - 1) as usize;
    let mut min_x = i32::MAX;
    let mut max_x = i32::MIN;
    for y in y0..=y1 {
        for x in x0..=x1 {
            if differs(&buf[y * w * 4 + x * 4..y * w * 4 + x * 4 + 4]) {
                min_x = min_x.min(x as i32);
                max_x = max_x.max(x as i32);
            }
        }
    }
    if min_x > max_x { 0 } else { max_x - min_x + 1 }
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

/// Two-value variant for the continuity test, so the particles' painted
/// regions never overlap and each can be measured in its own crop.
fn two_value_drift(update: u64) -> Vec<CloudValue> {
    let direction = if (update / 4) % 2 == 0 { 1.0 } else { -1.0 };
    [("CPU package", 82.0), ("Ambient", 31.0)]
        .iter()
        .enumerate()
        .map(|(index, (label, value))| CloudValue {
            label: label.to_string(),
            value: value + direction * (index + 1) as f64 * 2.0,
            units: "°C".to_string(),
        })
        .collect()
}

#[derive(Clone, Debug)]
struct TextSample {
    scale: f64,
    painted_width: i32,
    reference_width: i32,
    text: String,
}

fn panel(title: &str, cloud: &Rc<ValueCloud>, margin: i32) -> gtk::Frame {
    let title_label = gtk::Label::builder()
        .label(title)
        .margin_top(margin)
        .margin_bottom(margin)
        .margin_start(margin)
        .margin_end(margin)
        .build();
    let container = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_top(margin)
        .margin_bottom(margin)
        .margin_start(margin)
        .margin_end(margin)
        .build();
    container.append(cloud.area());
    gtk::Frame::builder()
        .child(&container)
        .margin_top(margin)
        .margin_bottom(margin)
        .margin_start(margin)
        .margin_end(margin)
        .build()
}

/// Build the same window structure as the app and return the window plus the
/// two clouds.
fn app_window(margin: i32) -> (gtk::Window, Rc<ValueCloud>, Rc<ValueCloud>) {
    let temp_cloud = Rc::new(ValueCloud::new(Duration::from_millis(500)));
    let fan_cloud = Rc::new(ValueCloud::new(Duration::from_millis(500)));
    let metrics = gtk::Box::builder()
        .orientation(gtk::Orientation::Horizontal)
        .margin_top(margin)
        .margin_bottom(margin)
        .margin_start(margin)
        .margin_end(margin)
        .build();
    metrics.append(&panel("Temperatures", &temp_cloud, margin));
    metrics.append(&panel("Fan Speeds", &fan_cloud, margin));
    let container = gtk::Box::builder()
        .orientation(gtk::Orientation::Vertical)
        .margin_top(margin)
        .margin_bottom(margin)
        .margin_start(margin)
        .margin_end(margin)
        .build();
    container.append(&metrics);
    let window = gtk::Window::builder()
        .default_width((CLOUD_WIDTH * 2 + margin * 2).into())
        .default_height((CLOUD_HEIGHT + margin * 4 + 24).into())
        .resizable(false)
        .child(&container)
        .build();
    (window, temp_cloud, fan_cloud)
}

/// Run the real widget tree on the real frame clock for several seconds
/// (with sensor updates every 500 ms), rasterize the temperature canvas once
/// per presented frame (from an idle scheduled in the tick callback, i.e.
/// after the frame has been painted), measure each particle's painted text
/// width in a crop around its centre, and assert that no particle's rendered
/// scale (painted width / reference width) ever changes discontinuously from
/// one frame to the next. Rasterization quantizes to whole pixels, so at
/// ~130 px reference width one pixel is ~0.8%; allow 2.5% per frame. The
/// reported ~10% scale jumps are far above this.
#[test]
fn rendered_text_scale_never_jumps_between_frames() {
    init_gtk_once();
    const MARGIN: i32 = 12;
    let (window, temp_cloud, fan_cloud) = app_window(MARGIN);
    temp_cloud.set_values(two_value_drift(0));
    fan_cloud.set_values(vec![
        CloudValue {
            label: "CPU fan".into(),
            value: 3200.0,
            units: "RPM".into(),
        },
        CloudValue {
            label: "GPU fan".into(),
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
            temp_cloud.set_values(two_value_drift(tick));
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
        // Measure exactly once per presented frame: the tick callback runs in
        // the frame's layout phase, and the idle scheduled from it runs after
        // the frame has been painted, so we sample what was actually
        // presented.
        area.add_tick_callback(move |canvas, _clock| {
            if canvas.allocated_width() > 0 {
                let temp_cloud = Rc::clone(&temp_cloud);
                let renderer = renderer.clone();
                let frames = Rc::clone(&frames);
                let parent = canvas.parent().expect("canvas has a parent");
                gtk::glib::idle_add_local_once(move || {
                    let Some((buf, w, h)) = rasterize(&parent, temp_cloud.area(), &renderer) else {
                        return;
                    };
                    let mut frame = Vec::new();
                    for tag in temp_cloud.animation.borrow().tags.iter() {
                        let painted_width =
                            painted_width_in_crop(&buf, w, h, tag.center.x, tag.center.y, 110);
                        let reference_width = tag.base_name_size.0.max(tag.base_value_size.0);
                        let scale = if reference_width > 0 {
                            painted_width as f64 / reference_width as f64
                        } else {
                            0.0
                        };
                        frame.push(TextSample {
                            scale,
                            painted_width,
                            reference_width,
                            text: format!("{}/{}", tag.name_text, tag.value_text),
                        });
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
        frames.len() > 40,
        "expected many rendered frames, got {}",
        frames.len()
    );
    let particle_count = frames[0].len();
    assert!(particle_count > 0, "no particles rendered");
    // A sample with painted == 0 is a mid-frame snapshot artifact, not a
    // presented frame; skip those when checking continuity, but fail if they
    // are frequent, since a real vanish episode would produce long runs of
    // them.
    let zero_samples = frames
        .iter()
        .flat_map(|frame| frame.iter())
        .filter(|sample| sample.painted_width <= 0)
        .count();
    let total_samples = frames.len() * particle_count;
    assert!(
        zero_samples * 20 < total_samples,
        "{zero_samples} of {total_samples} rendered samples painted nothing"
    );
    let mut failures = Vec::new();
    for particle in 0..particle_count {
        let mut max_jump = 0_f64;
        let mut max_jump_at = 0_usize;
        for (frame_index, pair) in frames.windows(2).enumerate() {
            if pair[0][particle].painted_width <= 0 || pair[1][particle].painted_width <= 0 {
                continue;
            }
            let jump = (pair[1][particle].scale - pair[0][particle].scale).abs();
            if jump > max_jump {
                max_jump = jump;
                max_jump_at = frame_index;
            }
        }
        if max_jump > 0.025 {
            let before = &frames[max_jump_at][particle];
            let after = &frames[max_jump_at + 1][particle];
            failures.push(format!(
                "particle {} ({:?} -> {:?}) scale jumped {:.1}% between frames {} and {} (painted {}->{} px, reference {} px)",
                particle,
                before.text,
                after.text,
                max_jump * 100.0,
                max_jump_at,
                max_jump_at + 1,
                before.painted_width,
                after.painted_width,
                before.reference_width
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

/// Process CPU time (user + system) in seconds, from /proc/self/stat.
fn process_cpu_seconds() -> f64 {
    let stat = std::fs::read_to_string("/proc/self/stat").expect("read /proc/self/stat");
    // Fields 14 and 15 (utime, stime) follow the comm field, which is in
    // parentheses and may contain spaces.
    let after_comm = stat.rsplit(')').next().unwrap();
    let fields: Vec<&str> = after_comm.split_whitespace().collect();
    let utime: u64 = fields[11].parse().unwrap();
    let stime: u64 = fields[12].parse().unwrap();
    (utime + stime) as f64 / 100.0 // USER_HZ
}

/// Reproduce the performance problem end to end: run the real widget tree
/// (same structure as the app) on the real frame clock, measure process CPU
/// time and presented frames, and project the CPU cost to a 60 fps frame
/// rate. Run explicitly: cargo test per_frame_cpu -- --ignored --no-capture
#[test]
#[ignore = "performance reproduction; run explicitly"]
fn per_frame_cpu_cost_at_60fps() {
    init_gtk_once();
    const MARGIN: i32 = 12;
    let (window, temp_cloud, fan_cloud) = app_window(MARGIN);
    temp_cloud.set_values(drifted_values(0));
    fan_cloud.set_values(vec![
        CloudValue {
            label: "CPU fan".into(),
            value: 3200.0,
            units: "RPM".into(),
        },
        CloudValue {
            label: "Case intake".into(),
            value: 1800.0,
            units: "RPM".into(),
        },
        CloudValue {
            label: "Case exhaust".into(),
            value: 1450.0,
            units: "RPM".into(),
        },
        CloudValue {
            label: "GPU fan".into(),
            value: 980.0,
            units: "RPM".into(),
        },
    ]);
    window.present();

    let update_tick = Rc::new(Cell::new(0_u64));
    {
        let temp_cloud = Rc::clone(&temp_cloud);
        let fan_cloud = Rc::clone(&fan_cloud);
        let update_tick = Rc::clone(&update_tick);
        gtk::glib::timeout_add_local(Duration::from_millis(500), move || {
            let tick = {
                let next = update_tick.get() + 1;
                update_tick.set(next);
                next
            };
            let direction = if (tick / 4) % 2 == 0 { 1.0 } else { -1.0 };
            temp_cloud.set_values(drifted_values(tick));
            fan_cloud.set_values(vec![
                CloudValue {
                    label: "CPU fan".into(),
                    value: 3200.0 + direction * tick as f64,
                    units: "RPM".into(),
                },
                CloudValue {
                    label: "Case intake".into(),
                    value: 1800.0 - direction * tick as f64,
                    units: "RPM".into(),
                },
                CloudValue {
                    label: "Case exhaust".into(),
                    value: 1450.0 + direction * 2.0 * tick as f64,
                    units: "RPM".into(),
                },
                CloudValue {
                    label: "GPU fan".into(),
                    value: 980.0 - direction * 2.0 * tick as f64,
                    units: "RPM".into(),
                },
            ]);
            gtk::glib::ControlFlow::Continue
        });
    }

    let frame_count = Rc::new(Cell::new(0_u64));
    {
        let area = temp_cloud.area().clone();
        let frame_count = Rc::clone(&frame_count);
        area.add_tick_callback(move |canvas, _clock| {
            if canvas.allocated_width() > 0 {
                frame_count.set(frame_count.get() + 1);
            }
            gtk::glib::ControlFlow::Continue
        });
    }

    let context = gtk::glib::MainContext::default();
    let cpu_before = process_cpu_seconds();
    let wall_start = Instant::now();
    let deadline = wall_start + Duration::from_secs(10);
    while Instant::now() < deadline {
        context.iteration(true);
    }
    let wall = wall_start.elapsed();
    let cpu = process_cpu_seconds() - cpu_before;
    let frames = frame_count.get();
    window.close();

    let fps = frames as f64 / wall.as_secs_f64();
    let cpu_per_frame = if frames > 0 { cpu / frames as f64 } else { 0.0 };
    println!(
        "PERF frames={frames} wall={:.1}s fps={:.1} process_cpu={:.2}s cpu/frame={:.2}ms projected_60fps_core={:.0}%",
        wall.as_secs_f64(),
        fps,
        cpu,
        cpu_per_frame * 1000.0,
        cpu_per_frame * 60.0 * 100.0
    );
    assert!(frames > 20, "too few frames presented to measure: {frames}");
}

/// Split the per-tick cost: pure model advance vs. canvas sync (which only
/// rewrites render data and queues one redraw — no per-child widget calls).
/// Run explicitly: cargo test tick_cost_split -- --ignored --no-capture
#[test]
#[ignore = "performance diagnosis; run explicitly"]
fn tick_cost_split() {
    init_gtk_once();
    let cloud = ValueCloud::new(Duration::from_millis(500));
    cloud.set_values(drifted_values(0));
    let dt = Duration::from_millis(16);
    // warm up
    for i in 0..30 {
        if i % 4 == 0 {
            cloud.set_values(drifted_values(i / 4 + 1));
        }
        cloud.test_advance_only(dt);
        cloud.test_sync_only();
    }
    let n = 600_u64;
    let mut advance_time = Duration::ZERO;
    let mut sync_time = Duration::ZERO;
    for i in 0..n {
        if i % 4 == 0 {
            cloud.set_values(drifted_values(i / 4 + 31));
        }
        let t = Instant::now();
        cloud.test_advance_only(dt);
        advance_time += t.elapsed();
        let t = Instant::now();
        cloud.test_sync_only();
        sync_time += t.elapsed();
    }
    println!(
        "SPLIT ticks={n} advance={:.3}ms/tick sync={:.3}ms/tick total={:.3}ms/tick (projected 60fps core: advance {:.0}%, sync {:.0}%)",
        advance_time.as_secs_f64() * 1000.0 / n as f64,
        sync_time.as_secs_f64() * 1000.0 / n as f64,
        (advance_time + sync_time).as_secs_f64() * 1000.0 / n as f64,
        advance_time.as_secs_f64() / n as f64 * 60.0 * 100.0,
        sync_time.as_secs_f64() / n as f64 * 60.0 * 100.0
    );
}
