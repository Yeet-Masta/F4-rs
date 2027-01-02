//! Parts that snap to each other.

use f4_core::maths::{AngleOrder, Transform, rotation::to_angles};
use f4_physics::{Hit, Near, Pose, Shape};
use glam::{Mat3, Quat, Vec3};

use super::{
    Footing, InTheWay, Item, JOINED, Kind, Neighbor, Rules, Surroundings, add_new, filter_of, in_the_way,
    item::block_around, layer, sought,
};
use crate::settlement::snapping::{Match, Matches, Point, Search, names_fit};

/// How near to a point something has to be to be there.
const AT_POINT: f32 = 4.0;

/// What is at a point where something can snap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Joined<T> {
    /// The thing there.
    pub thing: Option<T>,
    /// Whether there is a joined mesh, and no thing.
    pub is_part: bool,
}

/// What is within `reach` of a place, besides the thing that asks.
///
/// For things that share power, only others count that share it too, and have a point there.
pub fn joined_at<S: Surroundings>(around: &S, own: S::Thing, place: Vec3, reach: f32) -> Joined<S::Thing> {
    let shares = around.neighbor(own).is_some_and(|own| own.shares_power);
    let mut joined = Joined { thing: None, is_part: false };
    for hit in near(around, place, reach, &[layer::STATIC, layer::ANIMATED]) {
        let Some(thing) = around.owner(hit.body) else {
            joined.is_part |= filter_of(around, &hit).group == JOINED;
            continue;
        };
        let counts = |other: Neighbor<'_>| !shares || other.shares_power && has_point_at(&other, place);
        if thing != own && around.neighbor(thing).is_some_and(counts) {
            return Joined { thing: Some(thing), is_part: false };
        }
    }
    joined
}

/// Whether a thing has a point for parts at a place.
fn has_point_at(thing: &Neighbor<'_>, place: Vec3) -> bool {
    const SAME: f32 = 2.0;
    let is_there = |point: &Point<'_>| thing.place.point(point.place).distance_squared(place) < SAME * SAME;
    thing.points.iter().any(|point| point.is_for_parts() && is_there(point))
}

/// The things that share power with one that stands `at` a place, because they are snapped to it.
pub fn shares_power_with<S: Surroundings>(around: &S, own: S::Thing, item: &Item<'_>, at: &Transform) -> Vec<S::Thing> {
    /// A little more than for other questions.
    const REACH: f32 = 8.0;
    let mut things = Vec::new();
    if item.traits.shares_power {
        for point in &item.points {
            let thing = joined_at(around, own, at.point(point.place), REACH).thing;
            let shares = |thing: &S::Thing| around.neighbor(*thing).is_some_and(|thing| thing.shares_power);
            if let Some(thing) = thing.filter(shares) {
                add_new(&mut things, thing);
            }
        }
    }
    things
}

/// The bodies near a place, each once and the nearest first.
fn near(around: &impl Surroundings, place: Vec3, reach: f32, layers: &[u8]) -> Vec<Hit> {
    let shape = Shape::Sphere { center: Vec3::ZERO, radius: reach };
    touching(around, &shape, Pose { position: place, rotation: Quat::IDENTITY }, layers)
}

/// The bodies that touch a shape, each once and the deepest first.
fn touching(around: &impl Surroundings, shape: &Shape, pose: Pose, layers: &[u8]) -> Vec<Hit> {
    let mut hits = Vec::new();
    around.physics().closest(&Near { shape, pose, distance: 0.0, sought: sought(layers) }, &mut hits);
    let mut bodies = Vec::new();
    hits.retain(|hit| {
        let is_new = !bodies.contains(&hit.body);
        bodies.push(hit.body);
        is_new
    });
    hits
}

/// A point of a held thing, and the one of another thing that it snaps to.
#[derive(Clone, Copy, Debug)]
pub(super) struct Snap<'a, T> {
    pub own: Point<'a>,
    pub to: Match<'a, T>,
}

/// Looks for a point that a thing at a place can snap to. `candidate` chooses between those that are as close.
///
/// Gives how many are as close, too.
pub(super) fn find<'a, S: Surroundings>(
    around: &'a S,
    item: &Item<'a>,
    at: &Transform,
    candidate: &mut usize,
) -> (usize, Option<Snap<'a, S::Thing>>) {
    use layer::{ANIMATED, NOT_COLLIDABLE, STATIC, TRANSPARENT_SMALL};
    let heading = to_angles(AngleOrder::Zxy, &at.rotation).z;
    let mut matches: Matches<'a, (S::Thing, usize)> = Matches::default();
    for (index, own) in item.points.iter().enumerate() {
        let place = at.point(own.place);
        if !around.is_in_view(place) {
            continue;
        }
        let search = Search { name: own.name, place, reach: item.snap_reach, heading };
        let layers = [STATIC, ANIMATED, NOT_COLLIDABLE, TRANSPARENT_SMALL];
        for hit in near(around, place, item.snap_reach, &layers) {
            let Some(thing) = around.owner(hit.body) else { continue };
            let Some(other) = around.neighbor(thing) else { continue };
            let is_free = |place: Vec3| {
                around.is_in_view(place)
                    && (other.ignores_others || {
                        let joined = joined_at(around, thing, place, AT_POINT);
                        joined.thing.is_none() && !joined.is_part
                    })
            };
            let points = other.points.iter().filter(|point| point.is_for_parts()).copied();
            matches.look_at(&search, (thing, index), &other.place, points, is_free);
        }
    }
    let count = matches.best.iter().len() + if matches.best.is_some() { matches.others.len() } else { 0 };
    if *candidate > count {
        *candidate = 0;
    }
    let chosen = candidate.checked_sub(1).and_then(|other| matches.others.get(other)).or(matches.best.as_ref());
    let snap = chosen.and_then(|found| {
        let (thing, index) = found.thing;
        let Match { point, place, rotation, distance_squared, turned_away, .. } = *found;
        let to = Match { thing, point, place, rotation, distance_squared, turned_away };
        Some(Snap { own: *item.points.get(index)?, to })
    });
    (count, snap)
}

impl<T: Copy> Snap<'_, T> {
    /// Where a thing at a place goes so that both points are at one place and look at each other. Its heading comes
    /// second.
    pub fn pose(&self, at: &Transform, heading: f32) -> (Vec3, f32) {
        let own = at.rotation * Mat3::from_quat(self.own.rotation);
        let turn = to_angles(AngleOrder::Zxy, &(own.transpose() * self.to.rotation)).z;
        let heading = turn - std::f32::consts::PI + heading;
        let turned = super::hold::standing(at.translation, heading);
        (self.to.place - turned.point(self.own.place) + at.translation, heading)
    }
}

/// What a thing that snaps to another one may go through.
#[derive(Debug)]
pub(super) struct Allowed<'a, T> {
    /// Things that do not count. Those that touch, but would snap as well, are added.
    pub things: &'a mut Vec<T>,
    /// The joined mesh that it stands on.
    pub part: Option<f4_physics::BodyKey>,
}

/// Whether a thing that would snap `at` a place is in something else there.
///
/// `shown` is the heading that the player saw last.
pub(super) fn is_blocked<S: Surroundings>(
    around: &S,
    item: &Item<'_>,
    at: &Transform,
    shown: f32,
    snap: &Snap<'_, S::Thing>,
    allowed: &mut Allowed<'_, S::Thing>,
    rules: &Rules,
) -> bool {
    use layer::{ANIMATED, BIPED, CLUTTER, LARGE_CLUTTER, STATIC, TRANSPARENT_SMALL};
    // Turrets and other people go through everything.
    if item.traits.is_person {
        return false;
    }
    let shape = block_around(item.snap_bounds(rules));
    let pose = Pose { position: at.translation, rotation: Quat::from_mat3(&at.rotation) };
    let layers = [STATIC, ANIMATED, CLUTTER, BIPED, TRANSPARENT_SMALL, LARGE_CLUTTER];
    let mut is_blocked = false;
    for hit in touching(around, &shape, pose, &layers) {
        if allowed.part == Some(hit.body) {
            continue;
        }
        is_blocked |= match in_the_way(around, &hit) {
            InTheWay::Never => false,
            InTheWay::Part => filter_of(around, &hit).group == JOINED,
            InTheWay::Thing(thing, _) if allowed.things.contains(&thing) => false,
            InTheWay::Thing(thing, kind) => {
                let may_be = matches!(kind, Kind::Person) || would_snap(around, thing, item, shown, snap, rules);
                if may_be {
                    allowed.things.push(thing);
                }
                !may_be
            }
        };
    }
    is_blocked
}

/// Whether a thing that is in the way would be snapped to the held one as well, such as the next wall of a corner.
///
/// The original compares places on the two models as if they had the same origin, which is only right for some parts.
fn would_snap<S: Surroundings>(
    around: &S,
    other: S::Thing,
    item: &Item<'_>,
    shown: f32,
    snap: &Snap<'_, S::Thing>,
    rules: &Rules,
) -> bool {
    /// How much it may be turned away, in radians.
    const TURNED: f32 = 0.01;
    let Some(thing) = around.neighbor(other) else { return false };
    let (mut fitting, mut rejected, mut is_target, mut snaps) = (0, 0, false, false);
    for own in &item.points {
        for point in thing.points.iter().filter(|point| point.is_for_parts()) {
            if other == snap.to.thing && *point == snap.to.point {
                is_target = true;
                continue;
            }
            if !names_fit(own.name, point.name) {
                continue;
            }
            fitting += 1;
            let rotation = thing.place.rotation * Mat3::from_quat(point.rotation);
            let turn = to_angles(AngleOrder::Zxy, &(rotation.transpose() * thing.place.rotation)).z;
            snaps = own.place.distance_squared(point.place) <= rules.touching * rules.touching
                && (turn - std::f32::consts::PI - shown).abs() < TURNED
                && joined_at(around, other, thing.place.point(point.place), AT_POINT).thing.is_none();
            if snaps {
                break;
            }
            rejected += 1;
        }
        if snaps {
            break;
        }
    }
    snaps || is_target && fitting == rejected
}

/// Whether the ground is so high that a snapped thing would be below it.
pub(super) fn is_buried<T>(item: &Item<'_>, at: &Transform, footing: &Footing<T>) -> bool {
    let top = at.translation.z - item.foot + item.height();
    let ground = footing.height.into_iter().chain(footing.height_in_middle).reduce(f32::min);
    // The original compares whole units.
    footing.is_ground && ground.is_some_and(|ground| ground.trunc() >= top.trunc())
}
