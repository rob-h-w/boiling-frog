pub const CLOUD_WIDTH: i32 = 360;
pub const CLOUD_HEIGHT: i32 = 240;

const MIN_FONT_SIZE: f64 = 10.0;
const MAX_FONT_SIZE: f64 = 42.0;
const PANEL_PADDING: f64 = 12.0;
const TAG_PERIMETER_PADDING: f64 = 10.2;
const CIRCLE_AREA_UTILIZATION: f64 = 0.9;
const MIN_DENSE_FONT_SIZE: f64 = 2.0;
const NAME_FONT_RATIO: f64 = 0.55;
const LOGARITHMIC_CONTRAST: f64 = 190.0;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Fixed, Justification, Label, Orientation};
use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;
use std::time::{Duration, Instant};

use crate::particle_arrangement::{ParticleArrangement, ParticleSpec, Point};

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

#[derive(Clone, Debug, PartialEq)]
pub struct CloudValue {
    pub label: String,
    pub value: f64,
    pub units: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedTag {
    pub id: String,
    pub value: f64,
    pub name_text: String,
    pub value_text: String,
    pub name_font_size: f64,
    pub name_line_count: usize,
    pub value_font_size: f64,
    pub perimeter_radius: f64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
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
        let minimum = values
            .iter()
            .filter(|value| value.value.is_finite())
            .map(|value| value.value)
            .fold(f64::INFINITY, f64::min);
        let maximum = values
            .iter()
            .filter(|value| value.value.is_finite())
            .map(|value| value.value)
            .fold(f64::NEG_INFINITY, f64::max);
        let specs: Vec<_> = placed_tags
            .iter()
            .map(|tag| ParticleSpec {
                id: tag.id.clone(),
                radius: tag.perimeter_radius,
                vertical_priority: if (maximum - minimum).abs() <= f64::EPSILON {
                    0.5
                } else {
                    ((tag.value - minimum) / (maximum - minimum)).clamp(0.0, 1.0)
                },
            })
            .collect();
        let mut animation = self.animation.borrow_mut();
        animation.arrangement.set_targets(&specs);
        let positions: HashMap<_, _> = animation
            .arrangement
            .positions()
            .into_iter()
            .map(|position| (position.id, (position.center, position.radius)))
            .collect();
        animation.tags.clear();

        for tag in placed_tags {
            let tag_box = GtkBox::builder()
                .orientation(Orientation::Vertical)
                .halign(gtk::Align::Center)
                .valign(gtk::Align::Center)
                .build();

            let name = Label::builder()
                .label(escape_markup(&tag.name_text))
                .use_markup(true)
                .wrap(true)
                .justify(Justification::Center)
                .build();
            name.set_text(&tag.name_text);

            let value = Label::builder()
                .use_markup(true)
                .justify(Justification::Center)
                .build();
            value.set_text(&tag.value_text);

            tag_box.append(&name);
            tag_box.append(&value);
            let (center, radius) = positions.get(&tag.id).copied().unwrap_or((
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

fn finite_values(values: &[CloudValue]) -> Option<(f64, f64)> {
    let mut minimum = f64::INFINITY;
    let mut maximum = f64::NEG_INFINITY;

    for value in values {
        if value.value.is_finite() {
            minimum = minimum.min(value.value);
            maximum = maximum.max(value.value);
        }
    }

    (minimum.is_finite() && maximum.is_finite()).then_some((minimum, maximum))
}

fn logarithmic_font_size(value: f64, minimum: f64, maximum: f64) -> f64 {
    if (maximum - minimum).abs() <= f64::EPSILON {
        return (MIN_FONT_SIZE + MAX_FONT_SIZE) / 2.0;
    }

    let normalized = ((value - minimum) / (maximum - minimum)).clamp(0.0, 1.0);
    let contrasted = 1.0
        - (1.0 + LOGARITHMIC_CONTRAST * (1.0 - normalized)).ln()
            / (1.0 + LOGARITHMIC_CONTRAST).ln();
    MIN_FONT_SIZE + contrasted * (MAX_FONT_SIZE - MIN_FONT_SIZE)
}

fn wrap_name(name: &str, max_width: f64, font_size: f64) -> String {
    let maximum_chars = (max_width / (font_size * 0.58)).floor().max(1.0) as usize;
    if name.chars().count() <= maximum_chars {
        return name.to_string();
    }

    let mut lines = Vec::new();
    let mut remaining: Vec<char> = name.chars().collect();
    while !remaining.is_empty() {
        let mut split_at = remaining.len().min(maximum_chars);
        if split_at < remaining.len()
            && remaining[split_at - 1].is_alphanumeric()
            && remaining[split_at].is_alphanumeric()
        {
            while split_at > 1
                && remaining[split_at - 1].is_alphanumeric()
                && remaining[split_at - 1] != ' '
            {
                split_at -= 1;
                if let Some(space) = remaining[..split_at].iter().rposition(|c| *c == ' ') {
                    split_at = space;
                    break;
                }
            }
        }

        let line: String = remaining.drain(..split_at).collect();
        lines.push(line.trim().to_string());
        if let Some(first) = remaining.first()
            && first.is_whitespace()
        {
            remaining.remove(0);
        }
    }

    lines.join("\n")
}

fn tag_geometry(
    value: &CloudValue,
    value_font: f64,
    width: i32,
) -> (String, String, f64, f64, f64, f64, usize) {
    let name_font = value_font * NAME_FONT_RATIO;
    let value_text = format!("{:.0}{}", value.value, value.units);
    let max_text_width = width as f64 - 2.0 * PANEL_PADDING;
    let name_text = wrap_name(&value.label, max_text_width, name_font);
    let name_line_count = name_text.lines().count().max(1);
    let name_width = name_text
        .lines()
        .map(|line| line.chars().count() as f64 * name_font * 0.58)
        .fold(0.0_f64, f64::max)
        .min(max_text_width);
    let value_width = (value_text.chars().count() as f64 * value_font * 0.58).min(max_text_width);
    let tag_width = name_width.max(value_width).max(name_font);
    let tag_height = name_font * 1.25 * name_line_count as f64 + value_font * 1.25;
    let radius = (tag_width * tag_width / 4.0 + tag_height * tag_height / 4.0).sqrt()
        + TAG_PERIMETER_PADDING;
    (
        name_text,
        value_text,
        name_font,
        tag_width,
        tag_height,
        radius,
        name_line_count,
    )
}

pub fn layout_cloud(values: &[CloudValue], width: i32, height: i32) -> Vec<PlacedTag> {
    if values.is_empty() || width <= 0 || height <= 0 {
        return Vec::new();
    }

    let Some((minimum, maximum)) = finite_values(values) else {
        return Vec::new();
    };

    let mut ordered: Vec<&CloudValue> = values
        .iter()
        .filter(|value| value.value.is_finite())
        .collect();
    ordered.sort_by(|left, right| {
        right
            .value
            .total_cmp(&left.value)
            .then_with(|| left.label.cmp(&right.label))
    });

    let mut value_fonts: Vec<f64> = ordered
        .iter()
        .map(|value| logarithmic_font_size(value.value, minimum, maximum))
        .collect();

    let available_area =
        (width as f64 - 2.0 * PANEL_PADDING) * (height as f64 - 2.0 * PANEL_PADDING);
    let mut id_counts = HashMap::<String, usize>::new();
    let ids: Vec<String> = ordered
        .iter()
        .map(|value| {
            let base = format!("{}\0{}", value.label, value.units);
            let count = id_counts.entry(base.clone()).or_default();
            let id = format!("{base}\0{count}");
            *count += 1;
            id
        })
        .collect();

    let targets = loop {
        let circular_area: f64 = ordered
            .iter()
            .zip(&value_fonts)
            .map(|(value, font)| {
                let (_, _, _, _, _, radius, _) = tag_geometry(value, *font, width);
                std::f64::consts::PI * radius * radius
            })
            .sum();
        let lowest_font = value_fonts.iter().copied().fold(f64::INFINITY, f64::min);
        let specs: Vec<_> = ordered
            .iter()
            .zip(value_fonts.iter())
            .zip(&ids)
            .map(|((value, font), id)| {
                let (_, _, _, _, _, radius, _) = tag_geometry(value, *font, width);
                let vertical_priority = if (maximum - minimum).abs() <= f64::EPSILON {
                    0.5
                } else {
                    ((value.value - minimum) / (maximum - minimum)).clamp(0.0, 1.0)
                };
                ParticleSpec {
                    id: id.clone(),
                    radius,
                    vertical_priority,
                }
            })
            .collect();
        let packed = crate::particle_arrangement::layout_targets(&specs, width, height);
        if circular_area <= available_area * CIRCLE_AREA_UTILIZATION
            && let Some(targets) = packed
        {
            break targets;
        }
        if lowest_font <= MIN_DENSE_FONT_SIZE
            && let Some(targets) = packed
        {
            break targets;
        }
        for font in &mut value_fonts {
            *font = (*font * 0.88).max(0.25);
        }
    };

    let mut placed = Vec::with_capacity(ordered.len());
    for (index, ((value, font), target)) in ordered.iter().zip(value_fonts).zip(targets).enumerate()
    {
        let (name_text, value_text, name_font, tag_width, tag_height, radius, name_line_count) =
            tag_geometry(value, font, width);
        placed.push(PlacedTag {
            id: ids[index].clone(),
            value: value.value,
            name_text,
            value_text,
            name_font_size: name_font,
            name_line_count,
            value_font_size: font,
            perimeter_radius: radius,
            x: target.x - tag_width / 2.0,
            y: target.y - tag_height / 2.0,
            width: tag_width,
            height: tag_height,
        });
    }

    placed
}

#[cfg(test)]
mod tests {
    use super::*;

    fn value(label: &str, value: f64) -> CloudValue {
        CloudValue {
            label: label.to_string(),
            value,
            units: "°C".to_string(),
        }
    }

    #[test]
    fn logarithmic_font_sizes_accentuate_high_values() {
        let low = logarithmic_font_size(0.0, 0.0, 100.0);
        let middle = logarithmic_font_size(50.0, 0.0, 100.0);
        let high = logarithmic_font_size(100.0, 0.0, 100.0);

        assert!(low < middle && middle < high);
        assert!(high - middle > middle - low);
        assert_eq!(high, MAX_FONT_SIZE);
        assert_eq!(logarithmic_font_size(50.0, 50.0, 50.0), 26.0);
    }

    #[test]
    fn tag_perimeter_padding_is_reduced_by_fifteen_percent() {
        let (_, _, _, width, height, radius, _) = tag_geometry(&value("sensor", 50.0), 20.0, 360);
        let geometric_radius = (width * width / 4.0 + height * height / 4.0).sqrt();

        assert!((radius - geometric_radius - 10.2).abs() < 1.0e-10);
    }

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
    fn logarithmic_compression_keeps_largest_visible() {
        let low = logarithmic_font_size(10.0, 10.0, 100.0);
        let high = logarithmic_font_size(100.0, 10.0, 100.0);
        assert!(high > low);
        assert_eq!(high, MAX_FONT_SIZE);
    }

    #[test]
    fn layout_is_bounded_and_deterministic() {
        let values = vec![
            value("low", 10.0),
            value("middle", 30.0),
            value("high", 90.0),
        ];
        let first = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let second = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        assert_eq!(first, second);
        assert!(first.iter().all(|tag| {
            tag.x >= 0.0
                && tag.y >= 0.0
                && tag.x + tag.width <= CLOUD_WIDTH as f64
                && tag.y + tag.height <= CLOUD_HEIGHT as f64
        }));
    }

    #[test]
    fn larger_value_is_larger_and_higher() {
        let values = vec![value("low", 10.0), value("high", 90.0)];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let low = tags.iter().find(|tag| tag.value == 10.0).unwrap();
        let high = tags.iter().find(|tag| tag.value == 90.0).unwrap();
        assert!(high.value_font_size > low.value_font_size);
        assert!(high.perimeter_radius > low.perimeter_radius);
        assert!(high.value_font_size > high.name_font_size);
        assert!(
            high.y < low.y,
            "high y={} h={} font={} r={} low y={} h={} font={} r={}",
            high.y,
            high.height,
            high.value_font_size,
            high.perimeter_radius,
            low.y,
            low.height,
            low.value_font_size,
            low.perimeter_radius
        );
    }

    #[test]
    fn circular_perimeters_do_not_overlap() {
        let values = vec![
            value("A", 10.0),
            value("B", 20.0),
            value("C", 30.0),
            value("D", 40.0),
        ];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        for (index, tag) in tags.iter().enumerate() {
            let cx = tag.x + tag.width / 2.0;
            let cy = tag.y + tag.height / 2.0;
            for other in tags.iter().skip(index + 1) {
                let ox = other.x + other.width / 2.0;
                let oy = other.y + other.height / 2.0;
                if (cx - ox).hypot(cy - oy) < tag.perimeter_radius + other.perimeter_radius - 1.0 {
                    eprintln!(
                        "overlap ({cx:.1},{cy:.1}) r={} with ({ox:.1},{oy:.1}) r={} distance={:.1}",
                        tag.perimeter_radius,
                        other.perimeter_radius,
                        (cx - ox).hypot(cy - oy),
                    );
                }
                assert!(
                    (cx - ox).hypot(cy - oy) >= tag.perimeter_radius + other.perimeter_radius - 1.0,
                    "overlap: ({cx:.1},{cy:.1},r={:.1}) vs ({ox:.1},{oy:.1},r={:.1}), distance={:.1}",
                    tag.perimeter_radius,
                    other.perimeter_radius,
                    (cx - ox).hypot(cy - oy),
                );
            }
        }
    }

    #[test]
    fn empty_values_return_empty_layout() {
        assert!(layout_cloud(&[], CLOUD_WIDTH, CLOUD_HEIGHT).is_empty());
    }

    #[test]
    fn long_names_are_wrapped_without_ellipsis_or_data_loss() {
        let name = "long temperature sensor name with several words";
        let values = vec![CloudValue {
            label: name.to_string(),
            value: 75.0,
            units: "°C".to_string(),
        }];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let rendered = tags[0]
            .name_text
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        assert_eq!(rendered, name);
        assert!(!rendered.contains("..."));
    }

    #[test]
    fn dense_layout_returns_every_tag_inside_the_panel() {
        let values: Vec<CloudValue> = (0..20)
            .map(|index| CloudValue {
                label: format!("sensor {index}"),
                value: 20.0 + index as f64,
                units: "°C".to_string(),
            })
            .collect();
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        assert_eq!(tags.len(), values.len());
        assert!(tags.iter().all(|tag| {
            tag.x >= 0.0
                && tag.y >= 0.0
                && tag.x + tag.width <= CLOUD_WIDTH as f64
                && tag.y + tag.height <= CLOUD_HEIGHT as f64
        }));
    }

    #[test]
    fn busy_temperature_cloud_keeps_label_boxes_separate() {
        let values: Vec<CloudValue> = (0..8)
            .map(|index| CloudValue {
                label: format!("Core {index} temperature"),
                value: 40.0 + index as f64 * 3.0,
                units: "°C".to_string(),
            })
            .collect();
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);

        assert_eq!(tags.len(), values.len());
        for (index, tag) in tags.iter().enumerate() {
            assert!(tag.x >= 0.0 && tag.y >= 0.0);
            assert!(tag.x + tag.width <= CLOUD_WIDTH as f64);
            assert!(tag.y + tag.height <= CLOUD_HEIGHT as f64);
            for other in tags.iter().skip(index + 1) {
                let overlaps_horizontally =
                    tag.x < other.x + other.width && other.x < tag.x + tag.width;
                let overlaps_vertically =
                    tag.y < other.y + other.height && other.y < tag.y + tag.height;
                assert!(
                    !(overlaps_horizontally && overlaps_vertically),
                    "label boxes overlap: {} and {}",
                    tag.name_text,
                    other.name_text,
                );
            }
        }
    }

    #[test]
    fn all_equal_values_keep_value_larger_than_name() {
        let values = vec![value("A", 50.0), value("B", 50.0)];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        assert!(
            tags.iter()
                .all(|tag| tag.value_font_size > tag.name_font_size)
        );
    }
}
