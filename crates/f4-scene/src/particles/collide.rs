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
/// More than rounding changes a coordinate, as a part of it.
const STEP: f32 = 1.0 / (1 << 21) as f32;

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
            Shape::Sphere { center, .. } => (hit.point - center).normalize_or_zero(),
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
                if !is_inside && miss >= radius * radius {
                    return None;
                }
                let half = ((radius * radius - miss).abs() / speed).sqrt();
                // Those inside meet it where they would leave it.
                let after = if is_inside { nearest + half } else { nearest - half };
                let mut point = particle.position + velocity * after;
                if !is_inside {
                    // Rounding must not put it inside, where it could not get out again.
                    let largest = center.abs().max_element() + radius;
                    let gap = NEAR / radius + STEP * largest;
                    point = center + (point - center).normalize_or_zero() * (radius + gap);
                }
                (after < until - start).then_some(Hit { time: start + after, point })
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BALL: Shape = Shape::Sphere { center: Vec3::ZERO, radius: 2.0 };

    /// Where a particle on the x axis is that hits the ball within a second, when it does, and how fast it is then.
    fn bounce(x: f32, speed: f32) -> Option<[f32; 3]> {
        let particle = Particle { position: Vec3::X * x, velocity: Vec3::X * speed, ..Particle::default() };
        let (moment, mut particles) = (Moment { now: 1.0, last: 0.0, wind: Vec3::ZERO }, vec![particle]);
        let ball = Collider { shape: BALL, bounce: 0.5, removes: false };
        Collider::bounce_all(&[ball], &mut particles, &moment);
        let Particle { position, velocity, last_update, .. } = particles[0];
        (last_update > 0.0).then_some([position.x, last_update, velocity.x])
    }

    #[test]
    fn particles_bounce_off_the_near_side_of_a_ball() {
        let is_close = |found: Option<[f32; 3]>, expected: [f32; 3]| {
            found.is_some_and(|found| found.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-3))
        };
        // The original lets it fly to the far side, which it reaches at 2 after 0.75 seconds, and turns it there.
        assert!(is_close(bounce(-4.0, 8.0), [-2.0, 0.25, -4.0]));
        // That takes too long for this one, and so it is in the ball when the second is over.
        assert!(is_close(bounce(-4.0, 4.0), [-2.0, 0.5, -2.0]));
        // Those inside stay there, as in the original.
        assert!(is_close(bounce(0.0, 4.0), [2.0, 0.5, -2.0]));
        // Too slow, and the wrong way.
        assert_eq!([bounce(-4.0, 1.5), bounce(-4.0, -8.0)], [None; 2]);
    }

    #[test]
    fn particles_at_a_ball_do_not_get_in() {
        let center = Vec3::new(3000.0, -700.0, 50.0);
        let ball = Collider { shape: Shape::Sphere { center, radius: 30.0 }, bounce: 1.0, removes: false };
        for number in 0..100_u16 {
            let direction = Vec3::new(f32::from(number) - 50.0, 20.0, 10.0).normalize();
            let fall = Particle { velocity: direction * -10.0, ..Particle::default() };
            let mut particles = vec![Particle { position: center + direction * 31.0, ..fall.clone() }];
            for step in 0..3_u16 {
                // It is pushed back each time, right after it has hit the ball.
                particles[0].velocity = fall.velocity;
                let (last, now) = (f32::from(step), f32::from(step + 1));
                Collider::bounce_all(
                    std::slice::from_ref(&ball),
                    &mut particles,
                    &Moment { now, last, wind: Vec3::ZERO },
                );
                let Particle { position, velocity, .. } = &particles[0];
                assert!(velocity.dot(direction) > 0.0, "{number} gets in in step {step}");
                assert!((position.distance(center) - 30.0).abs() < 0.01, "{position} in step {step}");
            }
        }
    }
}
