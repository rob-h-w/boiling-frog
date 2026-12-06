use super::cloud_model::particle_arrangement::{ParticleSpec, Point, layout_targets};
use std::collections::HashMap;

use crate::typed;
use crate::value_cloud::cloud_model::types::*;

typed! { pub CLOUD_WIDTH: Pixels = 360 }
typed! { pub CLOUD_HEIGHT: Pixels = 240 }

const MIN_CLOUD_DIMENSION: Pixels = CLOUD_WIDTH.min(CLOUD_HEIGHT);

typed! { MIN_FONT_SIZE: Points = 10.0 }
typed! { pub(super) MAX_FONT_SIZE: Points = 42.0 }
typed! { MIN_DENSE_FONT_SIZE: Points = 2.0 }

typed! { PANEL_PADDING: Relative = 12.0/240.0 }
typed! { TAG_PERIMETER_PADDING: Relative = 10.2/240.0 }
typed! { CIRCLE_AREA_UTILIZATION: Relative = 0.9 }
typed! { pub(super) NAME_FONT_RATIO: Relative = 0.55 }
typed! { AVG_CHAR_WIDTH_EM: Relative = 0.58 }
typed! { PX_PER_PT_AT_SCALE_1: Relative = 1.0 }
/// Calibration pixel scale: 1 pt = R px at the calibration font size (R > 1).
const CALIBRATION_PX_PER_PT: Relative = Relative::new(2.0);

/// Text is wrapped once at this fixed reference size, so the line breaks of
/// a particle's name never change as its font size animates. Since all text
/// scales uniformly with the font, the relative layout is static at any
/// scale and only needs to be measured once per particle.
const WRAP_REFERENCE_FONT: Points = Points::new(MAX_FONT_SIZE.get() * NAME_FONT_RATIO.get());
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
    pub name_font_size: Points,
    pub name_line_count: usize,
    pub value_font_size: Points,
    pub perimeter_radius: Fpixels,
    pub x: Fpixels,
    pub y: Fpixels,
    pub width: Fpixels,
    pub height: Fpixels,
}

#[derive(Clone, Debug)]
struct TagGeometry {
    name_text: String,
    value_text: String,
    name_font_size: Points,
    name_line_count: usize,
    width: Fpixels,
    height: Fpixels,
    perimeter_radius: Fpixels,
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

/// Assumes the value range begins at 0.
fn logarithmic_font_size(value: f64, minimum: f64, maximum: f64) -> Points {
    if (maximum - minimum).abs() <= f64::EPSILON {
        return (MIN_FONT_SIZE + MAX_FONT_SIZE) / Relative::new(2.0);
    }

    let normalized = ((value - minimum) / (maximum - minimum)).clamp(0.0, 1.0);
    let contrasted = 1.0
        - (1.0 + LOGARITHMIC_CONTRAST * (1.0 - normalized)).ln()
            / (1.0 + LOGARITHMIC_CONTRAST).ln();
    MIN_FONT_SIZE + (MAX_FONT_SIZE - MIN_FONT_SIZE) * Relative::new(contrasted)
}

fn wrap_name(name: &str, max_width: Fpixels) -> String {
    let maximum_chars = (max_width
        / (WRAP_REFERENCE_FONT.to_fpixels(PX_PER_PT_AT_SCALE_1) * AVG_CHAR_WIDTH_EM))
        .get()
        .floor()
        .max(1.0) as usize;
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

/// Compute the total circular area of all placed tags.
#[allow(dead_code)]
pub(super) fn total_particle_area(tags: &[PlacedTag]) -> Spixels {
    tags.iter()
        .map(|tag| {
            (tag.perimeter_radius * tag.perimeter_radius) * Relative::new(std::f64::consts::PI)
        })
        .fold(Spixels::ZERO, |area, next| area + next)
}

pub(super) fn format_value(value: f64, units: &str) -> String {
    if units == "°C" {
        format!("{value:.1}{units}")
    } else {
        format!("{value:.0}{units}")
    }
}

fn tag_geometry(
    value: &CloudValue,
    value_font: Points,
    width: Pixels,
    px_per_pt: Relative,
) -> TagGeometry {
    let name_font_points = value_font * NAME_FONT_RATIO;
    let name_font_size = name_font_points;
    let value_font_size = value_font;
    let value_text = format_value(value.value, &value.units);
    let max_text_width =
        width.to_fpixels() - Relative::new(2.0) * PANEL_PADDING * MIN_CLOUD_DIMENSION;
    let name_text = wrap_name(&value.label, max_text_width);
    let name_line_count = name_text.lines().count().max(1);
    let name_font_pixels = name_font_size.to_fpixels(px_per_pt);
    let value_font_pixels = value_font_size.to_fpixels(px_per_pt);
    let name_width = name_text
        .lines()
        .map(|line| {
            name_font_pixels * Relative::new(line.chars().count() as f64) * AVG_CHAR_WIDTH_EM
        })
        .fold(Fpixels::ZERO, Fpixels::max)
        .min(max_text_width);
    let value_width =
        (value_font_pixels * Relative::new(value_text.chars().count() as f64) * AVG_CHAR_WIDTH_EM)
            .min(max_text_width);
    let width = name_width.max(value_width).max(name_font_pixels);
    // TODO Understand and control these hard coded magic values.
    let line_height = Relative::new(1.25);
    let height = name_font_pixels * line_height * Relative::new(name_line_count as f64)
        + value_font_pixels * line_height;
    let perimeter_radius =
        Fpixels::sqrt_area((width * width + height * height) * Relative::new(0.25))
            + TAG_PERIMETER_PADDING * MIN_CLOUD_DIMENSION;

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

/// Compute the circular perimeter area of a particle geometry at `font_size`.
fn geometry_area(
    value: &CloudValue,
    font_size: Points,
    width: Pixels,
    px_per_pt: Relative,
) -> Spixels {
    let geometry = tag_geometry(value, font_size, width, px_per_pt);
    (geometry.perimeter_radius * geometry.perimeter_radius) * Relative::new(std::f64::consts::PI)
}

/// Calibrate the fixed font size `P` (1 pt = `CALIBRATION_PX_PER_PT` px, R > 1)
/// such that, when all particles are geometry-rendered at `P`, the particle with
/// the smallest geometry area has area >= `CIRCLE_AREA_UTILIZATION` x panel area.
fn calibration_font_size(values: &[CloudValue], panel_area: Spixels) -> Points {
    if values.is_empty() {
        return MIN_FONT_SIZE;
    }
    let target = panel_area * CIRCLE_AREA_UTILIZATION;
    let mut lo = MIN_FONT_SIZE;
    let mut hi = Points::new(400.0);
    // Smallest geometry area grows monotonically with P; find the minimal P.
    for _ in 0..40 {
        let mid = lo + (hi - lo) * Relative::new(0.5);
        let min_area = values
            .iter()
            .map(|value| geometry_area(value, mid, CLOUD_WIDTH, CALIBRATION_PX_PER_PT))
            .fold(Spixels::new(f64::INFINITY), |area, next| {
                Spixels::new(area.get().min(next.get()))
            });
        if min_area >= target {
            hi = mid;
        } else {
            lo = mid;
        }
    }
    (lo + (hi - lo) * Relative::new(0.5)).max(MIN_FONT_SIZE)
}

pub fn layout_cloud(values: &[CloudValue], width: Pixels, height: Pixels) -> Vec<PlacedTag> {
    if values.is_empty() || width <= Pixels::ZERO || height <= Pixels::ZERO {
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

    let mut value_fonts: Vec<Points> = ordered
        .iter()
        .map(|value| logarithmic_font_size(value.value, minimum, maximum))
        .collect();

    let available_width =
        width.to_fpixels() - Relative::new(2.0) * PANEL_PADDING * MIN_CLOUD_DIMENSION;
    let available_height =
        height.to_fpixels() - Relative::new(2.0) * PANEL_PADDING * MIN_CLOUD_DIMENSION;
    let available_area = available_width * available_height;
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

    // Calibrate the fixed font size P and measure geometry radii at P.
    let panel_area = width.to_fpixels() * height.to_fpixels();
    let calibration_font = calibration_font_size(values, panel_area);
    let geometry_radii: Vec<Fpixels> = ordered
        .iter()
        .map(|value| {
            tag_geometry(value, calibration_font, width, CALIBRATION_PX_PER_PT).perimeter_radius
        })
        .collect();

    // Proportional factor fᵢ = |valueᵢ|² / max(|values|)² ∈ [0, 1].
    // For the all-zero case this factor is not used (Step 3 fallback handles it).
    let max_abs = ordered.iter().map(|v| v.value.abs()).fold(0.0, f64::max);
    let mut proportional_radii: Vec<Fpixels> = ordered
        .iter()
        .zip(&geometry_radii)
        .map(|(value, radius)| {
            if max_abs > 0.0 {
                *radius * Relative::new((value.value.abs() / max_abs).powi(2))
            } else {
                *radius
            }
        })
        .collect();

    // Packed radii: scale proportional radii by k so total packed area =
    // CIRCLE_AREA_UTILIZATION × panel area. k ∈ [0, 1] by calibration.
    let target_area = panel_area * CIRCLE_AREA_UTILIZATION;
    let total_proportional_area = proportional_radii
        .iter()
        .map(|radius| (*radius * *radius) * Relative::new(std::f64::consts::PI))
        .fold(Spixels::ZERO, |area, next| area + next);
    let k = if total_proportional_area > Spixels::ZERO {
        (target_area / total_proportional_area).get().sqrt()
    } else {
        0.0
    };
    let mut packed_radii: Vec<Fpixels> = proportional_radii
        .iter()
        .map(|radius| *radius * Relative::new(k))
        .collect();
    if max_abs == 0.0 || total_proportional_area <= Spixels::ZERO {
        // All-zero fallback: equal radius so total packed area is preserved.
        let n = ordered.len().max(1) as f64;
        let equal = Fpixels::sqrt_area(target_area / Relative::new(n * std::f64::consts::PI));
        for radius in &mut packed_radii {
            *radius = equal;
        }
    }

    // If any font is already below MIN_DENSE_FONT_SIZE after initial
    // proportional scaling, skip the packing loop and fall back to dense
    // layout (all tags placed with minimum font).
    let lowest_initial_font = value_fonts.iter().copied().fold(MAX_FONT_SIZE, Points::min);
    let (targets, geometries) = if lowest_initial_font <= MIN_DENSE_FONT_SIZE {
        // Dense fallback: use minimum font for all tags.
        let geometries: Vec<_> = ordered
            .iter()
            .zip(&packed_radii)
            .map(|(value, radius)| {
                let mut geometry =
                    tag_geometry(value, MIN_DENSE_FONT_SIZE, width, PX_PER_PT_AT_SCALE_1);
                geometry.perimeter_radius = *radius;
                geometry
            })
            .collect();
        let specs: Vec<_> = geometries
            .iter()
            .zip(&ids)
            .map(|(geometry, id)| ParticleSpec {
                id: id.clone(),
                radius: geometry.perimeter_radius,
            })
            .collect();
        let packed = layout_targets(&specs, width, height);
        match packed {
            Some(targets) => (targets, geometries),
            None => {
                // Absolute fallback: place tags at center with min font.
                let cx = width.to_fpixels() / Relative::new(2.0);
                let cy = height.to_fpixels() / Relative::new(2.0);
                let geometries: Vec<_> = ordered
                    .iter()
                    .zip(&packed_radii)
                    .map(|(value, radius)| {
                        let mut geometry =
                            tag_geometry(value, MIN_DENSE_FONT_SIZE, width, PX_PER_PT_AT_SCALE_1);
                        geometry.perimeter_radius = *radius;
                        geometry
                    })
                    .collect();
                (
                    std::iter::repeat_n(Point { x: cx, y: cy }, geometries.len()).collect(),
                    geometries,
                )
            }
        }
    } else {
        // Normal path: pack with proportional radii, shrinking if needed.
        let (targets, geometries) = loop {
            let geometries: Vec<_> = ordered
                .iter()
                .zip(&value_fonts)
                .zip(&packed_radii)
                .map(|((value, font), radius)| {
                    let mut geometry = tag_geometry(value, *font, width, PX_PER_PT_AT_SCALE_1);
                    geometry.perimeter_radius = *radius;
                    geometry
                })
                .collect();
            let circular_area: Spixels = geometries
                .iter()
                .map(|geometry| {
                    (geometry.perimeter_radius * geometry.perimeter_radius)
                        * Relative::new(std::f64::consts::PI)
                })
                .fold(Spixels::ZERO, |area, next| area + next);
            let lowest_font = value_fonts.iter().copied().fold(MAX_FONT_SIZE, Points::min);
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
                // Clamp fonts to MIN_DENSE_FONT_SIZE before breaking.
                for font in &mut value_fonts {
                    *font = (*font * Relative::new(0.88)).max(MIN_DENSE_FONT_SIZE);
                }
                break (targets, geometries);
            }
            // Scale all radii down uniformly and retry.
            for radius in packed_radii.iter_mut() {
                *radius = *radius * Relative::new(0.88);
            }
            for font in &mut value_fonts {
                *font = (*font * Relative::new(0.88)).max(Points::new(0.25));
            }
        };
        (targets, geometries)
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
                x: target.x - geometry.width * Relative::new(0.5),
                y: target.y - geometry.height * Relative::new(0.5),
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
        assert_eq!(logarithmic_font_size(50.0, 50.0, 50.0), Points::new(26.0));
    }

    #[test]
    fn tag_perimeter_padding_is_reduced_by_fifteen_percent() {
        let geometry = tag_geometry(
            &value("sensor", 50.0),
            Points::new(20.0),
            Pixels::new(360),
            PX_PER_PT_AT_SCALE_1,
        );
        let geometric_radius = Fpixels::sqrt_area(
            (geometry.width * geometry.width + geometry.height * geometry.height)
                * Relative::new(0.25),
        );

        assert!((geometry.perimeter_radius.get() - geometric_radius.get() - 10.2).abs() < 1.0e-10);
    }

    #[test]
    fn temperature_interpolation_is_visible_to_one_decimal_place() {
        let geometry = tag_geometry(
            &value("sensor", 40.1),
            Points::new(20.0),
            CLOUD_WIDTH,
            PX_PER_PT_AT_SCALE_1,
        );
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
            tag.x >= Fpixels::ZERO
                && tag.y >= Fpixels::ZERO
                && tag.x + tag.width <= CLOUD_WIDTH.to_fpixels()
                && tag.y + tag.height <= CLOUD_HEIGHT.to_fpixels()
        }));
    }

    #[test]
    fn larger_value_is_larger() {
        let values = vec![value("low", 10.0), value("high", 90.0)];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let low = tags.iter().find(|tag| tag.value == 10.0).unwrap();
        let high = tags.iter().find(|tag| tag.value == 90.0).unwrap();
        assert!(high.value_font_size > low.value_font_size);
        assert!(high.perimeter_radius > low.perimeter_radius);
        assert!(high.value_font_size > high.name_font_size);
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
            let cx = tag.x + tag.width * Relative::new(0.5);
            let cy = tag.y + tag.height * Relative::new(0.5);
            for other in tags.iter().skip(index + 1) {
                let ox = other.x + other.width * Relative::new(0.5);
                let oy = other.y + other.height * Relative::new(0.5);
                let minimum_distance =
                    tag.perimeter_radius + other.perimeter_radius - Fpixels::new(1.0);
                assert!(
                    (cx - ox).hypot(cy - oy) >= minimum_distance,
                    "overlap: ({cx:.1},{cy:.1},r={:.1}) vs ({ox:.1},{oy:.1},r={:.1}), distance={:.1}",
                    tag.perimeter_radius.get(),
                    other.perimeter_radius.get(),
                    (cx - ox).hypot(cy - oy).get(),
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
            wrap_name(
                label,
                CLOUD_WIDTH.to_fpixels() - Relative::new(2.0) * PANEL_PADDING * MIN_CLOUD_DIMENSION,
            )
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
            tag.x >= Fpixels::ZERO
                && tag.y >= Fpixels::ZERO
                && tag.x + tag.width <= CLOUD_WIDTH.to_fpixels()
                && tag.y + tag.height <= CLOUD_HEIGHT.to_fpixels()
        }));
    }

    #[test]
    fn busy_temperature_cloud_keeps_particles_separate() {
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
            assert!(tag.x >= Fpixels::ZERO && tag.y >= Fpixels::ZERO);
            assert!(tag.x + tag.width <= CLOUD_WIDTH.to_fpixels());
            assert!(tag.y + tag.height <= CLOUD_HEIGHT.to_fpixels());
            for other in tags.iter().skip(index + 1) {
                let cx = tag.x + tag.width * Relative::new(0.5);
                let cy = tag.y + tag.height * Relative::new(0.5);
                let ox = other.x + other.width * Relative::new(0.5);
                let oy = other.y + other.height * Relative::new(0.5);
                let minimum_distance =
                    tag.perimeter_radius + other.perimeter_radius - Fpixels::new(1.0);
                assert!(
                    (cx - ox).hypot(cy - oy) >= minimum_distance,
                    "particle circles overlap: {} and {}",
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

    #[test]
    fn measures_actual_area_fraction() {
        // Establish a baseline: how much of the available area do particles
        // actually occupy with the current layout algorithm?
        let values: Vec<CloudValue> = (0..10)
            .map(|index| CloudValue {
                label: format!("sensor {index}"),
                value: 20.0 + index as f64 * 8.0,
                units: "°C".to_string(),
            })
            .collect();
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);

        let available_width =
            CLOUD_WIDTH.to_fpixels() - Relative::new(2.0) * PANEL_PADDING * MIN_CLOUD_DIMENSION;
        let available_height =
            CLOUD_HEIGHT.to_fpixels() - Relative::new(2.0) * PANEL_PADDING * MIN_CLOUD_DIMENSION;
        let available_area = available_width * available_height;

        let total_particle_area = total_particle_area(&tags);

        let fraction = total_particle_area.get() / available_area.get();
        println!(
            "Area fraction: {:.4} (target: {:.4}), particles: {}, available: {:.0}",
            fraction,
            CIRCLE_AREA_UTILIZATION.get(),
            tags.len(),
            available_area.get()
        );
        assert!(fraction > 0.0, "particles must occupy some area");
        assert!(
            fraction <= CIRCLE_AREA_UTILIZATION.get(),
            "area fraction {:.4} exceeds utilization {:.4}",
            fraction,
            CIRCLE_AREA_UTILIZATION.get()
        );
    }

    #[test]
    fn target_area_matches_utilization_constant() {
        // Verify the target area formula: available_area × CIRCLE_AREA_UTILIZATION.
        let available_width =
            CLOUD_WIDTH.to_fpixels() - Relative::new(2.0) * PANEL_PADDING * MIN_CLOUD_DIMENSION;
        let available_height =
            CLOUD_HEIGHT.to_fpixels() - Relative::new(2.0) * PANEL_PADDING * MIN_CLOUD_DIMENSION;
        let available_area = available_width * available_height;
        let expected_target = available_area * CIRCLE_AREA_UTILIZATION;

        // The target area should be 90% of the available area.
        assert!(
            (expected_target.get() - 65318.4).abs() < 1.0,
            "expected ~65318.4, got {:.1}",
            expected_target.get()
        );
    }

    #[test]
    fn total_particle_area_computes_correct_sum() {
        // Verify the helper computes π × r² for each tag and sums correctly.
        let tags = vec![
            PlacedTag {
                id: "a".to_string(),
                value: 0.0,
                name_text: "a".to_string(),
                value_text: "0".to_string(),
                name_font_size: Points::new(12.0),
                name_line_count: 1,
                value_font_size: Points::new(12.0),
                perimeter_radius: Fpixels::new(10.0),
                x: Fpixels::ZERO,
                y: Fpixels::ZERO,
                width: Fpixels::new(20.0),
                height: Fpixels::new(20.0),
            },
            PlacedTag {
                id: "b".to_string(),
                value: 0.0,
                name_text: "b".to_string(),
                value_text: "0".to_string(),
                name_font_size: Points::new(12.0),
                name_line_count: 1,
                value_font_size: Points::new(12.0),
                perimeter_radius: Fpixels::new(20.0),
                x: Fpixels::new(50.0),
                y: Fpixels::new(50.0),
                width: Fpixels::new(40.0),
                height: Fpixels::new(40.0),
            },
        ];
        let expected = (Relative::new(std::f64::consts::PI)
            * (Fpixels::new(10.0) * Fpixels::new(10.0))
            + Relative::new(std::f64::consts::PI) * (Fpixels::new(20.0) * Fpixels::new(20.0)))
        .get();
        let actual = total_particle_area(&tags).get();
        assert!(
            (actual - expected).abs() < 1.0e-10,
            "expected {:.6}, got {:.6}",
            expected,
            actual
        );
    }
}
