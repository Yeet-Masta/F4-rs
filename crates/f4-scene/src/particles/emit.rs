//! How particles start.

use std::f32::consts::TAU;

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::particles::Emitter;
use glam::Vec3;

use super::{Particle, body::BodySurface, clock::Burst};

/// Where particles start, in the space of the object that they come from.
#[derive(Clone, Debug)]
pub enum Source {
    /// Anywhere in a box with this width, height and depth.
    Box(Vec3),
    /// Anywhere in a sphere, most of them near the middle.
    Sphere {
        /// Its size.
        radius: f32,
    },
    /// Anywhere in a cylinder, most of them near the axis.
    Cylinder {
        /// Its width.
        radius: f32,
        /// How long it is.
        height: f32,
    },
    /// On triangles.
    Surface(Surface),
    /// On the skin of somebody.
    Body(BodySurface),
}

/// The surfaces that particles come from.
#[derive(Clone, Debug)]
pub struct Surface {
    /// Each with its place among the particles.
    pub shapes: Vec<(Transform, Choice<Triangle>)>,
    /// Which shape to take.
    pub choice: Choice<usize>,
    /// Whether particles fly off at a right angle to the surface.
    pub along_normals: bool,
    /// Whether they start anywhere on a triangle and not in its middle.
    pub anywhere: bool,
}

/// A triangle that particles come from.
#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    /// Its corners.
    pub corners: [Vec3; 3],
    /// The sum of what its corners take for the direction away from the surface.
    pub normal: Vec3,
}

/// Things of which some are taken more often.
#[derive(Clone, Debug)]
pub struct Choice<T> {
    /// Each with the chance that it is this one or one before it.
    items: Vec<(f32, T)>,
    /// The sum of their weights.
    pub weight: f32,
}

impl<T: Copy> Choice<T> {
    /// From things with their weights.
    pub fn new(items: impl IntoIterator<Item = (f32, T)>) -> Self {
        let mut weight = 0.0;
        let mut items: Vec<_> = items
            .into_iter()
            .map(|(more, item)| {
                weight += more;
                (weight, item)
            })
            .collect();
        for (chance, _) in &mut items {
            *chance /= weight;
        }
        Self { items, weight }
    }

    /// One of them. There is no need for a random number if there is no choice.
    pub fn pick(&self, random: &mut Random) -> Option<T> {
        if self.items.len() <= 1 {
            return self.items.first().map(|&(_, item)| item);
        }
        let number = random.unit();
        let index = self.items.partition_point(|&(chance, _)| chance < number);
        // Rounding can leave the last chance just below 1. The first is what the original has then.
        self.items.get(index).or(self.items.first()).map(|&(_, item)| item)
    }
}

/// The sine and cosine of an angle, which is taken down to a part of 512 of a turn.
///
/// The original has them in a table.
fn sine_and_cosine(angle: f32) -> (f32, f32) {
    const STEPS: f32 = 512.0;
    let step = (angle * (STEPS / TAU)) as i32 & 511;
    (step as f32 * (TAU / STEPS)).sin_cos()
}

/// A random direction for an axis.
pub fn any_direction(random: &mut Random) -> Vec3 {
    let (_, z) = sine_and_cosine(random.unit() * std::f32::consts::PI);
    let radius = (1.0 - z * z).sqrt();
    let (sine, cosine) = sine_and_cosine(random.unit() * TAU);
    Vec3::new(sine * radius, cosine * radius, z)
}

/// A number in the middle of a range, and how long the range is.
fn within([middle, range]: [f32; 2], random: &mut Random) -> f32 {
    middle + (random.unit() - 0.5) * range
}

/// A number, and how far to each side it can be.
pub fn about([middle, reach]: [f32; 2], random: &mut Random) -> f32 {
    middle + random.between(-1.0, 1.0) * reach
}

/// How old a new particle gets.
pub fn life_span(emitter: &Emitter, random: &mut Random) -> f32 {
    let life_span = within(emitter.life_span, random);
    if life_span <= 0.0 { 1e-6 } else { life_span }
}

/// A new particle. Without a place to start it is at `center`, where its system is.
pub fn start(emitter: &Emitter, source: &Source, place: &Transform, center: Vec3, random: &mut Random) -> Particle {
    let speed = within(emitter.speed, random);
    let (out, along) = sine_and_cosine(about(emitter.declination, random));
    let (sine, cosine) = sine_and_cosine(about(emitter.planar_angle, random));
    let velocity = Vec3::new(out * cosine, out * sine, along) * speed;
    let (position, velocity) = source.start(velocity, place, random).unwrap_or((center, velocity));
    let radius = about(emitter.radius, random);
    Particle { position, velocity, color: emitter.color, radius, size: 1.0, ..Particle::default() }
}

impl Source {
    /// The position and speed of a particle that starts with this speed.
    fn start(&self, velocity: Vec3, place: &Transform, random: &mut Random) -> Option<(Vec3, Vec3)> {
        let position = match self {
            Self::Box(size) => {
                let [depth, height, width] = std::array::from_fn(|_| random.unit() - 0.5);
                size * Vec3::new(width, height, depth)
            }
            Self::Sphere { radius } => {
                let radius = random.unit() * radius;
                let (sine, cosine) = sine_and_cosine(random.unit() * TAU);
                let (out, along) = sine_and_cosine(random.unit() * TAU);
                radius * Vec3::new(out * cosine, out * sine, along)
            }
            Self::Cylinder { radius, height } => {
                let radius = random.unit() * radius;
                let (sine, cosine) = sine_and_cosine(random.unit() * TAU);
                Vec3::new(radius * cosine, radius * sine, (random.unit() - 0.5) * height)
            }
            Self::Surface(surface) => return surface.start(velocity, random),
            Self::Body(surface) => return surface.start(velocity, random),
        };
        Some((place.point(position), place.rotation * velocity))
    }
}

impl Surface {
    fn start(&self, mut velocity: Vec3, random: &mut Random) -> Option<(Vec3, Vec3)> {
        let (place, triangles) = self.shapes.get(self.choice.pick(random)?)?;
        let Triangle { corners: [a, b, c], normal } = triangles.pick(random)?;
        if self.along_normals {
            velocity = normal.normalize_or_zero() * velocity.length();
        }
        let position = if self.anywhere { anywhere([a, b, c], random) } else { (a + b + c) / 3.0 };
        Some((place.point(position), place.rotation * velocity))
    }
}

/// A point on a triangle, where each is equally likely.
pub fn anywhere([a, b, c]: [Vec3; 3], random: &mut Random) -> Vec3 {
    let (from_first, to_last) = (random.unit().sqrt(), random.unit());
    a * (1.0 - from_first) + b * ((1.0 - to_last) * from_first) + c * (to_last * from_first)
}

/// The ages of new particles, if `amount` times as many are to be made. `rest` is what is left of the last one.
///
/// If there are more then, their ages start over. The original reads on behind the last one.
pub fn multiply(ages: &[f32], amount: f32, rest: &mut f32) -> impl Iterator<Item = f32> {
    let count = ages.len() as f32 * amount + *rest;
    *rest = count.fract();
    ages.iter().copied().cycle().take(count as usize)
}

/// Counts particles to make, and keeps what is left of the last one.
#[derive(Clone, Copy, Debug, Default)]
pub struct Counter {
    rest: f32,
}

impl Counter {
    /// How old the particles are that there are to make, the youngest first. `share` is the factor for their number at
    /// this distance.
    pub fn count(&mut self, burst: &Burst, share: f32) -> Vec<f32> {
        /// The most at once.
        const MOST: u16 = 15;
        let &Burst { from, to, start, stop, rate, .. } = burst;
        if rate <= 0.0 || start >= stop || to <= start || from >= stop {
            return Vec::new();
        }
        let (current, previous) = (to.min(stop) - start, (from - start).max(0.0));
        let births = (share * rate * current - share * rate * previous).max(0.0);
        let mut whole = births.floor();
        self.rest += births - whole;
        if self.rest >= 1.0 {
            self.rest -= 1.0;
            whole += 1.0;
        }
        let interval = 1.0 / (share * rate);
        (0..(whole as u16).min(MOST)).map(|index| f32::from(index) * interval).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many particles an emitter makes in the tenth of a second after 10 seconds, at 100 in a second.
    fn births(share: f32) -> usize {
        let burst = Burst { now: 10.1, from: 10.0, to: 10.1, start: 0.0, stop: 20.0, rate: 100.0 };
        Counter { rest: 0.5 }.count(&burst, share).len()
    }

    #[test]
    fn large_bodies_get_more_particles() {
        let mut rest = 0.5;
        let mut ages = |amount| multiply(&[0.0, 0.1], amount, &mut rest).collect::<Vec<_>>();
        assert_eq!(ages(1.0), [0.0, 0.1]);
        // 2 * 1.75 + 0.5 are 4, and then nothing is left for the next time.
        assert_eq!(ages(1.75), [0.0, 0.1, 0.0, 0.1]);
        assert_eq!([ages(0.25), ages(0.25)], [vec![], vec![0.0]]);
    }

    #[test]
    fn emitters_go_on_when_the_distance_changes() {
        // The original takes the particles until now times this factor, less those until the last time times the factor of
        // that time. If that was 0.51, it has 1,010 * 0.5 - 1,000 * 0.51 and makes none.
        assert_eq!(births(0.5), 5);
        // If it was 0.99, it has 1,010 - 1,000 * 0.99, and makes 15, which are the most at once.
        assert_eq!(births(1.0), 10);
        assert_eq!(births(0.0), 0);
    }
}
