//! Sleeping and waiting, against the game.

use std::{
    ffi::{CStr, c_char, c_void},
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_gameplay::player::resting::{
    Claim, Furniture, GotUp, Kind, Obstacle, Owner, Resting, RestingPlace, SavesAfterRest, Situation,
};
use f4_oracle::shading::Memory;

use crate::original::{FunctionTable, Original, lasting, nothing};

/// Something that the game did, which others hear of.
#[derive(Clone, Debug, PartialEq)]
enum Told {
    Began(Kind, f32, f32),
    GotUp(Kind, bool),
    Spell,
    Healed,
    Saves,
    Message(String),
}

/// What is asked about the world around the player.
#[derive(Default)]
struct World {
    told: Vec<Told>,
    days: f32,
    situation: Situation,
    place: Option<RestingPlace>,
    bed: usize,
    person: usize,
}

static WORLD: LazyLock<Mutex<World>> = LazyLock::new(Mutex::default);

fn world() -> MutexGuard<'static, World> {
    WORLD.lock().unwrap_or_else(PoisonError::into_inner)
}

fn furniture() -> Furniture {
    world().place.and_then(|place| place.furniture).unwrap_or_default()
}

/// What the game compares keywords by.
const FORBIDS_REST: usize = 0x1_458e_3410;
const IS_POWER_ARMOR: usize = 0x1234;

extern "win64" fn days_passed(_: usize) -> f32 {
    world().days
}

extern "win64" fn sleep_began(now: f32, until: f32, _bed: usize) {
    world().told.push(Told::Began(Kind::Sleep, now, until));
}

extern "win64" fn wait_began(now: f32, until: f32) {
    world().told.push(Told::Began(Kind::Wait, now, until));
}

extern "win64" fn sleep_ended(was_interrupted: bool, _bed: usize) {
    world().told.push(Told::GotUp(Kind::Sleep, was_interrupted));
}

extern "win64" fn wait_ended(was_interrupted: bool) {
    world().told.push(Told::GotUp(Kind::Wait, was_interrupted));
}

extern "win64" fn cast() {
    world().told.push(Told::Spell);
}

extern "win64" fn heal() {
    world().told.push(Told::Healed);
}

extern "win64" fn save(_: usize, kind: u32) {
    assert_eq!(kind, 1, "the game only saves by itself here");
    world().told.push(Told::Saves);
}

unsafe extern "win64" fn current_furniture(_process: usize, handle: *mut u32) -> *mut u32 {
    handle
}

/// Finds the bed that the player is on, whatever its handle is.
unsafe extern "win64" fn resolve_bed(_handle: *const u32, found: *mut usize) -> bool {
    let bed = world().bed;
    // SAFETY: the game passes a place for a reference, and lets go of it afterwards.
    unsafe {
        found.write(bed);
        if bed != 0 {
            *((bed + 0x28) as *mut u32) = 2;
        }
    }
    bed != 0
}

extern "win64" fn is_furniture(_: usize) -> bool {
    world().place.is_some_and(|place| place.furniture.is_some())
}

extern "win64" fn has_keyword(_: usize, keyword: usize, _: usize) -> bool {
    if keyword == IS_POWER_ARMOR {
        world().place.is_some_and(|place| place.is_power_armor)
    } else {
        furniture().forbids_rest
    }
}

extern "win64" fn power_armor_keyword() -> usize {
    IS_POWER_ARMOR
}

extern "win64" fn is_forbidden_here(_: usize) -> bool {
    world().situation.is_forbidden_here
}

extern "win64" fn is_swimming(_: usize, bits: u16) -> bool {
    assert_eq!(bits, 0x400);
    world().situation.is_swimming
}

extern "win64" fn is_in_air(_: usize) -> bool {
    world().situation.is_in_air
}

extern "win64" fn is_pursued() -> bool {
    world().situation.is_pursued
}

extern "win64" fn has_enemies_near() -> bool {
    world().situation.has_enemies_near
}

extern "win64" fn loses_health(_: usize) -> bool {
    world().situation.loses_health
}

extern "win64" fn is_irradiated(_: usize) -> bool {
    world().situation.is_irradiated
}

extern "win64" fn is_busy(_: usize) -> bool {
    world().situation.is_busy
}

/// The handle of a reference, which is 7 here.
unsafe extern "win64" fn handle(_: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes a place for a handle.
    unsafe { handle.write(7) };
    handle
}

/// The furniture that the player is on: the same, or another.
unsafe extern "win64" fn occupied(_: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes a place for a handle.
    unsafe { handle.write(if furniture().is_used_by_player { 7 } else { 8 }) };
    handle
}

extern "win64" fn is_for_rest(_: usize) -> bool {
    furniture().is_for_rest
}

extern "win64" fn has_room(_: usize, _: bool) -> bool {
    furniture().has_room
}

/// The owner: none, or a form of the kind that the claim says.
extern "win64" fn owner(_: usize) -> usize {
    const FACTION: u8 = 0x0e;
    const PERSON: u8 = 0x2d;
    let kind = match furniture().claim {
        Claim::Nobody => return 0,
        Claim::Person(_) => PERSON,
        Claim::Location { .. } | Claim::Faction { .. } => FACTION,
    };
    let owner = lasting();
    owner.set(0x1a, kind);
    owner.address()
}

extern "win64" fn is_crime(_: usize) -> bool {
    true
}

extern "win64" fn location(_: usize) -> usize {
    let Claim::Location { is_cleared } = furniture().claim else { return 0 };
    let location = lasting();
    location.set(0x134, is_cleared);
    location.address()
}

/// Somebody who is near, if anybody is.
unsafe extern "win64" fn find_person(_handle: *const u32, found: *mut usize) -> bool {
    let is_near = match furniture().claim {
        Claim::Faction { is_near } => is_near,
        Claim::Person(owner) => owner != Owner::Away,
        Claim::Nobody | Claim::Location { .. } => false,
    };
    let person = if is_near { world().person } else { 0 };
    // SAFETY: as for `resolve_bed`.
    unsafe {
        found.write(person);
        if person != 0 {
            *((person + 0x28) as *mut u32) = 2;
        }
    }
    is_near
}

/// The same, but with the empty handle that the original begins with.
unsafe extern "win64" fn find_person_or_nobody(handle: *const u32, found: *mut usize) -> bool {
    // SAFETY: as above.
    unsafe {
        if *handle == 0 {
            found.write(0);
            return false;
        }
        find_person(handle, found)
    }
}

extern "win64" fn is_dead(_: usize, _: bool) -> bool {
    furniture().claim == Claim::Person(Owner::Dead)
}

unsafe extern "win64" fn show_message(text: *const c_char, _sound: usize, _: bool, _: bool) {
    // SAFETY: the game passes the text of a setting.
    let text = unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned();
    world().told.push(Told::Message(text));
}

pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_40d1_db20, days_passed as *const c_void),
    (0x1_4043_75c0, sleep_began as *const c_void),
    (0x1_4043_7fc0, wait_began as *const c_void),
    (0x1_4043_76c0, sleep_ended as *const c_void),
    (0x1_4043_8050, wait_ended as *const c_void),
    (0x1_40e1_3ba0, cast as *const c_void),
    (0x1_40d7_a370, heal as *const c_void),
    (0x1_40cf_1220, save as *const c_void),
    (0x1_40e7_5370, current_furniture as *const c_void),
    (0x1_4000_ac90, resolve_bed as *const c_void),
    (0x1_40e7_6090, nothing as *const c_void),
    (0x1_40f0_5220, nothing as *const c_void),
    (0x1_40f0_3c70, nothing as *const c_void),
    (0x1_4047_c9a0, is_furniture as *const c_void),
    (0x1_401e_29d0, power_armor_keyword as *const c_void),
    (0x1_403b_5690, is_forbidden_here as *const c_void),
    (0x1_40e2_3070, is_swimming as *const c_void),
    (0x1_40d7_2930, is_in_air as *const c_void),
    (0x1_40f0_6c10, is_pursued as *const c_void),
    (0x1_40f0_e900, has_enemies_near as *const c_void),
    (0x1_40c6_bec0, loses_health as *const c_void),
    (0x1_40c6_bf70, is_irradiated as *const c_void),
    (0x1_40d8_9d90, is_busy as *const c_void),
    (0x1_4081_1870, nothing as *const c_void),
    (0x1_4041_1410, handle as *const c_void),
    (0x1_40e7_53a0, occupied as *const c_void),
    (0x1_4031_50f0, is_for_rest as *const c_void),
    (0x1_4031_5110, nothing as *const c_void),
    (0x1_4047_c3f0, has_room as *const c_void),
    (0x1_4047_ed20, owner as *const c_void),
    (0x1_4047_f770, nothing as *const c_void),
    (0x1_4041_0140, is_crime as *const c_void),
    (0x1_4040_eff0, location as *const c_void),
    (0x1_40f0_8160, handle_of_person as *const c_void),
    (0x1_40f0_8030, handle_of_person as *const c_void),
    (0x1_4002_3870, find_person_or_nobody as *const c_void),
    (0x1_40ae_1e90, show_message as *const c_void),
];

/// The handle of a person near, which is never empty here.
unsafe extern "win64" fn handle_of_person(_lists: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes a place for a handle.
    unsafe { handle.write(9) };
    handle
}

/// What the player is told, by the settings of the original.
const MESSAGES: [(&str, usize); 20] = [
    ("sObjectInUse", 0x1_4372_ef40),
    ("sNoWaitDefault", 0x1_4373_1610),
    ("sNoWaitTrespass", 0x1_4373_1628),
    ("sNoWaitWarnToLeave", 0x1_4373_1640),
    ("sNoWaitHostileActorsNear", 0x1_4373_1658),
    ("sNoWaitInAir", 0x1_4373_1670),
    ("sNoWaitInCell", 0x1_4373_1688),
    ("sNoWaitTakingHealthDamage", 0x1_4373_16a0),
    ("sNoWaitTakingRadDamage", 0x1_4373_16b8),
    ("sNoWaitWhileAlarm", 0x1_4373_16d0),
    ("sNoSleepDefault", 0x1_4373_16e8),
    ("sNoSleepTrespass", 0x1_4373_1700),
    ("sNoSleepWarnToLeave", 0x1_4373_1718),
    ("sNoSleepHostileActorsNear", 0x1_4373_1730),
    ("sNoSleepInAir", 0x1_4373_1748),
    ("sNoSleepInCell", 0x1_4373_1760),
    ("sNoSleepTakingHealthDamage", 0x1_4373_1778),
    ("sNoSleepTakingRadDamage", 0x1_4373_1790),
    ("sNoSleepWhileAlarm", 0x1_4373_17a8),
    ("sNoSleepInOwnedBed", 0x1_4373_17c0),
];

fn furniture_from(random: &mut Random) -> Furniture {
    let mut chance = |of: u32| random.below(of) == 0;
    let (forbids_rest, is_for_rest) = (chance(8), !chance(6));
    let (is_used_by_player, has_room, flag) = (chance(4), !chance(4), chance(2));
    let claim = match random.below(6) {
        0 => Claim::Nobody,
        1 => Claim::Location { is_cleared: flag },
        2 => Claim::Faction { is_near: flag },
        3 => Claim::Person(Owner::Away),
        4 => Claim::Person(Owner::Alive),
        _ => Claim::Person(Owner::Dead),
    };
    Furniture { forbids_rest, is_for_rest, is_used_by_player, has_room, claim }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_player_may_rest_in_the_same_situations() {
    /// `PlayerCharacter::CanPassTime`.
    const MAY_REST: usize = 0x1_40e9_c1e0;
    type MayRest = unsafe extern "win64" fn(*mut Memory, usize, bool, bool) -> bool;
    /// How many methods the functions table of an actor has up to the one that says whether they are dead.
    const IS_DEAD: usize = 0x600 / 8;

    let original = Original::new();
    let cell = lasting();
    original.player.set(0xb8, cell.address());
    original.player.set(0x300, lasting().address());
    let bed = lasting();
    bed.set(0x50, FunctionTable::leak(&[(1, has_keyword as *const c_void)]));
    bed.set(0xe0, lasting().address());
    let person = lasting();
    person.set(0x00, FunctionTable::leak(&[(IS_DEAD, is_dead as *const c_void)]));
    world().person = person.address();
    // SAFETY: a global with a pointer, which is only compared.
    unsafe { original.game.global::<usize>(FORBIDS_REST).write(FORBIDS_REST) };

    let mut random = Random::new(1);
    let mut seen = std::collections::HashMap::<_, u32>::new();
    for _ in 0..20_000 {
        // Mostly nothing is in the way, so that each reason gets its turn.
        let mut rarely = || random.below(14) == 0;
        let situation = Situation {
            is_forbidden_here: rarely(),
            is_swimming: rarely(),
            is_forbidden_by_script: rarely(),
            is_trespassing: rarely(),
            is_told_to_leave: rarely(),
            is_in_air: rarely(),
            is_pursued: rarely(),
            has_enemies_near: rarely(),
            loses_health: rarely(),
            is_irradiated: rarely(),
            is_busy: rarely(),
        };
        let place = (random.below(4) > 0).then(|| RestingPlace {
            furniture: (random.below(8) > 0).then(|| furniture_from(&mut random)),
            is_power_armor: random.below(4) == 0,
        });
        let is_told = random.below(4) > 0;
        {
            let mut world = world();
            (world.situation, world.place) = (situation, place);
            world.told.clear();
        }
        original.player.set(0xcf2, u8::from(situation.is_forbidden_by_script) << 1);
        original.player.set(0x43c, u32::from(situation.is_trespassing) << 12);
        cell.set(0x40, u16::from(situation.is_told_to_leave) << 9);

        let thing = if place.is_some() { bed.address() } else { 0 };
        // SAFETY: the signature of the original, with objects that have what it looks at.
        let theirs =
            unsafe { original.game.function::<MayRest>(MAY_REST)(&raw mut *original.player, thing, is_told, true) };
        let ours = situation.obstacle(place.as_ref());
        assert_eq!(theirs, ours.is_none(), "{situation:?} {place:?}: {ours:?}");
        let message = ours.filter(|obstacle| is_told || obstacle.is_always_told());
        let message = message.and_then(|obstacle| obstacle.message(place.is_some()));
        let text = message.map(|name| {
            let (_, setting) = MESSAGES.iter().find(|(other, _)| *other == name).expect("a setting of the original");
            // SAFETY: a setting has the address of its text there.
            let text = unsafe { CStr::from_ptr(original.game.global::<*const c_char>(setting + 8).read()) };
            Told::Message(text.to_string_lossy().into_owned())
        });
        assert_eq!(std::mem::take(&mut world().told), Vec::from_iter(text), "{situation:?} {place:?}");
        *seen.entry(ours).or_default() += 1;
    }
    println!("{seen:?}");
    for obstacle in [Obstacle::Owned, Obstacle::InUse, Obstacle::Busy, Obstacle::Enemies, Obstacle::Furniture] {
        assert!(seen[&Some(obstacle)] > 100, "{obstacle:?}");
    }
    assert!(seen[&None] > 1000);
}

#[test]
#[ignore = "needs the game's executable"]
fn resting_begins_and_ends_the_same() {
    const SLEEP: usize = 0x1_40e9_9540;
    const WAIT: usize = 0x1_40e9_9650;
    const INTERRUPT: usize = 0x1_40e9_96d0;
    const GET_UP: usize = 0x1_40e9_96f0;
    const SECONDS: usize = 0xb6c;
    /// The flags of which one says that the player rests, and that one.
    const FLAGS: usize = 0xdfd;
    const RESTS: u8 = 1 << 2;
    const DIFFICULTY: usize = 0x1_4379_5c60;
    const HAS_SURVIVAL: usize = 0x1_4379_5de0;
    /// What the original keeps between calls: whether the player sleeps rather than waits, and was interrupted.
    const SLEEPS: usize = 0x1_4379_59f8;
    const WAS_INTERRUPTED: usize = 0x1_45ac_7bab;

    let original = Original::new();
    original.player.set(0x300, lasting().address());
    let (bed, furniture) = (lasting(), lasting());
    bed.set(0xe0, furniture.address());
    let spell = lasting();
    spell.set(0x1a, 0x19_u8);
    // SAFETY: two bytes of the game, with what they are at its start.
    unsafe {
        original.game.global::<bool>(SLEEPS).write(true);
        original.game.global::<bool>(WAS_INTERRUPTED).write(false);
    }
    let mut ours = Resting::default();
    let mut random = Random::new(2);
    for step in 0..20_000 {
        let saves: SavesAfterRest = original.game.settings(random.number());
        let is_survival = random.below(3) == 0;
        let hours = if random.below(5) == 0 { random.number().cast_signed() } else { random.integer_between(-2, 24) };
        let (on_bed, has_spell) = (random.below(2) == 0, random.below(2) == 0);
        furniture.set(0x180, if has_spell { spell.address() } else { 0 });
        let days = random.between(0.0, 500.0);
        {
            let mut world = world();
            (world.days, world.bed) = (days, if on_bed { bed.address() } else { 0 });
            world.told.clear();
        }
        let player = &raw mut *original.player;
        let mut told = Vec::new();
        // SAFETY: the signatures are those of the original, and the settings are numbers.
        unsafe {
            original.game.global::<i32>(DIFFICULTY).write(if is_survival { 6 } else { random.integer_between(0, 5) });
            original.game.global::<bool>(HAS_SURVIVAL).write(is_survival);
            type Begin = unsafe extern "win64" fn(*mut Memory, i32);
            type End = unsafe extern "win64" fn(*mut Memory);
            match random.below(4) {
                0 => {
                    original.game.function::<Begin>(SLEEP)(player, hours);
                    told.extend((on_bed && has_spell).then_some(Told::Spell));
                    let began = ours.begin(Kind::Sleep, hours, days);
                    told.extend(began.map(|began| Told::Began(began.kind, began.now, began.until)));
                }
                1 => {
                    original.game.function::<Begin>(WAIT)(player, hours);
                    let began = ours.begin(Kind::Wait, hours, days);
                    told.extend(began.map(|began| Told::Began(began.kind, began.now, began.until)));
                }
                ending => {
                    let up = if ending == 2 {
                        original.game.function::<End>(INTERRUPT)(player);
                        ours.interrupt(&saves, is_survival)
                    } else {
                        original.game.function::<End>(GET_UP)(player);
                        ours.get_up(&saves, is_survival)
                    };
                    let GotUp { kind, was_interrupted, saves } = up;
                    told.extend((kind == Kind::Sleep).then_some(Told::Healed));
                    told.push(Told::GotUp(kind, was_interrupted));
                    told.extend(saves.then_some(Told::Saves));
                }
            }
        }
        assert_eq!(told, std::mem::take(&mut world().told), "step {step}");
        let seconds = original.player.get::<u32>(SECONDS);
        assert_eq!(ours.rest.map_or(0, |rest| rest.hours_left()), seconds.div_ceil(3600), "step {step}");
        assert_eq!(ours.rest.is_some(), original.player.get::<u8>(FLAGS) & RESTS != 0, "step {step}");
    }
}
