//! Being in water. The game does this in the middle of the update of an actor, so all of `Actor::Update` runs.

use std::cell::RefCell;

use f4_ai::life::{Close, Depths, LifeState, Splash, SwimTraits, Swimmer, Wetness};
use f4_core::{formulas::movement::Diving, random::Random};
use f4_oracle::game::{Game, game};

use super::{
    original::{Cast, FRAME, IS_INVULNERABLE, Patch, at, place, prepare, write, zeros},
    stage::{Stage, chance, random_life, set_stage},
};

/// Places that only matter here.
const SECONDS: usize = 0x394;
const HEIGHT: usize = 0xd8;

#[derive(Clone, Debug, Default)]
struct World {
    swimmer: Swimmer,
    splashes: Vec<Splash>,
    /// Whether the game lets them swim now.
    begins_to_swim: bool,
}

thread_local! {
    static WORLD: RefCell<World> = RefCell::default();
}

fn world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with_borrow_mut(action)
}

fn splash(splash: Splash) {
    world(|world| world.splashes.push(splash));
}

extern "win64" fn none() -> usize {
    0
}

extern "win64" fn yes() -> bool {
    true
}

extern "win64" fn no_change(_: usize, to: usize) -> usize {
    to
}

extern "win64" fn depth(_: usize, _: usize, _: usize, _: usize) -> f32 {
    world(|world| world.swimmer.depth)
}

extern "win64" fn longest_breath(_: usize) -> f32 {
    world(|world| world.swimmer.longest_breath)
}

extern "win64" fn breathes_water(_: usize) -> bool {
    world(|world| world.swimmer.breathes_water)
}

extern "win64" fn walk_speed(_: usize) -> f32 {
    world(|world| world.swimmer.walk_speed)
}

extern "win64" fn surface(_: usize) -> f32 {
    world(|world| world.swimmer.way_up)
}

extern "win64" fn is_surfacing(_: usize) -> bool {
    world(|world| world.swimmer.is_surfacing)
}

extern "win64" fn player_swims() {
    splash(Splash::PlayerSwims);
}

extern "win64" fn enters(_: usize, _: usize) -> bool {
    splash(Splash::Enters);
    true
}

extern "win64" fn leaves(_: usize, _: usize) -> bool {
    splash(Splash::Leaves);
    true
}

extern "win64" fn gasps(_: usize, _: u32, _: bool) {
    splash(Splash::Gasps);
}

extern "win64" fn drowns(_: usize, damage: f32, _: usize) -> bool {
    splash(Splash::Drowns { damage });
    false
}

extern "win64" fn surfaces(_: usize) {
    splash(Splash::Surfaces);
}

extern "win64" fn set_swimming(_: usize, is_so: bool) -> bool {
    world(|world| world.begins_to_swim |= is_so);
    true
}

/// What the update of an actor calls beside water, in the order of the original.
fn patch(game: &mut Game) -> Patch {
    let nothing = [
        0x1_40d9_72a0,
        0x1_40dc_2c40,
        0x1_41d9_97a0,
        0x1_40e0_0c30,
        0x1_40d8_9f00,
        0x1_40e7_8580,
        0x1_40e7_8bf0,
        0x1_40e7_8c30,
        0x1_40e7_8710,
        0x1_4124_b0f0,
        0x1_409c_c980,
        0x1_4002_3f90,
        0x1_40e0_fe20,
        0x1_416a_60d0,
        0x1_40eb_5da0,
        0x1_4076_8570,
        0x1_4248_98f0,
        0x1_4248_91c0,
        0x1_4008_b4a0,
        0x1_40d5_bd90,
        0x1_40dd_7450,
        0x1_40dd_7530,
        0x1_40d7_44b0,
        0x1_40e4_9790,
        0x1_40dd_7620,
        0x1_40e3_8b20,
        0x1_40dc_4c10,
        0x1_40d7_3ea0,
    ];
    let mut functions: Vec<(usize, *const std::ffi::c_void)> =
        nothing.iter().map(|address| (*address, none as _)).collect();
    functions.extend([
        (0x1_4124_9d70, no_change as *const std::ffi::c_void),
        (0x1_40df_f2b0, yes as _),
        (0x1_40d7_03b0, no_change as _),
        (0x1_40d8_6f30, depth as _),
        (0x1_4066_46f0, longest_breath as _),
        (0x1_4043_8aa0, player_swims as _),
        (0x1_40e1_0890, enters as _),
        (0x1_40e1_0a60, leaves as _),
        (0x1_40d7_1850, breathes_water as _),
        (0x1_40d9_4090, gasps as _),
        (0x1_40d7_9eb0, drowns as _),
        (0x1_41ac_81f0, yes as _),
        (0x1_40d9_7b30, walk_speed as _),
        (0x1_4041_0b80, surface as _),
        (0x1_40d7_2a90, is_surfacing as _),
        (0x1_40d8_0b30, surfaces as _),
        (0x1_40db_80d0, set_swimming as _),
    ]);
    Patch::stand_ins(game, &functions)
}

/// Lets the actor of the game be this wet.
fn set(cast: &Cast, wetness: &Wetness, swimmer: &Swimmer, is_swimming: bool) {
    let actor = cast.actor();
    // SAFETY: the places of the original's fields.
    unsafe {
        let flags: u32 = at(actor + place::FLAGS);
        write(actor + place::FLAGS, flags & !(1 << 18) | u32::from(wetness.is_in_water) << 18);
        write(actor + place::OTHER_FLAGS, u32::from(wetness.is_under_water) << 31);
        write(actor + place::POSTURE, u32::from(is_swimming) << 10);
        write(actor + SECONDS, wetness.seconds);
        write(actor + HEIGHT, 0.0f32);
        let race: usize = at(actor + place::RACE);
        write(race + 0x1a0, if swimmer.only_swims { 1u32 << 6 } else { 1 << 6 | 1 << 8 });
        // An attached cell, and water with magic.
        let cell: usize = at(actor + place::CELL);
        write(cell + 0x44, 8u8);
        let loaded: usize = at(actor + place::LOADED);
        write(loaded + 0x10, WATER.with(|water| *water));
    }
    IS_INVULNERABLE.set(swimmer.is_invulnerable);
}

thread_local!(static WATER: usize = zeros(0x400));

fn wetness(cast: &Cast) -> Wetness {
    let actor = cast.actor();
    // SAFETY: as in `set`.
    unsafe {
        Wetness {
            is_in_water: at::<u32>(actor + place::FLAGS) & 1 << 18 != 0,
            is_under_water: at::<u32>(actor + place::OTHER_FLAGS) & 1 << 31 != 0,
            seconds: at(actor + SECONDS),
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_drown_the_same() {
    const UPDATE: usize = 0x1_40d7_b020;
    let mut game = game();
    let cast = prepare(&mut game);
    let _patch = patch(&mut game);
    let mut random = Random::new(23);
    let mut counts = [0usize; 6];
    for case in 0..12_000u32 {
        let mut stage = Stage::random(&mut random);
        stage.subject.has_model = true;
        // So that nobody walks on water, and nobody has something to do with furniture.
        stage.scene.health = 0.0;
        stage.scene.interaction = None;
        if !stage.subject.thinks() {
            continue;
        }
        let mut life = random_life(&mut random, &stage);
        life.state = LifeState::Alive;
        set_stage(stage.clone());
        cast.set(&game, &stage, &life);
        let seed = if case % 3 == 0 { 0 } else { case };
        let (depths, diving) = (game.settings::<Depths>(seed), game.settings::<Diving>(seed));
        let mut ours = Wetness {
            is_in_water: chance(&mut random, 2),
            is_under_water: chance(&mut random, 2),
            seconds: random.between(0.0, 6.0),
        };
        let mut swimmer = Swimmer {
            is_player: stage.subject.is_player(),
            full_health: stage.scene.full_health,
            only_swims: chance(&mut random, 4),
            breathes_water: chance(&mut random, 6),
            is_invulnerable: chance(&mut random, 6),
            ..Swimmer::default()
        };
        for step in 0..12 {
            swimmer.longest_breath = random.between(0.0, 6.0);
            swimmer.depth = [0.0, 0.3, 0.7, 0.875, random.between(0.0, 1.5), 1.25][random.below(6) as usize];
            swimmer.way_up = random.between(0.0, 400.0);
            swimmer.walk_speed = random.between(50.0, 200.0);
            swimmer.is_surfacing = chance(&mut random, 4);
            let seconds = random.between(0.0, 2.0);
            let is_swimming = chance(&mut random, 2);
            set(&cast, &ours, &swimmer, is_swimming);
            WORLD.set(World { swimmer, ..World::default() });
            // SAFETY: a number of the game, and the function has this signature.
            unsafe {
                *game.global::<f32>(FRAME) = seconds;
                game.function::<unsafe extern "win64" fn(usize, f32)>(UPDATE)(cast.actor(), seconds);
            }
            let about = format!("case {case}, step {step}: {ours:?}, {life:?}, {swimmer:?}, {depths:?}");
            // Who is not close has the same breath each time.
            let mut other = Close::default().breath;
            let breath = life.close.as_mut().map_or(&mut other, |close| &mut close.breath);
            let splashes = ours.update(seconds, breath, &swimmer, &depths, &diving);
            let world = WORLD.take();
            assert_eq!(world.splashes, splashes, "{about}");
            assert_eq!(wetness(&cast), ours, "{about}");
            let has_to_swim = depths.has_to_swim(swimmer.depth) && !is_swimming;
            assert_eq!(world.begins_to_swim, has_to_swim, "{about}");
            if let Some(close) = &life.close {
                // SAFETY: the process of somebody close has its breath there.
                let breath: f32 = unsafe { at(at::<usize>(cast.process() + 0x10) + 0x3ec) };
                assert_eq!(breath, close.breath, "{about}");
            }
            for splash in splashes {
                counts[match splash {
                    Splash::PlayerSwims => 0,
                    Splash::Enters => 1,
                    Splash::Leaves => 2,
                    Splash::Gasps => 3,
                    Splash::Drowns { .. } => 4,
                    Splash::Surfaces => 5,
                }] += 1;
            }
        }
    }
    assert!(counts.iter().all(|count| *count > 500), "{counts:?}");
}

thread_local!(static WATER_HEIGHT: std::cell::Cell<(f32, f32)> = const { std::cell::Cell::new((0.0, 0.0)) });

extern "win64" fn relevant_surface(_: usize) -> f32 {
    WATER_HEIGHT.get().0
}

extern "win64" fn height(_: usize) -> f32 {
    WATER_HEIGHT.get().1
}

#[test]
#[ignore = "needs the game's executable"]
fn depth_is_a_part_of_the_height() {
    const DEPTH: usize = 0x1_40d8_6f30;
    let mut game = game();
    let cast = prepare(&mut game);
    let _patch = Patch::stand_ins(&mut game, &[(0x1_4041_0b80, relevant_surface as _), (HEIGHT_OF, height as _)]);
    let mut random = Random::new(3);
    for _ in 0..10_000 {
        let (surface, point) = (random.between(-100.0, 300.0), random.between(-100.0, 300.0));
        let height = if chance(&mut random, 10) { 0.0 } else { random.between(1.0, 200.0) };
        WATER_HEIGHT.set((surface, height));
        // SAFETY: the function has this signature.
        let theirs = unsafe {
            let depth = game.function::<unsafe extern "win64" fn(usize, &[f32; 3], usize, usize) -> f32>(DEPTH);
            depth(cast.actor(), &[0.0, 0.0, point], 0, 0)
        };
        assert_eq!(theirs, Depths::depth(surface, point, height));
    }
}

/// How tall somebody is.
const HEIGHT_OF: usize = 0x1_40d8_66a0;

thread_local!(static SWIMS: std::cell::Cell<SwimTraits> = std::cell::Cell::default());

extern "win64" fn is_alarmed(_: usize) -> bool {
    SWIMS.get().is_alarmed
}

extern "win64" fn is_fleeing(_: usize) -> bool {
    false
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_may_swim() {
    let mut game = game();
    let cast = prepare(&mut game);
    let _patch = Patch::stand_ins(&mut game, &[(0x1_40d7_2590, is_alarmed as _), (0x1_4089_e260, is_fleeing as _)]);
    let stage = Stage::random(&mut Random::new(1));
    let life = random_life(&mut Random::new(1), &stage);
    set_stage(stage.clone());
    cast.set(&game, &stage, &life);
    let combat = zeros(0x200);
    for bits in 0..1 << 10 {
        let bit = |place: u32| bits >> place & 1 == 1;
        let traits = SwimTraits {
            swims: bit(0),
            walks: bit(1),
            flies: bit(2),
            is_in_water: bit(3),
            is_alarmed: bit(4),
            is_fighting: bit(8),
            avoids_fights_in_water: bit(5),
            package: bit(6).then(|| bit(7)),
        };
        SWIMS.set(traits);
        let actor = cast.actor();
        // SAFETY: the places of the original's fields, and the functions have these signatures.
        unsafe {
            let flag = |is_set: bool, place: u32| u32::from(is_set) << place;
            // One of two notes says that they are in water.
            write(actor + place::FLAGS, flag(traits.is_in_water && bit(9), 18));
            write(actor + place::MORE_FLAGS, flag(traits.is_in_water && !bit(9), 11));
            let race: usize = at(actor + place::RACE);
            // Nobody flees here, so it is for the race to say whether they fight in water.
            let moves = flag(traits.swims, 6) | flag(traits.flies, 7) | flag(traits.walks, 8);
            write(race + 0x1a0, moves | flag(traits.avoids_fights_in_water, 11));
            write(actor + place::COMBAT, if traits.is_fighting { combat } else { 0 });
            write(actor + place::PROCESS, cast.process());
            write(cast.process() + 0x20, if traits.package.is_some() { combat } else { 0 });
            write(cast.process() + 0x3c, flag(traits.package == Some(true), 18));
            let ask = |address| game.function::<unsafe extern "win64" fn(usize) -> bool>(address)(actor);
            assert_eq!(ask(0x1_40d7_2600), traits.may_swim(), "{traits:?}");
            assert_eq!(ask(0x1_40d7_1ad0), traits.fights_in_water(), "{traits:?}");
            assert_eq!(ask(0x1_40d7_19a0), traits.only_swims(), "{traits:?}");
            assert_eq!(ask(0x1_40d7_1890), !traits.only_swims(), "{traits:?}");
            assert_eq!(ask(0x1_40d7_19e0), traits.swims, "{traits:?}");
        }
    }
}
