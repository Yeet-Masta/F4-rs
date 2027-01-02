//! Lets cloth fall: what [`Operator::Simulate`](super::Operator::Simulate) does.
//!
//! Particles have no speed of their own. Where they were before says how fast they are, so whatever puts a particle
//! elsewhere makes it faster, too. The time of a step is cut into parts. In each of them all particles fall on, and then
//! the [rules](Rule) and the colliders put them where they may be, one after the other. None of these has the last word,
//! so the next part begins with what is still wrong.

mod collision;
mod rules;
mod volume;
mod wind;

use std::sync::Arc;

use glam::{Affine3A, Quat, Vec3};

pub use self::wind::Wind;
use super::{
    Cloth, Vertices,
    fabric::{Carrier, Particle, Share, Solve},
};

/// What a cloth has around it while it falls.
#[derive(Clone, Copy, Debug)]
pub struct Moment<'a> {
    /// Where its bones are at the end of the step, all that the fabric has numbers of.
    pub bones: &'a [Affine3A],
    /// How long the step is, in seconds.
    pub seconds: f32,
    /// What blows at it.
    pub winds: &'a [Wind],
}

impl Cloth {
    /// Lets a step go by, in which the cloth falls. `parts` and `order` are those of the operator.
    pub fn fall(&mut self, moment: &Moment, parts: u32, order: &[Solve]) {
        let fabric = Arc::clone(&self.fabric);
        let seconds = moment.seconds / self.slowdown;
        if let Some(carrier) = &fabric.carrier {
            self.carry(carrier, moment.bones[carrier.bone], seconds);
        }
        self.aim_colliders(moment.bones, seconds);

        let part_of_step = 1.0 / parts as f32;
        let part_seconds = seconds * part_of_step;
        let keeps_speed = parts != 1 || self.slowdown != 1.0;
        let held = self.held_particles();
        for part in 0..parts {
            self.move_colliders(part_seconds);
            self.move_held(&held, (part + 1) as f32 * part_of_step);
            self.advance(part_seconds, moment.winds);
            for &solve in order {
                match solve {
                    Solve::Rule(number) => {
                        let stiffness = fabric.rules[number].softened(part, parts, self.slowdown);
                        self.apply_rule(number, stiffness, keeps_speed, moment.bones);
                    }
                    Solve::Colliders => self.collide(part_seconds),
                }
            }
        }
        self.face_triangles();
    }

    /// Takes the particles along with a bone, as far as the [carrier](Carrier) wants it. They keep their speed.
    pub fn carry(&mut self, carrier: &Carrier, bone: Affine3A, seconds: f32) {
        let from = std::mem::replace(&mut self.carried_from, bone);
        let to_bone = from.inverse();
        let way = to_bone * bone;
        let (axis, angle) = axis_and_angle(Quat::from_mat3a(&way.matrix3));

        let part_of = |share: Option<Share>, speed| share.map_or(0.0, |share| share.part_at(speed));
        let move_part = part_of(carrier.moves, way.translation.length() / seconds);
        let turn_part = part_of(carrier.turns, angle.to_degrees() / seconds);
        if move_part <= 0.0 && turn_part <= 0.0 {
            return;
        }
        let turn = Quat::from_axis_angle(axis, angle * turn_part);
        let passed_on = Affine3A::from_rotation_translation(turn, (way.translation * move_part).into());
        let passed_on = from * passed_on * to_bone;

        let points = self.particles.positions.iter_mut().zip(&mut self.previous);
        for ((position, previous), particle) in points.zip(&self.fabric.particles) {
            if !particle.is_held() {
                *position = passed_on.transform_point3(*position);
                *previous = passed_on.transform_point3(*previous);
            }
        }
    }

    /// The particles that only bones move, each with its place before the step and after it.
    fn held_particles(&self) -> Vec<(usize, [Vec3; 2])> {
        let held = self.fabric.particles.iter().enumerate().filter(|(_, particle)| particle.is_held());
        held.map(|(number, _)| (number, [self.previous[number], self.particles.positions[number]])).collect()
    }

    /// Puts them where they are after some part of the step. Nothing else needs to know how fast they are.
    fn move_held(&mut self, held: &[(usize, [Vec3; 2])], part_of_step: f32) {
        for &(number, [start, end]) in held {
            let position = start * (1.0 - part_of_step) + end * part_of_step;
            self.particles.positions[number] = position;
            self.previous[number] = position;
        }
    }

    /// Moves each particle on with its speed, and lets it fall.
    pub fn advance(&mut self, seconds: f32, winds: &[Wind]) {
        let fabric = Arc::clone(&self.fabric);
        let speed_left = (1.0 - fabric.damping).max(0.0).powf(seconds);
        let pushes: Vec<_> = winds.iter().map(|wind| wind.push_on(&fabric)).collect();

        let normals = &self.particles.normals;
        let points = self.particles.positions.iter_mut().zip(&mut self.previous);
        for (((position, previous), &normal), particle) in points.zip(normals).zip(&fabric.particles) {
            if particle.is_held() {
                continue;
            }
            let way = *position - *previous;
            let pushed: Vec3 = pushes.iter().map(|push| push.on(normal, way / seconds)).sum();
            *previous = *position;
            *position += way * speed_left + (fabric.gravity + pushed) * (seconds * seconds);
        }
    }

    /// Finds out which way the cloth faces at each particle.
    pub fn face_triangles(&mut self) {
        /// How much a triangle that faces the other way counts, against 1 for all others. That it is not -1 looks like a
        /// mistake of the original, but it changes how wind pushes such cloth.
        const FLIPPED: f32 = -3.0;

        let Vertices { positions, normals } = &mut self.particles;
        normals.fill(Vec3::ZERO);
        for triangle in &self.fabric.triangles {
            let [a, b, c] = triangle.corners.map(|corner| positions[usize::from(corner)]);
            let facing = (b - a).cross(c - a) * if triangle.is_flipped { FLIPPED } else { 1.0 };
            for corner in triangle.corners {
                normals[usize::from(corner)] += facing;
            }
        }
        for normal in normals {
            *normal = direction_and_length(*normal).0;
        }
    }
}

impl Particle {
    /// Whether only bones move it.
    fn is_held(&self) -> bool {
        self.mass == 0.0
    }

    /// How easily it is moved.
    fn inverse_mass(&self) -> f32 {
        if self.is_held() { 0.0 } else { 1.0 / self.mass }
    }
}

impl Share {
    fn part_at(&self, speed: f32) -> f32 {
        let Self { speeds: [low, high], parts: [low_part, high_part] } = *self;
        if speed >= high {
            high_part
        } else if speed > low {
            low_part + (high_part - low_part) * (speed - low) / (high - low)
        } else {
            low_part
        }
    }
}

/// Which way a vector leads, and how far. One of length 0 leads nowhere.
fn direction_and_length(vector: Vec3) -> (Vec3, f32) {
    let length = vector.length();
    // What is not a number stays so: this is how others see that a cloth is torn.
    (if length == 0.0 { Vec3::ZERO } else { vector / length }, length)
}

/// What a rotation turns around, and by how much. The angle is never more than half a turn.
fn axis_and_angle(rotation: Quat) -> (Vec3, f32) {
    let shorter = if rotation.w < 0.0 { -rotation } else { rotation };
    let (axis, sine) = direction_and_length(shorter.xyz());
    (if sine == 0.0 { Vec3::X } else { axis }, 2.0 * sine.atan2(shorter.w))
}

#[cfg(test)]
mod tests;
