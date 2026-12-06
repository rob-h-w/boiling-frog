use std::collections::HashMap;
use std::time::Duration;

use super::super::types::{Fpixels, Pixels, Relative, Spixels};
use super::particle::Particle;
#[cfg(test)]
use super::particle_position::ParticlePosition;
use super::particle_spec::ParticleSpec;
use super::point::{Direction, Point};

const PANEL_PADDING: Fpixels = Fpixels::new(12.0);
const PACKING_STEP: Fpixels = Fpixels::new(2.0);
const PACKING_ATTEMPTS: usize = 20_000;
const COLLISION_EPSILON: Fpixels = Fpixels::new(1.0e-6);
/// Visible gap kept between particle bounding circles, so painted text (which
/// is slightly larger than the layout estimate) never interpenetrates.
const SEPARATION_MARGIN: Fpixels = Fpixels::new(6.0);
const MOTION_EPSILON: Fpixels = Fpixels::new(1.0e-3);
pub(crate) const CENTER_ATTRACTION_SPEED: Fpixels = Fpixels::new(240.0);

fn progress(elapsed: Duration, duration: Duration) -> Relative {
    if duration.is_zero() {
        Relative::new(1.0)
    } else {
        Relative::new((elapsed.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0))
    }
}

fn eased_value(start: Fpixels, target: Fpixels, progress: Relative) -> Fpixels {
    let eased_progress = progress * progress * (Relative::new(3.0) - Relative::new(2.0) * progress);
    start + (target - start) * eased_progress
}

pub struct ParticleArrangement {
    width: Fpixels,
    height: Fpixels,
    update_period: Duration,
    particles: Vec<Particle>,
    target_specs: Vec<ParticleSpec>,
}

impl ParticleArrangement {
    pub fn new(width: Pixels, height: Pixels, update_period: Duration) -> Self {
        Self {
            width: width.max(Pixels::new(1)).to_fpixels(),
            height: height.max(Pixels::new(1)).to_fpixels(),
            update_period,
            particles: Vec::new(),
            target_specs: Vec::new(),
        }
    }

    pub fn position_at(&self, index: usize) -> Option<(Point, Fpixels)> {
        self.particles
            .get(index)
            .map(|particle| (particle.center, particle.radius))
    }

    #[cfg(test)]
    fn positions(&self) -> Vec<ParticlePosition> {
        self.particles
            .iter()
            .map(|particle| ParticlePosition {
                id: particle.id.clone(),
                center: particle.center,
                radius: particle.radius,
            })
            .collect()
    }

    pub fn is_animating(&self) -> bool {
        self.particles.iter().any(|particle| {
            particle.is_moving
                || (particle.radius - particle.target_radius).abs() > COLLISION_EPSILON
        })
    }

    pub fn set_targets(&mut self, specs: &[ParticleSpec]) {
        if self.target_specs.len() == specs.len()
            && self.target_specs.iter().zip(specs).all(|(old, new)| {
                old.id == new.id && (old.radius - new.radius).abs() <= Fpixels::new(0.5)
            })
        {
            return;
        }
        let targets = layout_targets(specs, self.width.to_pixels(), self.height.to_pixels())
            .unwrap_or_else(|| {
                let cx = self.width * Relative::new(0.5);
                let cy = self.height * Relative::new(0.5);
                std::iter::repeat_n(Point { x: cx, y: cy }, specs.len()).collect()
            });
        let previous: HashMap<String, Particle> = self
            .particles
            .drain(..)
            .map(|particle| (particle.id.clone(), particle))
            .collect();
        let membership_changed = previous.len() != specs.len()
            || specs.iter().any(|spec| !previous.contains_key(&spec.id));
        self.particles = specs
            .iter()
            .zip(targets)
            .map(|(spec, target)| {
                let previous_particle = previous.get(&spec.id);
                let center = previous_particle.map_or(target, |particle| particle.center);
                let radius = previous_particle.map_or(spec.radius, |particle| particle.radius);
                let radius_changed = (radius - spec.radius).abs() > COLLISION_EPSILON;
                let easing_in_progress = previous_particle
                    .is_some_and(|particle| particle.radius_elapsed < self.update_period);
                let restart_easing = radius_changed && !easing_in_progress;
                let center_offset = Point {
                    x: center.x - self.width * Relative::new(0.5),
                    y: center.y - self.height * Relative::new(0.5),
                };
                let distance_squared_at_frame_start = center_offset.length_squared();
                Particle {
                    id: spec.id.clone(),
                    center,
                    radius,
                    start_radius: if restart_easing {
                        radius
                    } else {
                        previous_particle.map_or(radius, |particle| particle.start_radius)
                    },
                    target_radius: spec.radius,
                    radius_elapsed: if restart_easing {
                        Duration::ZERO
                    } else {
                        previous_particle
                            .map_or(self.update_period, |particle| particle.radius_elapsed)
                    },
                    distance_at_frame_start: Fpixels::sqrt_area(distance_squared_at_frame_start),
                    distance_squared_at_frame_start,
                    is_moving: membership_changed
                        || previous_particle.map_or_else(
                            || {
                                distance_squared_at_frame_start
                                    > COLLISION_EPSILON * COLLISION_EPSILON
                            },
                            |particle| particle.is_moving || radius_changed,
                        ),
                }
            })
            .collect();
        self.resolve_overlaps();
        self.target_specs = specs.to_vec();
    }

    #[cfg(test)]
    pub fn advance(&mut self, elapsed: Duration) -> Vec<ParticlePosition> {
        self.advance_in_place(elapsed);
        self.positions()
    }

    pub fn advance_in_place(&mut self, elapsed: Duration) {
        if elapsed.is_zero() {
            return;
        }

        let center = Point {
            x: self.width * Relative::new(0.5),
            y: self.height * Relative::new(0.5),
        };
        for particle in &mut self.particles {
            let to_center = Point {
                x: center.x - particle.center.x,
                y: center.y - particle.center.y,
            };
            particle.distance_squared_at_frame_start = to_center.length_squared();
            particle.distance_at_frame_start =
                Fpixels::sqrt_area(particle.distance_squared_at_frame_start);
            particle.radius_elapsed = particle
                .radius_elapsed
                .saturating_add(elapsed)
                .min(self.update_period);
            particle.radius = eased_value(
                particle.start_radius,
                particle.target_radius,
                progress(particle.radius_elapsed, self.update_period),
            );
            particle.is_moving = false;
        }

        let distance_to_move = Fpixels::new(CENTER_ATTRACTION_SPEED.get() * elapsed.as_secs_f64());
        for index in 0..self.particles.len() {
            let particle = &self.particles[index];
            let to_center = Point {
                x: center.x - particle.center.x,
                y: center.y - particle.center.y,
            };
            let distance = particle.distance_at_frame_start;
            if distance <= COLLISION_EPSILON {
                continue;
            }
            let distance_to_move = distance_to_move.min(distance);
            let displacement = Point {
                x: to_center.x * (distance_to_move / distance),
                y: to_center.y * (distance_to_move / distance),
            };
            let next_center = slide_through_particles(
                index,
                displacement,
                self.width,
                self.height,
                &self.particles,
            );
            self.particles[index].center = keep_inside(
                next_center,
                self.particles[index].effective_radius(),
                self.width,
                self.height,
            );
        }
        self.resolve_overlaps();
        for particle in &mut self.particles {
            let dx = center.x - particle.center.x;
            let dy = center.y - particle.center.y;
            let distance_squared_to_center = dx * dx + dy * dy;
            let minimum_inward_distance =
                (particle.distance_at_frame_start - MOTION_EPSILON).max(Fpixels::ZERO);
            particle.is_moving =
                distance_squared_to_center < minimum_inward_distance * minimum_inward_distance;
        }
    }

    fn resolve_overlaps(&mut self) {
        for _ in 0..32 {
            let mut had_overlap = false;
            for left in 0..self.particles.len() {
                for right in (left + 1)..self.particles.len() {
                    let delta = Point {
                        x: self.particles[right].center.x - self.particles[left].center.x,
                        y: self.particles[right].center.y - self.particles[left].center.y,
                    };
                    let desired = self.particles[left].effective_radius()
                        + self.particles[right].effective_radius()
                        + SEPARATION_MARGIN;
                    let minimum_distance = desired - COLLISION_EPSILON;
                    if minimum_distance <= Fpixels::ZERO
                        || delta.length_squared() >= minimum_distance * minimum_distance
                    {
                        continue;
                    }
                    had_overlap = true;
                    let distance = delta.length();
                    let normal = if distance <= COLLISION_EPSILON {
                        let angle = Relative::new((left * 37 + right * 17) as f64 * 0.618);
                        Direction::at_angle(angle)
                    } else {
                        Direction {
                            x: delta.x / distance,
                            y: delta.y / distance,
                        }
                    };
                    let overlap = desired - distance + COLLISION_EPSILON;
                    let adjustment = normal.scaled(overlap * Relative::new(0.5));
                    self.particles[left].center = self.particles[left].center - adjustment;
                    self.particles[right].center = self.particles[right].center + adjustment;
                    for index in [left, right] {
                        self.particles[index].center = keep_inside(
                            self.particles[index].center,
                            self.particles[index].effective_radius(),
                            self.width,
                            self.height,
                        );
                    }
                }
            }
            if !had_overlap {
                break;
            }
        }
    }
}

pub fn layout_targets(specs: &[ParticleSpec], width: Pixels, height: Pixels) -> Option<Vec<Point>> {
    let mut placed: Vec<(Point, Fpixels)> = Vec::with_capacity(specs.len());
    let width = width.max(Pixels::new(1)).to_fpixels();
    let height = height.max(Pixels::new(1)).to_fpixels();
    let center = Point {
        x: width * Relative::new(0.5),
        y: height * Relative::new(0.5),
    };

    for spec in specs {
        let min_x = PANEL_PADDING + spec.radius;
        let max_x = width - PANEL_PADDING - spec.radius;
        let min_y = PANEL_PADDING + spec.radius;
        let max_y = height - PANEL_PADDING - spec.radius;
        // Stray outside the panel is allowed: if a particle's radius is too big
        // to fit within the panel, fall back to the panel centre.
        let stray = min_x > max_x || min_y > max_y;

        // No notion of rank: every particle is placed relative to the centre.
        let preferred = center;
        // Phase 1: in-panel clamped placement. Phase 2 (only if phase 1
        // found nothing): stray outside the panel — no margins enforced.
        let mut candidate = None;
        let phase_start = if stray { 1 } else { 0 };
        for phase in phase_start..2 {
            for index in 0..PACKING_ATTEMPTS {
                let angle = Relative::new(index as f64 * 2.399963229728653);
                let radial_distance = PACKING_STEP * Relative::new((index as f64).sqrt());
                let offset = Direction::at_angle(angle).scaled(radial_distance);
                let point = match phase {
                    0 => Point {
                        x: (preferred.x + offset.x).clamp(min_x, max_x),
                        y: (preferred.y + offset.y).clamp(min_y, max_y),
                    },
                    _ => preferred + offset,
                };
                if placed.iter().all(|(other_center, other_radius)| {
                    let min_distance = spec.radius + *other_radius - COLLISION_EPSILON;
                    let delta = point - *other_center;
                    min_distance <= Fpixels::ZERO
                        || delta.length_squared() >= min_distance * min_distance
                }) {
                    candidate = Some(point);
                    break;
                }
            }
            if candidate.is_some() {
                break;
            }
        }

        let point = candidate.unwrap_or(preferred);
        placed.push((point, spec.radius));
    }

    Some(placed.into_iter().map(|(point, _)| point).collect())
}

fn keep_inside(point: Point, _radius: Fpixels, _width: Fpixels, _height: Fpixels) -> Point {
    // Stray outside the panel is allowed: no margins are enforced.
    point
}

fn slide_through_particles(
    index: usize,
    remaining: Point,
    width: Fpixels,
    height: Fpixels,
    particles: &[Particle],
) -> Point {
    let mut center = particles[index].center;

    if remaining.length() <= COLLISION_EPSILON {
        return center;
    }

    let mut first_contact: Option<(Relative, usize, Point)> = None;
    for (other_index, other) in particles.iter().enumerate() {
        if other_index == index {
            continue;
        }
        let relative = center - other.center;
        let combined_radius = particles[index].effective_radius() + other.effective_radius();
        let c = relative.dot(relative) - combined_radius * combined_radius;
        let a = remaining.dot(remaining);
        let b = relative.dot(remaining) * Relative::new(2.0);
        let epsilon_area = COLLISION_EPSILON * COLLISION_EPSILON;
        if c < Spixels::new(-epsilon_area.get()) || a <= epsilon_area || b >= Spixels::ZERO {
            continue;
        }
        let b_over_a = b / a;
        let c_over_a = c / a;
        let discriminant = b_over_a * b_over_a - Relative::new(4.0) * c_over_a;
        if discriminant < Relative::new(0.0) {
            continue;
        }
        let contact_time =
            (Relative::new(-b_over_a.get() - discriminant.get().sqrt())) / Relative::new(2.0);
        if contact_time < Relative::new(0.0) || contact_time > Relative::new(1.0) {
            continue;
        }
        let contact = center + remaining * contact_time;
        if first_contact.is_none_or(|(time, _, _)| contact_time < time) {
            first_contact = Some((contact_time, other_index, contact));
        }
    }

    let Some((contact_time, other_index, contact)) = first_contact else {
        return center + remaining;
    };

    center = contact;
    let other = &particles[other_index];
    let separation = center - other.center;
    let normal = separation.direction();
    let residual = remaining * (Relative::new(1.0) - contact_time);
    let normal_speed = normal.dot(residual);
    let tangent = residual - normal.scaled(normal_speed);
    let tangent_distance = tangent.length();
    if tangent_distance <= COLLISION_EPSILON {
        return center;
    }

    let combined_radius =
        particles[index].effective_radius() + other.effective_radius() + COLLISION_EPSILON;
    let cross = normal.x * tangent.y - normal.y * tangent.x;
    let direction = Relative::new(cross.get().signum());
    let angle = direction * (tangent_distance / combined_radius);
    let steps = (tangent_distance / Fpixels::new(1.0)).get().ceil().max(1.0) as usize;
    let mut last_safe_center = center;
    for step in 1..=steps {
        let fraction = Relative::new(step as f64 / steps as f64);
        let rotation = angle * fraction;
        let rotated_normal = normal.rotate(rotation);
        let candidate = other.center + rotated_normal.scaled(combined_radius);
        let radius = particles[index].effective_radius();
        if candidate.x < PANEL_PADDING + radius
            || candidate.x > width - PANEL_PADDING - radius
            || candidate.y < PANEL_PADDING + radius
            || candidate.y > height - PANEL_PADDING - radius
        {
            break;
        }
        if particles
            .iter()
            .enumerate()
            .any(|(candidate_index, particle)| {
                candidate_index != index
                    && (candidate - particle.center).length()
                        < particles[index].radius + particle.radius - COLLISION_EPSILON
            })
        {
            break;
        }
        last_safe_center = candidate;
    }
    last_safe_center
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f64, y: f64) -> Point {
        Point {
            x: Fpixels::new(x),
            y: Fpixels::new(y),
        }
    }

    fn spec(id: &str, radius: f64) -> ParticleSpec {
        ParticleSpec {
            id: id.to_string(),
            radius: Fpixels::new(radius),
        }
    }

    fn arrangement() -> ParticleArrangement {
        ParticleArrangement::new(
            Pixels::new(360),
            Pixels::new(240),
            Duration::from_millis(500),
        )
    }

    fn set_position(arrangement: &mut ParticleArrangement, id: &str, center: Point, radius: f64) {
        let radius = Fpixels::new(radius);
        let offset = center
            - point(
                arrangement.width.get() / 2.0,
                arrangement.height.get() / 2.0,
            );
        arrangement.particles.push(Particle {
            id: id.to_string(),
            center,
            radius,
            start_radius: radius,
            target_radius: radius,
            radius_elapsed: Duration::from_millis(500),
            distance_at_frame_start: offset.length(),
            distance_squared_at_frame_start: offset.length_squared(),
            is_moving: true,
        });
    }

    trait PixelValue: Copy {
        fn as_f64(self) -> f64;
    }

    impl PixelValue for f64 {
        fn as_f64(self) -> f64 {
            self
        }
    }

    impl PixelValue for Fpixels {
        fn as_f64(self) -> f64 {
            self.get()
        }
    }

    fn positions_are_separated<R: PixelValue>(positions: &[ParticlePosition], radii: &[R]) -> bool {
        positions.iter().enumerate().all(|(index, position)| {
            positions
                .iter()
                .skip(index + 1)
                .enumerate()
                .all(|(offset, other)| {
                    let other_index = index + offset + 1;
                    (position.center - other.center).length().get()
                        >= radii[index].as_f64() + radii[other_index].as_f64() - 1.0e-4
                })
        })
    }

    #[test]
    fn layout_places_circles_without_overlap_and_inside_panel() {
        let specs: Vec<_> = (0..12)
            .map(|index| spec(&format!("sensor-{index}"), 14.0 + index as f64))
            .collect();
        let positions = layout_targets(&specs, Pixels::new(360), Pixels::new(240)).unwrap();
        let public: Vec<_> = specs
            .iter()
            .zip(&positions)
            .map(|(spec, point)| ParticlePosition {
                id: spec.id.clone(),
                center: *point,
                radius: spec.radius,
            })
            .collect();
        let radii: Vec<_> = specs.iter().map(|spec| spec.radius).collect();
        assert!(positions_are_separated(&public, &radii));
        assert!(positions.iter().zip(&specs).all(|(point, spec)| {
            point.x >= PANEL_PADDING + spec.radius
                && point.x <= Fpixels::new(360.0) - PANEL_PADDING - spec.radius
                && point.y >= PANEL_PADDING + spec.radius
                && point.y <= Fpixels::new(240.0) - PANEL_PADDING - spec.radius
        }));
    }

    #[test]
    fn layout_returns_stray_position_when_the_panel_cannot_contain_a_particle() {
        // Stray outside the panel is allowed (no margins enforced).
        let targets = layout_targets(&[spec("large", 200.0)], Pixels::new(360), Pixels::new(240));
        assert_eq!(targets.map(|t| t[0]), Some(point(180.0, 120.0)));
    }

    #[test]
    fn free_particle_moves_towards_the_pane_center() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "a", point(60.0, 80.0), 10.0);
        let start = cloud.positions()[0].center;
        let after = cloud.advance(Duration::from_millis(100))[0].center;
        let start_distance = (point(180.0, 120.0) - start).length().get();
        let after_distance = (point(180.0, 120.0) - after).length().get();
        assert!((start_distance - after_distance - 24.0).abs() < 1.0e-4);
        assert!(after.x > start.x && after.y > start.y);
    }

    #[test]
    fn free_motion_is_independent_of_frame_partitioning() {
        let mut one_frame = arrangement();
        let mut many_frames = arrangement();
        set_position(&mut one_frame, "a", point(60.0, 80.0), 10.0);
        set_position(&mut many_frames, "a", point(60.0, 80.0), 10.0);
        one_frame.advance(Duration::from_millis(250));
        for _ in 0..15 {
            many_frames.advance(Duration::from_millis(16));
        }
        many_frames.advance(Duration::from_millis(10));
        let one = one_frame.positions()[0].center;
        let many = many_frames.positions()[0].center;
        assert!((one.x - many.x).abs() < Fpixels::new(1.0e-4));
        assert!((one.y - many.y).abs() < Fpixels::new(1.0e-4));
    }

    #[test]
    fn free_particle_stops_at_the_center_without_overshooting() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "a", point(160.0, 120.0), 10.0);
        cloud.advance(Duration::from_secs(1));
        assert_eq!(cloud.positions()[0].center, point(180.0, 120.0));
        cloud.advance(Duration::from_millis(16));
        assert!(!cloud.is_animating());
    }

    #[test]
    fn radius_scaling_eases_in_and_out() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 10.0)]);
        cloud.set_targets(&[spec("a", 20.0)]);

        let start = cloud.positions()[0].radius;
        let early = cloud.advance(Duration::from_millis(100))[0].radius;
        let middle = cloud.advance(Duration::from_millis(150))[0].radius;
        let late = cloud.advance(Duration::from_millis(150))[0].radius;
        let end = cloud.advance(Duration::from_millis(100))[0].radius;

        assert_eq!(start, Fpixels::new(10.0));
        assert!(
            early > start && early < Fpixels::new(12.0),
            "early radius={early}"
        );
        assert!((middle - Fpixels::new(15.0)).abs() < Fpixels::new(1.0e-4));
        assert!(late > middle && late < Fpixels::new(20.0));
        assert_eq!(end, Fpixels::new(20.0));
    }

    #[test]
    fn continuously_updated_radius_targets_do_not_restart_easing() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 10.0)]);

        for frame in 1..=30 {
            let target = 10.0 + 10.0 * frame as f64 / 30.0;
            cloud.set_targets(&[spec("a", target)]);
            cloud.advance(Duration::from_nanos(16_666_667));
        }

        let radius = cloud.positions()[0].radius;
        assert!(
            radius >= Fpixels::new(19.0),
            "radius easing lagged behind its continuously moving target: {radius}"
        );
    }

    #[test]
    fn increasing_a_target_radius_does_not_snap_particle_positions() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 10.0), spec("b", 10.0)]);
        let before: Vec<_> = cloud.positions().iter().map(|p| p.center).collect();

        cloud.set_targets(&[spec("a", 22.0), spec("b", 10.0)]);

        let after: Vec<_> = cloud.positions().iter().map(|p| p.center).collect();
        assert_eq!(
            after, before,
            "target radius change snapped particle centers"
        );
    }

    #[test]
    fn reapplying_unchanged_targets_does_not_restart_radius_easing() {
        let target = [spec("a", 20.0)];
        let mut repeated = arrangement();
        let mut uninterrupted = arrangement();
        for cloud in [&mut repeated, &mut uninterrupted] {
            cloud.set_targets(&[spec("a", 10.0)]);
            cloud.set_targets(&target);
            cloud.advance(Duration::from_millis(100));
        }

        repeated.set_targets(&target);
        repeated.advance(Duration::from_millis(100));
        uninterrupted.advance(Duration::from_millis(100));

        assert_eq!(
            repeated.positions()[0].radius,
            uninterrupted.positions()[0].radius
        );
    }

    #[test]
    fn head_on_collision_keeps_a_particle_from_the_center() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "moving", point(150.0, 120.0), 10.0);
        set_position(&mut cloud, "obstacle", point(180.0, 120.0), 10.0);
        let positions = cloud.advance(Duration::from_millis(500));
        // The moving particle must rest outside the obstacle's circle plus
        // the separation margin, not inside or touching it.
        let rest = Fpixels::new(10.0 + 10.0) + SEPARATION_MARGIN - Fpixels::new(1.0e-4);
        let obstacle = positions[1].center;
        let gap = (positions[0].center - obstacle).length();
        assert!(gap >= rest, "gap {gap} < {rest}");
        assert!((positions[0].center.y - Fpixels::new(120.0)).abs() < Fpixels::new(1.0e-3));
        assert!(positions_are_separated(&positions, &[10.0, 10.0]));
        // Let the push-out from the separation margin settle.
        for _ in 0..40 {
            cloud.advance(Duration::from_millis(16));
        }
        assert!(!cloud.particles[0].is_moving);
    }

    #[test]
    fn glancing_collision_slides_toward_the_center_along_the_perimeter() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "moving", point(70.0, 100.0), 10.0);
        set_position(&mut cloud, "obstacle", point(100.0, 100.0), 10.0);
        cloud.particles[1].is_moving = false;
        let first = cloud.advance(Duration::from_millis(100))[0].center;
        let second = cloud.advance(Duration::from_millis(100))[0].center;
        let obstacle = cloud.positions()[1].center;
        assert!(second.x > first.x || second.y > first.y);
        assert!((second - obstacle).length() >= Fpixels::new(20.0 - 1.0e-4));
        assert!(positions_are_separated(&cloud.positions(), &[10.0, 10.0]));
    }

    #[test]
    fn collision_never_moves_particles_through_each_other() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "left", point(70.0, 120.0), 10.0);
        set_position(&mut cloud, "right", point(100.0, 120.0), 10.0);
        for _ in 0..20 {
            let positions = cloud.advance(Duration::from_millis(25));
            assert!(positions_are_separated(&positions, &[10.0, 10.0]));
        }
    }

    #[test]
    fn particles_remain_inside_panel_during_long_motion() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "a", point(30.0, 30.0), 15.0);
        for _ in 0..20 {
            cloud.advance(Duration::from_millis(25));
        }
        let point = cloud.positions()[0].center;
        assert!(
            point.x >= PANEL_PADDING + Fpixels::new(15.0)
                && point.x <= cloud.width - PANEL_PADDING - Fpixels::new(15.0)
                && point.y >= PANEL_PADDING + Fpixels::new(15.0)
                && point.y <= cloud.height - PANEL_PADDING - Fpixels::new(15.0)
        );
    }

    #[test]
    fn zero_elapsed_time_does_not_move_particles() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "a", point(60.0, 60.0), 10.0);
        assert!(cloud.is_animating());
        let before = cloud.positions();
        assert_eq!(cloud.advance(Duration::ZERO), before);
    }

    #[test]
    fn target_updates_keep_existing_particle_positions() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 12.0), spec("b", 12.0)]);
        cloud.advance(Duration::from_millis(100));
        let before: HashMap<_, _> = cloud
            .positions()
            .into_iter()
            .map(|position| (position.id, position.center))
            .collect();
        cloud.set_targets(&[spec("b", 12.0), spec("a", 12.0)]);
        for position in cloud.positions() {
            assert_eq!(Some(&position.center), before.get(&position.id));
        }
    }

    #[test]
    fn particles_stay_at_the_center_after_arriving() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "a", point(160.0, 120.0), 10.0);
        cloud.advance(Duration::from_millis(500));
        let at_center = cloud.positions()[0].center;
        for _ in 0..10 {
            cloud.advance(Duration::from_millis(16));
        }
        assert_eq!(at_center, point(180.0, 120.0));
        assert_eq!(cloud.positions()[0].center, at_center);
    }

    #[test]
    fn growing_radii_are_separated_before_the_new_layout_is_shown() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 10.0), spec("b", 10.0), spec("c", 10.0)]);
        cloud.advance(Duration::from_millis(100));
        cloud.set_targets(&[spec("a", 22.0), spec("b", 22.0), spec("c", 22.0)]);

        assert!(
            cloud
                .positions()
                .iter()
                .all(|position| position.radius == Fpixels::new(10.0))
        );
        for expected_radius in [Fpixels::new(16.0), Fpixels::new(22.0)] {
            let positions = cloud.advance(Duration::from_millis(250));
            let radii: Vec<_> = positions
                .iter()
                .map(|position| position.radius.get())
                .collect();
            assert!(
                radii
                    .iter()
                    .all(|radius| (radius - expected_radius.get()).abs() < 1.0e-4)
            );
            assert!(positions_are_separated(&positions, &radii));
        }
    }

    #[test]
    fn shrinking_radii_and_particle_positions_animate_together() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 22.0), spec("b", 22.0), spec("c", 22.0)]);
        cloud.advance(Duration::from_millis(500));
        cloud.set_targets(&[spec("a", 10.0), spec("b", 10.0), spec("c", 10.0)]);

        assert!(
            cloud
                .positions()
                .iter()
                .all(|position| position.radius == Fpixels::new(22.0))
        );
        let positions = cloud.advance(Duration::from_millis(250));
        let radii: Vec<_> = positions
            .iter()
            .map(|position| position.radius.get())
            .collect();
        assert!(radii.iter().all(|radius| (radius - 16.0).abs() < 1.0e-4));
        assert!(positions_are_separated(&positions, &radii));

        let positions = cloud.advance(Duration::from_millis(250));
        let radii: Vec<_> = positions
            .iter()
            .map(|position| position.radius.get())
            .collect();
        assert!(radii.iter().all(|radius| (radius - 10.0).abs() < 1.0e-4));
        assert!(positions_are_separated(&positions, &radii));
    }

    #[test]
    fn repeated_retargeting_keeps_every_circle_separated_and_inside() {
        let mut cloud = arrangement();
        let ids = ["a", "b", "c", "d", "e", "f"];
        let specs: Vec<_> = ids
            .iter()
            .enumerate()
            .map(|(index, id)| spec(id, 13.0 + index as f64))
            .collect();
        cloud.set_targets(&specs);

        for update in 0..12 {
            let mut retargeted = specs.clone();
            let particle_count = retargeted.len();
            for (index, item) in retargeted.iter_mut().enumerate() {
                item.radius =
                    Fpixels::new(13.0 + ((index * 5 + update * 3) % particle_count) as f64);
            }
            cloud.set_targets(&retargeted);
            for _ in 0..20 {
                let positions = cloud.advance(Duration::from_millis(25));
                let radii: Vec<_> = cloud
                    .particles
                    .iter()
                    .map(|particle| particle.radius.get())
                    .collect();
                assert!(
                    positions_are_separated(&positions, &radii),
                    "collision overlap after update {update}: {positions:?}"
                );
                assert!(cloud.particles.iter().all(|particle| {
                    particle.center.x >= PANEL_PADDING + particle.radius - Fpixels::new(1.0e-4)
                        && particle.center.x
                            <= cloud.width - PANEL_PADDING - particle.radius + Fpixels::new(1.0e-4)
                        && particle.center.y
                            >= PANEL_PADDING + particle.radius - Fpixels::new(1.0e-4)
                        && particle.center.y
                            <= cloud.height - PANEL_PADDING - particle.radius + Fpixels::new(1.0e-4)
                }));
            }
        }
    }

    #[test]
    fn high_speed_motion_cannot_tunnel_through_a_particle() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "moving", point(40.0, 120.0), 10.0);
        set_position(&mut cloud, "obstacle", point(120.0, 120.0), 10.0);
        cloud.particles[1].is_moving = false;
        let positions = cloud.advance(Duration::from_millis(500));
        assert!(positions_are_separated(&positions, &[10.0, 10.0]));
        assert!(positions[0].center.x < positions[1].center.x);
    }

    #[test]
    fn growing_a_particle_to_half_the_pane_never_overlaps_its_neighbour() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("big", 20.0), spec("small", 20.0)]);
        for _ in 0..30 {
            cloud.advance(Duration::from_millis(16));
        }
        // The large particle grows to nearly half the pane while both keep
        // being attracted to the centre.
        cloud.set_targets(&[spec("big", 108.0), spec("small", 30.0)]);
        for tick in 0..600 {
            let positions = cloud.advance(Duration::from_millis(16));
            let radii: Vec<f64> = cloud.particles.iter().map(|p| p.radius.get()).collect();
            assert!(
                positions_are_separated(&positions, &radii),
                "overlap at tick {tick}: {positions:?} radii {radii:?}"
            );
        }
    }

    #[test]
    fn a_small_particle_never_ends_up_inside_a_large_one() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("big", 80.0), spec("small", 20.0)]);
        let positions = cloud.positions();
        assert!(
            positions_are_separated(&positions, &[80.0, 20.0]),
            "particles overlap at initialization: {positions:?}"
        );
        // The large particle grows to nearly half the pane while animating.
        cloud.set_targets(&[spec("big", 105.0), spec("small", 20.0)]);
        for tick in 0..240 {
            let positions = cloud.advance(Duration::from_millis(16));
            let radii: Vec<f64> = cloud
                .particles
                .iter()
                .map(|particle| particle.radius.get())
                .collect();
            assert!(
                positions_are_separated(&positions, &radii),
                "particles overlapped during animation at tick {tick}: {positions:?} radii {radii:?}"
            );
        }
    }

    #[test]
    fn removed_particles_disappear_and_new_particles_are_added() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("old", 12.0)]);
        cloud.set_targets(&[spec("new", 12.0)]);
        let positions = cloud.positions();
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0].id, "new");
    }

    #[test]
    fn adding_particles_to_a_moving_cloud_keeps_all_perimeters_separate() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 16.0), spec("b", 16.0)]);
        cloud.set_targets(&[spec("a", 16.0), spec("b", 16.0), spec("c", 16.0)]);
        let positions = cloud.positions();
        assert_eq!(positions.len(), 3);
        assert!(positions_are_separated(&positions, &[16.0, 16.0, 16.0]));
    }

    #[test]
    fn dense_motion_stays_separated_for_a_range_of_particle_counts() {
        for count in 2..=18 {
            let mut cloud = arrangement();
            let specs: Vec<_> = (0..count)
                .map(|index| spec(&format!("sensor-{index}"), 5.0 + (index % 4) as f64))
                .collect();
            cloud.set_targets(&specs);
            for frame in 0..10 {
                let mut next = specs.clone();
                for (index, item) in next.iter_mut().enumerate() {
                    item.radius = Fpixels::new(5.0 + ((index * 7 + frame * 3) % count) as f64);
                }
                cloud.set_targets(&next);
                for _ in 0..8 {
                    let positions = cloud.advance(Duration::from_millis(16));
                    let radii: Vec<_> = cloud
                        .particles
                        .iter()
                        .map(|particle| particle.radius.get())
                        .collect();
                    assert!(
                        positions_are_separated(&positions, &radii),
                        "particles overlapped with count={count}, frame={frame}"
                    );
                }
            }
        }
    }

    #[test]
    fn particles_settle_at_the_center_without_continuous_animation() {
        for count in [2, 6, 12, 18] {
            let mut cloud = arrangement();
            let specs: Vec<_> = (0..count)
                .map(|index| spec(&format!("sensor-{index}"), 10.0))
                .collect();
            cloud.set_targets(&specs);

            let mut frames = 0;
            for frame in 0..300 {
                cloud.advance(Duration::from_millis(16));
                frames = frame + 1;
                if !cloud.is_animating() {
                    break;
                }
            }

            assert!(
                !cloud.is_animating(),
                "cloud did not settle with {count} particles after {frames} frames: {:?}",
                cloud.positions()
            );
            let positions = cloud.positions();
            assert!(positions_are_separated(&positions, &vec![10.0; count]));
            assert!(positions.iter().all(|position| {
                position.center.x >= PANEL_PADDING + position.radius
                    && position.center.x <= cloud.width - PANEL_PADDING - position.radius
                    && position.center.y >= PANEL_PADDING + position.radius
                    && position.center.y <= cloud.height - PANEL_PADDING - position.radius
            }));
        }
    }
}
