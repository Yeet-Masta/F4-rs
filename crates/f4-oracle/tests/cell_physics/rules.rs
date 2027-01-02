//! Two rules that each world of a cell has: what is carried does not push heavy things, and what limp bodies in furniture
//! touch.

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{Change, Physics, Shape};
use glam::Vec3;

use crate::{
    both::{Both, Kind, Sample, any_turn, any_vector, number, samples},
    floors,
    original::{Body, Number, World},
    worlds,
};

/// The virtual functions of `hknpBSMoveLimitModifier`, and the flag of the bodies that it is for.
const MOVE_LIMIT: (usize, u32) = (0x1_42e4_27b8, 0x800_0000);
/// The same for `RagdollFurnitureModifier`.
const FURNITURE: (usize, u32) = (0x1_42cb_ea28, 0x2_0000);

/// When a rule is asked. Worlds of the tests have the one about backs of triangles already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Turn {
    /// Before that one, as in the worlds of the game.
    First = 0,
    Last = 1,
}

/// `hknpModifierManager::addModifier`
fn add_rule(world: &mut World, (functions, flag): (usize, u32), turn: Turn) {
    const MODIFIERS: usize = 0x150;
    let rule = Box::leak(Memory::new());
    rule.set(0, functions);
    // SAFETY: its signature. Both rules have nothing but their virtual functions.
    unsafe {
        let add: unsafe extern "win64" fn(usize, u32, *mut Memory, i32) = world.game.function(0x1_416a_4d30);
        add(world.memory.get(MODIFIERS), flag, rule, turn as i32);
    }
}

/// `hknpWorld::enableBodyFlags`, which lets contacts be found anew.
fn set_flag(world: &mut World, body: Number, flag: u32) {
    const ANEW: i32 = 1;
    // SAFETY: its signature.
    unsafe {
        let enable: unsafe extern "win64" fn(*mut Memory, Number, u32, i32) = world.game.function(0x1_414b_5ca0);
        enable(&raw mut *world.memory, body, flag, ANEW);
    }
}

/// Floors, and things that can be moved.
fn things(game: &Game) -> [Vec<Sample>; 2] {
    let [floors, mut movers] = [Kind::Mesh, Kind::Solid].map(|kind| samples(game, 61, kind));
    // The original looks for the contacts of two capsules in another way.
    movers.retain(|sample| !matches!(*sample.ours.bodies[0].shape, Shape::Capsule { .. }));
    [floors, movers]
}

/// A world in which some things fall onto a floor and each other.
fn pile<'a>(game: &'a Game, [floors, movers]: &'a [Vec<Sample>; 2], random: &mut Random) -> Both<'a> {
    const COUNT: usize = 5;
    let mut both = floors::on_floor(game, floors, 0.0);
    for place in 0..COUNT {
        let sample = &movers[random.below(movers.len() as u32) as usize];
        let center = any_vector(random) * 0.3 + Vec3::Z * (0.5 + 0.4 * place as f32);
        floors::add(&mut both, sample, center, any_turn(random));
        both.set_speed(place + 1, any_vector(random) * 2.0, any_vector(random));
    }
    both
}

/// How far the velocities of both worlds are apart after single steps from the same state, in meters a second.
fn compare(both: &mut Both, steps: usize, count: usize, differences: &mut Vec<f32>) {
    for _ in 0..steps {
        worlds::follow(both);
        worlds::step(both);
        for place in 1..=count {
            let [ours, theirs] = worlds::states(both, both.body(place));
            differences.push(ours.velocity.distance(theirs.velocity));
        }
    }
}

/// The number that so many of some are below.
fn below(all: &mut [f32], part: f32) -> f32 {
    all.sort_by(f32::total_cmp);
    all[((all.len() - 1) as f32 * part) as usize]
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn what_is_carried_leaves_heavy_things_alone_as_in_the_game() {
    /// On both sides of the border, which is at 95 kilograms.
    const MASSES: [f32; 5] = [5.0, 60.0, 94.0, 96.0, 400.0];
    let (game, mut random) = (game(), Random::new(3));
    let things = things(&game);
    // With the rule in both worlds, only in that of the game, and in none of them.
    let parts = [[true; 2], [true, false], [false; 2]].map(|[theirs, ours]| {
        let mut differences = Vec::new();
        for _ in 0..120 {
            let mut both = floors::on_floor(&game, &things[0], 0.0);
            add_rule(&mut both.theirs, MOVE_LIMIT, Turn::First);
            // One lies there, or falls a little, and the other one comes down on it.
            for height in [0.3, 1.0] {
                let sample = &things[1][random.below(things[1].len() as u32) as usize];
                floors::add(&mut both, sample, any_vector(&mut random) * 0.2 + Vec3::Z * height, any_turn(&mut random));
            }
            both.set_speed(2, Vec3::new(random.signed_unit(), random.signed_unit(), -6.0), any_vector(&mut random));
            for place in [1, 2] {
                let (key, mass) = (both.body(place), MASSES[random.below(MASSES.len() as u32) as usize]);
                both.ours.change(key, Change::Mass(mass));
                both.theirs.set_mass(number(key), mass);
                // Now and then both are carried, and then they push each other.
                if place == 2 || random.below(4) == 0 {
                    both.ours.set_gentle(key, ours);
                    if theirs {
                        set_flag(&mut both.theirs, number(key), MOVE_LIMIT.1);
                    }
                }
            }
            compare(&mut both, 30, 2, &mut differences);
        }
        [0.5, 0.9, 0.95].map(|part| below(&mut differences, part))
    });
    println!("meters a second below which 50, 90 and 95 of 100 are: {parts:?}");
    let [same, without, usual] = parts;
    for (same, usual) in same.into_iter().zip(usual) {
        assert!(same < 1.5 * usual + 1e-5, "{parts:?}");
    }
    assert!(without[2] > 10.0 * usual[2], "the rule makes no difference here: {parts:?}");
}

/// The game has a rule that lets limp bodies in furniture go through what rests or is slow. But each of its worlds then asks
/// another rule, about the backs of triangles, and that one takes back what the first has said. So ours has no such rule.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn limp_bodies_in_furniture_touch_everything_as_in_the_game() {
    let game = game();
    let things = things(&game);
    let velocities = [Turn::First, Turn::Last].map(|turn| {
        let (mut random, mut differences) = (Random::new(4), Vec::new());
        for _ in 0..15 {
            let mut both = pile(&game, &things, &mut random);
            add_rule(&mut both.theirs, FURNITURE, turn);
            let body = number(both.body(1));
            set_flag(&mut both.theirs, body, FURNITURE.1);
            assert!(both.theirs.body(body).flags & (FURNITURE.1 | Body::DYNAMIC) > FURNITURE.1);
            compare(&mut both, 50, 5, &mut differences);
        }
        [0.5, 0.95].map(|part| below(&mut differences, part))
    });
    println!(
        "meters a second below which 50 and 95 of 100 are, as in the game and the other way round: {velocities:?}"
    );
    let [as_in_the_game, other_way_round] = velocities;
    assert!(as_in_the_game[1] < 1e-3, "{velocities:?}");
    assert!(other_way_round[1] > 0.05, "the rule does not work here at all: {velocities:?}");
}
