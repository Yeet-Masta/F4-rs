//! What the [rules](Rule) do that hold particles together.

use std::sync::Arc;

use glam::{Affine3A, Vec3};

use super::{
    super::{
        Cloth, Rule,
        fabric::{Bend, BendLink, BonePlane, CompressibleLink, Link, Range},
    },
    direction_and_length,
};

/// Two particles that a link holds, as they are now.
struct Pair {
    particles: [u16; 2],
    /// From the first to the second.
    direction: Vec3,
    length: f32,
}

impl Cloth {
    /// Applies the rule with a number once. `stiffness` is how much of its own is [left](Rule::softened).
    ///
    /// Most rules change how fast particles are. With `keeps_speed`, those that hold them near bones do not.
    pub fn apply_rule(&mut self, number: usize, stiffness: f32, keeps_speed: bool, bones: &[Affine3A]) {
        if stiffness <= 0.0 {
            return;
        }
        let fabric = Arc::clone(&self.fabric);
        match &fabric.rules[number] {
            Rule::Links(links) => links.iter().for_each(|link| self.apply_link(link, stiffness)),
            Rule::StretchLinks(links) => links.iter().for_each(|link| self.apply_stretch_link(link, stiffness)),
            Rule::BendLinks(links) => links.iter().for_each(|link| self.apply_bend_link(link, stiffness)),
            Rule::CompressibleLinks(links) => {
                links.iter().for_each(|link| self.apply_compressible_link(link, stiffness));
            }
            Rule::Bends { bends, has_rest } => {
                bends.iter().for_each(|bend| self.apply_bend(bend, *has_rest, stiffness));
            }
            Rule::Ranges { skin, ranges, stiffness: own, has_normals } => {
                for range in ranges {
                    let skin = self.vertices(*skin);
                    let vertex = usize::from(range.vertex);
                    let normal = has_normals.then(|| skin.normals[vertex]);
                    let pulled = self.pulled_back(range, skin.positions[vertex], normal, stiffness * own);
                    self.put(range.particle, pulled, keeps_speed);
                }
            }
            Rule::Planes(planes) => {
                for plane in planes {
                    if let Some(pushed) = self.pushed_up(plane, bones[plane.bone], stiffness) {
                        self.put(plane.particle, pushed, keeps_speed);
                    }
                }
            }
            Rule::Volume(volume) => self.apply_volume(volume, number, stiffness),
        }
    }

    fn position(&self, particle: u16) -> Vec3 {
        self.particles.positions[usize::from(particle)]
    }

    fn move_by(&mut self, particle: u16, way: Vec3) {
        self.particles.positions[usize::from(particle)] += way;
    }

    fn inverse_mass(&self, particle: u16) -> f32 {
        self.fabric.particles[usize::from(particle)].inverse_mass()
    }

    /// Puts a particle elsewhere, and if it is to keep its speed, also where it was before.
    fn put(&mut self, particle: u16, position: Vec3, keeps_speed: bool) {
        let old = std::mem::replace(&mut self.particles.positions[usize::from(particle)], position);
        if keeps_speed {
            let previous = &mut self.previous[usize::from(particle)];
            *previous = position - (old - *previous);
        }
    }

    fn pair(&self, particles: [u16; 2]) -> Pair {
        let [first, second] = particles.map(|particle| self.position(particle));
        let (direction, length) = direction_and_length(second - first);
        Pair { particles, direction, length }
    }

    /// Moves two particles towards each other. What is lighter moves more.
    fn bring_together(&mut self, pair: &Pair, way: f32) {
        let [first, second] = pair.particles;
        let way = pair.direction * way;
        self.move_by(first, way * self.inverse_mass(first));
        self.move_by(second, -way * self.inverse_mass(second));
    }

    fn apply_link(&mut self, link: &Link, stiffness: f32) {
        let pair = self.pair(link.particles);
        self.bring_together(&pair, (pair.length - link.length) * link.stiffness * stiffness);
    }

    /// Only the second particle moves, whatever its mass is.
    fn apply_stretch_link(&mut self, link: &Link, stiffness: f32) {
        let pair = self.pair(link.particles);
        let too_long = (pair.length - link.length).max(0.0);
        self.move_by(link.particles[1], -pair.direction * (too_long * link.stiffness * stiffness));
    }

    fn apply_bend_link(&mut self, link: &BendLink, stiffness: f32) {
        let pair = self.pair(link.particles);
        let pull = (pair.length - link.longest).max(0.0) * link.pull;
        let push = (link.shortest - pair.length).max(0.0) * link.push;
        self.bring_together(&pair, (pull - push) * stiffness);
    }

    fn apply_compressible_link(&mut self, link: &CompressibleLink, stiffness: f32) {
        let pair = self.pair(link.particles);
        let wanted = if pair.length < link.shortest {
            link.shortest
        } else if pair.length > link.length {
            link.length
        } else {
            return;
        };
        self.bring_together(&pair, (pair.length - wanted) * link.stiffness * stiffness);
    }

    /// Moves the corners of two triangles along the way from where their common side is to where it would be if they were
    /// flat. At rest this way can have some length along their normal.
    fn apply_bend(&mut self, bend: &Bend, has_rest: bool, stiffness: f32) {
        let [a, b, c, d] = bend.particles.map(|particle| self.position(particle));
        let [weight_a, weight_b, weight_c, weight_d] = bend.weights;
        let mut way = a * weight_a + b * weight_b + c * weight_c + d * weight_d;
        if has_rest {
            // The common side goes from the third to the fourth corner.
            let side = d - c;
            let (facing_a, size_a) = direction_and_length(side.cross(a - c));
            let (facing_b, size_b) = direction_and_length((b - c).cross(side));
            let (normal, _) = direction_and_length(facing_a + facing_b);
            way += normal * (size_a * size_b / side.length_squared() * bend.rest);
        }
        for (particle, weight) in bend.particles.into_iter().zip(bend.weights) {
            let part = stiffness * bend.stiffness * weight * self.inverse_mass(particle);
            self.move_by(particle, way * part);
        }
    }

    /// Where a particle goes that is too far from its vertex of the skin.
    fn pulled_back(&self, range: &Range, vertex: Vec3, normal: Option<Vec3>, stiffness: f32) -> Vec3 {
        let (direction, distance) = direction_and_length(self.position(range.particle) - vertex);
        let back = ((range.distance - distance) * stiffness).min(0.0);
        let pulled = self.position(range.particle) + direction * back;
        let Some(normal) = normal else { return pulled };

        // This is not softened by any stiffness.
        let [least, most] = range.along_normal;
        let along = direction.dot(normal) * (distance + back);
        pulled + normal * ((least - along).max(0.0) - (along - most).max(0.0))
    }

    /// Where a particle goes that is below its plane.
    fn pushed_up(&self, plane: &BonePlane, bone: Affine3A, stiffness: f32) -> Option<Vec3> {
        let normal = bone.transform_vector3(plane.normal);
        let position = self.position(plane.particle);
        let above = (position - Vec3::from(bone.translation)).dot(normal) + plane.offset;
        (above < 0.0).then(|| position - normal * (above * stiffness * plane.stiffness))
    }
}
