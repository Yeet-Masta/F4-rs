//! People who flee.

use std::ffi::c_void;

use f4_ai::packages::{
    inputs::older::Older,
    made::{Escape, Memory, Safety},
    places::Surroundings,
    rules::kind::Kind,
};
use f4_core::random::Random;
use f4_forms::{
    FormId, Link,
    package::{PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
};
use f4_oracle::game::Game;
use glam::Vec3;

use super::{
    spectacle::hazards,
    stage::{COUNT, ME, Object, World, apply, call, chance, id, key, one_of, read, seeds, stage, things, write},
};

/// Where the package has what it remembers.
pub mod field {
    pub const PLACE: usize = 0x38;
    pub const TARGET: usize = 0x40;
    pub const AVOIDED: usize = 0xc8;
    pub const AVOIDED_COUNT: usize = 0xd8;
    pub const POSITION: usize = 0xe0;
    pub const SAFE_SECONDS: usize = 0xec;
    pub const DOOR: usize = 0xf0;
    pub const REFUGE: usize = 0xf4;
    /// Whether they find their goal, flee from a fight, have escaped, know the danger, and ride.
    pub const FLAGS: usize = 0xf8;
}

/// What the game's package remembers.
pub fn theirs(package: Object) -> Escape {
    let [avoided, count] =
        [read::<Object>(package, field::AVOIDED), read::<u32>(package, field::AVOIDED_COUNT) as usize];
    let person = |place: usize| things().key_of_handle(read(avoided, place * 4)).unwrap_or_default();
    let [finds_own_goal, is_from_fight, has_escaped, knows_danger, rides]: [bool; 5] = read(package, field::FLAGS);
    Escape {
        avoided: (0..count).map(person).collect(),
        unused_position: Vec3::from_array(read(package, field::POSITION)),
        safe_seconds: read(package, field::SAFE_SECONDS),
        door: things().key_of_handle(read(package, field::DOOR)),
        refuge: things().key_of_handle(read(package, field::REFUGE)),
        finds_own_goal,
        is_from_fight,
        has_escaped,
        knows_danger,
        rides,
    }
}

/// The references that the place and the target of the game's package mean, by their numbers.
///
/// What is gone has no number any more, and the game only finds that out when it looks.
fn their_aims(package: Object) -> [Option<FormId>; 2] {
    [field::PLACE, field::TARGET].map(|offset| {
        let aim: Object = read(package, offset);
        let key = things().key_of_handle(read(aim, if offset == field::PLACE { 0x18 } else { 8 }))?;
        (0..COUNT).find(|&place| super::stage::key(place) == key).map(id)
    })
}

fn our_aims(package: &Older) -> [Option<FormId>; 2] {
    let place = match package.place.unwrap().at {
        PlaceChoice::Reference(link) => link.map(|link| link.id),
        other => panic!("{other:?}"),
    };
    let target = match package.target.unwrap().who {
        TargetChoice::Reference(link) => link.map(|link| link.id),
        other => panic!("{other:?}"),
    };
    [place, target]
}

/// Without people who are gone, but with their places.
fn without_gone(mut escape: Escape, world: &World) -> Escape {
    for danger in &mut escape.avoided {
        *danger = world.there(Some(*danger)).unwrap_or_default();
    }
    (escape.door, escape.refuge) = (world.there(escape.door), world.there(escape.refuge));
    escape
}

/// Anything that happens, but nobody is deleted: some of the game's functions take that for being there.
fn change(world: &mut World, random: &mut Random) {
    world.change(random);
    world.things.iter_mut().for_each(|thing| thing.is_deleted = false);
}

/// Somebody flees from somebody else, in both worlds.
pub fn begin(game: &Game, danger: usize, distance: i32) -> (Object, Older, Escape) {
    const MAKE: usize = 0x1_40f5_3c40;
    let package = super::stage::room(0x20);
    call!(game, MAKE, fn(Object, Object, Object, Object) -> Object, package, things().objects[danger], 0, 0);
    write(read(package, field::TARGET), 0x10, distance);
    let Some(Memory::Escape(ours)) = Memory::new(Kind::Flee) else { unreachable!() };
    assert_eq!(ours, theirs(package));
    let mut older = Older::new(Kind::Flee).unwrap();
    let link = Some(Link::new(id(danger)));
    older.place = Some(PackagePlace { at: PlaceChoice::Reference(link), ..PackagePlace::default() });
    older.target = Some(PackageTarget { who: TargetChoice::Reference(link), value: distance });
    (package, older, ours)
}

/// Makes the package about somebody.
fn set_aim(game: &Game, package: Object, older: &mut Older, aim: usize) {
    const SET_TARGET: usize = 0x1_4072_96a0;
    const SET_PLACE: usize = 0x1_4072_6850;
    let object = things().objects[aim];
    for (offset, set) in [(field::PLACE, SET_PLACE), (field::TARGET, SET_TARGET)] {
        call!(game, set, fn(Object, Object), read(package, offset), object);
    }
    let link = Some(Link::new(id(aim)));
    older.place.as_mut().unwrap().at = PlaceChoice::Reference(link);
    older.target.as_mut().unwrap().who = TargetChoice::Reference(link);
}

fn is_any_disabled(escape: &Escape, world: &World) -> bool {
    escape.avoided.iter().any(|&danger| world.thing(danger).is_some_and(|(_, thing)| thing.is_disabled))
}

#[test]
#[ignore = "needs the game's executable"]
fn people_flee_from_the_same() {
    const ADD: usize = 0x1_40f5_4d30;
    const REMOVE: usize = 0x1_40f5_4d50;
    const FORGET: usize = 0x1_40f5_4700;
    const IS_POINTLESS: usize = 0x1_40f5_4900;
    const CLOSEST: usize = 0x1_40f5_4a20;
    const HAZARDS: usize = 0x1_40f5_5350;
    const SET_REFUGE: usize = 0x1_40f5_4ec0;

    let game = stage();
    let safety = Safety::default();
    let (mut pointless, mut found, mut turned, mut avoided) = (0, 0, 0, 0);
    for seed in seeds(1500) {
        let mut random = Random::new(seed);
        let mut world = World::new(&mut random);
        change(&mut world, &mut random);
        apply(&world);
        let danger = 1 + random.below(COUNT as u32 - 1) as usize;
        if world.things[danger].is_gone {
            continue;
        }
        let distance = one_of(&mut random, &[0, 100, 256, 257, 1500]);
        let (package, mut older, mut ours) = begin(&game, danger, distance);
        let flags = [!chance(&mut random, 6), !chance(&mut random, 3)];
        write(package, field::FLAGS, flags);
        [ours.finds_own_goal, ours.is_from_fight] = flags;
        for step in 0..60 {
            if chance(&mut random, 3) {
                change(&mut world, &mut random);
                apply(&world);
            }
            let other = 1 + random.below(COUNT as u32 - 1) as usize;
            let is_there = !world.things[other].is_gone;
            let (object, handle) = (things().objects[other], things().handles[other]);
            let aims = our_aims(&older);
            let is_any_gone = ours.avoided.iter().any(|&danger| world.thing(danger).is_none());
            if aims[1].map_or(is_any_gone, |aim| world.reference(aim).is_none()) {
                // Ours cannot tell one that is gone from another, or from nobody. In the game that depends on whether it
                // looked for them since. Nobody is meant then, so both begin again.
                let aim = (0..COUNT).find(|&place| !world.things[place].is_gone).unwrap();
                set_aim(&game, package, &mut older, aim);
            }
            match random.below(9) {
                0..3 if is_there => {
                    call!(game, ADD, fn(Object, &u32), package, &handle);
                    ours.add(key(other));
                }
                3 if is_there => {
                    call!(game, REMOVE, fn(Object, &u32), package, &handle);
                    ours.remove(key(other), &mut older, &world);
                }
                // Ours also takes out who is only disabled, which the game does at the next question.
                4 if !is_any_disabled(&ours, &world) => {
                    call!(game, FORGET, fn(Object, Object), package, things().objects[ME]);
                    ours.forget_harmless(&mut world, &safety);
                }
                5 | 6 => {
                    let (mut closest, me) = (0_u32, things().handles[ME]);
                    type Handle = *const c_void;
                    let me = (&raw const me).cast::<c_void>();
                    call!(game, CLOSEST, fn(Object, &mut u32, Handle) -> Object, package, &mut closest, me);
                    let ours = ours.closest(key(ME), &mut older, &world);
                    assert_eq!(ours, things().key_of_handle(closest), "seed {seed}, step {step}");
                    found += usize::from(ours.is_some());
                }
                7 if is_there && chance(&mut random, 3) => {
                    call!(game, SET_REFUGE, fn(Object, Object), package, object);
                    ours.refuge = Some(key(other));
                }
                _ => {
                    let nodes = call!(game, HAZARDS, fn(Object) -> Object, package);
                    let ours = ours.hazards(&older, &world);
                    assert_eq!(ours, hazards(nodes), "seed {seed}, step {step}");
                    avoided += ours.len();
                }
            }
            let known = [ours.clone(), theirs(package)].map(|escape| without_gone(escape, &world));
            assert_eq!(known[0], known[1], "seed {seed}, step {step}");
            let there = |aim: Option<FormId>| aim.filter(|&aim| world.reference(aim).is_some());
            assert_eq!(our_aims(&older).map(there), their_aims(package).map(there), "seed {seed}, step {step}");
            turned += usize::from(aims != our_aims(&older));
            let is_pointless = call!(game, IS_POINTLESS, fn(Object) -> bool, package);
            assert_eq!(ours.is_pointless(&world), is_pointless, "seed {seed}, step {step}");
            pointless += usize::from(is_pointless && !ours.avoided.is_empty());
        }
    }
    assert!(
        pointless > 500 && found > 3000 && turned > 500 && avoided > 3000,
        "{pointless} {found} {turned} {avoided}"
    );
}
