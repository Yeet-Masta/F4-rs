//! What happens to particles while they live.

use f4_core::random::Random;
use f4_formats::nif::particles::{ColorModifier, FrameModifier, RotationModifier};
use glam::{Vec3, Vec4Swizzles};

use super::{
    Particle,
    collide::Collider,
    emit::{about, any_direction},
};

/// A direction and a place that forces go by, in the space of the particles.
#[derive(Clone, Copy, Debug)]
pub struct Axis {
    /// The place.
    pub origin: Vec3,
    /// The direction, one unit long.
    pub direction: Vec3,
}

/// How far a force reaches.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decay {
    /// It is the same everywhere.
    None,
    /// It is gone at a distance.
    Linear,
    /// It gets weaker and weaker.
    Exponential,
}

/// The shape of a blow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Symmetry {
    /// Away from a point.
    Sphere,
    /// Away from a line.
    Cylinder,
    /// Away from a plane.
    Plane,
}

/// One kind of change.
#[derive(Clone, Debug)]
pub enum Change {
    /// Lets particles get older, and takes away those that are too old.
    Age,
    /// Moves them as fast as they are.
    Move,
    /// Gives them a color by their age.
    Color(ColorModifier),
    /// Gives them a size by their age.
    Scale(Vec<f32>),
    /// Goes through the frames of their texture.
    Frames(FrameModifier),
    /// Turns them.
    Turn {
        /// How.
        turn: RotationModifier,
        /// Whether each has an axis. All others turn about the direction to the camera.
        has_axes: bool,
    },
    /// Lets the wind push them, by this factor.
    Wind(f32),
    /// Pulls them.
    Gravity {
        /// Where to, unless it is a point.
        axis: Axis,
        /// Whether it is a point.
        to_point: bool,
        /// How strong it is.
        strength: f32,
        /// How much it varies.
        turbulence: f32,
        /// How it gets weaker with the distance.
        decay: f32,
    },
    /// Slows them down in one direction.
    Drag {
        /// The direction, and where it works.
        axis: Axis,
        /// The part of the speed that they lose in a thirtieth of a second.
        percentage: f32,
        /// Up to which distance it works fully.
        range: f32,
        /// At which distance it ends.
        falloff: f32,
    },
    /// Pushes them away.
    Bomb {
        /// The middle, and the direction if it has one.
        axis: Axis,
        /// How strong it is.
        speed: f32,
        /// How far it reaches.
        decay: f32,
        /// How it gets weaker up to there.
        decay_kind: Decay,
        /// What it is that they fly away from.
        symmetry: Symmetry,
    },
    /// Lets them bounce off something.
    Collide(Vec<Collider>),
    /// Makes fewer and larger or smaller ones in the distance.
    Distance {
        /// Where that starts and ends. 7,200 units are 1.
        range: [f32; 2],
        /// Factor for the number at the end.
        number: f32,
        /// Factor for the size at the end.
        size: f32,
    },
}

/// What a change goes by.
#[derive(Clone, Copy, Debug)]
pub struct Moment {
    /// What time it is for the particles.
    pub now: f32,
    /// When the particles had their last turn.
    pub last: f32,
    /// Where the wind blows and how fast.
    pub wind: Vec3,
}

impl Change {
    /// Changes all particles.
    pub fn apply(&self, particles: &mut Vec<Particle>, moment: &Moment, random: &mut Random) {
        let now = moment.now;
        match self {
            Self::Age => grow_older(particles, now),
            Self::Move => {
                for particle in particles {
                    particle.position += particle.velocity * particle.since(now);
                    particle.last_update = now;
                }
            }
            Self::Color(colors) => particles.iter_mut().for_each(|particle| color(colors, particle)),
            Self::Scale(scales) => {
                for particle in particles {
                    particle.size = sample(scales, particle.part_of_life());
                }
            }
            Self::Frames(frames) => particles.iter_mut().for_each(|particle| next_frame(frames, particle, random)),
            Self::Turn { .. } => particles.iter_mut().for_each(|particle| turn(particle, now)),
            Self::Wind(strength) => {
                for particle in particles {
                    particle.velocity += moment.wind * (particle.since(now) * strength);
                }
            }
            &Self::Gravity { axis, to_point, strength, turbulence, decay } => {
                for particle in particles {
                    let pull = pull(&axis, to_point, strength, decay, particle.position, turbulence != 0.0);
                    let mut vary = || random.between(-1.0, 1.0) * turbulence;
                    let varied =
                        if turbulence == 0.0 { Vec3::ZERO } else { Vec3::from_array([(); 3].map(|()| vary())) };
                    particle.velocity += (pull + varied) * particle.since(now);
                }
            }
            &Self::Drag { axis, percentage, range, falloff } => {
                for particle in particles {
                    let distance = particle.position.distance(axis.origin);
                    let share = if distance <= range { 1.0 } else { 1.0 - (distance - range) / (falloff - range) };
                    if share > 0.0 {
                        /// How many times a second it loses that part.
                        const RATE: f32 = 30.0;
                        let lost = (particle.since(now) * RATE * percentage * share).min(1.0);
                        particle.velocity -= axis.direction * (particle.velocity.dot(axis.direction) * lost);
                    }
                }
            }
            &Self::Bomb { axis, speed, decay, decay_kind, symmetry } => {
                for particle in particles {
                    let push = push(&axis, decay, decay_kind, symmetry, particle.position);
                    particle.velocity += push * (speed * particle.since(now));
                }
            }
            Self::Collide(colliders) => Collider::bounce_all(colliders, particles, moment),
            Self::Distance { .. } => {}
        }
    }

    /// Sets up a new particle.
    pub fn start(&self, particle: &mut Particle, random: &mut Random) {
        let Self::Turn { turn, has_axes } = self else { return };
        if *has_axes {
            particle.axis = if turn.random_axis { any_direction(random) } else { turn.axis };
        }
        particle.angle = about(turn.angle, random);
        let speed = about(turn.speed, random);
        particle.rotation_speed = if turn.random_direction && random.unit() <= 0.5 { -speed } else { speed };
    }
}

fn grow_older(particles: &mut Vec<Particle>, now: f32) {
    // From the end, as the last one takes the place of one that is gone.
    for index in (0..particles.len()).rev() {
        let particle = &mut particles[index];
        particle.age += particle.since(now);
        if particle.age > particle.life_span {
            particles.swap_remove(index);
        }
    }
}

fn color(colors: &ColorModifier, particle: &mut Particle) {
    let &ColorModifier { fade_in, fade_out, first_end, second_start, second_end, third_start, .. } = colors;
    let [first, second, third] = colors.colors;
    let part = particle.part_of_life();
    let (to_second, to_third) = (second_start - first_end, third_start - second_end);
    let color = if to_second != 0.0 && part < second_start {
        first.lerp(second, ((part - first_end) / to_second).max(0.0))
    } else if to_third != 0.0 && part > second_end {
        second.lerp(third, ((part - second_end) / to_third).min(1.0))
    } else {
        second
    };
    let alpha = if fade_out != 0.0 && part > fade_out {
        second.w + (third.w - second.w) * ((part - fade_out) / (1.0 - fade_out))
    } else if fade_in != 0.0 && part < fade_in {
        first.w + (second.w - first.w) * (part / fade_in)
    } else {
        second.w
    };
    particle.color = color.xyz().extend(alpha);
}

/// The value at a part of evenly spread ones.
fn sample(values: &[f32], part: f32) -> f32 {
    let position = part.clamp(0.0, 1.0) * values.len().saturating_sub(1) as f32;
    let index = position as usize;
    let low = values.get(index).copied().unwrap_or(1.0);
    values.get(index + 1).map_or(low, |high| low + (high - low) * (position - index as f32))
}

fn next_frame(frames: &FrameModifier, particle: &mut Particle, random: &mut Random) {
    let mut from = |[start, range]: [f32; 2]| (random.between(0.0, range) + start) as i32;
    let count = *particle.frame_count.get_or_insert_with(|| from(frames.count) as u16);
    let step = (f32::from(count) * particle.part_of_life()) as i32;
    if particle.frame_step.is_some_and(|last| step <= last) {
        return;
    }
    let is_first = particle.frame_step.replace(step).is_none();
    particle.frame = if is_first {
        from(frames.start) as u8
    } else if f32::from(particle.frame) + 1.0 > frames.end {
        from(frames.loop_start) as u8
    } else {
        particle.frame + 1
    };
}

fn turn(particle: &mut Particle, now: f32) {
    use std::f32::consts::{PI, TAU};
    particle.angle += particle.rotation_speed * particle.since(now);
    if particle.angle > 10.0 * PI {
        particle.angle = 0.0;
    }
    while particle.angle > TAU {
        particle.angle -= TAU;
    }
}

/// How gravity changes the speed of a particle in a second.
fn pull(axis: &Axis, to_point: bool, strength: f32, decay: f32, position: Vec3, varies: bool) -> Vec3 {
    /// The unit of `strength`.
    const STRENGTH: f32 = 1.6;
    let offset = axis.origin - position;
    let (direction, distance) = if to_point {
        (offset.normalize_or_zero(), offset.length())
    } else {
        (axis.direction, offset.dot(axis.direction).abs())
    };
    if decay == 0.0 {
        return direction * (strength * STRENGTH);
    }
    // The original has it like this for a point whose pull varies and gets weaker.
    let direction = if varies { axis.direction } else { direction };
    direction * (strength * STRENGTH * (-decay * distance).exp())
}

/// How a blow changes the speed of a particle in a second, as a part of its strength.
fn push(axis: &Axis, decay: f32, decay_kind: Decay, symmetry: Symmetry, position: Vec3) -> Vec3 {
    let offset = position - axis.origin;
    if decay_kind != Decay::None && offset.length() > decay {
        return Vec3::ZERO;
    }
    let along = offset.dot(axis.direction);
    let away = match symmetry {
        Symmetry::Sphere => offset,
        Symmetry::Cylinder => offset - axis.direction * along,
        Symmetry::Plane => axis.direction * along,
    };
    let distance = away.length();
    let share = match decay_kind {
        Decay::None => 1.0,
        Decay::Linear => (decay - distance) / decay,
        Decay::Exponential => (-distance / decay).exp(),
    };
    let direction = match symmetry {
        // In the plane itself it goes along the axis.
        Symmetry::Plane if along == 0.0 => axis.direction,
        _ => away.normalize_or_zero(),
    };
    direction * share
}
