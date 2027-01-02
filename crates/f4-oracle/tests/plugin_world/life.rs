//! Small questions about people, and what somebody does in a step of a package.

use std::{
    f32::consts::PI,
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_ai::{
    detection::knowledge::{Detection, FightReaction, Pair},
    extra::{
        HealthView, LastTurn, Near, Whereabouts, in_other_conversations, is_close_to_ground, is_guide_behind,
        left_behind, sort_by_distance,
    },
    packages::{
        choose::{Content, MadePackage},
        rules::kind::{Action, Kind},
    },
    values::Known,
};
use f4_core::{
    formulas::{
        hits::HitFlash,
        magic::{SoulLevels, extra::SoulValues},
    },
    random::Random,
};
use f4_forms::{
    FormId, FormType, Link,
    item::MiscItem,
    magic::Spell,
    package::{Package, PackagePlace, PackageTarget, PlaceChoice, TargetChoice},
    person::Person,
};
use f4_gameplay::{
    extra::{SafeToSave, WarningTime, Warnings},
    magic::extra::{StartSpells, all_usable},
};
use f4_oracle::game::Game;
use f4_world::{
    ActorKey, Reference, References,
    calendar::{Calendar, Date},
};
use glam::Vec3;

use crate::{
    field, get, put,
    stage::{CELL, Stage, alone},
};

/// Where an actor has their position, their base, and what they do and whom they fight.
const POSITION: usize = 0xd0;
const BASE: usize = 0xe0;
const DOES: usize = 0x300;
const FIGHT: usize = 0x328;
/// Where what somebody does has their package, and the step of it.
const PACKAGE: usize = 0x20;
const STEP: usize = 0x34;
/// Where a package has its kind and what people do for it.
const KIND: usize = 0x24;
const ACTION: usize = 0xc0;
/// Where the game has the player, twice.
const PLAYER: usize = 0x1_45aa_4388;
const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;

fn zeros(size: usize) -> usize {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Where a made-up person says more about themselves: how far from the player they are, squared, and whom they talk to.
const DISTANCE: usize = 0xf00;
const DEAD: usize = 0xf04;
const FOLLOWS: usize = 0xf05;
const TALKS: usize = 0xf06;
const TALKS_TO: usize = 0xf08;

/// Who had to do something, and the pictures that were shown.
static DID: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static SHOWN: Mutex<Vec<f32>> = Mutex::new(Vec::new());

/// What the game gets to know about the one person here.
#[derive(Clone, Copy, Debug, Default)]
struct Facts {
    goal: [f32; 3],
    goal_cell: usize,
    body: usize,
    hips: usize,
    feet: f32,
    health: f32,
    full_health: f32,
    is_dead: bool,
    is_in_picture: bool,
    player: usize,
    is_fighting: bool,
    angle: f32,
    target: u32,
    level: u16,
    is_person: bool,
    is_taken: bool,
}

static FACTS: Mutex<Facts> = Mutex::new(Facts {
    goal: [0.0; 3],
    goal_cell: 0,
    body: 0,
    hips: 0,
    feet: 0.0,
    health: 0.0,
    full_health: 0.0,
    is_dead: false,
    is_in_picture: false,
    player: 0,
    is_fighting: false,
    angle: 0.0,
    target: 0,
    level: 0,
    is_person: false,
    is_taken: false,
});

/// Stand-ins for what the game asks about a person.
mod it {
    use super::{DEAD, DID, DISTANCE, FACTS, FOLLOWS, SHOWN, TALKS, TALKS_TO, get, lock, put};

    pub extern "win64" fn goal(_: usize, to: usize, _: usize) -> usize {
        put(to, 0, lock(&FACTS).goal);
        to
    }

    pub extern "win64" fn goal_cell(_: usize) -> usize {
        lock(&FACTS).goal_cell
    }

    pub extern "win64" fn target(_: usize, to: usize) -> usize {
        put(to, 0, lock(&FACTS).target);
        to
    }

    pub extern "win64" fn body(_: usize) -> usize {
        lock(&FACTS).body
    }

    pub extern "win64" fn hips(_: usize) -> usize {
        lock(&FACTS).hips
    }

    pub extern "win64" fn feet(_: usize, to: usize) {
        put(to, 8, lock(&FACTS).feet);
    }

    pub extern "win64" fn health(_: usize) -> f32 {
        lock(&FACTS).health
    }

    pub extern "win64" fn full_health(_: usize, _: usize) -> f32 {
        lock(&FACTS).full_health
    }

    pub extern "win64" fn is_dead(_: usize) -> bool {
        lock(&FACTS).is_dead
    }

    pub extern "win64" fn is_in_picture(_: usize, _: usize) -> bool {
        lock(&FACTS).is_in_picture
    }

    /// One of the two is the player, who has no distance of their own.
    pub extern "win64" fn distance_squared(one: usize, other: usize) -> f32 {
        let player = lock(&FACTS).player;
        get(if one == player { other } else { one }, DISTANCE)
    }

    pub extern "win64" fn follows(_: usize, actor: usize) -> bool {
        get(actor, FOLLOWS)
    }

    pub extern "win64" fn come(actor: usize) {
        lock(&DID).push(actor);
    }

    pub extern "win64" fn is_talking(actor: usize) -> bool {
        get(actor, TALKS)
    }

    pub extern "win64" fn talks_to(actor: usize, to: usize) -> usize {
        put(to, 0, get::<u32>(actor, TALKS_TO));
        to
    }

    pub extern "win64" fn is_this_dead(actor: usize) -> bool {
        get(actor, DEAD)
    }

    pub extern "win64" fn is_fighting(_: usize) -> bool {
        lock(&FACTS).is_fighting
    }

    pub extern "win64" fn health_part(_: usize) -> f32 {
        lock(&FACTS).health
    }

    pub extern "win64" fn image() -> usize {
        1
    }

    pub extern "win64" fn show_image(_: usize, strength: f32, _: usize) {
        lock(&SHOWN).push(strength);
    }

    pub extern "win64" fn angle(_: usize, _: usize) -> f32 {
        lock(&FACTS).angle
    }

    pub extern "win64" fn level(_: usize) -> u16 {
        lock(&FACTS).level
    }

    pub extern "win64" fn is_person(_: usize) -> bool {
        lock(&FACTS).is_person
    }

    pub extern "win64" fn is_taken(_: usize) -> bool {
        lock(&FACTS).is_taken
    }

    pub extern "win64" fn place_radius(_: usize) -> f32 {
        33.0
    }

    pub extern "win64" fn target_radius(_: usize) -> f32 {
        77.0
    }
}

/// The game, which asks the facts about a person.
fn with_facts() -> MutexGuard<'static, Game> {
    let mut game = alone();
    // SAFETY: the signatures are those of the originals, as far as the stand-ins look at what they get, and only the
    // tests of this file want them.
    unsafe {
        game.replace(0x1_4071_a5e0, it::goal as *const c_void);
        game.replace(0x1_4071_a3c0, it::goal_cell as *const c_void);
        game.replace(0x1_40e2_a230, it::target as *const c_void);
        game.replace(0x1_40e7_2d50, it::body as *const c_void);
        game.replace(0x1_40ca_5ac0, it::hips as *const c_void);
        game.replace(0x1_4081_a1c0, it::feet as *const c_void);
        game.replace(0x1_4047_e560, it::health as *const c_void);
        game.replace(0x1_401c_f520, it::is_in_picture as *const c_void);
        game.replace(0x1_4040_f6f0, it::distance_squared as *const c_void);
        game.replace(0x1_40da_b4d0, it::angle as *const c_void);
        game.replace(0x1_40ea_2270, it::follows as *const c_void);
        game.replace(0x1_40d8_5230, it::come as *const c_void);
        game.replace(0x1_40da_8e80, it::is_talking as *const c_void);
        game.replace(0x1_40d7_f650, it::talks_to as *const c_void);
        game.replace(0x1_40d7_a290, it::health_part as *const c_void);
        game.replace(0x1_4051_6cc0, it::image as *const c_void);
        game.replace(0x1_4039_6840, it::show_image as *const c_void);
        game.replace(0x1_40d7_9e90, it::level as *const c_void);
        game.replace(0x1_40db_6060, it::is_person as *const c_void);
        game.replace(0x1_40e7_9b20, it::is_taken as *const c_void);
        game.replace(0x1_4071_e690, it::place_radius as *const c_void);
        game.replace(0x1_4071_e7e0, it::target_radius as *const c_void);
    }
    game
}

/// Somebody with a package, who answers what the game asks.
fn somebody() -> usize {
    let actor = zeros(0x1000);
    let mut functions = vec![it::body as *const () as usize; 0x200];
    functions[0x600 / 8] = it::is_dead as *const () as usize;
    put(actor, 0, functions.leak().as_ptr());
    let base = zeros(0x200);
    put(base, 0x130, vec![it::full_health as *const () as usize; 4].leak().as_ptr());
    put(actor, BASE, base);
    let does = zeros(0x200);
    put(does, PACKAGE, zeros(0x100));
    put(actor, DOES, does);
    actor
}

fn point(random: &mut Random) -> Vec3 {
    let mut side = || (random.unit() - 0.5) * 4000.0;
    Vec3::new(side(), side(), side())
}

#[test]
#[ignore = "needs the game's executable"]
fn steps_are_about_the_same() {
    let game = with_facts();
    let (actor, mut seen) = (somebody(), [0; 5]);
    let does: usize = get(actor, DOES);
    let package: usize = get(does, PACKAGE);
    for &kind in Kind::ALL {
        for &action in Action::ALL {
            // The step after the last one is there too: it is the end.
            for step in 0..=action.steps() {
                put(package, KIND, kind.number());
                put(package, ACTION, action.number());
                put(does, STEP, step);
                let wanders = call!(game, 0x1_40e2_9160, fn(usize) -> bool, does);
                assert_eq!(action.wanders(step), wanders, "{action:?} {step}");
                let searches = call!(game, 0x1_40d7_3e30, fn(usize) -> bool, actor);
                assert_eq!(kind.searches_for_attacker(action, step), searches, "{action:?} {step}");
                for [has_place, has_target] in [[false, false], [true, false], [false, true], [true, true]] {
                    put(package, 0x38, usize::from(has_place));
                    put(package, 0x40, usize::from(has_target));
                    let theirs = call!(game, 0x1_40e2_9e60, fn(usize, usize) -> f32, does, actor);
                    let ours = action.goal_radius(step, || has_place.then_some(33.0), || has_target.then_some(77.0));
                    assert_eq!(ours.to_bits(), theirs.to_bits(), "{action:?} {step}");
                    seen[if theirs == 33.0 {
                        0
                    } else if theirs == 77.0 {
                        1
                    } else {
                        2
                    }] += 1;
                }
                seen[3] += usize::from(wanders);
                seen[4] += usize::from(searches);
            }
        }
    }
    println!("{seen:?} to places, to targets, to neither, around, and to look for somebody");
    assert!(seen.iter().all(|&count| count > 0));
}

#[test]
#[ignore = "needs the game's executable"]
fn guides_are_behind_the_same() {
    let game = with_facts();
    let mut random = Random::new(1);
    let mut seen = [0; 2];
    for _ in 0..1000 {
        let mut stage = Stage::new(&game, &[(MiscItem::TAG, Vec::new())]);
        let (player, other) = (stage.add(Some(0)), stage.add(Some(0)));
        let player_there = stage.theirs[player];
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<usize>(PLAYER) = player_there };
        let guide = somebody();
        let [goal, guide_place, player_place] = [(); 3].map(|()| point(&mut random));
        put(guide, POSITION, guide_place.to_array());
        put(player_there, POSITION, player_place.to_array());
        // No cell, one outside, or one of two rooms.
        let cells = [0, 1, 2, 3].map(|number| {
            let cell = if number == 0 { 0 } else { zeros(0x200) };
            if number > 1 {
                put(cell, 0x40, 1_u8);
            }
            cell
        });
        let room = |cell: usize| (cell > 1).then(|| Link::new(FormId(cell as u32)));
        let [goal_cell, player_cell] = [(); 2].map(|()| random.below(4) as usize);
        put(player_there, CELL, cells[player_cell]);
        let is_with_player = random.below(6) != 0;
        *lock(&FACTS) = Facts {
            goal: goal.to_array(),
            goal_cell: cells[goal_cell],
            target: stage.handle(if is_with_player { player } else { other }),
            ..Facts::default()
        };
        let kind = if random.below(6) == 0 { Kind::Follow } else { Kind::Escort };
        put(get(get(guide, DOES), PACKAGE), KIND, kind.number());
        let theirs = call!(game, 0x1_40d9_7520, fn(usize) -> bool, guide);
        // Only who leads the player can be behind.
        let leads_player = kind == Kind::Escort && is_with_player;
        let rooms = [room(goal_cell), room(player_cell)];
        assert_eq!(leads_player && is_guide_behind(goal, guide_place, player_place, rooms), theirs);
        seen[usize::from(theirs)] += 1;
    }
    println!("{seen:?} not behind and behind");
    assert!(seen.iter().all(|&count| count > 200));
}

#[test]
#[ignore = "needs the game's executable"]
fn ways_are_needed_at_once_the_same() {
    let game = with_facts();
    let mut random = Random::new(1);
    let worlds = [0, zeros(0x10), zeros(0x10)];
    let mut seen = [0; 2];
    for _ in 0..1000 {
        let mut stage = Stage::new(&game, &[(MiscItem::TAG, Vec::new())]);
        let target = stage.add(Some(0));
        let actor = somebody();
        let is_fighting = random.below(6) != 0;
        put(actor, FIGHT, usize::from(is_fighting));
        // Cells of worlds, and rooms.
        let cells: Vec<_> = (0..5_usize)
            .map(|number| {
                let world = number % 3;
                let cell = zeros(0x200);
                put(cell, 0x40, u8::from(world == 0));
                put(cell, 0xc8, worlds[world]);
                (cell, Whereabouts { world: link(world), cell: link(number + 1) })
            })
            .collect();
        let [one, other] = [(); 2].map(|()| cells[random.below(5) as usize]);
        put(actor, CELL, one.0);
        put(stage.theirs[target], CELL, other.0);
        let has_target = random.below(6) != 0;
        lock(&FACTS).target = if has_target { stage.handle(target) } else { 0 };
        let theirs = call!(game, 0x1_40d8_95e0, fn(usize) -> bool, actor);
        assert_eq!(is_fighting && has_target && one.1.needs_way_at_once(&other.1), theirs);
        seen[usize::from(theirs)] += 1;
    }
    println!("{seen:?}");
    assert!(seen.iter().all(|&count| count > 200));
}

/// A link for a number, or none for 0.
fn link<T>(number: usize) -> Option<Link<T>> {
    (number != 0).then(|| Link::new(FormId(number as u32)))
}

#[test]
#[ignore = "needs the game's executable"]
fn health_is_shown_for_the_same() {
    const IS_ON: usize = 0x1_4379_5ba0;
    const CAMERA: usize = 0x1_45aa_4358;
    /// Half a turn, which the game works out when it starts.
    const HALF_TURN: usize = 0x1_45ac_670c;
    let game = with_facts();
    let mut random = Random::new(1);
    let actor = somebody();
    // SAFETY: a setting, a pointer and a number of the game.
    unsafe {
        *game.global::<u8>(IS_ON) = 1;
        *game.global::<usize>(CAMERA) = zeros(0x200);
        *game.global::<f32>(HALF_TURN) = PI;
        *game.global::<usize>(PLAYER) = zeros(0x10);
    }
    let mut seen = [0; 2];
    for _ in 0..3000 {
        let mut often = || random.below(8) != 0;
        let [is_alive, is_active, is_in_picture] = [often(), often(), often()];
        let view = HealthView {
            health: [10.0, 50.0, 100.0][random.below(3) as usize],
            full_health: 100.0,
            is_dead: !is_alive,
            is_active,
            is_in_picture,
            distance: [0.0, 699.9, 700.0, 700.1][random.below(4) as usize],
            angle: [0.0, 1.5, PI / 2.0, 3.0][random.below(4) as usize],
        };
        let does: usize = get(actor, DOES);
        put(does, 0xdf, u8::from(!is_active));
        put(actor, DISTANCE, view.distance * view.distance);
        *lock(&FACTS) = Facts {
            health: view.health,
            full_health: view.full_health,
            is_dead: view.is_dead,
            is_in_picture,
            angle: view.angle,
            ..Facts::default()
        };
        let theirs = call!(game, 0x1_40d9_c290, fn(usize) -> bool, actor);
        assert_eq!(view.is_shown(), theirs, "{view:?}");
        seen[usize::from(theirs)] += 1;
    }
    // SAFETY: as above. The player has no health there.
    unsafe { *game.global::<usize>(PLAYER_REFERENCE) = actor };
    assert!(!call!(game, 0x1_40d9_c290, fn(usize) -> bool, actor));
    // SAFETY: as above.
    unsafe { *game.global::<usize>(PLAYER_REFERENCE) = 0 };
    println!("{seen:?} hidden and shown");
    assert!(seen.iter().all(|&count| count > 200));
}

#[test]
#[ignore = "needs the game's executable"]
fn people_are_as_close_to_the_ground() {
    let game = with_facts();
    let mut random = Random::new(1);
    let actor = somebody();
    for _ in 0..1000 {
        let [hips, feet] = [(); 2].map(|()| (random.below(8) != 0).then(|| (random.unit() - 0.5) * 400.0));
        let bone = zeros(0x100);
        put(bone, 0xa8, hips.unwrap_or(0.0));
        *lock(&FACTS) = Facts {
            hips: hips.map_or(0, |_| bone),
            body: usize::from(feet.is_some()),
            feet: feet.unwrap_or(0.0),
            ..Facts::default()
        };
        let height = (random.unit() - 0.3) * 200.0;
        let theirs = call!(game, 0x1_40d9_c1c0, fn(usize, f32) -> bool, actor, height);
        assert_eq!(is_close_to_ground(hips, feet, height), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_time_went_by() {
    const CALENDAR: usize = 0x1_458d_0ac0;
    let game = with_facts();
    let mut random = Random::new(1);
    let actor = somebody();
    let calendar = zeros(0x40);
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<usize>(CALENDAR) = calendar };
    let mut seen = 0;
    for _ in 0..3000 {
        let mut now = Calendar::default();
        now.year = 87.0 + random.below(2) as f32;
        now.month = 1.0 + random.below(2) as f32;
        now.day = 1.0 + random.below(28) as f32 + random.unit() * 0.9;
        now.hour = random.unit() * 24.0;
        now.time_scale = [1.0, 20.0, 33.0][random.below(3) as usize];
        for (place, value) in
            [(8, now.year), (0x10, now.month), (0x18, now.day), (0x20, now.hour), (0x30, now.time_scale)]
        {
            let global = zeros(0x40);
            put(global, 0x30, value);
            put(calendar, place, global);
        }
        let same_day = random.below(2) == 0;
        let day = if same_day { now.day as u16 } else { 1 + random.below(28) as u16 };
        let (month, year) = (1 + random.below(2) as u16, 87 + random.below(2) as u16);
        let last = LastTurn { date: Date::new(day, month, year), hour: random.unit() * 24.0 };
        let does: usize = get(actor, DOES);
        put(does, 0x48, last.hour);
        put(does, 0x50, u32::from(day) | u32::from(month) << 9 | u32::from(year) << 13);
        let theirs = call!(game, 0x1_40dc_1320, fn(usize) -> f32, actor);
        let ours = last.time_since(&now);
        assert_eq!(ours.to_bits(), theirs.to_bits(), "{last:?} {now:?}: {ours} {theirs}");
        seen += usize::from(theirs != 0.0);
    }
    println!("{seen} in the same month");
    assert!(seen > 500);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_have_the_same_level_soul_and_tilt() {
    let game = with_facts();
    let mut random = Random::new(1);
    for seed in 0..20 {
        let (levels, values) = (game.settings::<SoulLevels>(seed), game.settings::<SoulValues>(seed));
        for _ in 0..100 {
            let actor = somebody();
            let (level, is_person) = (random.below(30) as u16, random.below(4) == 0);
            let is_taken = random.below(5) == 0;
            *lock(&FACTS) = Facts { level, is_person, is_taken, ..Facts::default() };
            let soul = (!is_taken).then(|| levels.soul(level.into(), is_person));
            assert_eq!(values.worth(soul), call!(game, 0x1_40e1_54d0, fn(usize) -> i32, actor));

            let mut reference = Reference::object(FormId(1));
            reference.angle = point(&mut random);
            // Where an actor has their angles.
            put(actor, 0xc0, reference.angle.to_array());
            let tilt = call!(game, 0x1_40d9_84c0, fn(usize) -> f32, actor);
            assert_eq!(reference.angle.y.to_bits(), tilt.to_bits());
        }
    }
    for level in [1_u16, 7, 50, 1000] {
        // Flags, what they begin with, and the level.
        let mut data = vec![0; 20];
        data[6..8].copy_from_slice(&level.to_le_bytes());
        let mut stage = Stage::new(&game, &[(Person::TAG, field(b"ACBS", &data))]);
        let person = stage.add(Some(0));
        let theirs = call!(game, 0x1_40de_a8f0, fn(usize) -> u16, stage.theirs[person]);
        let record = stage.forms.people.iter().next().unwrap();
        assert_eq!((record.data.stats.level_beside(30), theirs), (level, level));
    }
}

/// Of whom the game thinks again, or whom it forgets.
static JUDGED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

extern "win64" fn judge(knowledge: usize) {
    lock(&JUDGED).push(knowledge);
}

#[test]
#[ignore = "needs the game's executable"]
fn people_think_again_about_the_same() {
    /// What the game has instead of a reaction that it did not work out yet.
    const UNKNOWN: u32 = 4;
    const REACTION: usize = 0x18;
    const DAMAGE: usize = 0x1c;
    let mut game = alone();
    // SAFETY: both get what is known of one person, and only this test wants them.
    unsafe {
        game.replace(0x1_40f5_de90, judge as *const c_void);
        game.replace(0x1_40f5_d870, judge as *const c_void);
    }
    let mut random = Random::new(1);
    for _ in 0..200 {
        let mut references = References::default();
        let mut people = (1..7).map(|id| {
            let key = references.add(Reference::actor(FormId(id))).unwrap();
            references.actor(key).unwrap()
        });
        let observer = people.next().unwrap();
        let others: Vec<ActorKey> = people.collect();
        let mut ours = Detection::<u8>::default();
        // What the game keeps: pairs of a number and what is known.
        let entries = zeros(0x10 * others.len());
        let theirs: Vec<usize> = others.iter().map(|_| zeros(0x100)).collect();
        for (place, (&target, &there)) in others.iter().zip(&theirs).enumerate() {
            let key = ours.know(Pair { observer, target }, FormId(2 + place as u32)).unwrap();
            let knowledge = ours.get_mut(key).unwrap();
            knowledge.reaction = [FightReaction::Neutral, FightReaction::Enemy][random.below(2) as usize];
            knowledge.damage_per_second = Some(5.0);
            put(entries, place * 0x10 + 8, there);
            put(there, REACTION, random.below(2));
            put(there, DAMAGE, 5.0_f32);
        }
        let near = zeros(0x400);
        put(near, 0x2e8, entries);
        put(near, 0x2f8, others.len() as u32);
        let does = zeros(0x100);
        put(does, 0x10, near);

        // Nothing is worked out again while it is known.
        call!(game, 0x1_40dd_47f0, fn(usize, usize), does, 0);
        assert!(lock(&JUDGED).is_empty());
        call!(game, 0x1_4053_f1f0, fn(usize, usize), does, 0);
        let forgotten = std::mem::take(&mut *lock(&JUDGED));
        assert_eq!(forgotten, theirs);
        ours.forget_all(observer);

        call!(game, 0x1_40dd_4880, fn(usize, usize), does, 0);
        ours.forget_reactions(observer);
        for (&target, &there) in others.iter().zip(&theirs) {
            let knowledge = ours.get(ours.find(Pair { observer, target }).unwrap()).unwrap();
            assert_eq!((get::<u32>(there, REACTION), get::<f32>(there, DAMAGE)), (UNKNOWN, f32::MIN));
            assert_eq!((knowledge.reaction, knowledge.damage_per_second), (FightReaction::Neutral, None));
            assert!(knowledge.awareness().is_none());
        }
        call!(game, 0x1_40dd_47f0, fn(usize, usize), does, 0);
        let mut judged = Vec::new();
        ours.judge(observer, |pair| {
            judged.push(theirs[others.iter().position(|&other| other == pair.target).unwrap()]);
            FightReaction::Ally
        });
        assert_eq!(judged, std::mem::take(&mut *lock(&JUDGED)));
        assert!(ours.known_by(observer).all(|knowledge| knowledge.reaction == FightReaction::Ally));
    }
}

/// Lets the game find somebody by this number. Other tests get much lower ones from the game itself.
fn give_handle(actor: usize, number: u32, game: &Game) {
    /// The game's list of all references with numbers, whose items are 16 bytes long.
    const HANDLES: usize = 0x1_438c_d030;
    const IS_USED: u32 = 1 << 26;
    const HAS_HANDLE: u32 = 1 << 10;
    /// Who counts references never gets to 0 here.
    const IN_USE: u32 = 0x100;
    put(actor, 0x28, number << 11 | HAS_HANDLE | IN_USE);
    let handle = HANDLES + number as usize * 16;
    // SAFETY: this is in the game's list, and nobody else has these numbers.
    unsafe {
        *game.global::<u32>(handle) = IS_USED;
        *game.global::<usize>(handle + 8) = actor + 0x20;
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_around_the_player_do_the_same() {
    const FIRST: u32 = 0x1f_0000;
    /// Where the game's lists of people have who is near.
    const HIGH: usize = 0x40;
    let game = with_facts();
    let mut random = Random::new(1);
    let mut functions = vec![it::body as *const () as usize; 0x200];
    functions[0x600 / 8] = it::is_this_dead as *const () as usize;
    functions[0x7b0 / 8] = it::come as *const () as usize;
    let functions = functions.leak().as_ptr().expose_provenance();
    let mut counts = [0; 3];
    for _ in 0..300 {
        let mut references = References::default();
        let count = random.below(8);
        // The first one is the player.
        let people: Vec<(ActorKey, usize, u32)> = (0..=count)
            .map(|place| {
                let key = references.add(Reference::actor(FormId(0x14 + place))).unwrap();
                let there = zeros(0x1000);
                put(there, 0, functions);
                give_handle(there, FIRST + place, &game);
                (references.actor(key).unwrap(), there, FIRST + place)
            })
            .collect();
        let player = people[0];
        lock(&FACTS).player = player.1;
        // SAFETY: the game has a pointer there.
        unsafe { *game.global::<usize>(PLAYER) = player.1 };
        let near: Vec<Near> = people[1..]
            .iter()
            .map(|&(key, there, _)| {
                let [is_dead, is_follower, talks] = [3, 2, 2].map(|chance| random.below(chance) == 0);
                let distance = [0.0, 349.5, 350.0, 350.5, 2000.0][random.below(5) as usize];
                // Somebody of these, or nobody that is there.
                let partner = people.get(random.below(count + 2) as usize);
                put(there, DISTANCE, distance * distance);
                put(there, DEAD, is_dead);
                put(there, FOLLOWS, is_follower);
                put(there, TALKS, talks);
                put(there, TALKS_TO, partner.map_or(0, |&(_, _, handle)| handle));
                Near { key, is_dead, is_follower, distance, talks_to: talks.then(|| partner.map(|&(key, ..)| key)) }
            })
            .collect();
        let there = |key| people.iter().find(|(person, ..)| *person == key).unwrap().1;
        let handles: Vec<u32> = people[1..].iter().map(|&(.., handle)| handle).collect();
        let lists = zeros(0x100);
        put(lists, HIGH, handles.as_ptr());
        put(lists, HIGH + 0x10, handles.len() as u32);

        call!(game, 0x1_40f0_a0e0, fn(usize), lists);
        let came = std::mem::take(&mut *lock(&DID));
        assert_eq!(left_behind(&near).map(there).collect::<Vec<_>>(), came);
        call!(game, 0x1_40f0_e660, fn(usize), lists);
        let stopped = std::mem::take(&mut *lock(&DID));
        assert_eq!(in_other_conversations(&near, player.0).map(there).collect::<Vec<_>>(), stopped);

        let mut sorted = near.clone();
        sort_by_distance(&mut sorted);
        let handle = |near: &Near| people.iter().find(|(key, ..)| *key == near.key).unwrap().2;
        for pair in sorted.windows(2) {
            let [one, other] = [0, 1].map(|place| handle(&pair[place]));
            let order = call!(game, 0x1_40f0_eb90, fn(&u32, &u32) -> i32, &one, &other);
            assert!(order == -1 || order == 0 && one < other, "{pair:?}");
            assert_eq!(call!(game, 0x1_40f0_eb90, fn(&u32, &u32) -> i32, &other, &one), -order);
        }
        for (count, add) in counts.iter_mut().zip([came.len(), stopped.len(), sorted.len()]) {
            *count += add;
        }
    }
    println!("{counts:?} who come, stop talking, and are sorted");
    assert!(counts.iter().all(|&count| count > 100));
}

#[test]
#[ignore = "needs the game's executable"]
fn the_player_may_save_and_is_warned_the_same() {
    const COUNT: usize = 0xa10;
    const LEFT: usize = 0xa14;
    /// Where the game has V.A.T.S., and where that has what its camera does.
    const VATS: usize = 0x1_458e_2a30;
    let game = with_facts();
    let mut random = Random::new(1);
    let player = zeros(0x1000);
    let mut functions = vec![it::image as *const () as usize; 0x200];
    functions[0x7f0 / 8] = it::is_fighting as *const () as usize;
    put(player, 0, functions.leak().as_ptr());
    let vats = zeros(0x100);
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<usize>(VATS) = vats };
    let (mut may_save, mut shown) = (0, 0);
    for seed in 0..30 {
        let (safe, time, flash) =
            (game.settings::<SafeToSave>(seed), game.settings::<WarningTime>(seed), game.settings::<HitFlash>(seed));
        let mut warnings = Warnings::default();
        put(player, COUNT, 0_u32);
        put(player, LEFT, -1.0_f32);
        for _ in 0..50 {
            let (is_fighting, health) = (random.below(2) == 0, random.unit());
            *lock(&FACTS) = Facts { is_fighting, health, ..Facts::default() };
            let theirs = call!(game, 0x1_40eb_8df0, fn(usize) -> bool, player);
            assert_eq!(safe.allows(is_fighting, health), theirs);
            may_save += usize::from(theirs);

            // Time goes by, until the warning is forgotten.
            let left = (random.below(3) != 0).then(|| random.unit() * 4.0);
            warnings.seconds_left = left;
            put(player, LEFT, left.unwrap_or(-1.0));
            call!(game, 0x1_40eb_1d00, fn(usize) -> f32, player);
            warnings.warn(&time);
            assert_eq!(warnings.count, get::<u32>(player, COUNT));
            assert_eq!(warnings.seconds_left.unwrap().to_bits(), get::<f32>(player, LEFT).to_bits());

            let thing = zeros(0x200);
            put(thing, 0, get::<usize>(player, 0));
            let [here, hit] = [(); 2].map(|()| point(&mut random));
            put(player, POSITION, here.to_array());
            put(thing, POSITION, hit.to_array());
            let is_in_vats = random.below(4) == 0;
            put(vats, 0x40, u32::from(is_in_vats));
            call!(game, 0x1_40eb_0b60, fn(usize, usize), player, thing);
            let ours: Vec<_> = flash.of_hit(here, hit, is_in_vats).into_iter().collect();
            assert_eq!(ours, std::mem::take(&mut *lock(&SHOWN)));
            shown += ours.len();
        }
    }
    println!("{may_save} times to save, {shown} pictures of hits");
    assert!(may_save > 100 && shown > 100);
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_values_have_names() {
    let game = f4_oracle::game::game();
    // The game makes its values when somebody asks for one.
    let [shouts, reflected] = [call!(game, 0x1_40f8_bf70, fn() -> usize), call!(game, 0x1_40fc_2f10, fn() -> usize)];
    let id = |known: Known| known.link().id.0;
    assert_eq!([shouts, reflected].map(crate::stage::id_of), [id(Known::ShoutRecoveryMult), id(Known::ReflectDamage)]);
}

/// A spell as far as the game looks at it here: what it says itself, and the skill that it needs.
fn spell(data: usize, skill: usize, kind: u32) -> usize {
    extern "win64" fn data_of(spell: usize) -> usize {
        get(spell, 0x100)
    }
    extern "win64" fn skill_of(spell: usize) -> usize {
        get(spell, 0x108)
    }
    extern "win64" fn kind_of(spell: usize) -> u32 {
        get(spell, 0x110)
    }
    let mut functions = vec![data_of as *const () as usize; 0x100];
    functions[0x3d0 / 8] = skill_of as *const () as usize;
    functions[0x338 / 8] = kind_of as *const () as usize;
    let spell = zeros(0x200);
    put(spell, 0, functions.leak().as_ptr());
    put(spell, 0x100, data);
    put(spell, 0x108, skill);
    put(spell, 0x110, kind);
    spell
}

static LEARNED: Mutex<Vec<usize>> = Mutex::new(Vec::new());
static BODY: Mutex<usize> = Mutex::new(0);

extern "win64" fn learn(_: usize, spell: usize) -> bool {
    lock(&LEARNED).push(spell);
    true
}

/// The base that a test wants, or else that of the person.
extern "win64" fn base_of(actor: usize) -> usize {
    Some(*lock(&BODY)).filter(|&base| base != 0).unwrap_or_else(|| get(actor, BASE))
}

extern "win64" fn forget_effects() {}

/// Takes a spell out of the list of a base, which gets to the function with the offset of its part for spells.
extern "win64" fn unlearn(part: usize, spell: usize, _: bool) -> bool {
    let list: usize = get(part, 8);
    let mut spells = crate::addresses(get(list, 0), get::<u32>(list, 0x18) as usize);
    spells.remove(spells.iter().position(|&own| own == spell).unwrap());
    put(list, 0x18, spells.len() as u32);
    put(list, 0, spells.leak().as_ptr());
    true
}

/// How good the player is at the one skill here.
extern "win64" fn skill_now(_: usize, skill: usize) -> f32 {
    get(skill, 0x180)
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_spells_are_there_from_the_start() {
    /// Where the game has all forms, and where that has its spells. The functions get the number of the type.
    const ALL_FORMS: usize = 0x1_458c_f080;
    const SPELLS: usize = 0x2c0;
    const SPELL: i32 = 0x19;
    const FOR_START: u32 = 1 << 17;
    let mut game = with_facts();
    // SAFETY: the signatures are those of the originals, and only this test wants them.
    unsafe {
        game.replace(0x1_40e1_0890, learn as *const c_void);
        game.replace(0x1_40d7_02a0, base_of as *const c_void);
        game.replace(0x1_4007_2b20, forget_effects as *const c_void);
        game.replace(0x1_4016_7930, unlearn as *const c_void);
    }
    let mut random = Random::new(1);
    let player = zeros(0x1000);
    put(player, 0x58, vec![skill_now as *const () as usize; 4].leak().as_ptr());
    // SAFETY: the game has pointers there.
    unsafe { *game.global::<usize>(PLAYER) = player };
    let (mut learned, mut lost) = (0, 0);
    for seed in 0..200 {
        const FIRST: u32 = 0x800;
        let settings = game.settings::<StartSpells>(seed % 20);
        let facts: Vec<_> = (0..10)
            .map(|_| {
                let flags = if random.below(2) == 0 { FOR_START } else { 1 };
                let skill = (random.below(2) == 0).then(|| random.unit() * 60.0);
                (flags, random.below(14), skill)
            })
            .collect();
        let records: Vec<_> = (FIRST..)
            .zip(&facts)
            .map(|(id, &(flags, kind, _))| {
                let data = [0, flags, kind, 0, 0, 0, 0, 0, 0];
                crate::record(Spell::TAG, id, &field(b"SPIT", &crate::numbers(&data)))
            })
            .collect();
        let forms = crate::load(&records);
        let theirs: Vec<usize> = facts
            .iter()
            .map(|&(flags, kind, skill)| {
                let (data, value) = (zeros(0x10), zeros(0x200));
                put(data, 4, flags);
                // Two is the number for skills.
                put(value, 0x170, if skill.is_some() { 2 } else { 1 + 2 * random.below(3) });
                put(value, 0x180, skill.unwrap_or(0.0));
                spell(data, value, kind)
            })
            .collect();
        let all = zeros(0x1100);
        put(all, SPELLS, theirs.as_ptr());
        put(all, SPELLS + 0x10, theirs.len() as u32);
        // SAFETY: as above.
        unsafe { *game.global::<usize>(ALL_FORMS) = all };

        let own: Vec<usize> = (0..10).filter(|_| random.below(2) == 0).collect();
        let (base, list) = (zeros(0x200), zeros(0x20));
        put(base, 0xf0, list);
        put(list, 0, own.iter().map(|&place| theirs[place]).collect::<Vec<_>>().leak().as_ptr());
        put(list, 0x18, own.len() as u32);
        *lock(&BODY) = base;
        let id = |place: usize| FormId(FIRST + place as u32);
        let place = |id: FormId| (id.0 - FIRST) as usize;
        let mut person = Person { spells: own.iter().map(|&place| id(place).link()).collect(), ..Person::default() };
        call!(game, 0x1_40eb_02c0, fn(usize), player);
        let to_learn = settings.begin(&mut person, |spell| facts[place(spell.id)].2, &forms);
        let ours: Vec<_> = to_learn.iter().map(|spell| theirs[place(spell.id)]).collect();
        assert_eq!(ours, std::mem::take(&mut *lock(&LEARNED)));
        let kept = crate::addresses(get(list, 0), get::<u32>(list, 0x18) as usize);
        assert_eq!(person.spells.iter().map(|spell| theirs[place(spell.unwrap().id)]).collect::<Vec<_>>(), kept);
        learned += ours.len();
        lost += own.len() - kept.len();

        let count = 0_u32;
        call!(game, 0x1_4053_f760, fn(usize, i32, *const u32), all, SPELL, &raw const count);
        let ours: Vec<_> = all_usable(&forms).map(|spell| theirs[place(spell.id)]).collect();
        assert_eq!(ours, std::mem::take(&mut *lock(&LEARNED)));
        // SAFETY: the game counted there.
        assert_eq!(unsafe { (&raw const count).read_volatile() } as usize, ours.len());
    }
    // SAFETY: as above.
    unsafe { *game.global::<usize>(ALL_FORMS) = 0 };
    *lock(&BODY) = 0;
    println!("{learned} learned and {lost} lost");
    assert!(learned > 200 && lost > 200);
}

/// The next package that the game makes, and the last one that somebody got.
static PACKAGE_MADE: Mutex<usize> = Mutex::new(0);
static GIVEN: Mutex<usize> = Mutex::new(0);

extern "win64" fn make_package(_: i32) -> usize {
    *lock(&PACKAGE_MADE)
}

extern "win64" fn give_package(_: usize, package: usize) {
    *lock(&GIVEN) = package;
}

extern "win64" fn ignore(_: usize) {}

#[test]
#[ignore = "needs the game's executable"]
fn people_warn_of_pickpockets_with_the_same_package() {
    const FLAGS: usize = 0x20;
    let mut game = with_facts();
    // SAFETY: the signatures are those of the originals, as far as the stand-ins look at what they get.
    unsafe {
        game.replace(0x1_4071_7660, make_package as *const c_void);
        game.replace(0x1_40e2_bb90, ignore as *const c_void);
        game.replace(0x1_40e4_54a0, ignore as *const c_void);
    }
    let mut random = Random::new(1);
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<usize>(PLAYER) = zeros(0x1000) };
    for _ in 0..200 {
        let mut stage = Stage::new(&game, &[(MiscItem::TAG, Vec::new())]);
        let thief = stage.add(Some(0));
        let actor = somebody();
        let mut functions = vec![ignore as *const () as usize; 0x200];
        functions[0x7f0 / 8] = it::is_fighting as *const () as usize;
        functions[0x7d0 / 8] = give_package as *const () as usize;
        put(actor, 0, functions.leak().as_ptr());
        let is_fighting = random.below(4) == 0;
        lock(&FACTS).is_fighting = is_fighting;
        let flags = random.number();
        let does: usize = get(actor, DOES);
        put(get(does, PACKAGE), FLAGS, flags);
        *lock(&PACKAGE_MADE) = game.create_form(Package::TAG).unwrap().address;
        *lock(&GIVEN) = 0;
        call!(game, 0x1_40d9_5e40, fn(usize, usize), actor, stage.theirs[thief]);

        let theirs = *lock(&GIVEN);
        assert_eq!(theirs == 0, is_fighting);
        if is_fighting {
            continue;
        }
        let mut before = Package::default();
        before.flags = flags;
        let whom = stage.link(thief);
        let ours = MadePackage::pickpocket_warning(FormId(0xff00_0000), whom, Some(&before)).unwrap();
        let Content::Older(older) = &ours.content else { panic!("it has no steps") };
        assert_eq!((older.kind().number(), ours.action.number()), (get(theirs, KIND), get(theirs, ACTION)));
        assert_eq!(older.flags.bits(), get::<u32>(theirs, FLAGS));
        // The place is the thief, with a radius of 0, and so is the target.
        let place: usize = get(theirs, 0x38);
        let handle = stage.handle(thief);
        assert_eq!((get::<u8>(place, 8), get::<u32>(place, 0xc), get::<u32>(place, 0x18)), (0, 0, handle));
        let PackagePlace { at, radius, .. } = older.place.unwrap();
        assert_eq!((at, radius), (PlaceChoice::Reference(Some(whom)), 0));
        let target: usize = get(theirs, 0x40);
        assert_eq!((get::<u8>(target, 0), get::<u32>(target, 8), get::<i32>(target, 0x10)), (0, handle, 0));
        assert_eq!(older.target, Some(PackageTarget { who: TargetChoice::Reference(Some(whom)), value: 0 }));
    }
}
