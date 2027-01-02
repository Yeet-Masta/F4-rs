//! Things that are laid on a grid beside others.

use f4_core::maths::Transform;
use f4_physics::{Bounds, Sought};
use glam::Vec3;

use super::{
    Item, Kind, Surroundings,
    item::{bounds_at, meters},
};

/// The corners of a box, the middles of its edges and sides, but not its own middle.
fn points(bounds: Bounds, at: &Transform) -> impl Iterator<Item = Vec3> {
    let steps = [bounds.min, bounds.center(), bounds.max];
    let places = (0..27).filter(|&index| index != 13);
    places.map(move |index| at.point(Vec3::new(steps[index % 3].x, steps[index / 3 % 3].y, steps[index / 9].z)))
}

/// What a thing at a place is laid beside: the nearest one that belongs to the settlement, and otherwise what the player
/// looks at.
pub(super) fn nearest<S: Surroundings>(around: &S, item: &Item<'_>, at: &Transform) -> Option<S::Thing> {
    /// How far away others can be, in meters.
    const REACH: f32 = 0.75;
    let own = item.blocks.iter().map(|block| bounds_at(&block.shape, &(*at * block.place)));
    let near = own.fold(Bounds::EMPTY, Bounds::with).grown(meters(REACH));
    let mut bodies = Vec::new();
    if !near.is_empty() {
        around.physics().bodies_in(near, Sought::default(), &mut bodies);
    }
    let own: Vec<_> = points(item.bounds, at).collect();
    let mut best = None;
    for thing in bodies.into_iter().filter_map(|body| around.owner(body)) {
        let Some(other) = around.neighbor(thing).filter(|other| other.is_member && other.kind != Kind::Wire) else {
            continue;
        };
        let distance = points(other.bounds, &other.place)
            .flat_map(|point| own.iter().map(move |own| own.distance_squared(point)))
            .fold(f32::MAX, f32::min);
        if best.is_none_or(|(_, least)| distance < least) {
            best = Some((thing, distance));
        }
    }
    let is_wire = |thing: &S::Thing| around.neighbor(*thing).is_some_and(|thing| thing.kind == Kind::Wire);
    best.map(|(thing, _)| thing).or_else(|| around.looked_at().filter(|thing| !is_wire(thing)))
}

#[cfg(test)]
mod tests {
    use f4_core::maths::Transform;
    use f4_physics::Bounds;
    use glam::Vec3;

    use super::points;

    #[test]
    fn a_box_has_26_points() {
        let points: Vec<_> = points(Bounds { min: -Vec3::ONE, max: Vec3::ONE }, &Transform::IDENTITY).collect();
        assert_eq!(points.len(), 26);
        assert!(points.iter().all(|point| point.abs().max_element() == 1.0));
        assert!(points.contains(&Vec3::new(-1.0, 0.0, 0.0)) && points.contains(&Vec3::new(1.0, 1.0, -1.0)));
    }
}
