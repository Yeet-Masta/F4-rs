//! What somebody stays away from: fixed places, edges of the meshes, others who walk, and what stands in the way.
//!
//! A [`Hazard`] makes ways longer that go through it, so the search for a path goes around. The rest is for who walks
//! already. [`Outline`](outline::Outline) and [`MovingBall`](outline::MovingBall) say when somebody would run into
//! something at a velocity, and [`choice::choose`] finds one at which they do not.
//!
//! Five helpers look after a path while somebody follows it, and each gives a [`Verdict`] on it:
//!
//! - [`Bounds`](bounds::Bounds): they would leave the meshes.
//! - [`Others`](others::Others): somebody stands in the way.
//! - [`Progress`](progress::Progress): they do not get ahead.
//! - [`Clearance`](clearance::Clearance): something is where they will be when they stop, such as a door.
//! - [`ahead::look`]: more of the way is loaded by now.

pub mod ahead;
pub mod bounds;
pub mod choice;
pub mod clearance;
pub mod doors;
pub mod edges;
pub mod others;
pub mod outline;
pub mod progress;
pub mod queue;
pub mod saved;

use glam::Vec3;

use crate::walk::Body;

/// Somebody who walks, as the helpers see them in a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Mover<'a> {
    /// How they stand and move.
    pub body: &'a Body,
    /// The level unit vector in which they move in the world, as
    /// [`direction_from_body`](crate::walk::angles::direction_from_body) gives it.
    pub direction: Vec3,
    /// How large they are.
    pub size: Size,
    /// How long the frame takes, in seconds.
    pub seconds: f32,
}

/// How large somebody is, in game units.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Size {
    /// How much room they take, from their middle.
    pub radius: f32,
    /// How much room they need on paths, from their middle.
    pub path_radius: f32,
    /// From their left to their right.
    pub width: f32,
    /// From their front to their back.
    pub length: f32,
    /// How tall they are.
    pub height: f32,
}

/// What is to become of somebody's path.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Verdict {
    /// Nothing is wrong with it.
    #[default]
    Continue,
    /// They stop for now, and look again in the next frame.
    Stop,
    /// They wait until a door is open.
    Wait,
    /// They need another path.
    Repath,
    /// They cannot go on, because of this place if it is known.
    Fail(Option<Trouble>),
}

/// A place where somebody did not get through.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trouble {
    /// Its middle.
    pub position: Vec3,
    /// How far it reaches.
    pub radius: f32,
}

/// A place to avoid, such as one where a fight goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hazard {
    /// Its middle, or one of its ends.
    pub position: Vec3,
    /// How far it reaches.
    pub radius: f32,
    /// So much more, as a part of the length, a way costs that goes right through the middle. It gets less toward the
    /// edge.
    pub cost: f32,
    /// What it looks like, and whether one can go through.
    pub kind: HazardKind,
}

/// The kinds of a [`Hazard`].
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum HazardKind {
    /// A sphere that one can go through.
    Sphere,
    /// Everything close to the line from the position to this one. For walking around it, only the first end counts.
    Line(Vec3),
    /// A sphere that nobody goes through, unless they start or end in there.
    Blocked,
}

impl Hazard {
    /// What it costs more to go through a point, as a part of the length of the way.
    fn cost_at(&self, point: Vec3) -> f32 {
        let offset = point - self.position;
        let distance_squared = match self.kind {
            HazardKind::Sphere | HazardKind::Blocked => offset.length_squared(),
            HazardKind::Line(end) => {
                let way = end - self.position;
                let (length_squared, along) = (way.length_squared(), offset.dot(way));
                if along < 0.0 {
                    offset.length_squared()
                } else if along > length_squared {
                    (point - end).length_squared()
                } else {
                    offset.length_squared() - along * along / length_squared
                }
            }
        };
        let radius_squared = self.radius * self.radius;
        if distance_squared < radius_squared { (1.0 - distance_squared / radius_squared) * self.cost } else { 0.0 }
    }
}

/// What all hazards together cost at a point.
pub(crate) fn cost_at(hazards: &[Hazard], point: Vec3) -> f32 {
    hazards.iter().fold(0.0, |cost, hazard| cost + hazard.cost_at(point))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hazards_cost_less_toward_their_edge() {
        let hazard = |kind| Hazard { position: Vec3::ZERO, radius: 10.0, cost: 4.0, kind };
        let sphere = hazard(HazardKind::Sphere);
        assert_eq!([0.0, 5.0, 10.0, 11.0].map(|x| sphere.cost_at(Vec3::X * x)), [4.0, 3.0, 0.0, 0.0]);
        // The line goes 20 to the east. Five beside it, and five beyond its end, are as far away.
        let line = hazard(HazardKind::Line(Vec3::X * 20.0));
        let points = [Vec3::new(15.0, 5.0, 0.0), Vec3::new(25.0, 0.0, 0.0), Vec3::new(-5.0, 0.0, 0.0)];
        assert_eq!(points.map(|point| line.cost_at(point)), [3.0; 3]);
        assert_eq!(cost_at(&[sphere, line], Vec3::Y * 5.0), 6.0);
    }
}
