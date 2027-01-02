//! What saves keep of packages that the game made: the game reads what ours writes, and writes the same again.

use f4_ai::packages::{
    choose::{Content, MadePackage},
    inputs::older::Older,
    made::{Alarm, CrimeMark, Danger, Duty, Escape, EscortDuty, Eviction, GuardDuty, Memory, Spectacle, Threat, Watch},
    places::{Area, Around, Fixed, Kind as PlaceKind, Nearness, Space},
    rules::kind::{Action, Kind, Parts},
    tree::guard::watch::Guard,
};
use f4_core::random::Random;
use f4_forms::{
    FormId, Link,
    package::{PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
};
use f4_oracle::game::Game;
use f4_world::ReferenceKey;

use super::{
    escape, spectacle,
    stage::{
        self, CRIME_NUMBER, Object, PEOPLE, World, apply, call, chance, id, key, loaded, one_of, position, read,
        read_back, room, saved, seeds, stage, things, written,
    },
};

/// Anybody who is there, or nobody.
fn anybody(world: &World, random: &mut Random) -> Option<ReferenceKey> {
    let place = 1 + random.below(PEOPLE as u32 - 1) as usize;
    (!world.things[place].is_gone && !chance(random, 4)).then(|| key(place))
}

fn any_memory(kind: Kind, world: &World, random: &mut Random) -> Memory {
    let some = |random: &mut Random| -> Vec<ReferenceKey> {
        let count = random.below(5);
        let mut people: Vec<_> = (0..count).filter_map(|_| anybody(world, random)).collect();
        if chance(random, 30) {
            // So many that their number takes two bytes.
            people = people.iter().copied().cycle().take(if people.is_empty() { 0 } else { 70 }).collect();
        }
        people
    };
    match kind {
        Kind::Alarm => {
            let marks = (0_i8..).zip(&world.crimes);
            let marks = marks.flat_map(|(kind, list)| list.iter().map(move |&number| CrimeMark { kind, number }));
            let crimes = marks.filter(|_| chance(random, 3)).collect();
            Memory::Alarm(Alarm { crimes, talks_first: chance(random, 2) })
        }
        Kind::Flee => Memory::Escape(Escape {
            avoided: some(random),
            unused_position: position(random),
            safe_seconds: random.between(-1.0, 5.0),
            door: anybody(world, random),
            refuge: anybody(world, random),
            finds_own_goal: chance(random, 2),
            is_from_fight: chance(random, 2),
            has_escaped: chance(random, 2),
            knows_danger: chance(random, 2),
            rides: chance(random, 2),
        }),
        Kind::Trespass => Memory::Eviction(Eviction {
            until_warning: random.between(-1.0, 9.0),
            warnings: random.integer_between(-2, 9),
            owner: anybody(world, random).and_then(|person| Some(Link::new(id(world.thing(person)?.0)))),
            crime: (!chance(random, 3)).then(|| random.below(900)),
            patience: random.integer_between(0, 5),
            people: random.integer_between(0, 3),
        }),
        Kind::Spectator => {
            let now = world.milliseconds;
            let threat = |random: &mut Random| Threat {
                attacker: anybody(world, random),
                victim: anybody(world, random),
                danger: one_of(random, &[Danger::None, Danger::Low, Danger::Medium, Danger::High]),
                noticed_at: now - u64::from(random.below(20_000)),
                radius: random.between(0.0, 700.0),
                attacker_position: (!chance(random, 4)).then(|| position(random)),
                victim_position: (!chance(random, 4)).then(|| position(random)),
            };
            Memory::Spectacle(Spectacle {
                threats: (0..random.below(6)).map(|_| threat(random)).collect(),
                center: position(random),
                radius: random.between(0.0, 900.0),
                is_over: chance(random, 2),
                sought_way_at: now - u64::from(random.below(20_000)),
                unused_timer: random.between(0.0, 9.0),
                silence: random.between(0.0, 9.0),
            })
        }
        other => panic!("{other:?} remembers nothing"),
    }
}

/// What the game's package remembers.
fn their_memory(kind: Kind, package: Object) -> Memory {
    match kind {
        Kind::Alarm => {
            let (mut crimes, mut node) = (Vec::new(), package + 0xc8);
            while node != 0 {
                let crime: Object = read(node, 0);
                if crime != 0 {
                    crimes.push(CrimeMark { kind: read(crime, 4), number: read(crime, CRIME_NUMBER) });
                }
                node = read(node, 8);
            }
            Memory::Alarm(Alarm { crimes, talks_first: read(package, 0xd8) })
        }
        Kind::Flee => Memory::Escape(escape::theirs(package)),
        Kind::Trespass => {
            let owner: Object = read(package, 0xd0);
            let crime: i32 = read(package, 0xd8);
            Memory::Eviction(Eviction {
                until_warning: read(package, 0xc8),
                warnings: read(package, 0xcc),
                owner: (owner != 0).then(|| Link::new(FormId(read(owner, 0x14)))),
                crime: u32::try_from(crime).ok(),
                patience: read(package, 0xdc),
                people: read(package, 0xe0),
            })
        }
        _ => Memory::Spectacle(spectacle::theirs(package)),
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn packages_have_the_same_bytes_in_saves() {
    /// For each kind, where the game writes and reads its packages.
    const KINDS: [(Kind, usize, usize); 4] = [
        (Kind::Alarm, 0x1_40f5_1460, 0x1_40f5_1580),
        (Kind::Flee, 0x1_40f5_5540, 0x1_40f5_5820),
        (Kind::Trespass, 0x1_40f5_be50, 0x1_40f5_bf70),
        (Kind::Spectator, 0x1_40f5_a5b0, 0x1_40f5_a770),
    ];
    let game = stage();
    for seed in seeds(1500) {
        let mut random = Random::new(seed);
        let world = World::new(&mut random);
        apply(&world);
        let (kind, save, load) = one_of(&mut random, &KINDS);
        let package = stage::package(&game, kind.number());
        // Only forms with such numbers are made by the game.
        const ID: FormId = FormId(0xff00_0800);
        stage::write(package, 0x14, ID.0);
        assert_eq!(Memory::new(kind), Some(their_memory(kind, package)), "a new package");

        let mut older = Older::new(kind).unwrap();
        older.place = Some(PackagePlace { at: PlaceChoice::Here, ..PackagePlace::default() });
        older.target = Some(PackageTarget { who: TargetChoice::Kind(0), value: random.integer_between(0, 900) });
        let action = kind.action(&Parts::default()).unwrap_or(Action::Travel);
        let mut ours = MadePackage::older(ID, older, action);
        ours.memory = Some(any_memory(kind, &world, &mut random));
        let bytes = saved(|writer| ours.save(&world, &world, writer));
        read_back(&bytes, |buffer| call!(game, load, fn(Object, Object), package, buffer));

        let again = loaded(&bytes, |reader| MadePackage::load(ours.id, kind.number(), &world, &world, reader).unwrap());
        assert_eq!(again.memory, Some(their_memory(kind, package)), "seed {seed}");
        if kind != Kind::Alarm {
            // Crimes come back in the opposite order.
            assert_eq!(again.memory, ours.memory, "seed {seed}");
        }
        assert!(matches!(again.content, Content::Older(_)));
        let theirs = written(|buffer| call!(game, save, fn(Object, Object), package, buffer));
        assert_eq!(saved(|writer| again.save(&world, &world, writer)), theirs, "seed {seed}");
    }
}

fn any_area(world: &World, random: &mut Random) -> Option<Area> {
    let nearness = &Nearness::default();
    let radius = random.between(0.0, 900.0);
    match random.below(3) {
        0 => Some(Area::Around(Around::new(anybody(world, random)?, PlaceKind::Actor, radius, nearness))),
        1 => {
            let space = Some(Space::Room(Link::new(FormId(0x910))));
            let heading = chance(random, 2).then_some(1.5);
            Some(Area::Fixed(Fixed::new(position(random), space, heading, radius, nearness)))
        }
        _ => None,
    }
}

fn any_duty(world: &World, random: &mut Random) -> Duty {
    if chance(random, 8) {
        return Duty::Escort(EscortDuty { package: anybody(world, random).map(|_| id(0)), people: Vec::new() });
    }
    let suspects = [TargetChoice::Kind(3), TargetChoice::Alias(7), TargetChoice::Myself];
    Duty::Guard(Box::new(GuardDuty {
        is_waiting: chance(random, 2),
        warned: anybody(world, random),
        warnings: random.integer_between(0, 9),
        since_warning: random.between(-1.0, 9.0),
        areas: Guard {
            warned_area: any_area(world, random),
            guarded_area: any_area(world, random),
            attacked_area: any_area(world, random),
            warning_place: any_area(world, random),
        },
        suspects: chance(random, 2).then(|| PackageTarget { who: one_of(random, &suspects), value: 77 }),
        interrupts: chance(random, 2),
        is_gesturing: chance(random, 2),
    }))
}

fn save_duty(game: &Game, duty: Object, kind: Kind) -> Vec<u8> {
    let save = if kind == Kind::Guard { 0x1_40f5_6a10 } else { 0x1_40f5_3580 };
    written(|buffer| call!(game, save, fn(Object, Object), duty, buffer))
}

#[test]
#[ignore = "needs the game's executable"]
fn duties_have_the_same_bytes_in_saves() {
    /// Makes what somebody remembers of a package of a kind.
    const MAKE: usize = 0x1_40e2_29c0;
    const LOAD_GUARD: usize = 0x1_40f5_6bc0;
    const SET_WARNED: usize = 0x1_40f5_6d80;
    const SET_AREAS: usize = 0x1_40f5_6df0;

    let game = stage();
    for seed in seeds(1500) {
        let mut random = Random::new(seed);
        let world = World::new(&mut random);
        apply(&world);
        let duty = any_duty(&world, &mut random);
        let kind = duty.kind();
        let theirs = call!(game, MAKE, fn(i32) -> Object, kind.number().into());
        let bytes = |duty: &Duty| saved(|writer| duty.save(&world, writer));
        assert_eq!(bytes(&Duty::new(kind).unwrap()), save_duty(&game, theirs, kind), "a new one");

        let ours = bytes(&duty);
        let again = loaded(&ours, |reader| Duty::load(kind, &world, reader).unwrap());
        assert_eq!(again.as_ref(), Some(&duty));
        let Duty::Guard(guard) = &duty else {
            // The game finds the package by its number, and here it is none.
            assert_eq!(ours.len(), 3);
            continue;
        };
        read_back(&ours, |buffer| {
            // It gets a place where the buffer is, and more that it does not need.
            let context = room(2);
            stage::write(context, 0, buffer);
            call!(game, LOAD_GUARD, fn(Object, Object), theirs, context);
        });
        assert_eq!(save_duty(&game, theirs, kind), ours, "seed {seed}");

        // Somebody else is warned, and the areas change their places.
        let mut changed = guard.clone();
        changed.warned = anybody(&world, &mut random);
        let handle = changed.warned.map_or(0, |person| things().handles[world.thing(person).unwrap().0]);
        call!(game, SET_WARNED, fn(Object, &u32), theirs, &handle);
        let [warned, guarded, attacked]: [Object; 3] = read(theirs, 0x18);
        call!(game, SET_AREAS, fn(Object, Object, Object, Object), theirs, guarded, attacked, warned);
        let Guard { warned_area, guarded_area, attacked_area, warning_place } = guard.areas.clone();
        changed.areas =
            Guard { warned_area: guarded_area, guarded_area: attacked_area, attacked_area: warned_area, warning_place };
        assert_eq!(save_duty(&game, theirs, kind), bytes(&Duty::Guard(changed)), "seed {seed}");
    }
    assert_eq!(GuardDuty::new(&Watch::default()).since_warning, 5.0);
}

#[test]
#[ignore = "needs the game's executable"]
fn alarms_are_about_the_same_crimes() {
    const ADD: usize = 0x1_40f5_1320;
    const IS_ABOUT: usize = 0x1_40f5_1430;
    let game = stage();
    for seed in seeds(300) {
        let mut random = Random::new(seed);
        let package = stage::package(&game, Kind::Alarm.number());
        let mut ours = Alarm::default();
        let marks: Vec<_> = (0..6).map(|number| CrimeMark { kind: random.below(7) as i8, number }).collect();
        let crimes: Vec<Object> = marks.iter().map(|&mark| stage::crime(mark)).collect();
        for _ in 0..8 {
            let place = random.below(6) as usize;
            let is_known = call!(game, IS_ABOUT, fn(Object, Object) -> bool, package, crimes[place]);
            assert_eq!(ours.is_about(marks[place]), is_known, "seed {seed}");
            if !is_known {
                call!(game, ADD, fn(Object, Object), package, crimes[place]);
                ours.add(marks[place]);
            }
            assert_eq!(Memory::Alarm(ours.clone()), their_memory(Kind::Alarm, package), "seed {seed}");
        }
    }
}
