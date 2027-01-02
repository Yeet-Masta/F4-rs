//! What is known about the triangle that somebody stands on, and the ground around them.

use std::f32::consts::FRAC_1_SQRT_2;

use glam::{Vec2, Vec3};

use crate::{Location, Meshes, PathBuilder, Reach, TriangleAt, locate::distance_from_room, meshes::is_deleted};

impl Meshes {
    /// How high a triangle is at a position, and up to where somebody is on it. Beside the triangle, its closest corner
    /// or side counts, more or less. Nothing if it stands upright.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn span(&self, at: TriangleAt, position: Vec3) -> Option<[f32; 2]> {
        /// Twice the area of the smallest triangle that has a height.
        const SMALLEST: f32 = 1e-4;
        /// There is at least so much room over each triangle.
        const LEAST_ROOM: f32 = 170.0;

        let corners = self.corners(at);
        let [a, b, c] = corners;
        let area = (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        if area.abs() <= SMALLEST {
            return None;
        }
        let [a, b, c] = corners.map(|corner| (corner - position).truncate());
        let weights = [b.perp_dot(c), c.perp_dot(a), a.perp_dot(b)].map(|weight| (weight / area).clamp(0.0, 1.0));
        let sum: f32 = weights.iter().sum();
        let height = corners.iter().zip(weights).fold(0.0, |height, (corner, weight)| height + corner.z * weight) / sum;
        Some([height, height + self.triangle(at).height.max(LEAST_ROOM)])
    }

    /// How far a position is above the room over a triangle, or below the triangle: that is less than 0, and 0 is within.
    /// Nothing if it is beside it, too far away, or if the triangle is deleted.
    ///
    /// # Panics
    ///
    /// If its mesh is no longer loaded.
    pub fn rise(&self, at: TriangleAt, position: Vec3) -> Option<f32> {
        let is_there = !is_deleted(self.triangle(at));
        distance_from_room(self.mesh(at.mesh()), at.triangle(), position, &Reach::USUAL).filter(|_| is_there)
    }
}

impl PathBuilder<'_> {
    /// Whether one can go so far from a place in each of the eight directions, without climbing.
    pub fn has_ground_around(&self, from: Location, radius: f32) -> bool {
        const DIAGONAL: f32 = FRAC_1_SQRT_2;
        const DIRECTIONS: [Vec2; 8] = [
            Vec2::new(0.0, 1.0),
            Vec2::new(DIAGONAL, DIAGONAL),
            Vec2::new(1.0, 0.0),
            Vec2::new(DIAGONAL, -DIAGONAL),
            Vec2::new(0.0, -1.0),
            Vec2::new(-DIAGONAL, -DIAGONAL),
            Vec2::new(-1.0, 0.0),
            Vec2::new(-DIAGONAL, DIAGONAL),
        ];
        let can_go = |direction: Vec2| {
            let goal = from.position + (direction * radius).extend(0.0);
            self.go(Some(from), from.position, goal).is_ok()
        };
        radius > 0.0 && DIRECTIONS.into_iter().all(can_go)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        PathSettings, Walker,
        test_floor::{Floor, at},
        test_world::{TestWorld, info, map, outside},
    };

    #[test]
    fn a_triangle_has_a_height_and_room_above_it() {
        let mut meshes = Meshes::default();
        let mesh = Floor::new(2, 2).add(&mut meshes, 0x800);
        let place = at(&meshes, mesh, 60.0, 30.0);
        // The floor is at 0, with 200 above it.
        assert_eq!(meshes.span(place.at, place.position + Vec3::Z * 50.0), Some([0.0, 200.0]));
        let rise = |height| meshes.rise(place.at, place.position + Vec3::Z * height);
        assert_eq!([-65.0, -60.0, 50.0, 199.0].map(rise), [None, Some(-60.0), Some(0.0), Some(0.0)]);
        assert_eq!(meshes.rise(place.at, place.position + Vec3::X * 500.0), None);
    }

    #[test]
    fn nobody_has_ground_around_them_at_an_edge() {
        let mut meshes = Meshes::default();
        let mesh = Floor::new(4, 4).add(&mut meshes, 0x800);
        let (map, world) = (map([info(0x800, outside(), 200.0, &[0x801])]), TestWorld::default());
        let (settings, walker) = (PathSettings::default(), Walker::default());
        let builder =
            PathBuilder { map: &map, meshes: &meshes, surroundings: &world, settings: &settings, walker: &walker };
        let has_ground = |x, y, radius| builder.has_ground_around(at(&meshes, mesh, x, y), radius);
        assert!(has_ground(200.0, 210.0, 100.0));
        assert!(!has_ground(200.0, 310.0, 100.0));
        assert!(!has_ground(90.0, 210.0, 100.0));
        assert!(!has_ground(200.0, 210.0, 0.0));
    }
}
