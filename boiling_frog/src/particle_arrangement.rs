use std::collections::HashMap;
use std::time::Duration;

const PANEL_PADDING: f64 = 12.0;
const PACKING_STEP: f64 = 2.0;
const PACKING_ATTEMPTS: usize = 20_000;
const COLLISION_EPSILON: f64 = 1.0e-6;

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    fn length(self) -> f64 {
        self.x.hypot(self.y)
    }

    fn dot(self, other: Self) -> f64 {
        self.x * other.x + self.y * other.y
    }
}

fn progress(elapsed: Duration, duration: Duration) -> f64 {
    if duration.is_zero() {
        1.0
    } else {
        (elapsed.as_secs_f64() / duration.as_secs_f64()).clamp(0.0, 1.0)
    }
}

fn eased_value(start: f64, target: f64, progress: f64) -> f64 {
    let eased_progress = progress * progress * (3.0 - 2.0 * progress);
    start + (target - start) * eased_progress
}

fn trajectory_position(
    start: Point,
    target: Point,
    start_velocity: Point,
    duration: Duration,
    elapsed: Duration,
) -> Point {
    if duration.is_zero() {
        return target;
    }
    let t = progress(elapsed, duration);
    let t2 = t * t;
    let t3 = t2 * t;
    let duration_seconds = duration.as_secs_f64();
    let start_tangent = duration_seconds * (t3 - 2.0 * t2 + t);
    let start_weight = 2.0 * t3 - 3.0 * t2 + 1.0;
    let target_weight = -2.0 * t3 + 3.0 * t2;
    Point {
        x: start.x * start_weight + start_velocity.x * start_tangent + target.x * target_weight,
        y: start.y * start_weight + start_velocity.y * start_tangent + target.y * target_weight,
    }
}

fn trajectory_velocity(
    start: Point,
    target: Point,
    start_velocity: Point,
    duration: Duration,
    elapsed: Duration,
) -> Point {
    if duration.is_zero() {
        return Point::default();
    }
    let t = progress(elapsed, duration);
    let t2 = t * t;
    let duration_seconds = duration.as_secs_f64();
    let start_weight = (6.0 * t2 - 6.0 * t) / duration_seconds;
    let tangent_weight = 3.0 * t2 - 4.0 * t + 1.0;
    let target_weight = (-6.0 * t2 + 6.0 * t) / duration_seconds;
    Point {
        x: start.x * start_weight + start_velocity.x * tangent_weight + target.x * target_weight,
        y: start.y * start_weight + start_velocity.y * tangent_weight + target.y * target_weight,
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticleSpec {
    pub id: String,
    pub radius: f64,
    pub vertical_priority: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ParticlePosition {
    pub id: String,
    pub center: Point,
    pub radius: f64,
}

#[derive(Clone, Debug)]
struct Particle {
    id: String,
    center: Point,
    motion_start: Point,
    target: Point,
    velocity: Point,
    motion_start_velocity: Point,
    radius: f64,
    start_radius: f64,
    target_radius: f64,
    elapsed_time: Duration,
    remaining_time: Duration,
    collided: bool,
    sliding_around: Option<String>,
}

pub struct ParticleArrangement {
    width: f64,
    height: f64,
    update_period: Duration,
    particles: Vec<Particle>,
}

impl ParticleArrangement {
    pub fn new(width: i32, height: i32, update_period: Duration) -> Self {
        Self {
            width: width.max(1) as f64,
            height: height.max(1) as f64,
            update_period,
            particles: Vec::new(),
        }
    }

    pub fn positions(&self) -> Vec<ParticlePosition> {
        self.particles
            .iter()
            .map(|particle| ParticlePosition {
                id: particle.id.clone(),
                center: particle.center,
                radius: particle.radius,
            })
            .collect()
    }

    pub fn position_at(&self, index: usize) -> Option<(Point, f64)> {
        self.particles
            .get(index)
            .map(|particle| (particle.center, particle.radius))
    }

    pub fn is_animating(&self) -> bool {
        self.particles.iter().any(|particle| {
            !particle.remaining_time.is_zero()
                && ((particle.center.x - particle.target.x)
                    .hypot(particle.center.y - particle.target.y)
                    > COLLISION_EPSILON
                    || particle.velocity.length() > COLLISION_EPSILON
                    || (particle.radius - particle.target_radius).abs() > COLLISION_EPSILON)
        })
    }

    pub fn set_targets(&mut self, specs: &[ParticleSpec]) {
        let Some(targets) = layout_targets(specs, self.width as i32, self.height as i32) else {
            return;
        };
        let previous: HashMap<String, Particle> = self
            .particles
            .drain(..)
            .map(|particle| (particle.id.clone(), particle))
            .collect();
        self.particles = specs
            .iter()
            .zip(targets)
            .map(|(spec, target)| {
                let previous_particle = previous.get(&spec.id);
                let center = previous_particle.map_or(target, |particle| particle.center);
                let radius = previous_particle.map_or(spec.radius, |particle| particle.radius);
                let velocity =
                    previous_particle.map_or(Point::default(), |particle| particle.velocity);
                Particle {
                    id: spec.id.clone(),
                    center,
                    motion_start: center,
                    target,
                    velocity,
                    motion_start_velocity: velocity,
                    radius,
                    start_radius: radius,
                    target_radius: spec.radius,
                    elapsed_time: Duration::ZERO,
                    remaining_time: self.update_period,
                    collided: false,
                    sliding_around: None,
                }
            })
            .collect();
        self.resolve_overlaps();
        for particle in &mut self.particles {
            particle.motion_start = particle.center;
        }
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

        for particle in &mut self.particles {
            let step_time = elapsed.min(particle.remaining_time);
            let next_elapsed = particle.elapsed_time + step_time;
            particle.radius = eased_value(
                particle.start_radius,
                particle.target_radius,
                progress(next_elapsed, self.update_period),
            );
        }

        for index in 0..self.particles.len() {
            let step_time = elapsed.min(self.particles[index].remaining_time);
            let step_seconds = step_time.as_secs_f64();
            if step_seconds <= 0.0 {
                continue;
            }
            let next_elapsed = self.particles[index].elapsed_time + step_time;
            let displacement = if self.particles[index].collided {
                Point {
                    x: self.particles[index].velocity.x * step_seconds,
                    y: self.particles[index].velocity.y * step_seconds,
                }
            } else {
                let from = trajectory_position(
                    self.particles[index].motion_start,
                    self.particles[index].target,
                    self.particles[index].motion_start_velocity,
                    self.update_period,
                    self.particles[index].elapsed_time,
                );
                let to = trajectory_position(
                    self.particles[index].motion_start,
                    self.particles[index].target,
                    self.particles[index].motion_start_velocity,
                    self.update_period,
                    next_elapsed,
                );
                Point {
                    x: to.x - from.x,
                    y: to.y - from.y,
                }
            };
            let sliding_index = self.particles[index]
                .sliding_around
                .as_ref()
                .and_then(|id| {
                    self.particles
                        .iter()
                        .position(|particle| &particle.id == id)
                });
            let (center, velocity, collided, sliding_around) =
                if let Some(obstacle_index) = sliding_index {
                    let (center, velocity, sliding_around) = follow_perimeter(
                        index,
                        obstacle_index,
                        displacement,
                        step_seconds,
                        self.width,
                        self.height,
                        &self.particles,
                    );
                    (center, velocity, true, sliding_around)
                } else {
                    slide_through_particles(
                        index,
                        displacement,
                        step_seconds,
                        self.width,
                        self.height,
                        &self.particles,
                    )
                };
            self.particles[index].center = keep_inside(
                center,
                self.particles[index].radius,
                self.width,
                self.height,
            );
            self.particles[index].elapsed_time = next_elapsed;
            self.particles[index].velocity = if collided || self.particles[index].collided {
                velocity
            } else {
                trajectory_velocity(
                    self.particles[index].motion_start,
                    self.particles[index].target,
                    self.particles[index].motion_start_velocity,
                    self.update_period,
                    next_elapsed,
                )
            };
            self.particles[index].collided |= collided;
            self.particles[index].sliding_around = sliding_around;
            self.particles[index].remaining_time = self.particles[index]
                .remaining_time
                .saturating_sub(step_time);
            if self.particles[index].remaining_time.is_zero() {
                if !self.particles[index].collided {
                    self.particles[index].center = self.particles[index].target;
                }
                self.particles[index].radius = self.particles[index].target_radius;
                self.particles[index].velocity = Point::default();
            }
        }
        self.resolve_overlaps();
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
                    let distance = delta.length();
                    let desired = self.particles[left].radius + self.particles[right].radius;
                    if distance >= desired - COLLISION_EPSILON {
                        continue;
                    }
                    had_overlap = true;
                    let normal = if distance <= COLLISION_EPSILON {
                        let angle = (left * 37 + right * 17) as f64 * 0.618;
                        Point {
                            x: angle.cos(),
                            y: angle.sin(),
                        }
                    } else {
                        Point {
                            x: delta.x / distance,
                            y: delta.y / distance,
                        }
                    };
                    let overlap = desired - distance + COLLISION_EPSILON;
                    self.particles[left].center.x -= normal.x * overlap * 0.5;
                    self.particles[left].center.y -= normal.y * overlap * 0.5;
                    self.particles[right].center.x += normal.x * overlap * 0.5;
                    self.particles[right].center.y += normal.y * overlap * 0.5;

                    for index in [left, right] {
                        self.particles[index].center = keep_inside(
                            self.particles[index].center,
                            self.particles[index].radius,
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

pub fn layout_targets(specs: &[ParticleSpec], width: i32, height: i32) -> Option<Vec<Point>> {
    let mut placed: Vec<(Point, f64)> = Vec::with_capacity(specs.len());
    let width = width.max(1) as f64;
    let height = height.max(1) as f64;
    let center = Point {
        x: width / 2.0,
        y: height / 2.0,
    };

    for spec in specs {
        let min_x = PANEL_PADDING + spec.radius;
        let max_x = width - PANEL_PADDING - spec.radius;
        let min_y = PANEL_PADDING + spec.radius;
        let max_y = height - PANEL_PADDING - spec.radius;
        if min_x > max_x || min_y > max_y {
            return None;
        }

        let priority = spec.vertical_priority.clamp(0.0, 1.0);
        let preferred = Point {
            x: center.x,
            y: center.y - (priority - 0.5) * height * 0.18,
        };
        let mut candidate = None;
        for index in 0..PACKING_ATTEMPTS {
            let angle = index as f64 * 2.399963229728653;
            let radial_distance = PACKING_STEP * (index as f64).sqrt();
            let point = Point {
                x: (preferred.x + angle.cos() * radial_distance).clamp(min_x, max_x),
                y: (preferred.y + angle.sin() * radial_distance).clamp(min_y, max_y),
            };
            if placed.iter().all(|(other_center, other_radius)| {
                (point.x - other_center.x).hypot(point.y - other_center.y)
                    >= spec.radius + other_radius - COLLISION_EPSILON
            }) {
                candidate = Some(point);
                break;
            }
        }

        let point = candidate?;
        placed.push((point, spec.radius));
    }

    Some(placed.into_iter().map(|(point, _)| point).collect())
}

fn keep_inside(point: Point, radius: f64, width: f64, height: f64) -> Point {
    Point {
        x: point.x.clamp(
            PANEL_PADDING + radius,
            (width - PANEL_PADDING - radius).max(PANEL_PADDING + radius),
        ),
        y: point.y.clamp(
            PANEL_PADDING + radius,
            (height - PANEL_PADDING - radius).max(PANEL_PADDING + radius),
        ),
    }
}

fn slide_through_particles(
    index: usize,
    remaining: Point,
    elapsed_seconds: f64,
    width: f64,
    height: f64,
    particles: &[Particle],
) -> (Point, Point, bool, Option<String>) {
    let mut center = particles[index].center;
    let mut velocity = Point {
        x: remaining.x / elapsed_seconds,
        y: remaining.y / elapsed_seconds,
    };

    if remaining.length() <= COLLISION_EPSILON {
        return (center, velocity, false, None);
    }

    let mut first_contact: Option<(f64, usize, Point)> = None;
    for (other_index, other) in particles.iter().enumerate() {
        if other_index == index {
            continue;
        }
        let relative = Point {
            x: center.x - other.center.x,
            y: center.y - other.center.y,
        };
        let combined_radius = particles[index].radius + other.radius;
        let c = relative.dot(relative) - combined_radius * combined_radius;
        let a = remaining.dot(remaining);
        let b = 2.0 * relative.dot(remaining);
        if c < -COLLISION_EPSILON || a <= COLLISION_EPSILON || b >= 0.0 {
            continue;
        }
        let discriminant = b * b - 4.0 * a * c;
        if discriminant < 0.0 {
            continue;
        }
        let contact_time = (-b - discriminant.sqrt()) / (2.0 * a);
        if !(0.0..=1.0).contains(&contact_time) {
            continue;
        }
        let contact = Point {
            x: center.x + remaining.x * contact_time,
            y: center.y + remaining.y * contact_time,
        };
        if first_contact.is_none_or(|(time, _, _)| contact_time < time) {
            first_contact = Some((contact_time, other_index, contact));
        }
    }

    let Some((contact_time, other_index, contact)) = first_contact else {
        center.x += remaining.x;
        center.y += remaining.y;
        return (center, velocity, false, None);
    };

    center = contact;
    let other = &particles[other_index];
    let separation = Point {
        x: center.x - other.center.x,
        y: center.y - other.center.y,
    };
    let distance = separation.length().max(COLLISION_EPSILON);
    let normal = Point {
        x: separation.x / distance,
        y: separation.y / distance,
    };
    let residual = Point {
        x: remaining.x * (1.0 - contact_time),
        y: remaining.y * (1.0 - contact_time),
    };
    let normal_speed = residual.dot(normal);
    let tangent = Point {
        x: residual.x - normal.x * normal_speed,
        y: residual.y - normal.y * normal_speed,
    };
    let tangent_distance = tangent.length();
    if tangent_distance <= COLLISION_EPSILON {
        return (center, Point::default(), true, None);
    }

    let combined_radius = particles[index].radius + other.radius + COLLISION_EPSILON;
    let direction = (normal.x * tangent.y - normal.y * tangent.x).signum();
    let angle = direction * tangent_distance / combined_radius;
    let steps = (tangent_distance / 1.0).ceil().max(1.0) as usize;
    let mut last_safe_center = center;
    for step in 1..=steps {
        let fraction = step as f64 / steps as f64;
        let rotation = angle * fraction;
        let rotated_normal = Point {
            x: normal.x * rotation.cos() - normal.y * rotation.sin(),
            y: normal.x * rotation.sin() + normal.y * rotation.cos(),
        };
        let candidate = Point {
            x: other.center.x + rotated_normal.x * combined_radius,
            y: other.center.y + rotated_normal.y * combined_radius,
        };
        if candidate.x < PANEL_PADDING + particles[index].radius
            || candidate.x > width - PANEL_PADDING - particles[index].radius
            || candidate.y < PANEL_PADDING + particles[index].radius
            || candidate.y > height - PANEL_PADDING - particles[index].radius
        {
            break;
        }
        if particles
            .iter()
            .enumerate()
            .any(|(candidate_index, particle)| {
                candidate_index != index
                    && (candidate.x - particle.center.x).hypot(candidate.y - particle.center.y)
                        < particles[index].radius + particle.radius - COLLISION_EPSILON
            })
        {
            break;
        }
        last_safe_center = candidate;
    }
    center = last_safe_center;
    let radial = Point {
        x: (center.x - other.center.x) / combined_radius,
        y: (center.y - other.center.y) / combined_radius,
    };
    let signed_speed =
        tangent_distance / (elapsed_seconds * (1.0 - contact_time).max(f64::EPSILON));
    velocity = Point {
        x: -radial.y * direction * signed_speed,
        y: radial.x * direction * signed_speed,
    };
    (center, velocity, true, Some(other.id.clone()))
}

fn follow_perimeter(
    index: usize,
    obstacle_index: usize,
    displacement: Point,
    elapsed_seconds: f64,
    width: f64,
    height: f64,
    particles: &[Particle],
) -> (Point, Point, Option<String>) {
    let particle = &particles[index];
    let obstacle = &particles[obstacle_index];
    let combined_radius = particle.radius + obstacle.radius + COLLISION_EPSILON;
    let radial = Point {
        x: particle.center.x - obstacle.center.x,
        y: particle.center.y - obstacle.center.y,
    };
    let distance = radial.length().max(COLLISION_EPSILON);
    let orbit_radius = distance.max(combined_radius);
    let normal = Point {
        x: radial.x / distance,
        y: radial.y / distance,
    };
    let tangent = Point {
        x: -normal.y,
        y: normal.x,
    };
    let direction = particle.velocity.dot(tangent).signum();
    let speed = displacement.length() / elapsed_seconds;
    if speed <= COLLISION_EPSILON || direction == 0.0 {
        return (particle.center, Point::default(), Some(obstacle.id.clone()));
    }

    let arc_distance = displacement.length();
    let angle = direction * arc_distance / combined_radius;
    let steps = (arc_distance / 1.0).ceil().max(1.0) as usize;
    let mut center = particle.center;
    let mut sliding_around = obstacle.id.clone();
    let mut velocity = Point::default();
    for step in 1..=steps {
        let rotation = angle * step as f64 / steps as f64;
        let rotated_normal = Point {
            x: normal.x * rotation.cos() - normal.y * rotation.sin(),
            y: normal.x * rotation.sin() + normal.y * rotation.cos(),
        };
        let candidate = Point {
            x: obstacle.center.x + rotated_normal.x * orbit_radius,
            y: obstacle.center.y + rotated_normal.y * orbit_radius,
        };
        if candidate.x < PANEL_PADDING + particle.radius
            || candidate.x > width - PANEL_PADDING - particle.radius
            || candidate.y < PANEL_PADDING + particle.radius
            || candidate.y > height - PANEL_PADDING - particle.radius
        {
            break;
        }
        let blocking_particle = particles
            .iter()
            .enumerate()
            .find(|(candidate_index, other)| {
                *candidate_index != index
                    && *candidate_index != obstacle_index
                    && (candidate.x - other.center.x).hypot(candidate.y - other.center.y)
                        < particle.radius + other.radius - COLLISION_EPSILON
            });
        if let Some((blocking_index, blocking)) = blocking_particle {
            let blocking_radial = Point {
                x: center.x - blocking.center.x,
                y: center.y - blocking.center.y,
            };
            let blocking_distance = blocking_radial.length().max(COLLISION_EPSILON);
            let blocking_normal = Point {
                x: blocking_radial.x / blocking_distance,
                y: blocking_radial.y / blocking_distance,
            };
            let blocking_tangent = Point {
                x: -blocking_normal.y,
                y: blocking_normal.x,
            };
            let incoming_tangent = Point {
                x: -rotated_normal.y * direction,
                y: rotated_normal.x * direction,
            };
            let blocking_radius =
                blocking_distance.max(particle.radius + blocking.radius + COLLISION_EPSILON);
            let rotation_step = (1.0 / blocking_radius).min(0.05);
            let direction = [1.0, -1.0]
                .into_iter()
                .filter_map(|direction| {
                    let rotation = direction * rotation_step;
                    let normal = Point {
                        x: blocking_normal.x * rotation.cos() - blocking_normal.y * rotation.sin(),
                        y: blocking_normal.x * rotation.sin() + blocking_normal.y * rotation.cos(),
                    };
                    let next = Point {
                        x: blocking.center.x + normal.x * blocking_radius,
                        y: blocking.center.y + normal.y * blocking_radius,
                    };
                    let is_free = next.x >= PANEL_PADDING + particle.radius
                        && next.x <= width - PANEL_PADDING - particle.radius
                        && next.y >= PANEL_PADDING + particle.radius
                        && next.y <= height - PANEL_PADDING - particle.radius
                        && particles
                            .iter()
                            .enumerate()
                            .all(|(candidate_index, other)| {
                                candidate_index == index
                                    || candidate_index == blocking_index
                                    || (next.x - other.center.x).hypot(next.y - other.center.y)
                                        >= particle.radius + other.radius - COLLISION_EPSILON
                            });
                    is_free.then_some((
                        direction,
                        incoming_tangent.dot(Point {
                            x: -normal.y,
                            y: normal.x,
                        }),
                    ))
                })
                .max_by(|left, right| left.1.total_cmp(&right.1))
                .map_or(0.0, |(direction, _)| direction);
            velocity = Point {
                x: blocking_tangent.x * direction * speed,
                y: blocking_tangent.y * direction * speed,
            };
            sliding_around = blocking.id.clone();
            break;
        }
        center = candidate;
    }

    if sliding_around == obstacle.id {
        let final_radial = Point {
            x: (center.x - obstacle.center.x) / orbit_radius,
            y: (center.y - obstacle.center.y) / orbit_radius,
        };
        velocity = Point {
            x: -final_radial.y * direction * speed,
            y: final_radial.x * direction * speed,
        };
    }
    (center, velocity, Some(sliding_around))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn spec(id: &str, radius: f64, priority: f64) -> ParticleSpec {
        ParticleSpec {
            id: id.to_string(),
            radius,
            vertical_priority: priority,
        }
    }

    fn arrangement() -> ParticleArrangement {
        ParticleArrangement::new(360, 240, Duration::from_millis(500))
    }

    fn set_position(arrangement: &mut ParticleArrangement, id: &str, center: Point, radius: f64) {
        arrangement.particles.push(Particle {
            id: id.to_string(),
            center,
            motion_start: center,
            target: center,
            velocity: Point::default(),
            motion_start_velocity: Point::default(),
            radius,
            start_radius: radius,
            target_radius: radius,
            elapsed_time: Duration::ZERO,
            remaining_time: Duration::from_millis(500),
            collided: true,
            sliding_around: None,
        });
    }

    fn positions_are_separated(positions: &[ParticlePosition], radii: &[f64]) -> bool {
        positions.iter().enumerate().all(|(index, position)| {
            positions
                .iter()
                .skip(index + 1)
                .enumerate()
                .all(|(offset, other)| {
                    let other_index = index + offset + 1;
                    (position.center.x - other.center.x).hypot(position.center.y - other.center.y)
                        >= radii[index] + radii[other_index] - 1.0e-4
                })
        })
    }

    #[test]
    fn layout_places_circles_without_overlap_and_inside_panel() {
        let specs: Vec<_> = (0..12)
            .map(|index| {
                spec(
                    &format!("sensor-{index}"),
                    14.0 + index as f64,
                    index as f64 / 11.0,
                )
            })
            .collect();
        let positions = layout_targets(&specs, 360, 240).unwrap();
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
                && point.x <= 360.0 - PANEL_PADDING - spec.radius
                && point.y >= PANEL_PADDING + spec.radius
                && point.y <= 240.0 - PANEL_PADDING - spec.radius
        }));
    }

    #[test]
    fn layout_returns_none_when_the_panel_cannot_contain_a_particle() {
        assert!(layout_targets(&[spec("large", 200.0, 0.5)], 360, 240).is_none());
    }

    #[test]
    fn free_particle_is_attracted_to_the_pane_center() {
        let target = layout_targets(&[spec("centered", 16.0, 0.5)], 360, 240).unwrap()[0];
        assert_eq!(target, Point { x: 180.0, y: 120.0 });
    }

    #[test]
    fn free_particle_arrives_at_target_after_one_update_period() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 16.0, 0.5)]);
        let start = cloud.positions()[0].center;
        cloud.set_targets(&[spec("a", 16.0, 0.0)]);
        let target = cloud.particles[0].target;
        let positions = cloud.advance(Duration::from_millis(500));
        assert!((positions[0].center.x - target.x).abs() < 1.0e-4);
        assert!((positions[0].center.y - target.y).abs() < 1.0e-4);
        assert_ne!(start, target);
    }

    #[test]
    fn free_motion_is_independent_of_frame_partitioning() {
        let mut one_frame = arrangement();
        let mut many_frames = arrangement();
        let targets = [spec("a", 16.0, 0.5)];
        one_frame.set_targets(&targets);
        many_frames.set_targets(&targets);
        one_frame.set_targets(&[spec("a", 16.0, 0.0)]);
        many_frames.set_targets(&[spec("a", 16.0, 0.0)]);
        one_frame.advance(Duration::from_millis(250));
        for _ in 0..15 {
            many_frames.advance(Duration::from_millis(16));
        }
        many_frames.advance(Duration::from_millis(10));
        let one = one_frame.positions()[0].center;
        let many = many_frames.positions()[0].center;
        assert!((one.x - many.x).abs() < 1.0e-4);
        assert!((one.y - many.y).abs() < 1.0e-4);
    }

    #[test]
    fn in_place_advancement_matches_collecting_positions() {
        let targets = [spec("a", 16.0, 0.3), spec("b", 12.0, 0.7)];
        let mut in_place = arrangement();
        let mut collecting = arrangement();
        in_place.set_targets(&targets);
        collecting.set_targets(&targets);
        let targets = [spec("a", 14.0, 0.8), spec("b", 18.0, 0.2)];
        in_place.set_targets(&targets);
        collecting.set_targets(&targets);

        in_place.advance_in_place(Duration::from_millis(125));
        let collected = collecting.advance(Duration::from_millis(125));

        assert_eq!(in_place.positions(), collected);
    }

    #[test]
    fn retargeting_preserves_velocity_and_eases_it_toward_the_new_path() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 16.0, 0.5)]);
        cloud.set_targets(&[spec("a", 16.0, 0.0)]);
        cloud.advance(Duration::from_millis(100));
        let prior_velocity = cloud.particles[0].velocity;
        assert!(prior_velocity.length() > 0.0);

        cloud.set_targets(&[spec("a", 16.0, 1.0)]);
        assert_eq!(cloud.particles[0].velocity, prior_velocity);

        cloud.advance(Duration::from_millis(1));
        let eased_velocity = cloud.particles[0].velocity;
        assert!(
            (eased_velocity.x - prior_velocity.x).hypot(eased_velocity.y - prior_velocity.y) < 1.0,
            "velocity changed abruptly: prior={prior_velocity:?}, current={eased_velocity:?}"
        );
    }

    #[test]
    fn radius_scaling_eases_in_and_out() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 10.0, 0.5)]);
        cloud.set_targets(&[spec("a", 20.0, 0.5)]);

        let start = cloud.positions()[0].radius;
        let early = cloud.advance(Duration::from_millis(100))[0].radius;
        let middle = cloud.advance(Duration::from_millis(150))[0].radius;
        let late = cloud.advance(Duration::from_millis(150))[0].radius;
        let end = cloud.advance(Duration::from_millis(100))[0].radius;

        assert_eq!(start, 10.0);
        assert!(early > start && early < 12.0, "early radius={early}");
        assert!((middle - 15.0).abs() < 1.0e-4);
        assert!(late > middle && late < 20.0);
        assert_eq!(end, 20.0);
    }

    #[test]
    fn head_on_collision_slides_the_remaining_motion_along_the_perimeter() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "moving", Point { x: 70.0, y: 120.0 }, 10.0);
        set_position(&mut cloud, "obstacle", Point { x: 100.0, y: 120.0 }, 10.0);
        cloud.particles[0].velocity = Point { x: 100.0, y: 0.0 };
        let positions = cloud.advance(Duration::from_millis(500));
        assert!((positions[0].center.x - 80.0).abs() < 1.0e-3);
        assert!((positions[0].center.y - 120.0).abs() < 1.0e-3);
        assert!(cloud.particles[0].velocity.length() < 1.0e-3);
    }

    #[test]
    fn glancing_collision_preserves_tangential_residual_motion() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "moving", Point { x: 70.0, y: 120.0 }, 10.0);
        set_position(&mut cloud, "obstacle", Point { x: 100.0, y: 120.0 }, 10.0);
        cloud.particles[0].velocity = Point { x: 100.0, y: 20.0 };
        let positions = cloud.advance(Duration::from_millis(500));
        assert!(positions[0].center.y > 120.0);
        assert!(
            (positions[0].center.x - 100.0).hypot(positions[0].center.y - 120.0) >= 20.0 - 1.0e-4
        );
        assert!((positions[0].center.x - 100.0).hypot(positions[0].center.y - 120.0) <= 20.01);
    }

    #[test]
    fn tangential_collision_motion_continues_across_animation_frames() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "moving", Point { x: 70.0, y: 120.0 }, 10.0);
        set_position(&mut cloud, "obstacle", Point { x: 100.0, y: 120.0 }, 10.0);
        cloud.particles[0].velocity = Point { x: 100.0, y: 20.0 };
        let first = cloud.advance(Duration::from_millis(150))[0].center;
        let second = cloud.advance(Duration::from_millis(150))[0].center;

        assert!(first.y > 120.0);
        assert!(second.y > first.y);
        assert!(((first.x - 100.0).hypot(first.y - 120.0) - 20.0).abs() < 0.01);
        assert!(
            ((second.x - 100.0).hypot(second.y - 120.0) - 20.0).abs() < 0.01,
            "second radial distance={}",
            (second.x - 100.0).hypot(second.y - 120.0)
        );
    }

    #[test]
    fn sliding_transfers_to_the_next_particle_perimeter() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "moving", Point { x: 120.0, y: 100.0 }, 10.0);
        set_position(&mut cloud, "first", Point { x: 100.0, y: 100.0 }, 10.0);
        set_position(
            &mut cloud,
            "second",
            Point {
                x: 100.0 + 39.0 * 0.9_f64.cos(),
                y: 100.0 + 39.0 * 0.9_f64.sin(),
            },
            10.0,
        );
        cloud.particles[0].velocity = Point { x: 0.0, y: 100.0 };
        cloud.particles[0].sliding_around = Some("first".to_string());

        let first = cloud.advance(Duration::from_millis(150));
        assert_eq!(cloud.particles[0].sliding_around.as_deref(), Some("second"));
        assert!(positions_are_separated(&first, &[10.0, 10.0, 10.0]));
        assert!(cloud.particles[0].velocity.length() > 0.0);

        let second = cloud.advance(Duration::from_millis(50));
        assert_ne!(
            second[0].center, first[0].center,
            "velocity={:?}",
            cloud.particles[0].velocity
        );
        assert!(positions_are_separated(&second, &[10.0, 10.0, 10.0]));
    }

    #[test]
    fn collision_never_moves_particles_through_each_other() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "left", Point { x: 70.0, y: 120.0 }, 10.0);
        set_position(&mut cloud, "right", Point { x: 100.0, y: 120.0 }, 10.0);
        cloud.particles[0].velocity = Point { x: 120.0, y: 0.0 };
        cloud.particles[1].velocity = Point { x: -120.0, y: 0.0 };
        for _ in 0..20 {
            let positions = cloud.advance(Duration::from_millis(25));
            assert!(positions_are_separated(&positions, &[10.0, 10.0]));
        }
    }

    #[test]
    fn particles_remain_inside_panel_during_long_motion() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "a", Point { x: 30.0, y: 30.0 }, 15.0);
        cloud.particles[0].velocity = Point {
            x: -100.0,
            y: -100.0,
        };
        for _ in 0..20 {
            cloud.advance(Duration::from_millis(25));
        }
        let point = cloud.positions()[0].center;
        assert!(point.x >= PANEL_PADDING + 15.0 && point.y >= PANEL_PADDING + 15.0);
    }

    #[test]
    fn zero_elapsed_time_does_not_move_particles() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 16.0, 0.5)]);
        assert!(!cloud.is_animating());
        cloud.set_targets(&[spec("a", 16.0, 0.0)]);
        assert!(cloud.is_animating());
        let before = cloud.positions();
        assert_eq!(cloud.advance(Duration::ZERO), before);
    }

    #[test]
    fn animation_becomes_idle_after_reaching_targets() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 16.0, 0.5)]);
        cloud.set_targets(&[spec("a", 16.0, 0.0)]);
        assert!(cloud.is_animating());

        cloud.advance(Duration::from_millis(500));

        assert!(!cloud.is_animating());
    }

    #[test]
    fn target_updates_keep_existing_particle_positions() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 12.0, 0.5), spec("b", 12.0, 0.5)]);
        cloud.advance(Duration::from_millis(100));
        let before: HashMap<_, _> = cloud
            .positions()
            .into_iter()
            .map(|position| (position.id, position.center))
            .collect();
        cloud.set_targets(&[spec("b", 12.0, 0.5), spec("a", 12.0, 0.0)]);
        for position in cloud.positions() {
            assert_eq!(Some(&position.center), before.get(&position.id));
        }
    }

    #[test]
    fn particles_stop_at_the_target_until_the_next_update() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 16.0, 0.5)]);
        cloud.set_targets(&[spec("a", 16.0, 0.0)]);
        let target = cloud.particles[0].target;
        cloud.advance(Duration::from_millis(500));
        let at_target = cloud.positions()[0].center;
        for _ in 0..10 {
            cloud.advance(Duration::from_millis(16));
        }
        assert_eq!(at_target, target);
        assert_eq!(cloud.positions()[0].center, target);
    }

    #[test]
    fn growing_radii_are_separated_before_the_new_layout_is_shown() {
        let mut cloud = arrangement();
        cloud.set_targets(&[
            spec("a", 10.0, 0.3),
            spec("b", 10.0, 0.7),
            spec("c", 10.0, 0.5),
        ]);
        cloud.advance(Duration::from_millis(100));
        cloud.set_targets(&[
            spec("a", 22.0, 0.3),
            spec("b", 22.0, 0.7),
            spec("c", 22.0, 0.5),
        ]);

        assert!(
            cloud
                .positions()
                .iter()
                .all(|position| position.radius == 10.0)
        );
        for expected_radius in [16.0, 22.0] {
            let positions = cloud.advance(Duration::from_millis(250));
            let radii: Vec<_> = positions.iter().map(|position| position.radius).collect();
            assert!(
                radii
                    .iter()
                    .all(|radius| (radius - expected_radius).abs() < 1.0e-4)
            );
            assert!(positions_are_separated(&positions, &radii));
        }
    }

    #[test]
    fn shrinking_radii_and_particle_positions_animate_together() {
        let mut cloud = arrangement();
        cloud.set_targets(&[
            spec("a", 22.0, 0.3),
            spec("b", 22.0, 0.7),
            spec("c", 22.0, 0.5),
        ]);
        cloud.advance(Duration::from_millis(500));
        cloud.set_targets(&[
            spec("a", 10.0, 0.3),
            spec("b", 10.0, 0.7),
            spec("c", 10.0, 0.5),
        ]);

        assert!(
            cloud
                .positions()
                .iter()
                .all(|position| position.radius == 22.0)
        );
        let positions = cloud.advance(Duration::from_millis(250));
        let radii: Vec<_> = positions.iter().map(|position| position.radius).collect();
        assert!(radii.iter().all(|radius| (radius - 16.0).abs() < 1.0e-4));
        assert!(positions_are_separated(&positions, &radii));

        let positions = cloud.advance(Duration::from_millis(250));
        let radii: Vec<_> = positions.iter().map(|position| position.radius).collect();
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
            .map(|(index, id)| spec(id, 13.0, index as f64 / 5.0))
            .collect();
        cloud.set_targets(&specs);

        for update in 0..12 {
            let mut retargeted = specs.clone();
            let particle_count = retargeted.len();
            for (index, item) in retargeted.iter_mut().enumerate() {
                item.vertical_priority = ((index * 5 + update * 3) % particle_count) as f64
                    / (particle_count - 1) as f64;
            }
            cloud.set_targets(&retargeted);
            for _ in 0..20 {
                let positions = cloud.advance(Duration::from_millis(25));
                let radii: Vec<_> = cloud
                    .particles
                    .iter()
                    .map(|particle| particle.radius)
                    .collect();
                assert!(
                    positions_are_separated(&positions, &radii),
                    "collision overlap after update {update}: {positions:?}"
                );
                assert!(cloud.particles.iter().all(|particle| {
                    particle.center.x >= PANEL_PADDING + particle.radius - 1.0e-4
                        && particle.center.x
                            <= cloud.width - PANEL_PADDING - particle.radius + 1.0e-4
                        && particle.center.y >= PANEL_PADDING + particle.radius - 1.0e-4
                        && particle.center.y
                            <= cloud.height - PANEL_PADDING - particle.radius + 1.0e-4
                }));
            }
        }
    }

    #[test]
    fn high_speed_motion_cannot_tunnel_through_a_particle() {
        let mut cloud = arrangement();
        set_position(&mut cloud, "moving", Point { x: 40.0, y: 120.0 }, 10.0);
        set_position(&mut cloud, "obstacle", Point { x: 120.0, y: 120.0 }, 10.0);
        cloud.particles[0].velocity = Point { x: 400.0, y: 0.0 };
        let positions = cloud.advance(Duration::from_millis(500));
        assert!(positions_are_separated(&positions, &[10.0, 10.0]));
        assert!(positions[0].center.x < positions[1].center.x);
    }

    #[test]
    fn removed_particles_disappear_and_new_particles_are_added() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("old", 12.0, 0.5)]);
        cloud.set_targets(&[spec("new", 12.0, 0.5)]);
        let positions = cloud.positions();
        assert_eq!(positions.len(), 1);
        assert_eq!(positions[0].id, "new");
    }

    #[test]
    fn adding_particles_to_a_moving_cloud_keeps_all_perimeters_separate() {
        let mut cloud = arrangement();
        cloud.set_targets(&[spec("a", 16.0, 0.1), spec("b", 16.0, 0.9)]);
        cloud.set_targets(&[
            spec("a", 16.0, 0.9),
            spec("b", 16.0, 0.1),
            spec("c", 16.0, 0.5),
        ]);
        let positions = cloud.positions();
        assert_eq!(positions.len(), 3);
        assert!(positions_are_separated(&positions, &[16.0, 16.0, 16.0]));
    }

    #[test]
    fn dense_motion_stays_separated_for_a_range_of_particle_counts() {
        for count in 2..=18 {
            let mut cloud = arrangement();
            let specs: Vec<_> = (0..count)
                .map(|index| {
                    spec(
                        &format!("sensor-{index}"),
                        5.0 + (index % 4) as f64,
                        index as f64 / (count - 1).max(1) as f64,
                    )
                })
                .collect();
            cloud.set_targets(&specs);
            for frame in 0..10 {
                let mut next = specs.clone();
                for (index, item) in next.iter_mut().enumerate() {
                    item.vertical_priority =
                        ((index * 7 + frame * 3) % count) as f64 / (count - 1).max(1) as f64;
                }
                cloud.set_targets(&next);
                for _ in 0..8 {
                    let positions = cloud.advance(Duration::from_millis(16));
                    let radii: Vec<_> = cloud
                        .particles
                        .iter()
                        .map(|particle| particle.radius)
                        .collect();
                    assert!(
                        positions_are_separated(&positions, &radii),
                        "particles overlapped with count={count}, frame={frame}"
                    );
                }
            }
        }
    }
}
