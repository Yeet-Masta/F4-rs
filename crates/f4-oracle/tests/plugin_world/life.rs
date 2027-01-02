//! Small questions about people, and what somebody does in a step of a package.

use std::{
    f32::consts::PI,
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_ai::{
    detection::knowledge::{Detection, FightReaction, Pair},
    extra::{HealthView, LastTurn, Whereabouts, is_close_to_ground, is_guide_behind},
    packages::rules::kind::{Action, Kind},
};
use f4_core::{
    formulas::magic::{SoulLevels, extra::SoulValues},
    random::Random,
};
use f4_forms::{FormId, FormType, Link, item::MiscItem, person::Person};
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
    distance_squared: f32,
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
    distance_squared: 0.0,
    angle: 0.0,
    target: 0,
    level: 0,
    is_person: false,
    is_taken: false,
});

/// Stand-ins for what the game asks about a person.
mod it {
    use super::{FACTS, lock, put};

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

    pub extern "win64" fn distance_squared(_: usize) -> f32 {
        lock(&FACTS).distance_squared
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

    pub extern "win64" fn values() -> usize {
        super::zeros(0x200)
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
        game.replace(0x1_4006_b1f0, it::values as *const c_void);
        game.replace(0x1_401c_f520, it::is_in_picture as *const c_void);
        game.replace(0x1_4040_f6f0, it::distance_squared as *const c_void);
        game.replace(0x1_40da_b4d0, it::angle as *const c_void);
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
        *lock(&FACTS) = Facts {
            health: view.health,
            full_health: view.full_health,
            is_dead: view.is_dead,
            is_in_picture,
            distance_squared: view.distance * view.distance,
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
