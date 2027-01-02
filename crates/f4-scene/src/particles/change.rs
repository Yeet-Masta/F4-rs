//! What happens to particles while they live.

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::particles::{ColorModifier, FrameModifier, RotationModifier};
use glam::{Mat3, Vec3, Vec4Swizzles};

use super::{
    Particle,
    collide::Collider,
    emit::{about, any_direction},
    speed::{Carried, Inherited},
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
    /// Ends the turn if there are no particles. Each emitter is such a step. So what measures speed stands still while
    /// there are none, and the first ones get none.
    Rest,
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
        /// Whether they start turned to where they fly, as the camera sees it.
        follows_flight: bool,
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
    /// Gives new ones the speed of something that moves.
    Inherit(Inherited),
    /// Lets all of them go along with something that moves.
    Carry(Carried),
    /// Puts those that leave a box back in on its other side.
    Recycle {
        /// The corner of the box with the lowest coordinates, and its axes.
        corner: Transform,
        /// How long its sides are.
        size: Vec3,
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
    pub fn apply(&mut self, particles: &mut Vec<Particle>, moment: &Moment, random: &mut Random) {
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
                    particle.velocity += moment.wind * (particle.since(now) * *strength);
                }
            }
            &mut Self::Gravity { axis, to_point, strength, turbulence, decay } => {
                for particle in particles {
                    let pull = pull(&axis, to_point, strength, decay, particle.position, turbulence != 0.0);
                    let mut vary = || random.between(-1.0, 1.0) * turbulence;
                    let varied =
                        if turbulence == 0.0 { Vec3::ZERO } else { Vec3::from_array([(); 3].map(|()| vary())) };
                    particle.velocity += (pull + varied) * particle.since(now);
                }
            }
            &mut Self::Drag { axis, percentage, range, falloff } => {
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
            &mut Self::Bomb { axis, speed, decay, decay_kind, symmetry } => {
                for particle in particles {
                    let push = push(&axis, decay, decay_kind, symmetry, particle.position);
                    particle.velocity += push * (speed * particle.since(now));
                }
            }
            Self::Collide(colliders) => Collider::bounce_all(colliders, particles, moment),
            Self::Distance { .. } | Self::Rest => {}
            Self::Inherit(speed) => speed.measure(now),
            Self::Carry(speed) => speed.carry(particles, now),
            Self::Recycle { corner, size } => recycle(corner, *size, particles),
        }
    }

    /// Sets up a new particle. `camera` has its directions to the right, up and forward.
    pub fn start(&mut self, particle: &mut Particle, camera: &Mat3, random: &mut Random) {
        let (turn, has_axes, follows_flight) = match self {
            Self::Turn { turn, has_axes, follows_flight } => (turn, *has_axes, *follows_flight),
            Self::Inherit(speed) => return speed.start(particle, random),
            Self::Carry(speed) => return speed.start(particle),
            _ => return,
        };
        if has_axes {
            particle.axis = if turn.random_axis { any_direction(random) } else { turn.axis };
        }
        if follows_flight {
            turn.angle[0] = angle_of_flight(particle.velocity, camera);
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

/// How far something is turned from the camera's upper side to where it flies, as the camera sees it.
fn angle_of_flight(velocity: Vec3, camera: &Mat3) -> f32 {
    /// How far the axis of the turn can be from where the camera looks, if it turns the other way.
    const SAME_WAY: f32 = 0.5;
    let (right, up, forward) = (camera.x_axis, camera.y_axis, camera.z_axis);
    let flight = velocity.normalize_or_zero();
    let seen = (up * flight.dot(up) + right * flight.dot(right)).normalize_or_zero();
    let angle = seen.dot(up).clamp(-1.0, 1.0).acos();
    let axis = seen.cross(up).normalize_or_zero();
    if axis.distance(forward) < SAME_WAY { std::f32::consts::TAU - angle } else { angle }
}

fn recycle(corner: &Transform, size: Vec3, particles: &mut [Particle]) {
    let into_box = corner.inverse();
    for particle in particles {
        let inside = into_box.point(particle.position);
        particle.position = corner.point(((inside % size) + size) % size);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particles_start_turned_to_where_they_fly() {
        use std::f32::consts::{FRAC_PI_2, PI};
        // A camera that looks along y, with x to the right and z up.
        let camera = Mat3::from_cols(Vec3::X, Vec3::Z, Vec3::Y);
        let angles = [Vec3::Z, Vec3::X, Vec3::NEG_Z, Vec3::NEG_X].map(|flight| {
            // What goes away from the camera does not count.
            angle_of_flight(flight * 20.0 + Vec3::Y * 7.0, &camera)
        });
        let expected = [0.0, FRAC_PI_2, PI, 3.0 * FRAC_PI_2];
        assert!(angles.iter().zip(expected).all(|(a, b)| (a - b).abs() < 1e-3), "{angles:?}");
    }

    #[test]
    fn particles_come_back_on_the_other_side_of_the_box() {
        let corner = Transform { translation: Vec3::new(100.0, 0.0, 0.0), ..Transform::IDENTITY };
        let at = |x: f32, y: f32| Particle { position: Vec3::new(x, y, 5.0), ..Particle::default() };
        let mut particles = [at(105.0, 5.0), at(99.0, 21.0), at(131.0, -3.0)];
        recycle(&corner, Vec3::new(20.0, 10.0, 10.0), &mut particles);
        let places = particles.map(|particle| (particle.position.x, particle.position.y));
        assert_eq!(places, [(105.0, 5.0), (119.0, 1.0), (111.0, 7.0)]);
    }
}
