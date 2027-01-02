//! How fast somebody gets to the velocity that they want, on ground that may slope and move.

use glam::{Mat3, Vec3};

/// What somebody wants, and what they walk on. Lengths are in meters.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Steering {
    /// Where they look.
    pub forward: Vec3,
    /// The direction up.
    pub up: Vec3,
    /// The direction away from the ground.
    pub ground: Vec3,
    /// How the ground moves.
    pub ground_velocity: Vec3,
    /// How they move now.
    pub velocity: Vec3,
    /// How they want to move.
    pub wish: Wanted,
    /// Which part of the difference is made up for, from 0 to 1.
    pub gain: f32,
    /// By how much their velocity can change at most.
    pub most_change: f32,
}

/// A velocity that somebody wants to have on some ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Wanted {
    /// Backward, to the left and away from the ground.
    Along(Vec3),
    /// A direction in the world, which is laid onto the ground. It keeps its length, also where it goes uphill.
    World(Vec3),
}

impl Steering {
    /// The velocity that they get, or nothing if they look straight up or down.
    pub fn velocity(&self) -> Option<Vec3> {
        let right = self.forward.cross(self.up);
        if right.length_squared() < f32::EPSILON {
            return None;
        }
        let backward = right.normalize().cross(self.ground).normalize_or_zero();
        let left = backward.cross(self.ground).normalize_or_zero();
        let frame = Mat3::from_cols(backward, left, self.ground);
        let velocity = frame.transpose() * (self.velocity - self.ground_velocity);
        let wanted = match self.wish {
            Wanted::Along(velocity) => velocity,
            Wanted::World(velocity) => {
                let level = Vec3::new(-velocity.dot(self.forward), velocity.dot(left), 0.0);
                level.normalize_or_zero() * velocity.length()
            }
        };
        let change = wanted - velocity;
        let length = change.length();
        let part = if length * self.gain > self.most_change { self.most_change / length } else { self.gain };
        Some(frame * (velocity + change * part) + self.ground_velocity)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WALK: Steering = Steering {
        forward: Vec3::Y,
        up: Vec3::Z,
        ground: Vec3::Z,
        ground_velocity: Vec3::ZERO,
        velocity: Vec3::ZERO,
        wish: Wanted::World(Vec3::new(0.0, 2.0, 0.0)),
        gain: 1.0,
        most_change: 100.0,
    };

    #[test]
    fn a_wish_follows_the_slope() {
        assert!(WALK.velocity().unwrap().abs_diff_eq(Vec3::Y * 2.0, 1e-6));
        // One goes up as fast as on even ground.
        let uphill = Steering { ground: Vec3::new(0.0, -0.6, 0.8), ..WALK };
        assert!(uphill.velocity().unwrap().abs_diff_eq(Vec3::new(0.0, 1.6, 1.2), 1e-6));
    }

    #[test]
    fn velocity_changes_by_so_much_at_most() {
        let slow = Steering { most_change: 0.5, ground_velocity: Vec3::X, ..WALK };
        // Without moving, one goes backward on a belt at first.
        let velocity = slow.velocity().unwrap();
        assert!((velocity.distance(slow.velocity) - 0.5).abs() < 1e-6 && velocity.x > 0.0, "{velocity}");
        assert!(Steering { gain: 0.25, ..WALK }.velocity().unwrap().abs_diff_eq(Vec3::Y * 0.5, 1e-6));
    }

    #[test]
    fn nobody_walks_who_looks_straight_up() {
        assert_eq!(Steering { forward: Vec3::Z, ..WALK }.velocity(), None);
    }
}
