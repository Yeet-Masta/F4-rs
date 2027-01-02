//! People who watch a fight.

use std::sync::Mutex;

use f4_ai::packages::{
    made::{Caution, Danger, Memory, Spectacle, Threat},
    rules::kind::Kind,
};
use f4_core::random::Random;
use f4_navigation::{Hazard, HazardKind};
use f4_oracle::game::Game;
use glam::Vec3;

use super::stage::{
    COUNT, ME, Object, PEOPLE, World, apply, call, chance, key, lock, position, read, room, seeds, stage, things, write,
};

/// Where the package has what it remembers.
mod field {
    pub const SOUGHT_WAY_AT: usize = 0xc8;
    pub const TIMER: usize = 0xd0;
    pub const SILENCE: usize = 0xd4;
    pub const RADIUS: usize = 0xd8;
    pub const IS_OVER: usize = 0xdc;
    pub const CENTER: usize = 0xe0;
    pub const THREATS: usize = 0xf0;
    pub const THREAT_COUNT: usize = 0x100;
}

fn vector(object: Object, offset: usize) -> Vec3 {
    Vec3::from_array(read(object, offset))
}

/// What the game's package remembers.
pub fn theirs(package: Object) -> Spectacle {
    let threats: Object = read(package, field::THREATS);
    let count: u32 = read(package, field::THREAT_COUNT);
    let threat = |place: usize| {
        let threat = threats + place * 0x40;
        let [attacker, victim] = read::<[u32; 2]>(threat, 0).map(|handle| things().key_of_handle(handle));
        let [has_attacker, has_victim]: [bool; 2] = read(threat, 0x34);
        Threat {
            attacker,
            victim,
            danger: [Danger::None, Danger::Low, Danger::Medium, Danger::High][read::<u32>(threat, 8) as usize],
            noticed_at: read(threat, 0x10),
            radius: read(threat, 0x18),
            attacker_position: has_attacker.then(|| vector(threat, 0x1c)),
            victim_position: has_victim.then(|| vector(threat, 0x28)),
        }
    };
    Spectacle {
        threats: (0..count as usize).map(threat).collect(),
        center: vector(package, field::CENTER),
        radius: read(package, field::RADIUS),
        is_over: read(package, field::IS_OVER),
        sought_way_at: read(package, field::SOUGHT_WAY_AT),
        unused_timer: read(package, field::TIMER),
        silence: read(package, field::SILENCE),
    }
}

/// Without people who are gone.
fn without_gone(mut spectacle: Spectacle, world: &World) -> Spectacle {
    for threat in &mut spectacle.threats {
        (threat.attacker, threat.victim) = (world.there(threat.attacker), world.there(threat.victim));
    }
    spectacle
}

/// What ours remembers at the beginning.
pub fn ours() -> Spectacle {
    let Some(Memory::Spectacle(spectacle)) = Memory::new(Kind::Spectator) else { unreachable!() };
    spectacle
}

/// Lets the game begin to watch somebody.
pub fn watch(game: &Game, package: Object, place: usize) {
    const WATCH: usize = 0x1_40f5_9dd0;
    call!(game, WATCH, fn(Object, Object), package, things().objects[place]);
}

/// What the game keeps away from, as an array of its own.
pub fn hazards(nodes: Object) -> Vec<Hazard> {
    let [data, count] = [read::<Object>(nodes, 0), read::<u32>(nodes, 0x10) as usize];
    let hazard = |place: usize| {
        let node = data + place * 0x24;
        let kind = match read::<u32>(node, 0x20) {
            0 => HazardKind::Sphere,
            1 => HazardKind::Line(vector(node, 0xc)),
            other => panic!("there is no kind {other}"),
        };
        Hazard { position: vector(node, 0), radius: read(node, 0x18), cost: read(node, 0x1c), kind }
    };
    (0..count).map(hazard).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn people_watch_the_same_fights() {
    const UPDATE: usize = 0x1_40f5_9490;
    const FORGET: usize = 0x1_40f5_a0b0;
    const IS_COMPLETE: usize = 0x1_40f5_9470;
    const REACHES: usize = 0x1_40f5_9d60;
    const HAZARDS: usize = 0x1_40f5_a2d0;
    const CENTER: usize = 0x1_40f5_a570;
    const RADIUS: usize = 0x1_40f5_a5a0;

    let game = stage();
    let caution = Caution::default();
    let (mut most, mut left, mut lines, mut dangers) = (0, 0, 0, [0; 4]);
    for seed in seeds(600) {
        let mut random = Random::new(seed);
        let mut world = World::new(&mut random);
        let (mut ours, package) = (ours(), super::stage::package(&game, Kind::Spectator.number()));
        assert_eq!(ours, theirs(package));
        for step in 0..200 {
            world.change(&mut random);
            apply(&world);
            let person = 2 + random.below(PEOPLE as u32 - 2) as usize;
            let (now, before) = (world.milliseconds, ours.clone());
            match random.below(8) {
                0..3 if !world.things[person].is_gone => {
                    watch(&game, package, person);
                    ours.watch(key(person), now, &world, &caution);
                }
                3 if chance(&mut random, 4) => {
                    call!(game, FORGET, fn(Object, Object), package, things().objects[person]);
                    if !world.things[person].is_gone {
                        ours.forget(key(person));
                    }
                }
                _ => {
                    let count = ours.threats.len();
                    call!(game, UPDATE, fn(Object, Object), package, things().objects[ME]);
                    ours.update(key(ME), now, &mut world.clone(), &caution);
                    left += usize::from(ours.threats.len() < count);
                }
            }
            let known = [ours.clone(), theirs(package)].map(|spectacle| without_gone(spectacle, &world));
            assert_eq!(known[0], known[1], "seed {seed}, step {step}: {before:?} {:?}", world.things);
            assert_eq!(ours.is_complete(), call!(game, IS_COMPLETE, fn(Object) -> bool, package));
            let me = things().objects[ME];
            let reaches = call!(game, REACHES, fn(Object, Object) -> bool, package, me);
            assert_eq!(ours.reaches(world.things[ME].position, &caution), reaches);
            let nodes = call!(game, HAZARDS, fn(Object) -> Object, package);
            assert_eq!(ours.hazards(), hazards(nodes), "seed {seed}, step {step}");
            lines += ours.hazards().iter().filter(|hazard| matches!(hazard.kind, HazardKind::Line(_))).count();
            let mut center = [0.0_f32; 3];
            call!(game, CENTER, fn(Object, &mut [f32; 3]) -> Object, package, &mut center);
            let radius = call!(game, RADIUS, fn(Object) -> f32, package);
            assert_eq!((ours.center, ours.radius), (Vec3::from_array(center), radius));
            most = most.max(ours.threats.len());
            ours.threats.iter().for_each(|threat| dangers[threat.danger as usize] += 1);
        }
    }
    assert!(most >= 5 && left > 500 && lines > 1000 && dangers.iter().all(|&count| count > 500));
}

/// What the game did at last: at whom they look, if that is so, and about whom they speak.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Gesture {
    looks_at: Option<Option<usize>>,
    speaks_about: Option<usize>,
}

static GESTURE: Mutex<Gesture> = Mutex::new(Gesture { looks_at: None, speaks_about: None });

extern "win64" fn look_at(_: Object, _: Object, whom: Object) {
    lock(&GESTURE).looks_at = Some(Some(things().place_of(whom)));
}

extern "win64" fn look_away(_: Object, _: Object, _: bool) {
    lock(&GESTURE).looks_at = Some(None);
}

extern "win64" fn speak(_: Object, _: Object, kind: u32, _: u32, about: Object) -> bool {
    const COMBAT: u32 = 7;
    assert_eq!(kind, COMBAT);
    lock(&GESTURE).speaks_about = Some(things().place_of(about));
    true
}

#[test]
#[ignore = "needs the game's executable"]
fn people_speak_about_fights_at_the_same_time() {
    const LOOK: usize = 0x1_40f5_9c70;
    const SPEAK: usize = 0x1_40f5_9a90;
    const SET_SEED: usize = 0x1_41b1_2b10;
    const FRAME_SECONDS: usize = 0x1_45b5_b6d0;
    const IS_SPEAKING: usize = 0x570;

    let mut game = stage();
    let stand_ins = [
        (0x1_40e4_5250, look_at as *const std::ffi::c_void),
        (0x1_40e4_54a0, look_away as *const std::ffi::c_void),
        (0x1_40e3_a4d0, speak as *const std::ffi::c_void),
    ];
    for (address, stand_in) in stand_ins {
        // SAFETY: the signatures are those of the originals, and no other test of this program uses these.
        unsafe { game.replace(address, stand_in) };
    }
    let (caution, near) = (Caution::default(), room(0xb4));
    let (mut spoken, mut silent) = (0, 0);
    for seed in seeds(200) {
        let mut random = Random::new(seed);
        let mut world = World::new(&mut random);
        world.has_process = true;
        let (mut ours, package) = (ours(), super::stage::package(&game, Kind::Spectator.number()));
        let mut dice = Random::new(seed);
        call!(game, SET_SEED, fn(u32), seed);
        for _ in 0..100 {
            world.change(&mut random);
            world.things[3].is_gone = false;
            apply(&world);
            let me = things().objects[ME];
            write(read(me, 0x300), 0x10, near);
            if chance(&mut random, 10) {
                watch(&game, package, 3);
                ours.watch(key(3), world.milliseconds, &world, &caution);
            }
            let (is_speaking, seconds) = (chance(&mut random, 4), random.between(0.0, 3.0));
            write(near, IS_SPEAKING, is_speaking);
            write(FRAME_SECONDS, 0, seconds);
            *lock(&GESTURE) = Gesture::default();
            call!(game, LOOK, fn(Object, Object, bool), package, me, true);
            call!(game, SPEAK, fn(Object, Object, bool), package, me, true);
            let gesture = *lock(&GESTURE);
            let place = |person| (0..COUNT).find(|&place| key(place) == person);
            let looks_at = Some(ours.attraction(&world).and_then(place));
            let speaks_about = ours.comment(is_speaking, seconds, &mut dice, &world, &caution).and_then(place);
            assert_eq!(Gesture { looks_at, speaks_about }, gesture, "seed {seed}");
            assert_eq!(ours.silence.to_bits(), read::<u32>(package, field::SILENCE));
            if speaks_about.is_some() { spoken += 1 } else { silent += 1 }
        }
    }
    assert!(spoken > 200 && silent > 1000, "{spoken} {silent}");
}

/// Threats that stand anywhere, without any person. Another one is forgotten, so that the center is found anew.
#[test]
#[ignore = "needs the game's executable"]
fn fights_have_the_same_center() {
    const UPDATE: usize = 0x1_40f5_9490;
    let game = stage();
    let mut random = Random::new(5);
    let package = super::stage::package(&game, Kind::Spectator.number());
    let mut world = World::new(&mut random);
    world.milliseconds = 5_000_000;
    apply(&world);
    let (mut ours, caution) = (ours(), Caution::default());
    for _ in seeds(20_000) {
        let count = random.below(7) as usize;
        let data = room(count * 8 + 8);
        for place in 0..count {
            let threat = data + place * 0x40;
            write(threat, 0x18, random.between(0.0, 600.0));
            write(threat, 0x1c, position(&mut random).to_array());
            write(threat, 0x28, position(&mut random).to_array());
            write(threat, 0x34, [!chance(&mut random, 3), !chance(&mut random, 3)]);
            write(threat, 0x10, world.milliseconds);
        }
        write(package, field::THREATS, data);
        write(package, field::THREAT_COUNT, count as u32 + 1);
        ours.threats = theirs(package).threats;
        call!(game, UPDATE, fn(Object, Object), package, things().objects[ME]);
        ours.update(key(ME), world.milliseconds, &mut world, &caution);
        assert_eq!(ours.threats.len(), count);
        assert_eq!(ours, theirs(package));
    }
}
