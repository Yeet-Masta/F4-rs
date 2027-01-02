//! What fighters ask about their areas and targets, and how they get and lose areas.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::combat::{
    area::{Area, AreaNews, Areas},
    events::HoldArea,
    group::Scene,
    state::Place,
    target::{Quarry, QuarrySettings},
};
use f4_core::random::Random;
use f4_forms::{FormId, Link, package::Package};
use f4_oracle::game::{Game, game};
use f4_world::ReferenceKey;
use proptest::prelude::*;

use super::{
    areas::{HELD_SIZE, PLAYER_HANDLE, PURPOSES, held, lost_by_group, note_search, settings},
    fight::{FIGHTER, Fight, Told, facts, fight},
    names::{cases, handle, position, reference, space},
    original::at,
    stage::{Object, replaced},
    world::{PEOPLE, PLAYER, actor},
};

thread_local! {
    /// How near the game noted that the fighter cannot come to the target.
    static UNREACHABLE: RefCell<Vec<f32>> = const { RefCell::new(Vec::new()) };
}

/// The radius of everybody in the world for groups.
const RADIUS: f32 = 1.0;

/// Where a thing has the square of its distance.
const THING_DISTANCE: usize = 0x100;

mod stand_ins {
    use super::{HELD_SIZE, THING_DISTANCE, UNREACHABLE, at, ptr};

    /// What the game makes of a place that a package names, which another test compares.
    pub unsafe extern "win64" fn held(area: usize, place: usize) -> usize {
        // SAFETY: the game gives room for an area, and the test passes one.
        unsafe { ptr::copy_nonoverlapping(at::<u8>(place).cast_const(), at::<u8>(area), HELD_SIZE) };
        area
    }
    /// A corner of a way has its space right behind the position, instead of a cell in it.
    pub extern "win64" fn cell(corner: usize) -> usize {
        corner + 0x10
    }
    pub extern "win64" fn space_of_cell(cell: usize) -> usize {
        cell
    }
    pub extern "win64" fn unreachable(_: usize, target: usize, _: usize, distance: f32, is_added: bool) {
        assert_eq!((target, is_added), (0, true));
        UNREACHABLE.with_borrow_mut(|all| all.push(distance));
    }
    pub unsafe extern "win64" fn thing_distance(thing: usize, _: &[f32; 3]) -> f32 {
        // SAFETY: a thing of the test.
        unsafe { *at::<f32>(thing + THING_DISTANCE) }
    }
}

/// Lets the game work with the fighter.
///
/// # Safety
///
/// As for [`fight`].
unsafe fn act<R>(game: &mut Game, action: impl FnOnce(&Game) -> R) -> R {
    let functions: [(usize, *const c_void); 5] = [
        (0x1_40ff_c6f0, stand_ins::held as _),
        (0x1_4248_9a50, stand_ins::cell as _),
        (0x1_4077_6410, stand_ins::space_of_cell as _),
        (0x1_4108_e9c0, stand_ins::unreachable as _),
        (0x1_410b_7100, stand_ins::thing_distance as _),
    ];
    let pointer = ptr::from_mut(game);
    // SAFETY: the signatures are those of what each replaces. Both change the image and nothing in the `Game`, and
    // `fight` does not look at it again before `action` is over.
    unsafe { fight(&mut *pointer, |_| replaced(&mut *pointer, &functions, || action(&*pointer))) }
}

/// A point of a way, as far as the game looks at it.
#[repr(C)]
#[derive(Clone, Copy)]
struct Corner {
    position: [f32; 4],
    space: usize,
    _others: [usize; 6],
}

proptest! {
    #![proptest_config(cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn fighters_hold_positions_for_packages(seed: u32, rounds in 1_usize..10) {
        type Start = unsafe extern "win64" fn(usize, usize, usize, usize, usize);
        type Stop = unsafe extern "win64" fn(usize, usize);
        type One = unsafe extern "win64" fn(usize);
        type MakeStandard = unsafe extern "win64" fn(usize, usize, &([f32; 4], usize));
        type Check = unsafe extern "win64" fn(usize, &([f32; 4], usize), f32) -> bool;
        type CheckWay = unsafe extern "win64" fn(usize, usize) -> bool;
        type CheckActor = unsafe extern "win64" fn(usize, usize) -> bool;
        type CheckTarget = unsafe extern "win64" fn(usize, f32) -> bool;

        let mut game = game();
        let mut random = Random::new(!seed);
        let settings = settings(&game, 0);
        let mut sides = Fight::new(&mut game, seed);
        let controller = sides.theirs.controller(FIGHTER);
        let player = reference(PLAYER as u32 + 1);
        let mut areas = Areas::default();
        let mut lost: Vec<ReferenceKey> = Vec::new();
        // Any addresses are packages.
        let packages = [0x1000_usize, 0x2000];
        let package = |index: usize| Some(Link::<Package>::new(FormId(index as u32 + 1)));
        let mut standard = Vec::new();
        // SAFETY: a handle in the image.
        unsafe { *game.global::<u32>(PLAYER_HANDLE) = PLAYER as u32 + 1 };

        for round in 0..rounds {
            facts(|facts| facts.told.clear());
            note_search(sides.group, random.below(3) == 0);
            let clock = sides.world.clock;
            let index = random.below(2) as usize;
            let mut told = Vec::new();
            match random.below(5) {
                0 | 1 => {
                    let (ours, theirs) = held(&sides, &game, &mut random);
                    areas.hold(&mut sides.fighter, package(index), ours, &lost, player, clock);
                    // The package names them in another order than that in which the areas are.
                    let places = [0, 1, 2].map(|index| theirs.address() + index * HELD_SIZE);
                    // SAFETY: `StartHoldPosition`, whose places become the areas.
                    unsafe {
                        act(&mut game, |game| {
                            game.function::<Start>(0x1_408a_0c10)(
                                controller, packages[index], places[0], places[1], places[2],
                            );
                        });
                    }
                }
                2 => {
                    if areas.stop_holding(&mut sides.fighter, package(index)) {
                        told.push(Told::Changed);
                    }
                    // SAFETY: `StopHoldPosition`.
                    unsafe { act(&mut game, |game| game.function::<Stop>(0x1_408a_0d40)(controller, packages[index])) };
                }
                3 => {
                    let place = Scene::place(&sides.world, actor(FIGHTER));
                    let mut area = Area::standard(place, &settings.standard);
                    area.package = package(index);
                    let key = areas.insert(area);
                    sides.fighter.areas.add(key);
                    let object = Object::new(0x110);
                    // SAFETY: the constructor of `CombatAreaStandard`, and `AddCombatArea`. The game never frees it.
                    unsafe {
                        act(&mut game, |game| {
                            let there = sides.theirs.place(&place);
                            game.function::<MakeStandard>(0x1_40ff_c0d0)(object.address(), controller, &there);
                            *at::<u32>(object.address() + 8) = 100;
                            *at::<usize>(object.address() + 0x18) = packages[index];
                            game.function::<Stop>(0x1_408a_2e40)(controller, object.address());
                        });
                    }
                    standard.push(object);
                }
                // Without a target, the game would look at nobody.
                _ if sides.fighter.target().is_some() => {
                    areas.renew(&sides.fighter);
                    let target = sides.fighter.target().and_then(|target| sides.squad.target(target));
                    for key in sides.fighter.areas.all().to_vec() {
                        let news =
                            areas.get_mut(key).unwrap().update(&sides.fighter, target, &sides.world, &settings, clock);
                        for news in news {
                            match news {
                                AreaNews::Moved if sides.fighter.areas.best() == Some(key) => told.push(Told::Changed),
                                AreaNews::Moved => {}
                                AreaNews::GivenUp { area, purpose } => {
                                    lost.extend(area.filter(|_| purpose == PURPOSES[2]));
                                    told.push(Told::GivenUp { area: area.map_or(0, handle), purpose: purpose as u32 });
                                }
                            }
                        }
                    }
                    if areas.choose(&mut sides.fighter) {
                        told.push(Told::Changed);
                    }
                    // SAFETY: `ForceUpdateCombatArea`.
                    unsafe { act(&mut game, |game| game.function::<One>(0x1_408a_0b90)(controller)) };
                }
                _ => {}
            }
            let has_lost_nothing = told.iter().any(|told| {
                matches!(told, Told::GivenUp { area: 0, purpose } if *purpose == HoldArea::UntilEngaged as u32)
            });
            prop_assert_eq!(told, facts(|facts| facts.told.clone()), "round {}", round);
            // From then on, the game takes every area without a reference for lost. Here none is.
            if has_lost_nothing {
                return Ok(());
            }
            // SAFETY: how many areas the controller has, and the one that counts.
            let (count, active) = unsafe { (*at::<u32>(controller + 0xf0), *at::<usize>(controller + 0xf8)) };
            prop_assert_eq!(sides.fighter.areas.all().len(), count as usize);
            prop_assert_eq!(areas.of(&sides.fighter).is_some(), active != 0);
            prop_assert_eq!(lost.is_empty(), lost_by_group(&game, sides.group).is_empty());

            let mut place = || Place {
                position: position(&mut random, 900.0), space: Some(space(random.below(2) as usize)),
            };
            let (there, way) = (place(), [(); 3].map(|()| place()));
            let way = &way[..random.below(4) as usize];
            let margin = [0.0, random.between(0.0, 300.0)][random.below(2) as usize];
            let who = random.below(PEOPLE as u32) as usize;
            let corners: Vec<_> = way.iter().map(|corner| {
                let (position, space) = sides.theirs.place(corner);
                Corner { position, space, _others: [0; 6] }
            }).collect();
            let mut solution = Object::new(0xb0);
            solution.set(0x90, corners.as_ptr());
            solution.set(0xa0, corners.len() as u32);
            let target = sides.fighter.target();
            UNREACHABLE.with_borrow_mut(Vec::clear);
            let person = sides.theirs.person(who);
            let location = sides.theirs.place(&there);
            // SAFETY: CheckMovement for a place, which is replaced while a fight goes on. Then the same for a position and
            // a way, CheckCombatArea, IsTargetReachable and CheckTargetReachable. The last two need a target.
            let (is_allowed, theirs, reaches) = unsafe {
                let is_allowed = game.function::<Check>(0x1_408a_1120)(controller, &location, margin);
                let (theirs, reaches) = act(&mut game, |game| {
                    (
                        [
                            game.function::<Check>(0x1_408a_10f0)(controller, &location, margin),
                            game.function::<CheckWay>(0x1_408a_1150)(controller, solution.address()),
                            game.function::<CheckActor>(0x1_408a_0b00)(controller, person),
                        ],
                        target.map(|_| {
                            [0x1_408a_1a30, 0x1_408a_1930]
                                .map(|address| game.function::<CheckTarget>(address)(controller, margin))
                        }),
                    )
                });
                (is_allowed, theirs, reaches)
            };
            let fighter = &sides.fighter;
            prop_assert_eq!(areas.allows(fighter, &there, margin), is_allowed);
            prop_assert_eq!(theirs, [
                areas.allows_position(fighter, there.position, margin),
                areas.allows_way(fighter, way.iter().copied()),
                areas.allows(fighter, &Scene::place(&sides.world, actor(who)), RADIUS),
            ]);
            if let Some(target) = target {
                let place = Scene::place(&sides.world, target);
                let is_allowed = areas.allows(fighter, &place, margin);
                prop_assert_eq!(reaches, Some([areas.can_reach_target(fighter, &place, margin), is_allowed]));
                let noted = UNREACHABLE.with_borrow(Clone::clone);
                prop_assert_eq!(noted, if is_allowed { vec![] } else { vec![margin] });
            }
            sides.go_on(&game, &mut random);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn packages_name_targets(seed: u32, distance in 0.0_f32..600.0) {
        type Check = unsafe extern "win64" fn(usize, usize) -> bool;

        let mut game = game();
        let settings: QuarrySettings = game.settings(seed % 5);
        let sides = Fight::new(&mut game, seed);
        let controller = sides.theirs.controller(FIGHTER);
        let mut thing = Object::new(0x200);
        thing.set(0x1a, 0x1f_u8);
        thing.set(THING_DISTANCE, distance * distance);
        let people: Vec<_> = (0..PEOPLE).map(|who| sides.theirs.person(who)).collect();
        // SAFETY: `CheckValidTarget`.
        let theirs = unsafe {
            act(&mut game, |game| {
                let check = game.function::<Check>(0x1_4089_df70);
                let things = std::iter::once(thing.address());
                people.iter().copied().chain(things).map(|it| check(controller, it)).collect::<Vec<_>>()
            })
        };
        let ours: Vec<_> = (0..PEOPLE)
            .map(|who| Quarry::Somebody(actor(who)))
            .chain([Quarry::Thing { distance_squared: distance * distance }])
            .map(|quarry| quarry.is_valid(&sides.squad, &settings))
            .collect();
        prop_assert_eq!(ours, theirs);
    }
}
