//! Branches that are bones.

use std::f32::consts::TAU;

use f4_core::maths::{Transform, direction};
use f4_formats::nif::{Block, Nif};
use glam::{Mat3, Quat, Vec3};

use super::Waves;
use crate::mesh::places;

/// The wind in a tree.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Breeze {
    /// Where it blows, with a length of 1.
    pub direction: Vec3,
    /// That of [`strength`](super::strength).
    pub strength: f32,
    /// How long it has moved the tree, in seconds.
    pub seconds: f32,
}

/// How a tree bends.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flexibility {
    /// How far its branches turn if they point where the wind comes from, in radians.
    pub front: f32,
    /// How far they turn if they point where it blows.
    pub back: f32,
    /// How far they turn around the trunk.
    pub side: f32,
    /// How fast they bend.
    pub rate: f32,
    /// How fast they turn around the trunk.
    pub side_rate: f32,
}

impl Flexibility {
    /// What the number in a tree's record means. 10 is the most that counts.
    pub fn new(branches: f32) -> Self {
        const MOST: f32 = 0.4;
        const FASTEST: f32 = 5.0;
        let flexibility = branches * 0.1;
        let back = (flexibility * MOST).clamp(0.0, MOST);
        let rate = (flexibility * FASTEST).clamp(0.0, FASTEST);
        Self { front: back * 0.75, back, side: back * 0.85, rate, side_rate: rate * 0.8 }
    }
}

/// A branch before the wind moves it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Branch {
    /// How it is turned on what it grows from.
    own: Mat3,
    /// From the world to what it grows from.
    into_parent: Mat3,
    /// Where it points, as seen from above.
    points_to: Vec3,
}

impl Branch {
    /// A branch of a model, by its place on what it grows from and by the places of both in the model.
    pub fn new(own: &Transform, parent: &Transform, in_model: &Transform) -> Self {
        Self {
            own: own.rotation,
            into_parent: parent.rotation.transpose(),
            points_to: direction(in_model.rotation.x_axis.with_z(0.0)),
        }
    }
}

/// The branches of a tree, from the lowest to the highest.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Branches(pub Vec<Branch>);

impl Branches {
    /// The branches of a mesh, if it is a tree that has some, and the number of the block of each.
    pub fn of_mesh(mesh: &Nif) -> Option<(Vec<usize>, Self)> {
        let bones = mesh.blocks.iter().find_map(|block| match block {
            Block::BSTreeNode(tree) => Some(&tree.branches),
            _ => None,
        })?;
        let places = places(mesh, &Transform::IDENTITY);
        let parent_of = |bone: usize| {
            let is_parent =
                |block: &Block| block.node().is_some_and(|node| node.children.iter().any(|link| link.0 == Some(bone)));
            mesh.blocks.iter().position(is_parent).and_then(|parent| places[parent]).unwrap_or_default()
        };
        let branch = |bone: usize| {
            let (own, in_model) = (mesh.blocks.get(bone)?.placed()?.transform, (*places.get(bone)?)?);
            Some((bone, in_model, Branch::new(&own, &parent_of(bone), &in_model)))
        };
        let mut branches: Vec<_> = bones.iter().filter_map(|bone| branch(bone.0?)).collect();
        branches.sort_by(|(_, a, _), (_, b, _)| a.translation.z.total_cmp(&b.translation.z));
        let (bones, branches) = branches.into_iter().map(|(bone, _, branch)| (bone, branch)).unzip();
        Some((bones, Self(branches)))
    }

    /// How many of them move at a distance, which is that of
    /// [`Fading::material_distance`](crate::fade::Fading::material_distance). The highest ones are still first.
    pub fn moving(&self, distance: f32) -> usize {
        const STILL: f32 = 0.85;
        let part = (1.0 - distance - STILL) * 10.000_004;
        (self.0.len() as f32 * part.clamp(0.0, 1.0)) as usize
    }

    /// How the first `count` branches are turned now, on what they grow from. `tree` is how the tree is turned.
    pub fn sway(
        &self,
        count: usize,
        tree: Mat3,
        breeze: &Breeze,
        flexibility: &Flexibility,
        waves: &Waves,
    ) -> Vec<Mat3> {
        let wind = tree.transpose() * breeze.direction;
        let turned = |(number, branch): (usize, &Branch)| {
            let time = (breeze.seconds + phase(number)) * breeze.strength;
            let waves = [flexibility.side_rate, flexibility.rate].map(|rate| waves.for_branches(time * rate));
            branch.turned(wind, flexibility, waves)
        };
        self.0.iter().take(count).enumerate().map(turned).collect()
    }
}

/// Branches do not move all at once.
fn phase(number: usize) -> f32 {
    const STEPS: f32 = 512.0;
    let step = (STEPS / TAU * number as f32) as usize % STEPS as usize;
    (step as f32 * (TAU / STEPS)).cos()
}

impl Branch {
    /// How it is turned by a wind, which is strong to the side and along itself by these numbers.
    fn turned(&self, wind: Vec3, flexibility: &Flexibility, [side, along]: [f32; 2]) -> Mat3 {
        let Flexibility { front, back, side: most_to_side, .. } = *flexibility;
        let across = Vec3::new(-wind.y, wind.x, 0.0);
        let with_wind = self.points_to.dot(wind);
        let most_along = if back == front {
            back
        } else {
            let part = (1.0 - (with_wind + 1.0) * 0.5 - back) / (front - back);
            part.clamp(0.0, 1.0).max(front).min(back)
        };
        let along = turn(self.into_parent * across, along * most_along);
        let side = turn(self.into_parent * Vec3::Z, side * most_to_side);
        Mat3::from_quat(side.slerp(along, with_wind.abs())) * self.own
    }
}

/// A turn around an axis, which does not need to have a length of 1.
fn turn(axis: Vec3, angle: f32) -> Quat {
    let (sine, cosine) = (angle * 0.5).sin_cos();
    Quat::from_vec4((axis * sine).extend(cosine))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stiff_trees_stand_still() {
        let place = Transform { rotation: Mat3::from_rotation_y(0.3), ..Transform::IDENTITY };
        let branches = Branches(vec![Branch::new(&place, &Transform::IDENTITY, &place); 20]);
        let sway = |flexibility: f32, time: f32| -> Vec<Mat3> {
            let (waves, flexibility) = (Waves::default(), Flexibility::new(flexibility));
            let breeze = Breeze { direction: Vec3::Y, strength: 0.05, seconds: time };
            branches.sway(20, Mat3::IDENTITY, &breeze, &flexibility, &waves)
        };
        assert!(sway(0.0, 3.0).iter().all(|turned| turned.abs_diff_eq(place.rotation, 1e-6)));
        let [now, later] = [3.0, 4.0].map(|time| sway(5.0, time));
        assert!(now.iter().zip(&later).all(|(now, later)| !now.abs_diff_eq(*later, 1e-4)));
        assert_ne!(now[0], now[1]);
    }

    #[test]
    fn fewer_branches_move_far_away() {
        let branches =
            Branches(vec![Branch::new(&Transform::IDENTITY, &Transform::IDENTITY, &Transform::IDENTITY); 30]);
        assert_eq!([0.0, 0.099, 0.2].map(|distance| branches.moving(distance)), [30, 15, 0]);
    }
}
