//! Things that are put against a wall or a ceiling.

use f4_core::maths::{AngleOrder, Transform, direction, rotation::from_angles};
use f4_physics::{BodyKey, Bounds, Hit, Near, Pose, Sought, Sweep};
use glam::{DMat3, DVec3, Quat, Vec3};

use super::{
    Block, Footing, InTheWay, Item, JOINED, Kind, Rules, Surroundings, View, add_new, along, filter_of,
    ground::Floors,
    hold::standing,
    in_the_way,
    item::{bounds_at, bounds_of, meters},
    layer, sought,
};

/// Where a thing goes that is put against something.
#[derive(Clone, Debug)]
pub(super) struct Lean<T> {
    /// Where it is then. Something that does not fit there is shown there too.
    pub place: Vec3,
    /// How it is turned about the vertical axis.
    pub heading: f32,
    /// Whether it holds there.
    pub holds: bool,
    /// What it is put against.
    pub things: Vec<T>,
    /// The joined meshes that it is put against.
    pub parts: Vec<BodyKey>,
}

/// What the four corners of a thing found in front of them.
#[derive(Clone, Debug)]
struct Corners<T> {
    /// Where each came to, or where it began if nothing was there.
    places: [Vec3; 4],
    /// Which of them met something.
    met: [bool; 4],
    /// How far the nearest one came.
    nearest: f32,
    /// Whether there is a door that gives way.
    has_door: bool,
    things: Vec<T>,
    parts: Vec<BodyKey>,
}

/// Puts a thing against the wall that the player looks at. `angles` are those of the thing.
pub(super) fn lean<S: Surroundings>(
    around: &S,
    item: &Item<'_>,
    view: &View,
    place: Vec3,
    angles: Vec3,
    footing: &mut Footing<S::Thing>,
    rules: &Rules,
) -> Lean<S::Thing> {
    /// How steep a wall has to be, as the upward part of its normal.
    const LEVEL: f32 = 0.2;
    /// How many corners have to meet it.
    const ENOUGH: usize = 3;
    /// How many times as far as a thing drops the wall can be.
    const REACH: f32 = 4.0;

    let mut lean = Lean { place, heading: angles.z, holds: false, things: Vec::new(), parts: Vec::new() };
    let Some(block) = item.blocks.first() else { return lean };
    let ahead = direction(view.direction);
    let turned = from_angles(AngleOrder::Zxy, angles);
    // The corners begin beside the player, and not behind a wall.
    let back = -ahead * (view.player - place).truncate().length();
    let way = ahead * meters(rules.drop) * REACH - back;
    let corners = face(bounds_of(&block.shape), ahead.y > 0.0, rules);
    let middle = place + turned * block.place.translation;
    let from = standing(middle + back, view.heading);
    let found = search(around, corners.map(|corner| from.point(corner)), way);

    let count = found.met.iter().filter(|met| **met).count();
    let wall = (count >= ENOUGH).then(|| normal(&found)).filter(|normal| normal.z.abs() <= LEVEL);
    if let Some(normal) = wall {
        let normal = if way.dot(normal) > 0.0 { -normal } else { normal };
        let front = turned * Vec3::NEG_Y;
        let angle = front.dot(normal).clamp(-1.0, 1.0).acos();
        let is_left = normal.cross(Vec3::Z).dot(front) > 0.0;
        lean.heading += if is_left { -angle } else { angle };
        lean.place = found.places.iter().sum::<Vec3>() / 4.0;
        lean.holds = is_flat(&corners, &found.places) && !found.has_door;
        lean.things = found.things;
        lean.parts = found.parts;
    } else if count > 0 {
        lean.place = place + back + ahead * found.nearest;
        lean.holds = true;
        footing.is_unsupported = true;
    }
    lean
}

/// The corners of the side of a box that looks to the wall, one after the other.
fn face(bounds: Bounds, is_north: bool, rules: &Rules) -> [Vec3; 4] {
    let most = Vec3::splat(meters(rules.wall_size));
    let (min, max) = (bounds.min.max(-most), bounds.max.min(most));
    let y = if is_north { max.y } else { min.y };
    [(max.x, max.z), (max.x, min.z), (min.x, min.z), (min.x, max.z)].map(|(x, z)| Vec3::new(x, y, z))
}

/// Follows a line from each corner until something is there.
fn search<S: Surroundings>(around: &S, from: [Vec3; 4], way: Vec3) -> Corners<S::Thing> {
    use layer::{ANIMATED, CLUTTER, GROUND, LARGE_CLUTTER, STATIC, TERRAIN};
    let layers = sought(&[STATIC, ANIMATED, CLUTTER, TERRAIN, GROUND, LARGE_CLUTTER]);
    let mut found = Corners {
        places: from,
        met: [false; 4],
        nearest: f32::MAX,
        has_door: false,
        things: Vec::new(),
        parts: Vec::new(),
    };
    for (corner, from) in from.into_iter().enumerate() {
        let kind = |hit: &Hit| around.owner(hit.body).and_then(|thing| Some((thing, around.neighbor(thing)?.kind)));
        let mut hits = along(around, [from, from + way], layers).into_iter().map(|hit| (hit, kind(&hit)));
        let Some((hit, thing)) = hits.find(|(_, thing)| !matches!(thing, Some((_, Kind::Wire)))) else { continue };
        found.places[corner] = hit.point;
        found.met[corner] = true;
        found.nearest = found.nearest.min(hit.distance);
        let filter = filter_of(around, &hit);
        if let Some((thing, kind)) = thing {
            // The frame of a door holds, and the door itself does not.
            if let Kind::Door { has_frame } = kind {
                found.has_door |= !has_frame || filter.layer == ANIMATED;
            }
            add_new(&mut found.things, thing);
        } else if filter.group == JOINED {
            add_new(&mut found.parts, hit.body);
        }
    }
    found
}

/// Whether the corners are almost as far from each other as on the thing, and so on one flat wall.
fn is_flat(own: &[Vec3; 4], found: &[Vec3; 4]) -> bool {
    const TOLERANCE: f32 = 4.0;
    let sides = |corners: &[Vec3; 4]| [0, 1, 2, 3].map(|at| corners[at].distance_squared(corners[(at + 1) % 4]));
    let own = sides(own);
    let most = own.into_iter().fold(0.0, f32::max) * TOLERANCE;
    sides(found).into_iter().zip(own).all(|(found, own)| (found - own).abs() <= most)
}

/// The direction in which the places of the corners that met something are spread the least.
fn normal<T>(corners: &Corners<T>) -> Vec3 {
    let met = corners.places.iter().zip(corners.met).filter(|(_, met)| *met).map(|(place, _)| place.as_dvec3());
    let places: Vec<_> = met.collect();
    let middle = places.iter().sum::<DVec3>() / places.len() as f64;
    let spread = places.iter().fold(DMat3::ZERO, |sum, place| {
        let away = *place - middle;
        sum + DMat3::from_cols(away * away.x, away * away.y, away * away.z)
    });
    least_axis(spread).as_vec3()
}

/// The axis of a symmetric matrix that belongs to its smallest factor.
///
/// Turns the matrix around one axis after the other until only its diagonal is left, as Jacobi did.
fn least_axis(mut matrix: DMat3) -> DVec3 {
    /// Each round makes the rest much smaller, so this is more than enough.
    const ROUNDS: usize = 12;
    let mut axes = DMat3::IDENTITY;
    for _ in 0..ROUNDS {
        for (one, other) in [(0, 1), (0, 2), (1, 2)] {
            let rest = matrix.col(one)[other];
            if rest == 0.0 {
                continue;
            }
            let angle = 0.5 * (2.0 * rest).atan2(matrix.col(one)[one] - matrix.col(other)[other]);
            let (sin, cos) = angle.sin_cos();
            let mut turn = DMat3::IDENTITY;
            turn.col_mut(one)[one] = cos;
            turn.col_mut(one)[other] = sin;
            turn.col_mut(other)[one] = -sin;
            turn.col_mut(other)[other] = cos;
            matrix = turn.transpose() * matrix * turn;
            axes *= turn;
        }
    }
    let factors = [0, 1, 2].map(|axis| matrix.col(axis)[axis]);
    let least = (0..3).min_by(|&one, &other| factors[one].total_cmp(&factors[other])).unwrap_or(0);
    axes.col(least)
}

/// Lifts something that hangs until it touches a ceiling. `shown` is where it was in the last picture.
pub(super) fn hang<S: Surroundings>(
    around: &S,
    item: &Item<'_>,
    shown: &Transform,
    place: Vec3,
    heading: f32,
    footing: &Footing<S::Thing>,
    rules: &Rules,
) -> Lean<S::Thing> {
    let mut lean = Lean { place, heading, holds: false, things: Vec::new(), parts: Vec::new() };
    if let Some(ceiling) = &footing.ceiling {
        lean.place.z = ceiling.height - item.height() + item.foot;
        lean.holds = true;
        lean.things.extend(ceiling.thing);
        return lean;
    }
    let top = |block: &Block| bounds_at(&block.shape, &(*shown * block.place)).max.z;
    let Some(block) = item.blocks.iter().reduce(|best, block| if top(block) > top(best) { block } else { best }) else {
        return lean;
    };
    let Some(side) = item.sides().first() else { return lean };
    let Some(side) = side.as_ref() else { return lean };
    let at = standing(place, heading) * block.place;
    let from = Pose { position: at.translation, rotation: Quat::from_mat3(&at.rotation) };
    let to = at.translation + Vec3::Z * meters(rules.drop);
    let sought = Sought { filter: block.filter, layers: None };
    let floors = Floors { ignored: None, is_any: true, is_unseen: false, layer: block.filter.layer };
    if let Some(floor) = floors.sweep(around, &Sweep { shape: side, from, to, sought }, rules) {
        lean.place.z += floor.hit.distance;
        // The original compares how far it rose with how high the ground is.
        if footing.height.is_none_or(|ground| floor.hit.distance > ground) {
            lean.holds = true;
            lean.things.extend(floor.thing);
            lean.parts.extend(floor.part);
        }
    }
    lean
}

/// Whether a thing is in something else where it is now. What it stands on or is put against does not count.
pub(super) fn is_inside_something<S: Surroundings>(
    around: &S,
    item: &Item<'_>,
    shown: &Transform,
    things: &[S::Thing],
    parts: &[BodyKey],
) -> bool {
    use layer::{
        ANIMATED, BIPED, CLUTTER, LARGE_CLUTTER, NAVIGATION_CUT, PROPS, STAIR_HELPER, STATIC, TRANSPARENT_SMALL, TREES,
    };
    /// How deep it has to be in something, in meters.
    const DEPTH: f32 = 0.1;
    let layers = sought(&[STATIC, ANIMATED, CLUTTER, BIPED, TREES, PROPS, TRANSPARENT_SMALL, LARGE_CLUTTER]);
    let solid = item.blocks.iter().filter(|block| !matches!(block.filter.layer, STAIR_HELPER | NAVIGATION_CUT));
    let is_wire = |thing: &S::Thing| around.neighbor(*thing).is_some_and(|thing| thing.kind == Kind::Wire);
    let may_cross_wires = things.iter().any(is_wire);
    solid.into_iter().any(|block| {
        let at = *shown * block.place;
        let pose = Pose { position: at.translation, rotation: Quat::from_mat3(&at.rotation) };
        let mut hits = Vec::new();
        around.physics().closest(&Near { shape: &block.shape, pose, distance: 0.0, sought: layers }, &mut hits);
        hits.iter().filter(|hit| hit.distance <= -meters(DEPTH) && !parts.contains(&hit.body)).any(|hit| {
            match in_the_way(around, hit) {
                InTheWay::Never => false,
                InTheWay::Thing(thing, kind) => !(things.contains(&thing) || may_cross_wires && kind == Kind::Wire),
                InTheWay::Part => {
                    let soil = around.soil(hit.surface);
                    !item.can_sink() || !soil.is_dirt && !soil.is_soft
                }
            }
        })
    })
}

#[cfg(test)]
mod tests {
    use glam::{DMat3, DQuat, DVec3};

    use super::least_axis;

    #[test]
    fn the_axis_of_the_smallest_factor_is_found() {
        let turn = DMat3::from_quat(DQuat::from_euler(glam::EulerRot::XYZ, 0.4, -1.1, 2.0));
        for (factors, axis) in [(DVec3::new(3.0, 0.0, 5.0), 1), (DVec3::new(2.0, 2.0, 1e-3), 2)] {
            let matrix = turn * DMat3::from_diagonal(factors) * turn.transpose();
            assert!((least_axis(matrix).dot(turn.col(axis)).abs() - 1.0).abs() < 1e-9);
        }
    }
}
