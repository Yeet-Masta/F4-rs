//! The lower side of a thing as many small balls, so that it can be put on uneven ground.

use std::sync::Arc;

use f4_core::maths::Transform;
use f4_physics::{
    Body, Filter, Layers, METER, Motion, Pose, Shape, Sought, Sweep, System, World,
    body::{Damping, Mass, TopSpeed},
    shape::Part,
};
use glam::{Quat, Vec3};

use super::{
    Rules,
    item::{bounds_of, meters},
};

/// The side of a shape that is put on something: the lower one, or the upper one of something that hangs.
///
/// Balls are moved against the shape on a grid, and those that meet it stay where they touch. `foot` at the bottom of
/// the shape does not count.
pub(super) fn lower_side(shape: &Arc<Shape>, hangs: bool, foot: f32, rules: &Rules) -> Option<Shape> {
    /// How far apart the balls are at the most, in meters.
    const STEP: f32 = 0.25;
    /// How many radii a ball begins away from the shape.
    const AWAY: f32 = 4.0;
    /// Something that moves stops a millimeter after it has touched something. Here it counts where it touches, as rows
    /// of balls often do that only just.
    const TOUCHING: f32 = 1e-3;

    let mut bounds = bounds_of(shape);
    if bounds.is_empty() {
        return None;
    }
    if foot < bounds.max.z - bounds.min.z {
        bounds.min.z += foot;
    }
    let size = bounds.max - bounds.min;
    let steps = [size.x, size.y].map(|size| size.min(meters(STEP)));
    let counts = [0, 1].map(|axis| count(size[axis] / steps[axis]));
    let radius = steps[0].min(steps[1]) * 0.5;
    let ball = Arc::new(Shape::Sphere { center: Vec3::ZERO, radius });

    let probe = Shape::Sphere { center: Vec3::ZERO, radius: radius + meters(TOUCHING) };
    let mut world = World::new(Layers { collides: [u64::MAX; 64], triggers: 0 });
    let body = Body {
        shape: Arc::clone(shape),
        materials: Vec::new(),
        pose: Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY },
        motion: Motion::Fixed,
        mass: Mass::default(),
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter::default(),
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    };
    world.add(&System { bodies: vec![body], joints: Vec::new() }, &Transform::IDENTITY);

    let meet = |column: u32, row: u32| {
        let [x, y] = [column as f32 * steps[0] + bounds.min.x, row as f32 * steps[1] + bounds.min.y];
        let below = Vec3::new(x + radius, y + radius, bounds.min.z - radius * AWAY);
        let above = below.with_z(bounds.max.z + radius * AWAY);
        let [from, to] = if hangs { [above, below] } else { [below, above] };
        let from = Pose { position: from, rotation: Quat::IDENTITY };
        let hit = world.sweep(&Sweep { shape: &probe, from, to, sought: Sought::default() })?;
        Some(below.with_z(hit.point.z))
    };
    let places = (0..counts[0]).flat_map(|column| (0..counts[1]).map(move |row| (column, row)));
    let places: Vec<_> = places.filter_map(|(column, row)| meet(column, row)).collect();
    let lowest = places.iter().map(|place| place.z).reduce(f32::min)?;
    let is_low = |place: &Vec3| (place.z - lowest) / METER <= rules.uneven;
    let part = |place: Vec3| Part {
        shape: Arc::clone(&ball),
        place: Transform { translation: place, ..Transform::IDENTITY },
        material: 0,
    };
    Some(Shape::Compound(places.into_iter().filter(is_low).map(part).collect()))
}

/// How many balls stand in a row of this many steps.
fn count(steps: f32) -> u32 {
    /// More than any shape needs, even one as large as a cell.
    const MOST: f32 = 1e3;
    // What has no size at all divides 0 by 0, and takes one.
    steps.clamp(0.0, MOST) as u32 + 1
}
