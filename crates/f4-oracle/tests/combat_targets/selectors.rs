//! Whom selectors choose.

use f4_ai::combat::{
    area::{Area, Areas, Bounds, HeldArea, Places, PlacesSettings, Purpose, StandardSettings},
    controller::Class,
    events::HoldArea,
    group::Scene,
    state::Place,
    target::{Approach, Choosing, Opponents, Selector, SelectorSettings, Selectors, Stand, Waiting},
};
use f4_core::{maths::Sphere, random::Random};
use f4_oracle::game::{Game, game};
use f4_world::{ActorKey, time::Clock};
use glam::Vec3;
use proptest::prelude::*;

use super::{
    buffers::{Loading, Saving},
    fight::{FIGHTER, Fight, fight},
    names::{NEWEST, bits, cases, read, reference, space, written},
    original::{at, listed, same_number, squad},
    stage::{Object, Shared},
    world::{PEOPLE, Store, actor},
};

/// Which kinds there are.
#[derive(Clone, Copy, Debug)]
pub enum Kind {
    Best,
    Preferring(usize),
    Fixed(usize),
    Random(f32, f32),
}

const RANK: u32 = 2;

impl Kind {
    pub fn any(random: &mut Random) -> Self {
        let who = random.below(PEOPLE as u32) as usize;
        match random.below(5) {
            0 => Self::Random(random.between(-0.2, 1.2), random.between(-0.5, 2.0)),
            1 => Self::Fixed(who),
            2 | 3 => Self::Preferring(who),
            _ => Self::Best,
        }
    }

    pub fn ours(self) -> Selector {
        match self {
            Self::Best => Selector::best(RANK),
            Self::Preferring(who) => Selector::preferring(actor(who), RANK),
            Self::Fixed(who) => Selector::fixed(actor(who), RANK),
            Self::Random(chance, interval) => Selector::random(RANK, chance, interval),
        }
    }

    /// Lets the game make one.
    ///
    /// # Safety
    ///
    /// Only within [`fight`].
    pub unsafe fn theirs(self, game: &Game, sides: &Fight) -> Object {
        type Make = unsafe extern "win64" fn(usize, usize, u32);
        type MakeFor = unsafe extern "win64" fn(usize, usize, usize, u32);
        type MakeRandom = unsafe extern "win64" fn(usize, usize, u32, f32, f32);

        let object = Object::new(0x38);
        let (memory, controller) = (object.address(), sides.theirs.controller(FIGHTER));
        // SAFETY: the constructors of the four classes.
        unsafe {
            match self {
                Self::Best => game.function::<Make>(0x1_410a_2d40)(memory, controller, RANK),
                Self::Preferring(who) => {
                    game.function::<MakeFor>(0x1_410a_3db0)(memory, controller, sides.theirs.person(who), RANK);
                }
                Self::Fixed(who) => {
                    game.function::<MakeFor>(0x1_410a_3f90)(memory, controller, sides.theirs.person(who), RANK);
                }
                Self::Random(chance, interval) => {
                    game.function::<MakeRandom>(0x1_410a_40e0)(memory, controller, RANK, chance, interval);
                }
            }
        }
        object
    }
}

/// Calls a virtual function of an object of the game.
///
/// # Safety
///
/// The function at this offset is an `F`.
unsafe fn function<F: Copy>(game: &Game, object: usize, offset: usize) -> F {
    // SAFETY: the caller vouches for it.
    unsafe { game.function(*at::<usize>(*at::<usize>(object) + offset)) }
}

/// An area that counts for the fighter, on both sides, or none.
///
/// # Safety
///
/// Only within [`fight`].
unsafe fn area(game: &Game, sides: &mut Fight, random: &mut Random) -> (Areas, Object) {
    type Make = unsafe extern "win64" fn(usize, usize, usize, *const u8);
    type MakeStandard = unsafe extern "win64" fn(usize, usize, &([f32; 4], usize));

    let mut areas = Areas::default();
    let object = Object::new(0xe0);
    let controller = sides.theirs.controller(FIGHTER);
    let place = sides.world.place(actor(FIGHTER));
    let their_place = sides.theirs.place(&place);
    let ours = match random.below(4) {
        0 => {
            // SAFETY: the constructor of `CombatAreaStandard`.
            unsafe { game.function::<MakeStandard>(0x1_40ff_c0d0)(object.address(), controller, &their_place) };
            Area::standard(place, &StandardSettings::default())
        }
        1 | 2 => {
            let radius = random.between(10.0, 900.0);
            let shape = super::areas::ball(game, &Sphere { center: place.position, radius });
            // SAFETY: the constructor of `CombatAreaShape`.
            unsafe {
                game.function::<Make>(0x1_408a_70f0)(
                    object.address(),
                    controller,
                    their_place.1,
                    shape.as_ptr().cast(),
                );
            }
            Area::fixed(Bounds::around(place, radius))
        }
        _ => {
            // SAFETY: a controller of the test.
            unsafe { *at::<usize>(controller + 0xf8) = 0 };
            return (areas, object);
        }
    };
    areas.add(&mut sides.fighter, ours);
    areas.choose(&mut sides.fighter);
    // SAFETY: as above.
    unsafe { *at::<usize>(controller + 0xf8) = object.address() };
    (areas, object)
}

/// Gives all settings of selectors other values, or none.
pub fn settings(game: &Game, seed: u32) -> SelectorSettings {
    let mut shared = Shared::default();
    let mut settings = SelectorSettings::default();
    settings.times = shared.vary(game, seed);
    settings.zones = shared.vary(game, seed);
    settings.score.doubt = shared.vary(game, seed);
    settings.score.merits = shared.vary(game, seed);
    settings.score.distance = shared.vary(game, seed);
    settings.score.sharing = shared.vary(game, seed);
    settings.score.threat = shared.vary(game, seed);
    settings.score.focus = shared.vary(game, seed);
    settings.score.ranged = shared.vary(game, seed);
    settings
}

proptest! {
    #![proptest_config(cases(1_500))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn selectors_choose_the_same_targets(seed: u32, rounds in 1_usize..6) {
        type Data = unsafe extern "win64" fn(usize, usize, usize);
        type Score = unsafe extern "win64" fn(usize, usize, usize, usize) -> f32;
        type Select = unsafe extern "win64" fn(usize, &mut u32);
        type Take = unsafe extern "win64" fn(usize, usize, &[f32; 3], u32);
        type Hear = unsafe extern "win64" fn(&[usize; 2], &[usize; 2]);
        type One = unsafe extern "win64" fn(usize);
        type Move<T> = unsafe extern "win64" fn(usize, &mut T);

        let mut game = game();
        let mut random = Random::new(!seed);
        let settings = settings(&game, if seed % 3 == 0 { random.number() } else { 0 });
        let mut sides = Fight::new(&mut game, seed);
        let kind = Kind::any(&mut random);
        // Whom nobody finds has no handle in the game.
        if let Kind::Preferring(who) | Kind::Fixed(who) = kind && !sides.world.people[who].is_there {
            return Ok(());
        }
        let mut selectors = Selectors::default();
        let key = selectors.add(&mut sides.fighter, kind.ours());
        let map = Object::new(0x40);
        // SAFETY: the constructors of `CombatPositionMap` and of the selector.
        let theirs = unsafe {
            game.function::<One>(0x1_408b_f9a0)(map.address());
            fight(&mut game, |game| kind.theirs(game, &sides))
        };

        for round in 0..rounds {
            // SAFETY: as in `area`.
            let (areas, _area) = unsafe { fight(&mut game, |game| area(game, &mut sides, &mut random)) };
            let mut places = Places::default();
            if random.below(3) != 0 {
                // Often where the target was last, so that the fighter is about to get there.
                let trace = sides.fighter.target().and_then(|target| sides.squad.target(target));
                let trace = trace.map_or(Vec3::ZERO, |target| target.attacked.place.position);
                let at = trace + Vec3::splat(random.between(-300.0, 300.0));
                places.take(actor(FIGHTER), Purpose::Main, at, 1.0, &PlacesSettings::default());
                // SAFETY: `ReservePosition`.
                unsafe {
                    fight(&mut game, |game| {
                        let fighter = sides.theirs.person(FIGHTER);
                        game.function::<Take>(0x1_408c_0760)(map.address(), fighter, &at.to_array(), 0);
                    });
                }
            } else {
                // SAFETY: `UnreservePosition` for both purposes.
                unsafe {
                    game.function::<unsafe extern "win64" fn(usize, &u32, u32)>(0x1_408c_08d0)(
                        map.address(), &(FIGHTER as u32 + 1), 2,
                    );
                }
            }
            let choosing = Choosing {
                fighter: &sides.fighter,
                squad: &sides.squad,
                areas: &areas,
                places: &places,
                scene: &sides.world,
                settings: &settings,
                clock: sides.world.clock,
            };

            // The score of everybody.
            let own = sides.world.own_facts(&sides.fighter);
            let (fighter, controller) = (sides.theirs.person(FIGHTER), sides.theirs.controller(FIGHTER));
            let data = Object::new(0x30);
            if matches!(kind, Kind::Best) {
                // SAFETY: what the scores need, and `CalculateTargetScore` for the targets of the group.
                let scores: Vec<f32> = unsafe {
                    let targets: Vec<u32> = listed(sides.group, squad::TARGETS);
                    let first = *at::<usize>(sides.group + squad::TARGETS.0);
                    fight(&mut game, |game| {
                        game.function::<Data>(0x1_410a_5040)(data.address(), fighter, controller);
                        let score = |index: usize| {
                            let target = first + index * squad::TARGETS.2;
                            game.function::<Score>(0x1_410a_3360)(theirs.address(), fighter, target, data.address())
                        };
                        (0..targets.len()).map(score).collect()
                    })
                };
                let ours: Vec<_> = (sides.squad.known_targets().iter())
                    .map(|target| choosing.score(target, &own).unwrap_or(f32::MIN))
                    .collect();
                prop_assert_eq!(bits(ours.clone()), bits(scores.clone()), "{:?} {:?}", ours, scores);
            }

            let selector = selectors.get_mut(key).unwrap();
            selector.update(&sides.squad, &sides.world);
            let chosen = selector.select(&choosing, &mut sides.random);
            let mut handle = 0;
            let mut saving = Saving::new();
            // SAFETY: `Update` and `SelectTarget`, as the fighter calls them, and `SaveGame`.
            let is_asked = unsafe {
                fight(&mut game, |game| {
                    let object = theirs.address();
                    if theirs.get::<u32>(0x20) & 2 == 0 {
                        function::<One>(game, object, 0x28)(object);
                    }
                    let is_asked = theirs.get::<u32>(0x20) == 1;
                    if is_asked {
                        function::<Select>(game, object, 0x30)(object, &mut handle);
                    }
                    function::<Move<Saving>>(game, object, 0x18)(object, &mut saving);
                    is_asked
                })
            };
            prop_assert_eq!(chosen, actor_of(handle).filter(|_| is_asked), "{:?} in round {}", kind, round);
            prop_assert!(same_number(&mut sides.random, &game), "{:?} {:?}", kind, chosen);

            let store = Store { gone: sides.world.gone(), ..Store::default() };
            let clock = sides.world.clock;
            let data = written(|writer| selector.save(&store, clock, writer));
            prop_assert_eq!(saving.written(), &*data);
            let mut copies = Selectors::default();
            let copy = copies.create(selector.class()).unwrap();
            read(&data, |reader| copies.get_mut(copy).unwrap().load(&store, clock, reader));
            prop_assert_eq!(&written(|writer| copies.get(copy).unwrap().save(&store, clock, writer)), &data);

            // Another object of the game reads what ours wrote.
            let (mut loading, mut again) = (Loading::new(&data, NEWEST), Saving::new());
            // SAFETY: the constructor, `LoadGame` and `SaveGame`.
            unsafe {
                fight(&mut game, |game| {
                    let other = Kind::theirs(kind, game, &sides);
                    function::<Move<Loading<'_>>>(game, other.address(), 0x20)(other.address(), &mut loading);
                    function::<Move<Saving>>(game, other.address(), 0x18)(other.address(), &mut again);
                });
            }
            prop_assert_eq!(loading.position as usize, data.len());
            prop_assert_eq!(again.written(), &*data);

            // Whom the fighter cannot come to is thought about again at once.
            let unreachable = random.below(PEOPLE as u32) as usize;
            if random.below(3) == 0 && sides.world.people[unreachable].is_there && matches!(kind, Kind::Best) {
                selector.hear_unreachable(actor(unreachable));
                let delegate = [theirs.address(), u32::MAX as usize];
                let event = [fighter, sides.theirs.person(unreachable)];
                // SAFETY: what the game calls for this kind of event, with the two people.
                unsafe { game.function::<Hear>(0x1_410a_48f0)(&delegate, &event) };
            }
            sides.go_on(&game, &mut random);
        }
    }
}

fn actor_of(handle: u32) -> Option<ActorKey> {
    handle.checked_sub(1).map(|who| actor(who as usize))
}

/// Saves have the same numbers for what there is here as the game.
#[test]
#[ignore = "needs the game's executable"]
fn classes_have_the_same_numbers() {
    let game = game();
    let clock = Clock::default();
    let place = Place { position: Vec3::ZERO, space: Some(space(0)) };
    let bounds = Bounds::around(place, 1.0);
    let held = HeldArea { purpose: HoldArea::Hold, bounds, reference: None };
    let areas = [
        Area::fixed(bounds),
        Area::following(reference(1), bounds, clock),
        Area::standard(place, &StandardSettings::default()),
        Area::hold([Some(held), None, None], &[], reference(1), clock).unwrap(),
    ];
    let selectors = [
        Selector::best(1),
        Selector::preferring(actor(1), 1),
        Selector::fixed(actor(1), 1),
        Selector::random(1, 1.0, 1.0),
    ];
    let ours = areas.iter().map(Area::class).chain(selectors.iter().map(Selector::class)).chain([
        Stand::class(),
        Approach::class(),
        Waiting::class(),
    ]);
    // `GetObjectType` of each.
    let theirs = [
        0x1_40ff_ba80_usize,
        0x1_40ff_c090,
        0x1_40ff_c6b0,
        0x1_40ff_d4a0,
        0x1_410a_3120,
        0x1_410a_3f10,
        0x1_410a_40a0,
        0x1_410a_4450,
        0x1_4109_2440,
        0x1_4109_3be0,
        0x1_4109_3ec0,
    ];
    // SAFETY: they look at nothing.
    let theirs = theirs.map(|address| unsafe { game.function::<unsafe extern "win64" fn() -> u32>(address)() });
    assert_eq!(ours.map(|Class(number)| number).collect::<Vec<_>>(), theirs);
    // SAFETY: the same for the class itself, without an object.
    let standard = unsafe { game.function::<unsafe extern "win64" fn() -> u32>(0x1_4100_1010)() };
    assert_eq!(areas[2].class(), Class(standard));
}
