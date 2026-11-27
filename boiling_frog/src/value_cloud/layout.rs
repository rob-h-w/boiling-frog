use std::collections::HashMap;

use crate::particle_arrangement::{ParticleSpec, layout_targets};

pub const CLOUD_WIDTH: i32 = 360;
pub const CLOUD_HEIGHT: i32 = 240;

const MIN_FONT_SIZE: f64 = 10.0;
const MAX_FONT_SIZE: f64 = 42.0;
const PANEL_PADDING: f64 = 12.0;
const TAG_PERIMETER_PADDING: f64 = 10.2;
const CIRCLE_AREA_UTILIZATION: f64 = 0.9;
const MIN_DENSE_FONT_SIZE: f64 = 2.0;
pub(super) const NAME_FONT_RATIO: f64 = 0.55;
/// Text is wrapped once at this fixed reference size, so the line breaks of
/// a particle's name never change as its font size animates. Since all text
/// scales uniformly with the font, the relative layout is static at any
/// scale and only needs to be measured once per particle.
const WRAP_REFERENCE_FONT: f64 = MAX_FONT_SIZE * NAME_FONT_RATIO;
const LOGARITHMIC_CONTRAST: f64 = 190.0;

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

#[derive(Clone, Debug)]
struct TagGeometry {
    name_text: String,
    value_text: String,
    name_font_size: f64,
    name_line_count: usize,
    width: f64,
    height: f64,
    perimeter_radius: f64,
}

pub(super) fn finite_value_range(values: &[CloudValue]) -> Option<(f64, f64)> {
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

fn wrap_name(name: &str, max_width: f64) -> String {
    let maximum_chars = (max_width / (WRAP_REFERENCE_FONT * 0.58)).floor().max(1.0) as usize;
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

pub(super) fn format_value(value: f64, units: &str) -> String {
    if units == "°C" {
        format!("{value:.1}{units}")
    } else {
        format!("{value:.0}{units}")
    }
}

fn tag_geometry(value: &CloudValue, value_font: f64, width: i32) -> TagGeometry {
    let name_font_size = value_font * NAME_FONT_RATIO;
    let value_text = format_value(value.value, &value.units);
    let max_text_width = width as f64 - 2.0 * PANEL_PADDING;
    let name_text = wrap_name(&value.label, max_text_width);
    let name_line_count = name_text.lines().count().max(1);
    let name_width = name_text
        .lines()
        .map(|line| line.chars().count() as f64 * name_font_size * 0.58)
        .fold(0.0_f64, f64::max)
        .min(max_text_width);
    let value_width = (value_text.chars().count() as f64 * value_font * 0.58).min(max_text_width);
    let width = name_width.max(value_width).max(name_font_size);
    let height = name_font_size * 1.25 * name_line_count as f64 + value_font * 1.25;
    let perimeter_radius =
        (width * width / 4.0 + height * height / 4.0).sqrt() + TAG_PERIMETER_PADDING;

    TagGeometry {
        name_text,
        value_text,
        name_font_size,
        name_line_count,
        width,
        height,
        perimeter_radius,
    }
}

pub fn layout_cloud(values: &[CloudValue], width: i32, height: i32) -> Vec<PlacedTag> {
    if values.is_empty() || width <= 0 || height <= 0 {
        return Vec::new();
    }

    let Some((minimum, maximum)) = finite_value_range(values) else {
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

    let (targets, geometries) = loop {
        let geometries: Vec<_> = ordered
            .iter()
            .zip(&value_fonts)
            .map(|(value, font)| tag_geometry(value, *font, width))
            .collect();
        let circular_area: f64 = geometries
            .iter()
            .map(|geometry| std::f64::consts::PI * geometry.perimeter_radius.powi(2))
            .sum();
        let lowest_font = value_fonts.iter().copied().fold(f64::INFINITY, f64::min);
        let specs: Vec<_> = geometries
            .iter()
            .zip(&ordered)
            .zip(&ids)
            .map(|((geometry, _value), id)| ParticleSpec {
                id: id.clone(),
                radius: geometry.perimeter_radius,
            })
            .collect();
        let packed = layout_targets(&specs, width, height);
        if circular_area <= available_area * CIRCLE_AREA_UTILIZATION
            && let Some(targets) = packed
        {
            break (targets, geometries);
        }
        if lowest_font <= MIN_DENSE_FONT_SIZE
            && let Some(targets) = packed
        {
            break (targets, geometries);
        }
        for font in &mut value_fonts {
            *font = (*font * 0.88).max(0.25);
        }
    };

    ordered
        .into_iter()
        .zip(value_fonts)
        .zip(geometries)
        .zip(targets)
        .zip(ids)
        .map(
            |((((value, value_font), geometry), target), id)| PlacedTag {
                id,
                value: value.value,
                name_text: geometry.name_text,
                value_text: geometry.value_text,
                name_font_size: geometry.name_font_size,
                name_line_count: geometry.name_line_count,
                value_font_size: value_font,
                perimeter_radius: geometry.perimeter_radius,
                x: target.x - geometry.width / 2.0,
                y: target.y - geometry.height / 2.0,
                width: geometry.width,
                height: geometry.height,
            },
        )
        .collect()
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
        let geometry = tag_geometry(&value("sensor", 50.0), 20.0, 360);
        let geometric_radius =
            (geometry.width.powi(2) / 4.0 + geometry.height.powi(2) / 4.0).sqrt();

        assert!((geometry.perimeter_radius - geometric_radius - 10.2).abs() < 1.0e-10);
    }

    #[test]
    fn temperature_interpolation_is_visible_to_one_decimal_place() {
        let geometry = tag_geometry(&value("sensor", 40.1), 20.0, CLOUD_WIDTH);
        assert_eq!(geometry.value_text, "40.1°C");
    }

    #[test]
    fn fan_interpolation_is_rounded_to_whole_rpm_for_display() {
        assert_eq!(format_value(1200.4, "RPM"), "1200RPM");
        assert_eq!(format_value(1200.6, "RPM"), "1201RPM");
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
        assert!(high.y < low.y);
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
    fn wrapped_name_is_fixed_at_the_reference_font_regardless_of_value() {
        let label = "alpha beta gamma delta epsilon zeta eta theta iota";
        // The same label must wrap identically no matter what font size its
        // value implies.
        let low = layout_cloud(
            &[
                CloudValue {
                    label: label.to_string(),
                    value: 20.0,
                    units: "°C".to_string(),
                },
                CloudValue {
                    label: "Y".to_string(),
                    value: 21.0,
                    units: "°C".to_string(),
                },
            ],
            CLOUD_WIDTH,
            CLOUD_HEIGHT,
        );
        let high = layout_cloud(
            &[
                CloudValue {
                    label: label.to_string(),
                    value: 95.0,
                    units: "°C".to_string(),
                },
                CloudValue {
                    label: "Y".to_string(),
                    value: 20.0,
                    units: "°C".to_string(),
                },
            ],
            CLOUD_WIDTH,
            CLOUD_HEIGHT,
        );
        let low_name = low
            .iter()
            .find(|t| t.name_text.contains("alpha"))
            .unwrap()
            .name_text
            .clone();
        let high_name = high
            .iter()
            .find(|t| t.name_text.contains("alpha"))
            .unwrap()
            .name_text
            .clone();
        assert_eq!(
            low_name, high_name,
            "wrapping changed with value-driven font size"
        );
        assert_eq!(
            low_name,
            wrap_name(label, CLOUD_WIDTH as f64 - 2.0 * PANEL_PADDING)
        );
    }

    #[test]
    fn empty_values_return_empty_layout() {
        assert!(layout_cloud(&[], CLOUD_WIDTH, CLOUD_HEIGHT).is_empty());
    }

    #[test]
    fn long_names_are_wrapped_without_ellipsis_or_data_loss() {
        let name = "long temperature sensor name with several words";
        let tags = layout_cloud(
            &[CloudValue {
                label: name.to_string(),
                value: 75.0,
                units: "°C".to_string(),
            }],
            CLOUD_WIDTH,
            CLOUD_HEIGHT,
        );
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
        let tags = layout_cloud(
            &[value("A", 50.0), value("B", 50.0)],
            CLOUD_WIDTH,
            CLOUD_HEIGHT,
        );
        assert!(
            tags.iter()
                .all(|tag| tag.value_font_size > tag.name_font_size)
        );
    }
}
