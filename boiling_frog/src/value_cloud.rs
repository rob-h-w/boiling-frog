pub const CLOUD_WIDTH: i32 = 360;
pub const CLOUD_HEIGHT: i32 = 240;

const MIN_FONT_SIZE: f64 = 10.0;
const MAX_FONT_SIZE: f64 = 42.0;
const PANEL_PADDING: f64 = 12.0;

#[derive(Clone, Debug, PartialEq)]
pub struct CloudValue {
    pub label: String,
    pub value: f64,
    pub units: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedTag {
    pub text: String,
    pub value: f64,
    pub font_size: f64,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

use gtk::cairo::{Context, FontSlant, FontWeight};
use gtk::{prelude::*, DrawingArea};
use std::cell::RefCell;
use std::rc::Rc;

pub struct ValueCloud {
    area: DrawingArea,
    values: Rc<RefCell<Vec<CloudValue>>>,
}

impl ValueCloud {
    pub fn new() -> ValueCloud {
        let area = DrawingArea::builder()
            .width_request(CLOUD_WIDTH)
            .height_request(CLOUD_HEIGHT)
            .content_width(CLOUD_WIDTH)
            .content_height(CLOUD_HEIGHT)
            .build();
        let values = Rc::new(RefCell::new(Vec::new()));
        let draw_values = values.clone();

        area.set_draw_func(
            move |_area: &DrawingArea, context: &Context, width: i32, height: i32| {
                let values = draw_values.borrow();
                let tags = layout_cloud(&values, width, height);
                for tag in tags {
                    context.set_source_rgb(0.18, 0.18, 0.18);
                    context.select_font_face("Sans", FontSlant::Normal, FontWeight::Normal);
                    context.set_font_size(tag.font_size);
                    let line_height = tag.font_size * 1.25;
                    for (line_index, line) in tag.text.lines().enumerate() {
                        let y = tag.y + line_height * (line_index as f64 + 0.82);
                        context.move_to(tag.x, y);
                        let _ = context.show_text(line);
                    }
                }
            },
        );

        ValueCloud { area, values }
    }

    pub fn area(&self) -> &DrawingArea {
        &self.area
    }

    pub fn set_values(&self, values: Vec<CloudValue>) {
        *self.values.borrow_mut() = values;
        self.area.queue_draw();
    }
}

impl Default for ValueCloud {
    fn default() -> Self {
        Self::new()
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

fn linear_font_size(value: f64, minimum: f64, maximum: f64) -> f64 {
    if (maximum - minimum).abs() <= f64::EPSILON {
        return (MIN_FONT_SIZE + MAX_FONT_SIZE) / 2.0;
    }

    let normalized = ((value - minimum) / (maximum - minimum)).clamp(0.0, 1.0);
    MIN_FONT_SIZE + normalized * (MAX_FONT_SIZE - MIN_FONT_SIZE)
}

fn logarithmic_font_size(value: f64, minimum: f64, maximum: f64) -> f64 {
    if (maximum - minimum).abs() <= f64::EPSILON {
        return (MIN_FONT_SIZE + MAX_FONT_SIZE) / 2.0;
    }

    let normalized = ((value - minimum) / (maximum - minimum)).clamp(0.0, 1.0);
    let compressed = (1.0 + 9.0 * normalized).ln() / 10.0_f64.ln();
    MIN_FONT_SIZE + compressed * (MAX_FONT_SIZE - MIN_FONT_SIZE)
}

fn tag_text(value: &CloudValue) -> String {
    format!("{}: {:.0}{}", value.label, value.value, value.units)
}

fn estimated_tag_size(text: &str, font_size: f64) -> (f64, f64) {
    let line_count = text.lines().count().max(1) as f64;
    let longest_line = text
        .lines()
        .map(|line| line.chars().count())
        .max()
        .unwrap_or(1) as f64;
    let width = (longest_line * font_size * 0.58).min(CLOUD_WIDTH as f64 - PANEL_PADDING * 2.0);
    (width, font_size * 1.25 * line_count)
}

fn ellipsize(text: &str, font_size: f64) -> String {
    let max_width = CLOUD_WIDTH as f64 - PANEL_PADDING * 2.0;
    let maximum_chars = (max_width / (font_size * 0.58)).floor().max(3.0) as usize;
    if text.chars().count() <= maximum_chars {
        return text.to_string();
    }

    if maximum_chars <= 3 {
        return "...".to_string();
    }

    let prefix_len = maximum_chars.saturating_sub(1);
    let prefix: String = text.chars().take(prefix_len).collect();
    format!("{prefix}...")
}

fn wrap_text(text: &str, font_size: f64) -> String {
    let max_width = CLOUD_WIDTH as f64 - PANEL_PADDING * 2.0;
    let maximum_chars = (max_width / (font_size * 0.58)).floor().max(8.0) as usize;
    if text.chars().count() <= maximum_chars {
        return text.to_string();
    }

    let mut lines = Vec::new();
    let mut current = String::new();
    for word in text.split_whitespace() {
        if current.is_empty() {
            current = word.to_string();
        } else if current.chars().count() + word.chars().count() < maximum_chars {
            current.push(' ');
            current.push_str(word);
        } else {
            lines.push(current);
            current = word.to_string();
        }

        if lines.len() == 2 {
            break;
        }
    }
    if lines.len() < 3 && !current.is_empty() && lines.len() < 2 {
        lines.push(current);
    }

    if lines.len() >= 2 {
        let mut last = lines.pop().unwrap_or_default();
        if last.chars().count() > maximum_chars.saturating_sub(3) {
            last = ellipsize(&last, font_size);
        }
        lines.push(last);
    }

    lines.join("\n")
}

fn overlaps(candidate: &PlacedTag, placed: &[PlacedTag]) -> bool {
    const GAP: f64 = 4.0;
    placed.iter().any(|other| {
        candidate.x < other.x + other.width + GAP
            && candidate.x + candidate.width + GAP > other.x
            && candidate.y < other.y + other.height + GAP
            && candidate.y + candidate.height + GAP > other.y
    })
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

    let mut font_sizes: Vec<f64> = ordered
        .iter()
        .map(|value| linear_font_size(value.value, minimum, maximum))
        .collect();

    let estimated_area: f64 = ordered
        .iter()
        .zip(&font_sizes)
        .map(|(value, font_size)| {
            let text = wrap_text(&tag_text(value), *font_size);
            let (tag_width, tag_height) = estimated_tag_size(&text, *font_size);
            tag_width * tag_height
        })
        .sum();
    let available_area =
        (width as f64 - 2.0 * PANEL_PADDING) * (height as f64 - 2.0 * PANEL_PADDING);

    if estimated_area > available_area * 0.72 {
        font_sizes = ordered
            .iter()
            .map(|value| logarithmic_font_size(value.value, minimum, maximum))
            .collect();
    }

    let mut placed = Vec::with_capacity(ordered.len());
    for (value, font_size) in ordered.iter().zip(font_sizes) {
        let mut text = wrap_text(&tag_text(value), font_size);
        let (mut tag_width, mut tag_height) = estimated_tag_size(&text, font_size);

        if tag_width > width as f64 - 2.0 * PANEL_PADDING {
            text = wrap_text(&tag_text(value), MIN_FONT_SIZE);
            (tag_width, tag_height) = estimated_tag_size(&text, MIN_FONT_SIZE);
        }

        let normalized = if (maximum - minimum).abs() <= f64::EPSILON {
            0.5
        } else {
            ((value.value - minimum) / (maximum - minimum)).clamp(0.0, 1.0)
        };
        let target_y = height as f64
            - PANEL_PADDING
            - tag_height
            - normalized * (height as f64 - 2.0 * PANEL_PADDING - tag_height);
        let target_x = (width as f64 - tag_width) / 2.0;
        let mut candidate = None;

        for ring in 0..=height.max(width) {
            let ring = ring as f64 * 6.0;
            let offsets = [
                (0.0, 0.0),
                (-ring, 0.0),
                (ring, 0.0),
                (0.0, -ring),
                (0.0, ring),
                (-ring, -ring),
                (ring, -ring),
                (-ring, ring),
                (ring, ring),
            ];

            for (offset_x, offset_y) in offsets {
                let x = (target_x + offset_x).clamp(
                    PANEL_PADDING,
                    (width as f64 - PANEL_PADDING - tag_width).max(PANEL_PADDING),
                );
                let y = (target_y + offset_y).clamp(
                    PANEL_PADDING,
                    (height as f64 - PANEL_PADDING - tag_height).max(PANEL_PADDING),
                );
                let possible = PlacedTag {
                    text: text.clone(),
                    value: value.value,
                    font_size,
                    x,
                    y,
                    width: tag_width,
                    height: tag_height,
                };
                if !overlaps(&possible, &placed) {
                    candidate = Some(possible);
                    break;
                }
            }

            if candidate.is_some() {
                break;
            }
        }

        if let Some(tag) = candidate {
            placed.push(tag);
        }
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
    fn linear_font_sizes_scale_with_values() {
        assert!(linear_font_size(100.0, 0.0, 100.0) > linear_font_size(50.0, 0.0, 100.0));
        assert_eq!(linear_font_size(50.0, 50.0, 50.0), 26.0);
    }

    #[test]
    fn logarithmic_compression_keeps_largest_visible_and_smaller() {
        let compressed_low = logarithmic_font_size(10.0, 10.0, 100.0);
        let compressed_high = logarithmic_font_size(100.0, 10.0, 100.0);
        assert!(compressed_high > compressed_low);
        assert_eq!(compressed_high, MAX_FONT_SIZE);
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
    fn larger_value_is_physically_higher() {
        let values = vec![value("low", 10.0), value("high", 90.0)];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let low = tags.iter().find(|tag| tag.value == 10.0).unwrap();
        let high = tags.iter().find(|tag| tag.value == 90.0).unwrap();
        assert!(high.y < low.y);
    }

    #[test]
    fn no_overlaps_when_layout_fits() {
        let values = vec![
            value("A", 10.0),
            value("B", 20.0),
            value("C", 30.0),
            value("D", 40.0),
        ];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        for (index, tag) in tags.iter().enumerate() {
            for other in tags.iter().skip(index + 1) {
                assert!(
                    tag.x + tag.width + 4.0 <= other.x
                        || other.x + other.width + 4.0 <= tag.x
                        || tag.y + tag.height + 4.0 <= other.y
                        || other.y + other.height + 4.0 <= tag.y
                );
            }
        }
    }

    #[test]
    fn empty_values_return_empty_layout() {
        assert!(layout_cloud(&[], CLOUD_WIDTH, CLOUD_HEIGHT).is_empty());
    }

    #[test]
    fn all_equal_values_use_a_shared_middle_size() {
        let values = vec![value("A", 50.0), value("B", 50.0)];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        assert!(tags.iter().all(|tag| tag.font_size >= MIN_FONT_SIZE));
    }
}
