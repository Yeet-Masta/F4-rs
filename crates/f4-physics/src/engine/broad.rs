//! Which bodies are near each other.

use glam::Vec3;
use slotmap::SecondaryMap;

use super::{
    Engine,
    body::{Activity, Body},
    grid::Box16,
};
use crate::{
    BodyKey,
    shape::Bounds,
    tree::{Leaf, Tree},
};

/// The bodies of the world by the cells that they can come into.
#[derive(Clone, Debug, Default)]
pub struct Surroundings {
    tree: Tree<BodyKey>,
    leaves: SecondaryMap<BodyKey, (Leaf, Bounds)>,
}

impl Surroundings {
    /// Adds a body, or says that its cells are others now.
    pub fn put(&mut self, body: BodyKey, cells: &Box16) {
        /// How many cells more a box in the tree has on each side. What moves slowly stays in it for some steps, in which
        /// the tree does not change.
        const SPARE: f32 = 4.0;

        let bounds = bounds(cells);
        if let Some((leaf, known)) = self.leaves.get(body).copied() {
            if known.with(bounds) == known {
                return;
            }
            self.tree.remove(leaf);
        }
        let bounds = bounds.grown(SPARE);
        self.leaves.insert(body, (self.tree.add(bounds, body), bounds));
    }

    /// Takes a body out.
    pub fn take(&mut self, body: BodyKey) {
        if let Some((leaf, _)) = self.leaves.remove(body) {
            self.tree.remove(leaf);
        }
    }

    /// Calls `visit` for each body that may be in some cells, in no order that means anything. Some are only near them.
    pub fn visit(&self, cells: &Box16, mut visit: impl FnMut(BodyKey)) {
        let sought = bounds(cells);
        let distance = |own: &Bounds| if own.touches(&sought) { 0.0 } else { f32::INFINITY };
        self.tree.visit(0.0, distance, |body| {
            visit(body);
            0.0
        });
    }
}

/// Cells as places. All their numbers are exact.
fn bounds(cells: &Box16) -> Bounds {
    let corner = |cell: [u16; 3]| Vec3::from_array(cell.map(f32::from));
    Bounds { min: corner(cells.min), max: corner(cells.max) }
}

impl Engine {
    /// Says that the cells of a body are others now, if it is in the world.
    pub(super) fn surround(&mut self, key: BodyKey) {
        if let Some(body) = self.bodies.get(key).filter(|body| body.is_added) {
            self.surroundings.put(key, &body.bounds);
        }
    }

    /// The pairs of bodies that came near each other since the last step and can collide, the lowest keys first.
    ///
    /// At least one of each pair is awake. Two that only the game moves have no contacts.
    pub(super) fn find_pairs(&self) -> Vec<[BodyKey; 2]> {
        let mut pairs = Vec::new();
        for (place, &key) in self.awake.iter().enumerate() {
            let Some(body) = self.bodies.get(key) else { continue };
            self.surroundings.visit(&body.bounds, |other_key| {
                let Some(other) = self.bodies.get(other_key) else { return };
                // Each of two that are awake finds the other one.
                let was_found = matches!(other.activity, Activity::Awake(other) if other <= place);
                if !was_found && came_near(body, other) && self.can_touch(key, other_key) {
                    pairs.push([key.min(other_key), key.max(other_key)]);
                }
            });
        }
        pairs.sort_unstable();
        pairs
    }

    /// Wakes what rests where something came that is awake.
    pub(super) fn wake_touched(&mut self, pairs: &[[BodyKey; 2]]) {
        for &body in pairs.iter().flatten() {
            if self.bodies.get(body).is_some_and(Body::is_resting) {
                self.mark(body);
            }
        }
        self.wake_marked();
    }
}

/// Whether two bodies can come into the same cells now, but could not in the last step. What goes through others never
/// comes near them.
fn came_near(one: &Body, other: &Body) -> bool {
    let is_solid = !one.goes_through && !other.goes_through;
    let is_near = one.bounds.touches(&other.bounds) && !one.last_bounds.touches(&other.last_bounds);
    is_solid && is_near && one.motion != other.motion
}

#[cfg(test)]
mod tests {
    use slotmap::SlotMap;

    use super::*;

    fn cells(low: u16, high: u16) -> Box16 {
        Box16 { min: [low; 3], max: [high; 3] }
    }

    #[test]
    fn bodies_are_found_where_they_are_now() {
        let mut keys = SlotMap::<BodyKey, ()>::with_key();
        let bodies: [BodyKey; 3] = std::array::from_fn(|_| keys.insert(()));
        let mut surroundings = Surroundings::default();
        for (body, low) in bodies.into_iter().zip([100, 200, 32_700]) {
            surroundings.put(body, &cells(low, low + 50));
        }
        let found = |surroundings: &Surroundings, sought: Box16| {
            let mut found = Vec::new();
            surroundings.visit(&sought, |body| found.push(body));
            found.sort_unstable();
            found
        };
        assert_eq!(found(&surroundings, cells(150, 200)), bodies[..2]);
        // Both ends of the grid count.
        assert_eq!(found(&surroundings, cells(32_750, 32_767)), bodies[2..]);
        surroundings.put(bodies[0], &cells(32_767, 32_767));
        assert_eq!(found(&surroundings, cells(150, 200)), [bodies[1]]);
        assert_eq!(found(&surroundings, cells(32_750, 32_767)), [bodies[0], bodies[2]]);
        surroundings.take(bodies[2]);
        surroundings.take(bodies[2]);
        assert_eq!(found(&surroundings, cells(0, 32_767)), bodies[..2]);
    }

    #[test]
    fn what_moves_a_little_is_still_found() {
        let mut keys = SlotMap::<BodyKey, ()>::with_key();
        let body = keys.insert(());
        let mut surroundings = Surroundings::default();
        for low in 100..200 {
            surroundings.put(body, &cells(low, low + 1));
            let mut count = 0;
            surroundings.visit(&cells(low + 1, low + 1), |_| count += 1);
            assert_eq!(count, 1, "at {low}");
        }
    }
}
