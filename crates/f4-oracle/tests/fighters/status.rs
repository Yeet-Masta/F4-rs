//! What a fight means for somebody beside the fight itself.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::{
    combat::{
        actor::{
            hands::Hands,
            status::{
                Bump, Bumped, Duties, FightState, IgnoringChange, Styles, fights_only_fighters, is_in_active_combat,
                recovers_at_once, speaks_for, watch_fight, witnesses,
            },
        },
        attacks::{AttackState, GunState},
    },
    packages::rules::flags::Flags,
};
use f4_core::random::Random;
use f4_forms::person::Attack;
use f4_oracle::game::{Game, game};
use f4_world::ActorKey;
use slotmap::{Key, KeyData};

use super::{
    enmity::cases,
    entries::{Functions, with_stand_ins},
    town::{Object, call, read, write, zeroed},
};

/// What the game did, in its order.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
    Told(u32),
    Paused,
    Resumed,
    Acted(u32),
    Recovered,
    Began,
    Endangered,
    Forgot,
    Learned(Object),
}

/// What the stand-ins answer.
#[derive(Default)]
struct Stage {
    is_in_combat: bool,
    is_dead: bool,
    is_essential: bool,
    group: Object,
    value: f32,
    command: Object,
    commander: Object,
    /// Whose factions were asked for, and the one that they are in.
    asked: Object,
    faction: Object,
    power_armor_style: Object,
    is_in_power_armor: bool,
    own_style: Object,
    base_style: Object,
    scene: Object,
    is_running: bool,
    is_ghost: bool,
    is_moving: bool,
    is_other_moving: bool,
    follow_target: u32,
    race: Object,
    can_watch: bool,
    is_attacking: bool,
    /// Those with numbers.
    people: Vec<Object>,
    notes: Vec<Note>,
}

thread_local! {
    static STAGE: RefCell<Stage> = RefCell::default();
}

fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(action)
}

fn note(note: Note) {
    stage(|stage| stage.notes.push(note));
}

fn notes() -> Vec<Note> {
    stage(|stage| std::mem::take(&mut stage.notes))
}

/// Makes a stand-in that answers with a field of the stage, whatever it is asked.
macro_rules! answers {
    ($($name:ident($($argument:ty),*) -> $type:ty = $field:ident;)*) => {
        $(extern "win64" fn $name($(_: $argument),*) -> $type {
            stage(|stage| stage.$field)
        })*
    };
}
answers! {
    is_in_combat(Object) -> bool = is_in_combat;
    is_dead(Object, bool) -> bool = is_dead;
    is_essential(Object, bool) -> bool = is_essential;
    group(Object) -> Object = group;
    command(Object) -> Object = command;
    power_armor_style() -> Object = power_armor_style;
    is_in_power_armor(Object) -> bool = is_in_power_armor;
    own_style(Object) -> Object = own_style;
    base_style(Object) -> Object = base_style;
    scene(Object) -> Object = scene;
    is_running(Object) -> bool = is_running;
    is_ghost(Object) -> bool = is_ghost;
    is_moving(Object) -> bool = is_moving;
    is_other_moving(Object) -> bool = is_other_moving;
    race(Object) -> Object = race;
    is_attacking(Object, u32) -> bool = is_attacking;
}

/// Makes a stand-in that only notes that it was called.
macro_rules! notes {
    ($($name:ident($($argument:ty),*) = $note:expr;)*) => {
        $(extern "win64" fn $name($(_: $argument),*) {
            note($note);
        })*
    };
}
notes! {
    pause(Object) = Note::Paused;
    resume(Object) = Note::Resumed;
    recover(Object) = Note::Recovered;
    add_danger(Object, Object) = Note::Endangered;
    forget(Object) = Note::Forgot;
}

extern "win64" fn nothing(_: Object, _: Object) {}

extern "win64" fn perform(_: Object, action: u32, _: Object) {
    note(Note::Acted(action));
}

extern "win64" fn get_value(_: Object, _: Object) -> f32 {
    stage(|stage| stage.value)
}

extern "win64" fn set_value(_: Object, _: Object, value: f32) {
    stage(|stage| stage.value = value);
}

extern "win64" fn tell(_: Object, _: Object, state: u32) {
    note(Note::Told(state));
}

/// Where an object counts who holds it. The lower bits are for that, and it never gets to none here.
const HOLDERS: usize = 0x28;

/// Finds somebody by a number, which is their place.
extern "win64" fn find(number: &u32, to: &mut Object) {
    *to = match *number {
        0 => 0,
        number => stage(|stage| stage.people[number as usize - 1]),
    };
    if *to != 0 {
        write(*to, HOLDERS, read::<u32>(*to, HOLDERS) + 1);
    }
}

extern "win64" fn commander(_: Object, to: Object) -> Object {
    let commander = stage(|stage| stage.commander);
    let place = stage(|stage| stage.people.iter().position(|&person| person == commander));
    write(to, 0, place.map_or(0, |place| place as u32 + 1));
    to
}

/// Puts the one faction into the list, which has a place for some of them in itself.
extern "win64" fn factions(who: Object, list: Object) {
    const PLACES: usize = 8;
    const COUNT: usize = 0x408;
    let faction = stage(|stage| {
        stage.asked = who;
        stage.faction
    });
    if faction != 0 {
        write(list, PLACES, faction);
        write(list, COUNT, 1_u32);
    }
}

extern "win64" fn follow_target(_: Object, to: Object) -> Object {
    write(to, 0, stage(|stage| stage.follow_target));
    to
}

/// Lets somebody watch, if they can: a package of that kind runs then.
extern "win64" fn begin_to_watch(who: Object, _: Object) {
    note(Note::Began);
    if stage(|stage| stage.can_watch) {
        set_watching(who, true);
    }
}

extern "win64" fn make_number(to: &mut u32, who: Object) -> *const u32 {
    *to = number_of(who);
    to
}

fn number_of(who: Object) -> u32 {
    stage(|stage| stage.people.iter().position(|&person| person == who).expect("somebody known") as u32 + 1)
}

/// Where somebody has things.
mod place {
    pub const TABLE: usize = 0;
    pub const VALUES: usize = 0x58;
    pub const MARKS: usize = 0x2d0;
    pub const PROCESS: usize = 0x300;
    pub const CONTROLLER: usize = 0x328;
    pub const RACE: usize = 0x418;
    pub const MORE_MARKS: usize = 0x43c;
    /// What says how they move has a table of its own.
    pub const STATE: usize = 0x128;
    pub const STRIKE: usize = 0x130;
    pub const STANCE: usize = 0x134;
}

/// Where a process has things.
mod process {
    pub const RUNS: usize = 0x20;
    pub const FLAGS_NOW: usize = 0x3c;
    pub const LEVEL: usize = 0xdf;
    pub const IGNORES_FIGHTS: usize = 0xe1;
    pub const HIGH: usize = 0x10;
}

/// Where a package has things.
mod package {
    pub const FLAGS: usize = 0x20;
    pub const KIND: usize = 0x24;
    pub const STYLE: usize = 0x68;
}

/// The kind of a package for who watches a fight.
const SPECTATOR: u8 = 0x18;
const PLAYER: usize = 0x1_45aa_4388;
const PLAYER_NUMBER: usize = 0x1_45aa_4390;
/// The same again, as a reference.
const PLAYER_REFERENCE: usize = 0x1_459d_6fd0;

/// Somebody with a made-up table of functions, whom others can find.
fn somebody() -> Object {
    let table = zeroed(0x1000);
    let functions: [(usize, *const c_void); 8] = [
        (0x2e0, scene as *const c_void),
        (0x340, base_style as *const c_void),
        (0x488, race as *const c_void),
        (0x600, is_dead as *const c_void),
        (0x788, in_combatant_faction as *const c_void),
        (0x790, group as *const c_void),
        (0x7f0, is_in_combat as *const c_void),
        (8, nothing as *const c_void),
    ];
    for (offset, function) in functions {
        write(table, offset, function);
    }
    let values = zeroed(0x100);
    write(values, 8, get_value as *const c_void);
    write(values, 0x48, set_value as *const c_void);
    let state = zeroed(0x200);
    write(state, 0xf8, is_other_moving as *const c_void);
    let (who, its_process) = (zeroed(0x1000), zeroed(0x1000));
    write(who, place::TABLE, table);
    write(who, place::VALUES, values);
    write(who, place::STATE, state);
    write(who, HOLDERS, 1_u32);
    write(who, place::PROCESS, its_process);
    stage(|stage| stage.people.push(who));
    who
}

/// Answers by a mark of the test at the end of somebody.
extern "win64" fn in_combatant_faction(who: Object) -> bool {
    read(who, FIGHTS_FOR_A_LIVING)
}
const FIGHTS_FOR_A_LIVING: usize = 0xf00;

fn set_watching(who: Object, watches: bool) {
    let its_process: Object = read(who, place::PROCESS);
    let runs = zeroed(0x100);
    write(runs, package::KIND, if watches { SPECTATOR } else { 1 });
    write(its_process, process::RUNS, runs);
}

/// Runs something while the game has these stand-ins, and while somebody else than before is the player.
fn with_game<R>(functions: &[(usize, *const c_void)], player: Object, action: &mut dyn FnMut(&Game) -> R) -> R {
    let mut game = game();
    let places = [PLAYER, PLAYER_REFERENCE].map(|place| game.global::<Object>(place));
    let number = game.global::<u32>(PLAYER_NUMBER);
    // SAFETY: these globals are plain addresses and a number, and nobody else uses the game now.
    let before = unsafe { (places.map(|place| place.replace(player)), number.replace(number_of(player))) };
    let pointer: *mut Game = &raw mut *game;
    let result = with_stand_ins(pointer, functions, &mut || {
        // SAFETY: the game stays where it is, and only its functions are used.
        action(unsafe { &*pointer })
    });
    // SAFETY: as above.
    unsafe {
        places.into_iter().zip(before.0).for_each(|(place, value)| place.write(value));
        number.write(before.1);
    }
    result
}

fn key(number: u32) -> ActorKey {
    KeyData::from_ffi(1 << 32 | u64::from(number)).into()
}

fn number(key: ActorKey) -> u32 {
    key.data().as_ffi() as u32
}

#[test]
#[ignore = "needs the game's executable"]
fn fights_are_shown_the_same() {
    stage(|stage| *stage = Stage::default());
    let who = somebody();
    let its_group = zeroed(0x200);
    let functions: Functions = vec![(0x1_4043_5080, tell as *const c_void)];
    let mut random = Random::new(3);
    with_game(&functions, who, &mut |game| {
        for _ in 0..cases(500) {
            let [is_in_combat, has_group, is_searching, ignores] = [0; 4].map(|_: u32| random.below(2) == 0);
            write(its_group, 0x98, u32::from(is_searching));
            write(read::<Object>(who, place::PROCESS), process::IGNORES_FIGHTS, ignores);
            stage(|stage| {
                stage.is_in_combat = is_in_combat;
                stage.group = if has_group { its_group } else { 0 };
            });
            let state = FightState::of(is_in_combat, has_group && is_searching);
            assert_eq!(state as u32, call!(game, 0x1_40df_e4e0, fn(Object) -> u32, who));
            let is_active = call!(game, 0x1_40df_f2b0, fn(Object) -> bool, who);
            assert_eq!(is_in_active_combat(is_in_combat, ignores), is_active);

            let now = [-1.0, 0.0, 1.0, 1.5, 2.0, 7.0, f32::NAN][random.below(7) as usize];
            stage(|stage| stage.value = now);
            call!(game, 0x1_40df_e540, fn(Object, u32), who, state as u32);
            let shown = state.shown_value(now).unwrap_or(now);
            assert_eq!(shown.to_bits(), stage(|stage| stage.value).to_bits(), "{state:?} with {now}");
            assert_eq!(notes(), [Note::Told(state as u32)]);
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn fights_are_ignored_the_same() {
    /// The animations of both changes.
    const PAUSES: u32 = 0x95;
    const RESUMES: u32 = 0x96;

    stage(|stage| *stage = Stage::default());
    let who = somebody();
    let its_process: Object = read(who, place::PROCESS);
    let packages = [zeroed(0x100), zeroed(0x100)];
    let functions: Functions = vec![
        (0x1_40e3_b050, command as *const c_void),
        (0x1_4089_ff80, pause as *const c_void),
        (0x1_4089_ffb0, resume as *const c_void),
        (0x1_40e0_4f60, perform as *const c_void),
    ];
    let mut random = Random::new(4);
    with_game(&functions, who, &mut |game| {
        for case in 0..cases(2_000) {
            let mut flags = || {
                let flag = if random.below(2) == 0 { Flags::IGNORES_COMBAT } else { Flags::empty() };
                Flags::from_bits_retain(random.number()).difference(Flags::IGNORES_COMBAT).union(flag)
            };
            let [now, given, next] = [(); 3].map(|()| flags());
            let [has_running, has_next, ignored, has_fight] = [(); 4].map(|()| random.below(2) == 0);
            let waits_for_player = [0.0, 0.0, -1.0, 1.0][random.below(4) as usize];
            // The command is the package that runs, another one, or none.
            let command = random.below(3);
            write(packages[0], package::FLAGS, given.bits());
            write(packages[1], package::FLAGS, next.bits());
            write(its_process, process::RUNS, if has_running { packages[0] } else { 0 });
            write(its_process, process::FLAGS_NOW, now.bits());
            write(its_process, process::IGNORES_FIGHTS, ignored);
            write(who, place::CONTROLLER, if has_fight { packages[0] } else { 0 });
            stage(|stage| {
                stage.value = waits_for_player;
                stage.command = [packages[0], packages[1], 0][command as usize];
            });
            let next_package = if has_next { packages[1] } else { 0 };
            call!(game, 0x1_40e2_b950, fn(Object, Object, Object), its_process, who, next_package);

            let duties = Duties {
                running: has_running.then_some([now, given]),
                is_commanded: command == 0,
                next: has_next.then_some(next),
                waits_for_player,
            };
            let ignores = duties.ignore_fights();
            assert_eq!(ignores, read::<bool>(its_process, process::IGNORES_FIGHTS), "case {case}: {duties:?}");
            let expected = match IgnoringChange::of(ignored, ignores).filter(|_| has_fight) {
                Some(IgnoringChange::Pauses) => vec![Note::Paused, Note::Acted(PAUSES)],
                Some(IgnoringChange::Resumes) => vec![Note::Resumed, Note::Acted(RESUMES)],
                None => Vec::new(),
            };
            assert_eq!(expected, notes(), "case {case}: {duties:?}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn soldiers_are_found_the_same() {
    const IS_COMPANION: u32 = 1 << 26;
    const IS_COMMANDED: u32 = 1 << 16;
    const IS_COMBATANT: u32 = 1 << 1;
    const TARGET_SIZE: usize = 0xd0;

    stage(|stage| *stage = Stage::default());
    let [who, player, chief] = [(); 3].map(|()| somebody());
    let (faction, its_group, targets) = (zeroed(0x100), zeroed(0x200), zeroed(TARGET_SIZE * 4));
    let functions: Functions = vec![
        (0x1_40da_2610, commander as *const c_void),
        (0x1_4002_3870, find as *const c_void),
        (0x1_4002_3740, find as *const c_void),
        (0x1_40dc_3e90, factions as *const c_void),
    ];
    let mut random = Random::new(5);
    with_game(&functions, player, &mut |game| {
        for case in 0..cases(1_000) {
            let [is_companion, is_commanded, has_chief, is_combatant, has_faction] =
                [(); 5].map(|()| random.below(2) == 0);
            write(who, place::MARKS, if is_companion { IS_COMPANION } else { 0 });
            write(who, place::MORE_MARKS, if is_commanded { IS_COMMANDED } else { 0 });
            write(faction, 0x58, if is_combatant { IS_COMBATANT } else { !IS_COMBATANT });
            stage(|stage| {
                stage.commander = if has_chief { chief } else { 0 };
                stage.faction = if has_faction { faction } else { 0 };
                stage.asked = 0;
            });
            let theirs = call!(game, 0x1_40df_e2c0, fn(Object) -> bool, who);
            let commander = is_commanded.then(|| has_chief.then(|| key(number_of(chief))));
            let speaker = speaks_for(key(number_of(who)), is_companion, commander, key(number_of(player)));
            let asked = stage(|stage| stage.asked);
            assert_eq!(speaker.map(number), (asked != 0).then(|| number_of(asked)), "case {case}");
            assert_eq!(theirs, speaker.is_some() && has_faction && is_combatant, "case {case}");

            // Then a group of targets, of whom some are gone.
            let count = random.below(4);
            let people: Vec<u32> = (0..count).map(|_| random.below(4)).collect();
            for (place, &person) in people.iter().enumerate() {
                write(targets, place * TARGET_SIZE, person);
            }
            for person in [who, player, chief] {
                write(person, FIGHTS_FOR_A_LIVING, random.below(3) != 0);
            }
            write(its_group, 8, targets);
            write(its_group, 0x18, count);
            let has_group = random.below(8) != 0;
            stage(|stage| stage.group = if has_group { its_group } else { 0 });
            let theirs = call!(game, 0x1_40df_e180, fn(Object) -> bool, who);
            let there = people.iter().filter(|&&person| person != 0).map(|&person| key(person));
            let is_soldier = |target| {
                let person = stage(|stage| stage.people[number(target) as usize - 1]);
                read(person, FIGHTS_FOR_A_LIVING)
            };
            let ours = has_group && fights_only_fighters(people.len(), there, is_soldier);
            assert_eq!(ours, theirs, "case {case}: {people:?}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn styles_are_found_the_same() {
    stage(|stage| *stage = Stage::default());
    let who = somebody();
    let its_process: Object = read(who, place::PROCESS);
    let runs = zeroed(0x100);
    let functions: Functions = vec![
        (0x1_4009_7380, own_style as *const c_void),
        (0x1_409c_c980, is_in_power_armor as *const c_void),
        (0x1_401e_2cb0, power_armor_style as *const c_void),
        (0x1_40d7_02a0, themselves as *const c_void),
    ];
    with_game(&functions, who, &mut |game| {
        for bits in 0..1_u32 << 6 {
            let [own, is_in_armor, armor, has_package, package, base] =
                [0, 1, 2, 3, 4, 5].map(|bit| bits >> bit & 1 != 0);
            let style = |is_there: bool, number: usize| if is_there { number } else { 0 };
            stage(|stage| {
                stage.own_style = style(own, 1);
                stage.is_in_power_armor = is_in_armor;
                stage.power_armor_style = style(armor, 2);
                stage.base_style = style(base, 4);
            });
            write(runs, package::STYLE, style(package, 3));
            write(its_process, process::RUNS, if has_package { runs } else { 0 });
            let styles = Styles {
                own: own.then_some(1),
                armor: (is_in_armor && armor).then_some(2),
                package: (has_package && package).then_some(3),
                base: base.then_some(4),
            };
            let theirs = call!(game, 0x1_40df_cb30, fn(Object) -> Object, who);
            assert_eq!(styles.chosen().unwrap_or(0), theirs, "{styles:?}");
        }
    });
}

extern "win64" fn themselves(who: Object) -> Object {
    who
}

#[test]
#[ignore = "needs the game's executable"]
fn people_make_way_the_same() {
    stage(|stage| *stage = Stage::default());
    let [who, player, other] = [(); 3].map(|()| somebody());
    let its_process: Object = read(who, place::PROCESS);
    let [races, armor_race] = [(); 2].map(|()| zeroed(0x200));
    let functions: Functions = vec![
        (0x1_40d7_2290, is_running as *const c_void),
        (0x1_40d7_3f50, is_ghost as *const c_void),
        (0x1_40e2_a270, follow_target as *const c_void),
        (0x1_401e_2c10, power_armor_race as *const c_void),
        (0x1_40db_86e0, is_moving as *const c_void),
        (0x1_40e4_8540, forget as *const c_void),
    ];
    write(armor_race, 0, 1_u8);
    stage(|stage| stage.power_armor_style = armor_race);
    let mut random = Random::new(6);
    with_game(&functions, player, &mut |game| {
        for case in 0..cases(4_000) {
            let mut is_so = |odds: u32| random.below(odds) == 0;
            let is_in_power_armor = is_so(3);
            let has_race = !is_so(5);
            let is_large_race = is_so(2);
            let bumped = Bumped {
                is_near: !is_so(6),
                is_in_scene: is_so(6),
                is_running: is_so(6),
                is_ghost: is_so(6),
                is_in_combat: is_so(6),
                is_other_there: !is_so(6),
                follows_player: is_so(2),
                is_large: has_race && is_large_race && !is_in_power_armor,
                is_other_moving: is_so(2),
                is_moving: is_so(2),
            };
            write(its_process, process::LEVEL, u8::from(!bumped.is_near));
            write(races, 0x1ac, if is_large_race { 2_i32 } else { 1 });
            write(who, place::RACE, if has_race { races } else { 0 });
            stage(|stage| {
                stage.scene = usize::from(bumped.is_in_scene);
                stage.is_running = bumped.is_running;
                stage.is_ghost = bumped.is_ghost;
                stage.is_in_combat = bumped.is_in_combat;
                stage.follow_target = if bumped.follows_player { 2 } else { 1 };
                stage.race = if is_in_power_armor { armor_race } else { races };
                stage.is_other_moving = bumped.is_other_moving;
                stage.is_moving = bumped.is_moving;
            });
            let other = if bumped.is_other_there { other } else { 0 };
            let responds = call!(game, 0x1_40dc_2850, fn(Object, Object, &Object) -> bool, who, 0, &other);
            let theirs = match (responds, notes().as_slice()) {
                (true, []) => Bump::Responds,
                (false, []) => Bump::Waits,
                (false, [Note::Forgot]) => Bump::Forgets,
                other => panic!("case {case}: {other:?}"),
            };
            assert_eq!(bumped.response(), theirs, "case {case}: {bumped:?}");
        }
    });
}

extern "win64" fn power_armor_race() -> Object {
    stage(|stage| stage.power_armor_style)
}

#[test]
#[ignore = "needs the game's executable"]
fn who_lies_there_recovers_the_same() {
    const IS_KEPT: u32 = 1 << 5;

    stage(|stage| *stage = Stage::default());
    let who = somebody();
    let functions: Functions =
        vec![(0x1_40d7_1fa0, is_essential as *const c_void), (0x1_40d7_a370, recover as *const c_void)];
    with_game(&functions, who, &mut |game| {
        for bits in 0..1_u32 << 5 {
            let [was_kept, is_kept, is_in_combat, is_essential, is_dead] =
                [0, 1, 2, 3, 4].map(|bit| bits >> bit & 1 != 0);
            write(who, place::MORE_MARKS, if was_kept { u32::MAX } else { !IS_KEPT });
            stage(|stage| {
                (stage.is_in_combat, stage.is_essential, stage.is_dead) = (is_in_combat, is_essential, is_dead);
            });
            call!(game, 0x1_40df_cab0, fn(Object, bool), who, is_kept);
            assert_eq!(read::<u32>(who, place::MORE_MARKS) & IS_KEPT != 0, is_kept);
            let recovers = recovers_at_once(was_kept, is_kept, is_in_combat, is_essential, is_dead);
            assert_eq!(notes(), if recovers { vec![Note::Recovered] } else { Vec::new() }, "{bits:b}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn fights_are_watched_the_same() {
    stage(|stage| *stage = Stage::default());
    let [spectator, fighter] = [(); 2].map(|()| somebody());
    let functions: Functions = vec![
        (0x1_40d9_5240, begin_to_watch as *const c_void),
        (0x1_40f5_9dd0, add_danger as *const c_void),
        (0x1_4108_5af0, nothing as *const c_void),
    ];
    with_game(&functions, fighter, &mut |game| {
        for bits in 0..1_u32 << 3 {
            let [watches, can_watch, is_same] = [0, 1, 2].map(|bit| bits >> bit & 1 != 0);
            stage(|stage| stage.can_watch = can_watch);
            set_watching(spectator, watches);
            let whom = if is_same { spectator } else { fighter };
            call!(game, 0x1_4108_50c0, fn(Object, Object, Object), 0, spectator, whom);
            let theirs = notes();

            let mut ours = (watches, Vec::new());
            watch_fight(
                &mut ours,
                key(number_of(spectator)),
                key(number_of(whom)),
                |(watches, _)| *watches,
                |(watches, notes)| {
                    notes.push(Note::Began);
                    *watches = can_watch;
                },
                |(_, notes)| notes.push(Note::Endangered),
            );
            assert_eq!(ours.1, theirs, "{bits:b}");
        }
    });
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_people_learn_of_a_death() {
    const MEMBER_SIZE: usize = 0x18;

    stage(|stage| *stage = Stage::default());
    let people = [(); 5].map(|()| somebody());
    let [player, dead, ..] = people;
    let functions: Functions = vec![
        (0x1_4002_3870, find as *const c_void),
        (0x1_4002_3740, find as *const c_void),
        (0x1_4000_a8a0, make_number as *const c_void),
        (0x1_4002_29c0, make_number as *const c_void),
        (0x1_40e7_8e40, learn_of as *const c_void),
    ];
    let mut random = Random::new(8);
    with_game(&functions, player, &mut |game| {
        for case in 0..cases(300) {
            let count = random.below(4) as usize;
            let (manager, groups) = (zeroed(0x100), zeroed(0x100));
            write(manager, 0x10, groups);
            write(manager, 0x1a, count as u16);
            let mut fighters = Vec::new();
            for place in 0..count {
                if random.below(4) == 0 {
                    continue;
                }
                let (its_group, members) = (zeroed(0x200), zeroed(0x200));
                let size = random.below(4);
                for member in 0..size as usize {
                    let number = 1 + random.below(people.len() as u32);
                    write(members, member * MEMBER_SIZE, number);
                    fighters.push(key(number));
                }
                write(its_group, 0x20, members);
                write(its_group, 0x30, size);
                write(groups, place * 8, its_group);
            }
            call!(game, 0x1_40dd_6240, fn(Object, &Object), manager, &dead);
            let ours: Vec<_> =
                witnesses(fighters, key(number_of(player))).map(|who| Note::Learned(person(who))).collect();
            assert_eq!(ours, notes(), "case {case}");
        }
    });
}

fn person(who: ActorKey) -> Object {
    stage(|stage| stage.people[number(who) as usize - 1])
}

/// Notes who learns it. A process does not know whose it is, so that is looked up.
extern "win64" fn learn_of(its_process: Object, _dead: Object) {
    let who =
        stage(|stage| stage.people.iter().copied().find(|&who| read::<Object>(who, place::PROCESS) == its_process));
    note(Note::Learned(who.expect("somebody with this process")));
}

#[test]
#[ignore = "needs the game's executable"]
fn attacks_are_judged_the_same() {
    stage(|stage| *stage = Stage::default());
    let who = somebody();
    let its_process: Object = read(who, place::PROCESS);
    let (high, attack) = (zeroed(0x1000), zeroed(0x100));
    write(its_process, process::HIGH, high);
    let functions: Functions =
        vec![(0x1_40e0_0a20, is_attacking as *const c_void), (0x1_40e4_7320, attack_data as *const c_void)];
    const GUNS: [GunState; 9] = [
        GunState::None,
        GunState::Relaxed,
        GunState::Down,
        GunState::Alert,
        GunState::Reloading,
        GunState::Ready,
        GunState::Sighted,
        GunState::Firing,
        GunState::FiringSighted,
    ];
    with_game(&functions, who, &mut |game| {
        for (stance, gun, is_attacking) in (0..8_u32)
            .flat_map(|stance| GUNS.map(|gun| (stance, gun)))
            .flat_map(|(stance, gun)| [(stance, gun, false), (stance, gun, true)])
        {
            write(who, place::STANCE, stance << 11 | (gun as u32) << 14);
            stage(|stage| stage.is_attacking = is_attacking);
            let mut hands = Hands::new(Vec::new());
            if is_attacking {
                hands.set_state(f4_ai::combat::attacks::EquipIndex(0), AttackState::Swing);
            }
            let is_in_cover = (2..=5).contains(&stance);
            let theirs = call!(game, 0x1_40e0_0d30, fn(Object) -> bool, who);
            assert_eq!(hands.fires_blindly(is_in_cover, gun), theirs, "{stance} {gun:?} {is_attacking}");
        }
        for (strike, flags) in [(0, 4), (1, 4), (1, 3), (6, 0xff), (1, !4)] {
            write(who, place::STRIKE, strike << 25);
            write(attack, 0x28, flags);
            for has_attack in [false, true] {
                stage(|stage| stage.command = if has_attack { attack } else { 0 });
                let mut hands = Hands::new(Vec::new());
                if strike != 0 {
                    hands.set_state(f4_ai::combat::attacks::EquipIndex(0), AttackState::Swing);
                }
                let ours = hands.is_power_attack(has_attack.then(|| Attack { flags, ..Attack::default() }).as_ref());
                assert_eq!(ours, call!(game, 0x1_40e0_0bc0, fn(Object) -> bool, who), "{strike} {flags:#x}");
            }
        }
    });
}

/// The attack of somebody, behind a pointer as the game has it.
extern "win64" fn attack_data(_: Object) -> *const Object {
    thread_local! {
        static ATTACK: std::cell::Cell<Object> = const { std::cell::Cell::new(0) };
    }
    let attack = stage(|stage| stage.command);
    ATTACK.with(|place| {
        place.set(attack);
        place.as_ptr()
    })
}
