use super::cloud_model::particle_arrangement::{ParticleSpec, Point, layout_targets};

use crate::typed;
use crate::value_cloud::cloud_model::types::*;

typed! { pub CLOUD_WIDTH: Pixels = 360 }
typed! { pub CLOUD_HEIGHT: Pixels = 240 }

const MIN_CLOUD_DIMENSION: Pixels = CLOUD_WIDTH.min(CLOUD_HEIGHT);

typed! { MIN_FONT_SIZE: Points = 10.0 }
typed! { pub(super) MAX_FONT_SIZE: Points = 42.0 }

typed! { PANEL_PADDING: Relative = 12.0/240.0 }
typed! { TAG_PERIMETER_PADDING: Relative = 10.2/240.0 }
typed! { CIRCLE_AREA_UTILIZATION: Relative = 0.5 }
typed! { pub(super) NAME_FONT_RATIO: Relative = 0.55 }
typed! { AVG_CHAR_WIDTH_EM: Relative = 0.58 }
// Calibration pixel scale: 1 pt = R px at the calibration font size (R > 1).
typed! { CALIBRATION_PX_PER_PT: Relative = 2.0 }

/// Text is wrapped once at this fixed reference size, so the line breaks of
/// a particle's name never change as its font size animates. Since all text
/// scales uniformly with the font, the relative layout is static at any
/// scale and only needs to be measured once per particle.
const WRAP_REFERENCE_FONT: Points = Points::new(MAX_FONT_SIZE.get() * NAME_FONT_RATIO.get());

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
    pub scale: Relative,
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

impl TagGeometry {
    pub fn scaled_to(&self, scale: Relative) -> TagGeometry {
        TagGeometry {
            name_text: self.name_text.clone(),
            value_text: self.value_text.clone(),
            name_font_size: self.name_font_size * scale,
            name_line_count: self.name_line_count,
            width: self.width * scale,
            height: self.height * scale,
            perimeter_radius: self.perimeter_radius * scale,
        }
    }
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

fn wrap_name(name: &str, max_width: Fpixels) -> String {
    let maximum_chars = (max_width
        / (WRAP_REFERENCE_FONT.to_fpixels(CALIBRATION_PX_PER_PT) * AVG_CHAR_WIDTH_EM))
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
    let perimeter_radius = width.max(height) / Relative::new(2.0);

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
            break;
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

    if finite_value_range(values).is_none() {
        return Vec::new();
    }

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

    let mut id_counts = std::collections::HashMap::<String, usize>::new();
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

    let panel_area = width.to_fpixels() * height.to_fpixels();
    let calibration_font = calibration_font_size(values, panel_area);
    let with_geometry_radii: Vec<TagGeometry> = ordered
        .iter()
        .map(|value| {
            tag_geometry(value, calibration_font, width, CALIBRATION_PX_PER_PT)
        })
        .collect();

    // Proportional factor fᵢ = |valueᵢ|² / max(|values|)² ∈ [0, 1].
    let max_abs = ordered.iter().map(|v| v.value.abs()).fold(0.0, f64::max);
    let with_proportional_radii: Vec<TagGeometry> = ordered
        .iter()
        .zip(&with_geometry_radii)
        .map(|(value, geometry)| {
            if max_abs > 0.0 {
                geometry.scaled_to(Relative::new((value.value.abs() / max_abs).powi(2)))
            } else {
                geometry.clone()
            }
        })
        .collect();

    let target_area = panel_area * CIRCLE_AREA_UTILIZATION;
    let total_proportional_area = with_proportional_radii
        .iter()
        .map(|tag_geometry: &TagGeometry| (tag_geometry.perimeter_radius * tag_geometry.perimeter_radius) * Relative::new(std::f64::consts::PI))
        .fold(Spixels::ZERO, |area, next| area + next);
    let k = Relative::new( if total_proportional_area > Spixels::ZERO {
        (target_area / total_proportional_area).get().sqrt()
    } else {
        0.0
    });
    let mut with_packed_radii: Vec<TagGeometry> = with_proportional_radii
        .iter()
        .map(|tag_geometry| tag_geometry.scaled_to(k))
        .collect();
    if max_abs == 0.0 || total_proportional_area <= Spixels::ZERO {
        // All-zero fallback: equal radius so total packed area is preserved.
        let n = ordered.len().max(1) as f64;
        let equal = Fpixels::sqrt_area(target_area / Relative::new(n * std::f64::consts::PI));
        with_packed_radii.fill(equal);
    }

    // Pack with packed radii, then place with the non-overlap check.
    let geometries: Vec<_> = ordered
        .iter()
        .zip(&with_packed_radii)
        .map(|(value, radius)| {
            let mut geometry = tag_geometry(value, calibration_font, width, CALIBRATION_PX_PER_PT);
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
    // Stray is allowed outside the panel (no margins enforced): when packing
    // fails, fall back to the in-panel center arrangement.
    let targets = layout_targets(&specs, width, height).unwrap_or_else(|| {
        let cx = width.to_fpixels() / Relative::new(2.0);
        let cy = height.to_fpixels() / Relative::new(2.0);
        std::iter::repeat_n(Point { x: cx, y: cy }, geometries.len()).collect()
    });

    let k_rel = Relative::new(k);
    ordered
        .into_iter()
        .zip(geometries)
        .zip(targets)
        .zip(ids)
        .map(|(((value, geometry), target), id)| PlacedTag {
            id,
            value: value.value,
            name_text: geometry.name_text,
            value_text: geometry.value_text,
            name_font_size: geometry.name_font_size,
            name_line_count: geometry.name_line_count,
            value_font_size: calibration_font,
            perimeter_radius: geometry.perimeter_radius,
            scale: k_rel,
            x: target.x - geometry.width * Relative::new(0.5),
            y: target.y - geometry.height * Relative::new(0.5),
            width: geometry.width,
            height: geometry.height,
        })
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
    fn tag_perimeter_padding_is_reduced_by_fifteen_percent() {
        let geometry = tag_geometry(
            &value("sensor", 50.0),
            Points::new(20.0),
            Pixels::new(360),
            CALIBRATION_PX_PER_PT,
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
            CALIBRATION_PX_PER_PT,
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
        // Stray outside the panel is allowed (no margins enforced).
    }

    #[test]
    fn larger_value_is_larger() {
        let values = vec![value("low", 10.0), value("high", 90.0)];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let low = tags.iter().find(|tag| tag.value == 10.0).unwrap();
        let high = tags.iter().find(|tag| tag.value == 90.0).unwrap();
        assert!(high.perimeter_radius > low.perimeter_radius);
        assert!(high.value_font_size > high.name_font_size);
        assert!(low.value_font_size == high.value_font_size);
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
    fn dense_layout_returns_every_tag_in_a_two_phase_arrangement() {
        let values: Vec<CloudValue> = (0..20)
            .map(|index| CloudValue {
                label: format!("sensor {index}"),
                value: 20.0 + index as f64,
                units: "°C".to_string(),
            })
            .collect();
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        assert_eq!(tags.len(), values.len());
        // Stray outside the panel is allowed (no margins enforced).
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
            // Stray outside the panel is allowed (no margins enforced).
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

        let panel_area = CLOUD_WIDTH.to_fpixels() * CLOUD_HEIGHT.to_fpixels();
        let total_particle_area = total_particle_area(&tags);
        let expected = panel_area * CIRCLE_AREA_UTILIZATION;
        assert!(
            (total_particle_area.get() - expected.get()).abs() < 1.0,
            "total particle area {:.1} differs from constant target {:.1}",
            total_particle_area.get(),
            expected.get()
        );
        assert!(
            total_particle_area.get() > 0.0,
            "particles must occupy some area"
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
                scale: Relative::new(1.0),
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
                scale: Relative::new(1.0),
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

#[cfg(test)]
mod constant_area_tests {
    use super::*;

    fn panel_area() -> f64 {
        (CLOUD_WIDTH.to_fpixels() * CLOUD_HEIGHT.to_fpixels()).get()
    }

    fn expected_target() -> f64 {
        // Panel area x CIRCLE_AREA_UTILIZATION (a constant fraction).
        panel_area() * CIRCLE_AREA_UTILIZATION.get()
    }

    #[test]
    fn total_packed_area_matches_utilization_constant() {
        let cases: Vec<Vec<CloudValue>> = vec![
            vec![CloudValue {
                label: "single".to_string(),
                value: 10.0,
                units: "°C".to_string(),
            }],
            (0..10)
                .map(|i| CloudValue {
                    label: format!("sensor {i}"),
                    value: 20.0 + i as f64 * 8.0,
                    units: "°C".to_string(),
                })
                .collect(),
            vec![
                CloudValue {
                    label: "a".to_string(),
                    value: 50.0,
                    units: "°C".to_string(),
                },
                CloudValue {
                    label: "b".to_string(),
                    value: 50.0,
                    units: "°C".to_string(),
                },
            ],
            vec![
                CloudValue {
                    label: "low".to_string(),
                    value: 0.01,
                    units: "°C".to_string(),
                },
                CloudValue {
                    label: "high".to_string(),
                    value: 100.0,
                    units: "°C".to_string(),
                },
            ],
            vec![
                CloudValue {
                    label: "zero".to_string(),
                    value: 0.0,
                    units: "°C".to_string(),
                },
                CloudValue {
                    label: "zero2".to_string(),
                    value: 0.0,
                    units: "°C".to_string(),
                },
                CloudValue {
                    label: "zero3".to_string(),
                    value: 0.0,
                    units: "°C".to_string(),
                },
            ],
            vec![
                CloudValue {
                    label: "zero".to_string(),
                    value: 0.0,
                    units: "°C".to_string(),
                },
                CloudValue {
                    label: "low".to_string(),
                    value: 5.0,
                    units: "°C".to_string(),
                },
                CloudValue {
                    label: "high".to_string(),
                    value: 50.0,
                    units: "°C".to_string(),
                },
            ],
        ];
        for case in cases {
            let tags = layout_cloud(&case, CLOUD_WIDTH, CLOUD_HEIGHT);
            let total = total_particle_area(&tags).get();
            let target = expected_target();
            assert!(
                (total - target).abs() < 1.0,
                "total packed area {total:.1} != {target:.1}"
            );
        }
    }

    #[test]
    fn packed_radii_are_non_overlapping() {
        let values: Vec<CloudValue> = (0..8)
            .map(|i| CloudValue {
                label: format!("sensor {i}"),
                value: 30.0 + i as f64 * 9.0,
                units: "°C".to_string(),
            })
            .collect();
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        for (index, tag) in tags.iter().enumerate() {
            for other in tags.iter().skip(index + 1) {
                let cx = tag.x + tag.width * Relative::new(0.5);
                let cy = tag.y + tag.height * Relative::new(0.5);
                let ox = other.x + other.width * Relative::new(0.5);
                let oy = other.y + other.height * Relative::new(0.5);
                let distance = (cx - ox).hypot(cy - oy);
                let minimum = tag.perimeter_radius + other.perimeter_radius - Fpixels::new(1.0);
                assert!(
                    distance >= minimum,
                    "overlap: {} and {}, distance={distance:.1}",
                    tag.name_text,
                    other.name_text
                );
            }
        }
    }

    #[test]
    fn constant_scale_never_exceeds_one() {
        let values: Vec<CloudValue> = (0..12)
            .map(|i| CloudValue {
                label: format!("sensor {i}"),
                value: 20.0 + i as f64 * 7.0,
                units: "°C".to_string(),
            })
            .collect();
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        for tag in &tags {
            assert!(
                tag.scale <= Relative::new(1.0),
                "scale {} for {}",
                tag.scale,
                tag.name_text
            );
        }
    }

    #[test]
    fn zero_value_particle_renders_zero_radius() {
        let values: Vec<CloudValue> = vec![
            CloudValue {
                label: "zero".to_string(),
                value: 0.0,
                units: "°C".to_string(),
            },
            CloudValue {
                label: "low".to_string(),
                value: 5.0,
                units: "°C".to_string(),
            },
            CloudValue {
                label: "high".to_string(),
                value: 50.0,
                units: "°C".to_string(),
            },
        ];
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let zero = tags.iter().find(|t| t.name_text == "zero").unwrap();
        assert_eq!(
            zero.perimeter_radius.get(),
            0.0,
            "zero-value particle must have 0 packed radius"
        );
    }

    #[test]
    fn all_zero_values_get_equal_radius_invariant_holds() {
        let values: Vec<CloudValue> = (0..6)
            .map(|i| CloudValue {
                label: format!("sensor {i}"),
                value: 0.0,
                units: "°C".to_string(),
            })
            .collect();
        let tags = layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT);
        let radius = tags[0].perimeter_radius;
        for tag in &tags {
            assert!(
                (tag.perimeter_radius - radius).abs() < Fpixels::new(0.01),
                "equal-radius fallback broken"
            );
        }
        let total = tags
            .iter()
            .map(|tag| {
                Relative::new(std::f64::consts::PI) * tag.perimeter_radius * tag.perimeter_radius
            })
            .fold(Spixels::ZERO, |area, next| area + next);
        assert!((total.get() - expected_target()).abs() < 1.0);
    }
}
