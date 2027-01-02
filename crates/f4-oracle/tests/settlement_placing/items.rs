//! What the game finds out about a thing when it is picked up.

use f4_core::{maths::Transform, random::Random};
use f4_gameplay::settlement::{
    placement::Ground,
    placing::{Item, Rules},
};
use f4_physics::{Bounds, METER, Shape};
use glam::Vec3;

use crate::{
    original::{Object, array, call, read, room},
    stage::{Placed, Stage, prepare, read_vector},
    world::{Description, PARTS, load},
};

/// Where the game's data of a held thing has its parts.
pub mod at {
    pub const SIDES: usize = 0x08;
    pub const BODIES: usize = 0x20;
    pub const POINTS: usize = 0x38;
    pub const PIVOT: usize = 0x50;
    pub const EXTENT: usize = 0x60;
    pub const SINK_DEPTH: usize = 0x80;
    pub const FOOT: usize = 0x84;
    pub const SNAP_REACH: usize = 0x8c;
    pub const FACING: usize = 0x90;
    pub const FLATTEST: usize = 0xb0;
    pub const IS_FACING: usize = 0xb6;
    pub const HAS_PIVOT: usize = 0xb7;
}

/// Lets the game look at a thing that is held: gives its `PlacementItemData`.
pub fn take(stage: &Stage, placed: &Placed) -> Object {
    let data = room(0x100);
    call!(stage.game, 0x1_4024_b8a0, fn(Object, Object), data, placed.reference);
    data
}

/// Changes what the actor values of a thing say, by chance.
pub fn vary(what: &mut Description, random: &mut Random) {
    let traits = &mut what.traits;
    traits.stands_on_all = random.below(2) == 0;
    traits.hangs = random.below(6) == 0;
    traits.ignores_ground = random.below(4) == 0;
    traits.needs_no_support = random.below(3) == 0;
    traits.snap_reach = if random.below(3) == 0 { random.between(10.0, 90.0) } else { 0.0 };
    traits.must_snap = random.below(8) == 0;
    traits.stacks_when_snapped = random.below(5) == 0;
    traits.snap_width = if random.below(8) == 0 { random.between(20.0, 200.0) } else { 0.0 };
    for corner in &mut traits.snap_bounds {
        for axis in 0..3 {
            corner[axis] = if random.below(8) == 0 { random.signed_unit() * 100.0 } else { 0.0 };
        }
    }
    traits.needs = match random.below(8) {
        0 => Ground::Dirt,
        1 => Ground::Water,
        2 => Ground::Any,
        _ => Ground::Dry,
    };
    what.set_clear(random.below(2) == 0);
    what.set_facing((random.below(6) == 0).then(|| random.number()));
}

fn balls(side: &Shape) -> Vec<(Vec3, f32)> {
    let Shape::Compound(parts) = side else { panic!("sides are many balls") };
    let ball = |part: &f4_physics::shape::Part| {
        let Shape::Sphere { radius, .. } = *part.shape else { panic!("sides are many balls") };
        (part.place.translation, radius)
    };
    parts.iter().map(ball).collect()
}

/// The balls of a `hknpDynamicCompoundShape`, in units of the game.
pub fn balls_of_game(shape: Object) -> Vec<(Vec3, f32)> {
    const PARTS: usize = 0x60;
    const SIZE: usize = 0x80;
    const PLACE: usize = 0x30;
    const SHAPE: usize = 0x50;
    const RADIUS: usize = 0x14;
    let (parts, count): (Object, u32) = (read(shape, PARTS), read(shape, PARTS + 8));
    let ball = |part: usize| {
        let part = parts + part * SIZE;
        (read_vector(part, PLACE) * METER, read::<f32>(read(part, SHAPE), RADIUS) * METER)
    };
    (0..count as usize).map(ball).collect()
}

/// Whether the sides of a thing are the same in both worlds. Some balls that only just touch an edge are not.
pub fn has_same_sides(item: &Item<'_>, data: Object) -> bool {
    let theirs: Vec<Object> = array(data, at::SIDES);
    item.sides().iter().zip(theirs).all(|(own, other)| {
        let own = own.as_ref().map(balls).unwrap_or_default();
        let other = if other == 0 { Vec::new() } else { balls_of_game(other) };
        let is_there = |ball: &(Vec3, f32)| other.iter().any(|(place, _)| place.abs_diff_eq(ball.0, 0.1));
        own.len() == other.len() && own.iter().all(is_there)
    })
}

#[test]
#[ignore = "needs the game's executable and files"]
fn things_are_the_same_when_they_are_taken() {
    let mut random = Random::new(7);
    let mut parts = load(&PARTS);
    let game = prepare();
    let rules: Rules = game.settings(0);
    // How many balls there are, how many of them only one side has, and how many things are the same in all.
    let (mut counts, mut alike) = ([0; 2], 0);
    for round in 0..3 {
        for what in &mut parts {
            vary(what, &mut random);
            let mut stage = Stage::new(&game);
            let place = Vec3::new(random.signed_unit() * 900.0, random.signed_unit() * 900.0, 300.0);
            let angles = Vec3::Z * random.between(0.0, 6.0);
            let placed = stage.add(0x100, what, place, angles, true);
            let data = take(&stage, &placed);
            let points = what.points();
            let at: Transform = placed.transform();
            let ours = Item::new(&what.when_taken(&points, at), &rules);
            let name = &what.name;
            let close = |what: &str, ours: f32, theirs: f32, most: f32| {
                assert!((ours - theirs).abs() <= most, "{name} {round}: {what}: ours {ours}, theirs {theirs}");
            };
            close("foot", ours.foot, read(data, at::FOOT), 0.01);
            close("sink depth", ours.sink_depth, read(data, at::SINK_DEPTH), 0.01);
            close("reach", ours.snap_reach, read(data, at::SNAP_REACH), 0.0);
            assert_eq!(ours.facing.is_some(), read::<bool>(data, at::IS_FACING), "{name}");
            close("facing", ours.facing.unwrap_or(0.0), read(data, at::FACING), 1e-4);
            assert_eq!(ours.pivot.is_some(), read::<bool>(data, at::HAS_PIVOT), "{name}");
            let theirs: Vec<Object> = array(data, at::POINTS);
            assert_eq!(ours.points.len(), theirs.len(), "{name}");
            for (own, other) in ours.points.iter().zip(theirs) {
                assert!(own.place.abs_diff_eq(Vec3::from_array(read(other, 0x28)), 1e-4), "{name}");
            }
            let bodies: Vec<Object> = array(data, at::BODIES);
            assert_eq!(ours.blocks.len(), bodies.len(), "{name}");
            let theirs: Vec<Object> = array(data, at::SIDES);
            assert_eq!(ours.sides().len(), theirs.len());
            let mut is_same = true;
            for (own, other) in ours.sides().iter().zip(theirs) {
                let own = own.as_ref().map(balls).unwrap_or_default();
                let other = if other == 0 { Vec::new() } else { balls_of_game(other) };
                // At the edges of a thing, a ball can just meet it or not.
                let is_there = |list: &[(Vec3, f32)], ball: &(Vec3, f32)| {
                    list.iter().any(|(place, radius)| place.abs_diff_eq(ball.0, 0.3) && (radius - ball.1).abs() < 1e-2)
                };
                let different = own.iter().filter(|ball| !is_there(&other, ball)).count()
                    + other.iter().filter(|ball| !is_there(&own, ball)).count();
                counts[0] += own.len() + other.len();
                counts[1] += different;
                is_same &= different == 0;
            }
            if is_same {
                let extent = [0, 0x10].map(|corner| read_vector(data, at::EXTENT + corner) * METER);
                let Bounds { min, max } = ours.extent();
                let is_close = min.abs_diff_eq(extent[0], 0.3) && max.abs_diff_eq(extent[1], 0.3);
                assert!(is_close, "{name}: ours {min} {max}, theirs {extent:?}");
                alike += 1;
            }
            assert_eq!(ours.flattest() as u32, read::<u32>(data, at::FLATTEST), "{name}");
        }
    }
    println!("{} balls, {} of one side only; {alike} things with the same ones", counts[0], counts[1]);
    // Those that touch an edge only just are a few units higher or lower.
    assert!(counts[1] * 100 <= counts[0] * 3 && alike * 2 > PARTS.len() * 3);
}
