//! What particles bounce off.

use glam::Vec3;

use super::{Particle, change::Moment};

/// Something that particles bounce off.
#[derive(Clone, Debug)]
pub struct Collider {
    /// Its shape.
    pub shape: Shape,
    /// The part of the speed that they keep.
    pub bounce: f32,
    /// Whether they are gone afterwards.
    pub removes: bool,
}

/// Its shape, in the space of the particles.
#[derive(Clone, Copy, Debug)]
pub enum Shape {
    /// A rectangle.
    Rectangle {
        /// Its middle.
        center: Vec3,
        /// The direction away from it.
        normal: Vec3,
        /// The directions of its sides, and the square of half their lengths.
        sides: [(Vec3, f32); 2],
    },
    /// A sphere.
    Sphere {
        /// Its middle.
        center: Vec3,
        /// Its size.
        radius: f32,
    },
}

/// A particle that meets something.
struct Hit {
    /// When.
    time: f32,
    /// Where.
    point: Vec3,
}

/// What counts as no distance.
const NEAR: f32 = 0.001;

impl Collider {
    /// Lets all particles bounce off the first thing that they meet.
    ///
    /// Their last turn is then when they met it, and for all others the last turn of the particle system.
    pub fn bounce_all(colliders: &[Self], particles: &mut Vec<Particle>, moment: &Moment) {
        let mut index = 0;
        while let Some(particle) = particles.get_mut(index) {
            index += 1;
            let mut first = None;
            let mut until = moment.now;
            for collider in colliders {
                if let Some(hit) = collider.shape.hit(particle, moment.last, until) {
                    until = hit.time;
                    first = Some((collider, hit));
                }
            }
            particle.last_update = if first.is_some() { until } else { moment.last };
            if let Some((collider, hit)) = first {
                collider.bounce(particle, &hit, moment.now);
                if collider.removes {
                    // The last one takes its place, and the original does not look at it.
                    particles.swap_remove(index - 1);
                }
            }
        }
    }

    fn bounce(&self, particle: &mut Particle, hit: &Hit, now: f32) {
        let normal = match self.shape {
            Shape::Rectangle { normal, .. } => normal,
            Shape::Sphere { center, radius } => (hit.point - center) / radius,
        };
        let speed = particle.velocity.dot(normal);
        let along = particle.velocity - normal * speed;
        particle.velocity = match self.shape {
            Shape::Rectangle { .. } if hit.time == now && speed < NEAR => along,
            _ => (along - normal * speed) * self.bounce,
        };
        particle.position = hit.point;
    }
}

impl Shape {
    fn hit(&self, particle: &Particle, start: f32, until: f32) -> Option<Hit> {
        match *self {
            Self::Rectangle { center, normal, sides } => {
                let is_inside = |point: Vec3| {
                    sides.iter().all(|&(side, half)| (side * (point - center).dot(side)).length_squared() < half)
                };
                let distance = (particle.position - center).dot(normal);
                if distance.abs() < NEAR {
                    let hit = Hit { time: start, point: particle.position };
                    return is_inside(hit.point).then_some(hit);
                }
                let duration = until - start;
                let travel = normal.dot(particle.velocity * duration);
                let end = distance + travel;
                if end.abs() < NEAR || end * distance >= 0.0 {
                    return None;
                }
                let after = -(duration * distance / travel);
                let mut point = particle.position + particle.velocity * after;
                if (point - center).dot(normal) * distance < 0.0 {
                    // Rounding has put it on the other side.
                    const STEP: f32 = 1.0 / (1 << 21) as f32;
                    point += normal * (STEP * point.abs().max_element()).copysign(distance);
                }
                is_inside(point).then_some(Hit { time: start + after, point })
            }
            Self::Sphere { center, radius } => {
                let (offset, velocity) = (particle.position - center, particle.velocity);
                let height = offset.length_squared() - radius * radius;
                let is_inside = height < -NEAR;
                let approach = -velocity.dot(offset);
                if height.abs() <= NEAR || !(is_inside || approach > 0.0) {
                    return None;
                }
                let speed = velocity.length_squared();
                let nearest = approach / speed;
                let miss = (velocity * nearest + offset).length_squared();
                let half = ((radius * radius - miss).abs() / speed).sqrt();
                if !is_inside && miss >= radius * radius {
                    return None;
                }
                // The original lets particles into the sphere and stops them where they would leave it.
                let after = if miss < radius * radius { nearest + half } else { nearest - half };
                let point = particle.position + velocity * after;
                (after < until - start).then_some(Hit { time: start + after, point })
            }
        }
    }
}
