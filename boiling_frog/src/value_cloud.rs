pub const CLOUD_WIDTH: i32 = 360;
pub const CLOUD_HEIGHT: i32 = 240;

const MIN_FONT_SIZE: f64 = 10.0;
const MAX_FONT_SIZE: f64 = 42.0;
const PANEL_PADDING: f64 = 12.0;
const TAG_PERIMETER_PADDING: f64 = 12.0;
const CIRCLE_AREA_UTILIZATION: f64 = 0.48;
const MIN_DENSE_FONT_SIZE: f64 = 2.0;
const NAME_FONT_RATIO: f64 = 0.55;

use gtk::prelude::*;
use gtk::{Box as GtkBox, Fixed, Justification, Label, Orientation};
use std::cell::RefCell;
use std::rc::Rc;

fn escape_markup(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

fn pango_size(font_size: f64) -> i32 {
    (font_size * 1024.0).round() as i32
}

#[derive(Clone, Debug, PartialEq)]
pub struct CloudValue {
    pub label: String,
    pub value: f64,
    pub units: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedTag {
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

#[derive(Clone)]
struct Particle {
    cx: f64,
    cy: f64,
    vx: f64,
    vy: f64,
    radius: f64,
}

pub struct ValueCloud {
    fixed: Fixed,
    values: Rc<RefCell<Vec<CloudValue>>>,
}

impl ValueCloud {
    pub fn new() -> ValueCloud {
        let fixed = Fixed::builder()
            .width_request(CLOUD_WIDTH)
            .height_request(CLOUD_HEIGHT)
            .build();
        let values = Rc::new(RefCell::new(Vec::new()));
        ValueCloud { fixed, values }
    }

    pub fn area(&self) -> &Fixed {
        &self.fixed
    }

    pub fn set_values(&self, values: Vec<CloudValue>) {
        *self.values.borrow_mut() = values;
        self.render();
    }

    fn render(&self) {
        let mut child = self.fixed.first_child();
        while let Some(widget) = child {
            child = widget.next_sibling();
            self.fixed.remove(&widget);
        }

        let values = self.values.borrow();
        for tag in layout_cloud(&values, CLOUD_WIDTH, CLOUD_HEIGHT) {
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
            name.set_markup(&format!(
                "<span size=\"{}\" weight=\"bold\">{}</span>",
                pango_size(tag.name_font_size),
                escape_markup(&tag.name_text)
            ));

            let value = Label::builder()
                .use_markup(true)
                .justify(Justification::Center)
                .build();
            value.set_markup(&format!(
                "<span size=\"{}\" weight=\"bold\">{}</span>",
                pango_size(tag.value_font_size),
                escape_markup(&tag.value_text)
            ));

            tag_box.append(&name);
            tag_box.append(&value);
            self.fixed.put(&tag_box, tag.x, tag.y);
        }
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
        .map(|value| linear_font_size(value.value, minimum, maximum))
        .collect();

    let circular_area: f64 = ordered
        .iter()
        .zip(&value_fonts)
        .map(|(value, font)| {
            let (_, _, _, _, _, radius, _) = tag_geometry(value, *font, width);
            std::f64::consts::PI * radius * radius
        })
        .sum();
    let available_area =
        (width as f64 - 2.0 * PANEL_PADDING) * (height as f64 - 2.0 * PANEL_PADDING);

    if circular_area > available_area * 0.72 {
        value_fonts = ordered
            .iter()
            .map(|value| logarithmic_font_size(value.value, minimum, maximum))
            .collect();
    }

    // Scale all font sizes together until the padded perimeters fit the fixed
    // panel area; relative value ordering is preserved.
    loop {
        let circular_area: f64 = ordered
            .iter()
            .zip(&value_fonts)
            .map(|(value, font)| {
                let (_, _, _, _, _, radius, _) = tag_geometry(value, *font, width);
                std::f64::consts::PI * radius * radius
            })
            .sum();
        let lowest_font = value_fonts.iter().copied().fold(f64::INFINITY, f64::min);
        if circular_area <= available_area * CIRCLE_AREA_UTILIZATION
            || lowest_font <= MIN_DENSE_FONT_SIZE
        {
            break;
        }
        for font in &mut value_fonts {
            *font = (*font * 0.88).max(MIN_DENSE_FONT_SIZE);
        }
    }

    let mut particles = Vec::with_capacity(ordered.len());
    for (index, (value, font)) in ordered.iter().zip(&value_fonts).enumerate() {
        let (_, _, _, _, _, radius, _) = tag_geometry(value, *font, width);
        let normalized = if (maximum - minimum).abs() <= f64::EPSILON {
            0.5
        } else {
            ((value.value - minimum) / (maximum - minimum)).clamp(0.0, 1.0)
        };
        let angle = index as f64 * 2.399963229728653;
        let ring = (index as f64).sqrt() * radius * 1.8;
        particles.push(Particle {
            cx: width as f64 / 2.0 + angle.cos() * ring,
            cy: height as f64 / 2.0 + angle.sin() * ring - normalized * height as f64 * 0.12,
            vx: 0.0,
            vy: 0.0,
            radius,
        });
    }

    for _ in 0..1200 {
        let mut forces = vec![(0.0_f64, 0.0_f64); particles.len()];

        for left in 0..particles.len() {
            for right in (left + 1)..particles.len() {
                let dx = particles[right].cx - particles[left].cx;
                let dy = particles[right].cy - particles[left].cy;
                let distance = dx.hypot(dy).max(0.001);
                let desired = particles[left].radius + particles[right].radius;
                let spring = (distance - desired) * if distance < desired { 0.14 } else { 0.035 };
                let fx = dx / distance * spring;
                let fy = dy / distance * spring;
                forces[left].0 -= fx;
                forces[left].1 -= fy;
                forces[right].0 += fx;
                forces[right].1 += fy;
            }
        }

        for index in 0..particles.len() {
            let normalized = if (maximum - minimum).abs() <= f64::EPSILON {
                0.5
            } else {
                ((ordered[index].value - minimum) / (maximum - minimum)).clamp(0.0, 1.0)
            };
            forces[index].1 -= normalized * 0.12;
            forces[index].0 += (width as f64 / 2.0 - particles[index].cx) * 0.001;
            forces[index].1 += (height as f64 / 2.0 - particles[index].cy) * 0.001;

            particles[index].vx = (particles[index].vx + forces[index].0) * 0.78;
            particles[index].vy = (particles[index].vy + forces[index].1) * 0.78;
            particles[index].cx += particles[index].vx;
            particles[index].cy += particles[index].vy;

            let radius = particles[index].radius;
            particles[index].cx = particles[index].cx.clamp(
                PANEL_PADDING + radius,
                (width as f64 - PANEL_PADDING - radius).max(PANEL_PADDING + radius),
            );
            particles[index].cy = particles[index].cy.clamp(
                PANEL_PADDING + radius,
                (height as f64 - PANEL_PADDING - radius).max(PANEL_PADDING + radius),
            );
        }
    }

    // Final circle-contact pass: preserve every tag's circular perimeter and
    // separate only pairs whose perimeters currently overlap.
    for pass in 0..3000 {
        for left in 0..particles.len() {
            for right in (left + 1)..particles.len() {
                let dx = particles[right].cx - particles[left].cx;
                let dy = particles[right].cy - particles[left].cy;
                let mut distance = dx.hypot(dy);
                let desired = particles[left].radius + particles[right].radius;
                if distance >= desired {
                    continue;
                }

                if distance < 0.001 {
                    let angle = ((left * 37 + right * 17 + pass) as f64 * 0.618).cos();
                    distance = 0.001;
                    let dx = angle.cos();
                    let dy = angle.sin();
                    particles[left].cx -= dx * (desired - distance) * 0.5;
                    particles[left].cy -= dy * (desired - distance) * 0.5;
                    particles[right].cx += dx * (desired - distance) * 0.5;
                    particles[right].cy += dy * (desired - distance) * 0.5;
                    continue;
                }

                let overlap = (desired - distance) * 0.5;
                let nx = dx / distance;
                let ny = dy / distance;
                particles[left].cx -= nx * overlap;
                particles[left].cy -= ny * overlap;
                particles[right].cx += nx * overlap;
                particles[right].cy += ny * overlap;
            }
        }

        for particle in &mut particles {
            particle.cx = particle.cx.clamp(
                PANEL_PADDING + particle.radius,
                (width as f64 - PANEL_PADDING - particle.radius)
                    .max(PANEL_PADDING + particle.radius),
            );
            particle.cy = particle.cy.clamp(
                PANEL_PADDING + particle.radius,
                (height as f64 - PANEL_PADDING - particle.radius)
                    .max(PANEL_PADDING + particle.radius),
            );
        }
    }

    let mut placed = Vec::with_capacity(ordered.len());
    for (index, (value, font)) in ordered.iter().zip(value_fonts).enumerate() {
        let (name_text, value_text, name_font, tag_width, tag_height, radius, name_line_count) =
            tag_geometry(value, font, width);
        let particle = &particles[index];
        placed.push(PlacedTag {
            value: value.value,
            name_text,
            value_text,
            name_font_size: name_font,
            name_line_count,
            value_font_size: font,
            perimeter_radius: radius,
            x: particle.cx - tag_width / 2.0,
            y: particle.cy - tag_height / 2.0,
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
    fn font_sizes_scale_with_values() {
        assert!(linear_font_size(100.0, 0.0, 100.0) > linear_font_size(50.0, 0.0, 100.0));
        assert_eq!(linear_font_size(50.0, 50.0, 50.0), 26.0);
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
    fn busy_temperature_cloud_keeps_label_perimeters_separate() {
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
            assert!(tag.perimeter_radius >= TAG_PERIMETER_PADDING);
            assert!(tag.x >= 0.0 && tag.y >= 0.0);
            assert!(tag.x + tag.width <= CLOUD_WIDTH as f64);
            assert!(tag.y + tag.height <= CLOUD_HEIGHT as f64);
            let cx = tag.x + tag.width / 2.0;
            let cy = tag.y + tag.height / 2.0;
            for other in tags.iter().skip(index + 1) {
                let ox = other.x + other.width / 2.0;
                let oy = other.y + other.height / 2.0;
                let distance = (cx - ox).hypot(cy - oy);
                assert!(
                    distance >= tag.perimeter_radius + other.perimeter_radius - 1.0,
                    "label perimeters overlap: {} (r={:.1}, font={:.1}) and {} (r={:.1}, font={:.1}), distance={:.1}",
                    tag.name_text,
                    tag.perimeter_radius,
                    tag.value_font_size,
                    other.name_text,
                    other.perimeter_radius,
                    other.value_font_size,
                    distance,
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
