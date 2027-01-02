//! Factions, relationships and crimes: the game's own functions say the same about the same people.
//!
//! The game constructs the people, the player and its lists itself, and its own functions fill them. What it would ask
//! the rest of the world about, such as who sees whom, comes from stand-ins that both sides ask.

#[path = "factions/player.rs"]
mod player;
#[path = "factions/possessions.rs"]
mod possessions;
#[path = "factions/stage.rs"]
mod stage;
#[path = "factions/town.rs"]
mod town;

use std::{
    collections::BTreeMap,
    ffi::c_void,
    sync::{
        Mutex, OnceLock,
        atomic::{AtomicBool, Ordering},
    },
};

use f4_core::random::Random;
use f4_forms::{Form, FormId, FormType, Link, item::MiscItem, person::Person};
use f4_gameplay::{
    crime::{
        Bounties, CrimeKey, CrimeKind, Fines, People,
        alarm::{Loot, Theft},
        fines::{fine, ignores},
        offenses::Offense,
        persuasion::{Bribes, Reason, Threats},
    },
    factions::{
        Attitude,
        relationships::{Favors, Level, Values},
    },
};
use f4_oracle::{numbers::number, stand_ins::Perk};
use f4_world::ReferenceKey;
use proptest::prelude::*;

use stage::{Event, Stage};
use town::{call, owners, town};

/// Settings of a test whose cases make people, whom the game never frees: 2,000 of them, or as many as
/// `PROPTEST_CASES` says.
fn few_cases() -> ProptestConfig {
    let config = ProptestConfig::default();
    if std::env::var_os("PROPTEST_CASES").is_some() { config } else { ProptestConfig { cases: 2_000, ..config } }
}

fn number_of(attitude: Attitude) -> i32 {
    match attitude {
        Attitude::Neutral => 0,
        Attitude::Enemy => 1,
        Attitude::Ally => 2,
        Attitude::Friend => 3,
    }
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's files"]
    fn people_are_in_the_same_factions(seed: u32) {
        let mut town = town();
        let random = &mut Random::new(seed);
        let someone = town.anybody(random);
        for _ in 0..random.below(8) {
            town.change_factions(someone, random);
            let faction = town.any_faction_of(someone, random);
            let theirs = town.game_faction(faction);
            let actor = town.people[someone].address;
            let member = town.member(someone);
            prop_assert_eq!(
                member.rank(faction).map_or(-2, i32::from),
                call!(town.game, 0x1_40da_3a30, fn(usize, usize, bool) -> i32, actor, theirs, false)
            );
            prop_assert_eq!(
                member.rank_of_player(faction, owners()).map_or(-2, i32::from),
                call!(town.game, 0x1_40da_3a30, fn(usize, usize, bool) -> i32, actor, theirs, true)
            );
            prop_assert_eq!(
                member.is_in(faction),
                call!(town.game, 0x1_40da_46c0, fn(usize, usize) -> bool, actor, theirs)
            );
            prop_assert_eq!(
                member.crime_faction().map(|faction| town.game_faction(faction)).unwrap_or(0),
                call!(town.game, 0x1_40d7_ed10, fn(usize) -> usize, actor)
            );
            prop_assert_eq!(
                member.cares_about_crimes(faction, owners()),
                call!(town.game, 0x1_40da_42e0, fn(usize, usize) -> bool, actor, theirs)
            );
            prop_assert_eq!(
                number_of(member.attitude_of(faction, owners())),
                call!(town.game, 0x1_40da_3040, fn(usize, usize) -> i32, actor, theirs)
            );
        }
    }

    #[test]
    #[ignore = "needs the game's files"]
    fn people_think_the_same_of_each_other(seed: u32) {
        let mut town = town();
        let random = &mut Random::new(seed);
        let values: Values = town.game.settings(if random.below(2) == 0 { 0 } else { seed });
        let [one, other] = town.pair(random);
        for who in [one, other] {
            for _ in 0..random.below(4) {
                town.change_factions(who, random);
            }
        }
        // The game still knows what the same two were to each other in an earlier case.
        let level = if random.below(2) == 0 { random.below(9) } else { Level::Acquaintance as u32 };
        town.relate([one, other], Level::ALL[level as usize]);
        let liking = values.value(town.relationships.level([one, other].map(|who| town.people[who].person.id)));
        let ours = town.member(one).attitude(&town.member(other), liking, &values, owners());
        let [theirs, target] = [one, other].map(|who| town.people[who].address);
        prop_assert_eq!(
            number_of(ours),
            call!(town.game, 0x1_40da_3190, fn(usize, usize, bool) -> i32, theirs, target, false)
        );
        let found = town.member(one).liking(&town.member(other), owners());
        let (mut rank, mut factions) = (0_i32, [0_usize; 2]);
        let [mine, his] = &mut factions;
        let value = call!(
            town.game, 0x1_40da_2800,
            fn(usize, usize, &mut i32, &mut usize, &mut usize) -> i32,
            theirs, target, &mut rank, mine, his
        );
        prop_assert_eq!(found.map_or(0, |found| found.value), value);
        let ours = found.map(|found| found.factions.map(|faction| town.game_faction(faction)));
        prop_assert_eq!(ours.unwrap_or_default(), factions);
    }
}

/// What the game told others about bounties: the new and the old one.
static TOLD: Mutex<Vec<[u32; 2]>> = Mutex::new(Vec::new());

/// Stands in for what tells others about a bounty.
extern "win64" fn bounty_changed(_: usize, event: &(usize, [u32; 2])) {
    TOLD.lock().unwrap().push(event.1);
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's files"]
    fn the_player_owes_the_same(seed: u32) {
        let mut town = town();
        let random = &mut Random::new(seed);
        let player = player::player(&mut town);
        // SAFETY: the signature is that of the original.
        unsafe { town.game.replace(0x1_40ee_4ff0, bounty_changed as *const c_void) };
        let factions = [(); 2].map(|()| town::any_faction(random));
        let mut ours = Bounties::default();
        for faction in factions {
            let faction = town.game_faction(faction);
            for is_violent in [false, true] {
                // The game still knows what the player owed in an earlier case.
                call!(town.game, 0x1_40eb_3e00, fn(usize, usize, bool, u32), player, faction, is_violent, 0);
                // Numbers wrap around, so once is not enough.
                for caps in [i32::MIN; 2] {
                    call!(town.game, 0x1_40eb_4060, fn(usize, usize, bool, i32), player, faction, is_violent, caps);
                }
            }
            call!(town.game, 0x1_40eb_48f0, fn(usize, usize, u32), player, faction, 0);
            call!(town.game, 0x1_40eb_4a60, fn(usize, usize, u32), player, faction, 0);
        }
        for _ in 0..10 {
            let faction = factions[random.below(2) as usize];
            let theirs = town.game_faction(faction);
            let is_violent = random.below(2) == 0;
            let caps = match random.below(8) {
                0 => random.below(u32::MAX) as i32,
                _ => random.integer_between(-1000, 2000),
            };
            TOLD.lock().unwrap().clear();
            let change = match random.below(6) {
                0 => {
                    let caps = caps as u32;
                    call!(town.game, 0x1_40eb_3e00, fn(usize, usize, bool, u32), player, theirs, is_violent, caps);
                    Some(ours.set(faction, is_violent, caps))
                }
                1 => {
                    call!(
                        town.game, 0x1_40eb_3fd0, fn(usize, usize, bool, i32) -> u32,
                        player, theirs, is_violent, caps
                    );
                    Some(ours.add(faction, is_violent, caps))
                }
                2 => {
                    call!(town.game, 0x1_40eb_4060, fn(usize, usize, bool, i32), player, theirs, is_violent, caps);
                    Some(ours.take_back(faction, is_violent, caps))
                }
                3 => {
                    call!(town.game, 0x1_40eb_4bd0, fn(usize, usize), player, theirs);
                    Some(ours.clear(faction))
                }
                4 => {
                    call!(town.game, 0x1_40eb_4a10, fn(usize, usize, u32), player, theirs, caps as u32);
                    let stolen = &mut ours.stolen_mut(faction).unnoticed;
                    *stolen = stolen.wrapping_add(caps as u32);
                    None
                }
                _ => {
                    call!(town.game, 0x1_40eb_4b80, fn(usize, usize, u32), player, theirs, caps as u32);
                    let stolen = &mut ours.stolen_mut(faction).noticed;
                    *stolen = stolen.wrapping_add(caps as u32);
                    None
                }
            };
            let change = change.map(|change| [change.after, change.before]);
            prop_assert_eq!(change.as_slice(), &TOLD.lock().unwrap()[..]);
            let ask = |address: usize| {
                // SAFETY: all of these take the player and a faction, and give a number.
                unsafe { town.game.function::<unsafe extern "win64" fn(usize, usize) -> u32>(address)(player, theirs) }
            };
            let (bounty, stolen) = (ours.bounty(faction), ours.stolen(faction));
            prop_assert_eq!(bounty.total(), ask(0x1_40eb_4250));
            prop_assert_eq!(bounty.violent, ask(0x1_40eb_4350));
            prop_assert_eq!(bounty.other, ask(0x1_40eb_4410));
            prop_assert_eq!(bounty.ever(), ask(0x1_40eb_44f0));
            prop_assert_eq!(bounty.violent_ever, ask(0x1_40eb_45e0));
            prop_assert_eq!(bounty.other_ever, ask(0x1_40eb_46c0));
            prop_assert_eq!(stolen.unnoticed, ask(0x1_40eb_4780));
            prop_assert_eq!(stolen.noticed, ask(0x1_40eb_4830));
        }
    }
}

/// The first thing that is not the same on both sides.
fn difference<T: PartialEq>([ours, theirs]: [Vec<T>; 2]) -> Option<(Option<T>, Option<T>)> {
    let (mut ours, mut theirs) = (ours.into_iter(), theirs.into_iter());
    loop {
        match (ours.next(), theirs.next()) {
            (None, None) => return None,
            (here, there) if here != there => return Some((here, there)),
            _ => {}
        }
    }
}

/// Checks that the same happened on both sides, and that both remember the same.
macro_rules! same_memories {
    ($stage:expr) => {
        let (here, there) = ($stage.events_here(), $stage.events_there());
        prop_assert_eq!(here, there, "what happened");
        prop_assert_eq!(difference($stage.memories()), None, "crimes");
        prop_assert_eq!(difference($stage.feelings()), None, "people");
        prop_assert_eq!(difference($stage.accounts()), None, "factions");
        let [ours, theirs] = $stage.last_violence();
        prop_assert_eq!(ours, theirs, "the last violence");
        let [ours, theirs] = $stage.committed();
        prop_assert_eq!(ours, theirs, "counts");
        let [ours, theirs] = $stage.warnings();
        prop_assert_eq!(ours, theirs, "warnings");
    };
}

/// Lets somebody attack somebody else, on both sides.
fn attack(stage: &mut Stage, random: &mut Random) {
    let victim = 1 + random.below(stage.keys.len() as u32 - 1) as usize;
    let attacker = if random.below(5) > 0 { 0 } else { 1 + random.below(3) as usize };
    if victim == attacker {
        return;
    }
    let is_minor = random.below(2) == 0;
    let [who, by] = [victim, attacker].map(|place| stage.keys[place]);
    stage.act(|law, scene| law.attack(who, by, is_minor, scene));
    stage.act_there(|game, people| {
        call!(game, 0x1_40d8_3c20, fn(usize, usize, bool), people[victim], people[attacker], is_minor);
    });
}

/// Lets somebody kill somebody else, on both sides.
fn murder(stage: &mut Stage, random: &mut Random) {
    let victim = 1 + random.below(stage.keys.len() as u32 - 1) as usize;
    let killer = if random.below(5) > 0 { 0 } else { 1 + random.below(3) as usize };
    let [who, by] = [victim, killer].map(|place| stage.keys[place]);
    stage.act(|law, scene| law.murder(who, Some(by), scene));
    stage.act_there(|game, people| {
        call!(game, 0x1_40d8_4330, fn(usize, usize), people[victim], people[killer]);
    });
}

/// A thing that somebody can take, here and in the game.
fn loot(stage: &Stage, random: &mut Random) -> (Loot, [usize; 2]) {
    let value = match random.below(4) {
        // Friends only forgive what is worth next to nothing.
        0 => random.integer_between(0, 5),
        // Owners fight from 100 caps on.
        1 => 50,
        _ => random.integer_between(0, 120),
    };
    let weight = random.below(20) as f32;
    let data = [&b"DATA\x08\0"[..], &value.to_le_bytes(), &weight.to_le_bytes()].concat();
    let form = stage.town.game.load_form(MiscItem::TAG, 131, &data).address;
    let loot = Loot { base: Link::new(FormId(0x900)), value, weight, is_person: false };
    (loot, [form, 0])
}

/// Lets somebody pick a pocket, on both sides.
fn pick_pocket(stage: &mut Stage, random: &mut Random) {
    let others = stage.keys.len() as u32 - 1;
    let victim = 1 + random.below(others) as usize;
    let thief = if random.below(5) > 0 { 0 } else { 1 + random.below(3) as usize };
    if thief == victim {
        return;
    }
    let (loot, instance) = loot(stage, random);
    let has_loot = random.below(4) > 0;
    let count = 1 + random.below(3);
    let [who, from] = [thief, victim].map(|place| stage.keys[place]);
    stage.act(|law, scene| law.pickpocket(who, from, has_loot.then_some(loot), count, scene));
    stage.act_there(|game, people| {
        let instance = if has_loot { instance.as_ptr().expose_provenance() } else { 0 };
        call!(game, 0x1_40d8_3530, fn(usize, usize, usize, i32), people[thief], people[victim], instance, count as i32);
    });
}

/// Lets somebody steal, on both sides.
fn steal(stage: &mut Stage, random: &mut Random) {
    let others = stage.keys.len() as u32 - 1;
    let thief = if random.below(4) > 0 { 0 } else { 1 + random.below(others) as usize };
    let from = (random.below(3) > 0).then(|| 1 + random.below(others) as usize);
    let owner = 1 + random.below(others) as usize;
    let member = stage.town.member(owner);
    let owner = match random.below(4) {
        0 => None,
        1 => member.crime_faction().map(|faction| (faction.id, stage.town.game_faction(faction))),
        _ => Some((member.person, town::read(stage.town.people[owner].address, 0xe0))),
    };
    let (id, address) = owner.unzip();
    stage.set_owner(id, address.unwrap_or(0));
    let (loot, instance) = loot(stage, random);
    let has_loot = random.below(4) > 0;
    let (count, value) = (1 + random.below(3), random.below(200));
    let theft = Theft {
        from: from.map(|from| stage.keys[from].into()),
        loot: has_loot.then_some(loot),
        count,
        value,
        owner: None,
        allows_warning: random.below(3) > 0,
        is_ride: false,
        is_from_horse: from.is_some() && random.below(5) == 0,
        is_never_ignored: false,
    };
    let who = stage.keys[thief];
    stage.act(|law, scene| law.steal(who, theft, scene));
    stage.set_horse(theft.is_from_horse);
    stage.act_there(|game, people| {
        let instance = if has_loot { instance.as_ptr().expose_provenance() } else { 0 };
        let from = from.map_or(0, |from| people[from]);
        call!(
            game,
            0x1_40d8_28f0,
            fn(usize, usize, usize, i32, i32, usize, bool),
            people[thief],
            from,
            instance,
            count as i32,
            value as i32,
            0,
            theft.allows_warning
        );
    });
}

/// Lets somebody be where they may not be, on both sides.
fn trespass(stage: &mut Stage, random: &mut Random) {
    let others = stage.keys.len() as u32 - 1;
    let who = if random.below(4) > 0 { 0 } else { 1 + random.below(others) as usize };
    let owner = 1 + random.below(others) as usize;
    let member = stage.town.member(owner);
    let owner = match random.below(5) {
        0 => None,
        1 => member.crime_faction().map(|faction| (faction.id, stage.town.game_faction(faction))),
        // Somebody who is not there, but whose faction wants to know.
        2 => {
            let those = |person: &&Form<Person>| {
                let is_here = stage.town.people.iter().any(|somebody| somebody.person.id == person.id);
                let faction = person.data.crime_faction.and_then(|faction| owners().get(faction));
                !is_here && faction.is_some_and(|faction| stage.rules.fines.of(&faction.data).trespass > 0)
            };
            let absent: Vec<_> = owners().people.iter().filter(those).collect();
            let person = absent[random.below(absent.len() as u32) as usize];
            Some((person.id, stage.town.make_base(person)))
        }
        _ => Some((member.person, town::read(stage.town.people[owner].address, 0xe0))),
    };
    // The game needs something that they come too close to, which can be anybody.
    let place = 1 + random.below(others) as usize;
    let (id, address) = owner.unzip();
    let target = Some(stage.keys[place].into());
    let trespasser = stage.keys[who];
    stage.act(|law, scene| law.trespass(trespasser, target, id.map(Link::new), None, scene));
    stage.act_there(|game, people| {
        let owner = address.unwrap_or(0);
        call!(game, 0x1_40d8_4a60, fn(usize, usize, usize, i32), people[who], people[place], owner, -1);
    });
}

/// Lets a witness react to what they saw, on both sides, or sometimes somebody who may not have seen anything.
fn react(stage: &mut Stage, random: &mut Random) {
    let saw = |&who: &usize| stage.law.offenses.get(stage.keys[who]).is_some_and(|offense| offense.reacts_to.is_some());
    let witnesses: Vec<_> = (1..stage.keys.len()).filter(saw).collect();
    let who = if witnesses.is_empty() || random.below(5) == 0 {
        1 + random.below(stage.keys.len() as u32 - 1) as usize
    } else {
        witnesses[random.below(witnesses.len() as u32) as usize]
    };
    if random.below(2) == 0 {
        stage.hide_player_from(who);
    }
    let witness = stage.keys[who];
    stage.act(|law, scene| law.react(witness, scene));
    stage.act_there(|game, people| {
        let process = town::read(people[who], 0x300);
        call!(game, 0x1_40e4_a620, fn(usize, usize), process, people[who]);
    });
}

/// Lets some time pass, in which somebody may die, and crimes be forgotten.
///
/// It is never more than a day. After that, the original can forget a crime while it still works on it, and goes on with
/// memory that is free.
fn wait(stage: &mut Stage, random: &mut Random) {
    let others = 1..stage.keys.len();
    match random.below(12) {
        0..4 => stage.kill(1 + random.below(others.len() as u32) as usize),
        // Then no witness is left, but some did not react yet.
        4 | 5 => others.for_each(|who| stage.kill(who)),
        _ => {}
    }
    let mut now = stage.now;
    now.seconds += [0.5, 2.0, 10.0, 40.0][random.below(4) as usize];
    if now.day == stage.first_day && random.below(4) == 0 {
        (now.day, now.date.day) = (now.day + 1, now.date.day % 30 + 1);
    }
    stage.set_time(now.seconds, now.day, now.date);
    stage.law.tried_to_yield |= random.below(4) == 0;
    let tried_to_yield = stage.law.tried_to_yield;
    stage.act(|law, scene| law.update(scene));
    stage.act_there(|game, people| {
        /// The bit that says that the player gave up.
        const TRIED_TO_YIELD: u8 = 1 << 2;
        let flags = town::read::<u8>(people[0], 0xdff) & !TRIED_TO_YIELD;
        town::write(people[0], 0xdff, if tried_to_yield { flags | TRIED_TO_YIELD } else { flags });
        call!(game, 0x1_40f0_b2a0, fn(usize), stage.lists_there());
    });
}

/// Lets somebody leave the world, or forgets what somebody did, on both sides.
fn leave(stage: &mut Stage, random: &mut Random) {
    let who = random.below(stage.keys.len() as u32) as usize;
    let key = stage.keys[who];
    if random.below(2) == 0 {
        stage.act(|law, scene| law.forget_reference(key.into(), scene.people));
        stage.act_there(|game, people| {
            call!(game, 0x1_40f0_7bb0, fn(usize, usize), stage.lists_there(), people[who]);
        });
    } else {
        stage.act(|law, scene| law.acquit(key, scene.people));
        stage.act_there(|game, people| {
            call!(game, 0x1_40f0_abf0, fn(usize, usize), stage.lists_there(), people[who]);
        });
    }
}

/// Lets the player give up, so that victims forgive what was done in the last seconds. Then some of it is remembered
/// again, all on both sides.
fn give_up(stage: &mut Stage, random: &mut Random) {
    let mut now = stage.now;
    now.seconds += random.below(8) as f32;
    stage.set_time(now.seconds, now.day, now.date);
    let seconds = random.below(8) as f32;
    let ours = stage.act(|law, scene| law.take_recent(seconds, scene));
    let theirs =
        stage.act_there(|game, _| call!(game, 0x1_40f0_a3e0, fn(usize, f32) -> usize, stage.lists_there(), seconds));
    let theirs = stage::items(theirs);
    let numbers: Vec<_> = ours.iter().map(|&key| stage.law.crimes.get(key).unwrap().number).collect();
    let numbers_there: Vec<u32> = theirs.iter().map(|&crime| town::read(crime, 0x48)).collect();
    assert_eq!(numbers, numbers_there);
    for (key, crime) in ours.into_iter().zip(theirs) {
        if random.below(2) == 0 {
            stage.act(|law, scene| law.remember_again(key, scene));
            stage.act_there(|game, people| call!(game, 0x1_40da_4260, fn(usize, usize), people[0], crime));
        }
    }
}

/// Lets the player refuse to come with guards, or not any more, and asks some time later whether they still do.
fn resist(stage: &mut Stage, random: &mut Random) {
    let factions = stage.factions();
    let faction = factions[random.below(factions.len() as u32) as usize];
    let theirs = stage.town.game_faction(faction);
    if random.below(3) > 0 {
        let resists = random.below(4) > 0;
        stage.act(|law, scene| law.set_resisting(faction, resists, scene));
        stage.act_there(|game, people| {
            call!(game, 0x1_40d8_5010, fn(usize, bool, usize), people[0], resists, theirs);
        });
    }
    let mut now = stage.now;
    now.seconds += random.below(400) as f32;
    stage.set_time(now.seconds, now.day, now.date);
    let fights_guard = random.below(4) == 0;
    stage.set_fights_guard(fights_guard);
    let patience = stage.rules.patience;
    let ours = stage.act(|law, scene| law.grudges.is_resisted(faction, fights_guard, scene.now, &patience));
    let there = stage.act_there(|game, _| call!(game, 0x1_405a_60f0, fn(usize) -> bool, theirs));
    assert_eq!(ours, there);
}

/// Lets factions make peace with the player if they were angry for long enough, on both sides.
fn wait_days(stage: &mut Stage, random: &mut Random) {
    let mut now = stage.now;
    now.day += 1 + random.below(2);
    stage.set_time(now.seconds, now.day, now.date);
    stage.act(|law, scene| law.calm_down(scene));
    stage.act_there(|game, _| {
        for faction in stage.factions() {
            // Asks whether the player is an enemy.
            call!(game, 0x1_405a_5510, fn(usize) -> bool, stage.town.game_faction(faction));
        }
    });
}

/// A test of many scenes, in which some of these things happen one after the other.
macro_rules! scenes {
    (fn $name:ident($($act:ident),*)) => {
        proptest! {
            #![proptest_config(few_cases())]

            #[test]
            #[ignore = "needs the game's files"]
            fn $name(seed: u32) {
                let random = &mut Random::new(seed);
                let mut stage = Stage::new(random);
                let acts = [$($act as fn(&mut Stage, &mut Random)),*];
                for _ in 0..1 + random.below(5) {
                    acts[random.below(acts.len() as u32) as usize](&mut stage, random);
                    same_memories!(stage);
                }
            }
        }
    };
}

scenes!(fn attacks_have_the_same_consequences(attack));
scenes!(fn murders_have_the_same_consequences(murder));
scenes!(fn pickpockets_are_treated_alike(pick_pocket));
scenes!(fn thieves_are_treated_alike(steal));
scenes!(fn trespassers_are_treated_alike(trespass));
scenes!(fn witnesses_react_alike(attack, murder, steal, pick_pocket, react, react, react, react));
scenes!(fn crimes_are_forgotten_alike(attack, murder, steal, pick_pocket, wait, wait, react));

scenes!(fn factions_make_peace_alike(attack, murder, steal, wait_days));
scenes!(fn players_who_give_up_are_treated_alike(attack, murder, steal, pick_pocket, give_up));
scenes!(fn players_who_resist_are_treated_alike(attack, murder, resist, resist, resist, wait_days));
scenes!(fn people_who_leave_are_forgotten_alike(attack, murder, steal, pick_pocket, leave));

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's files"]
    fn the_player_pretends_alike(seed: u32) {
        let random = &mut Random::new(seed);
        let mut stage = Stage::new(random);
        for _ in 0..6 {
            let place = random.below(stage.keys.len() as u32) as usize;
            let who = (place > 0).then(|| stage.keys[place]);
            let ends = random.below(2) == 0;
            let ended = stage.act(|law, _| {
                if ends { law.stop_pretending(who) } else { law.pretend(who); false }
            });
            let ended_there = stage.act_there(|game, people| {
                let whom = if place > 0 { people[place] } else { 0 };
                if ends {
                    return call!(game, 0x1_40eb_7b40, fn(usize, usize) -> bool, people[0], whom);
                }
                call!(game, 0x1_40eb_7a80, fn(usize, usize), people[0], whom);
                false
            });
            prop_assert_eq!(ended, ended_there);
            let is_now = stage.act_there(|game, people| {
                let whom = call!(game, 0x1_40eb_7bf0, fn(usize) -> usize, people[0]);
                people.iter().position(|&other| other == whom)
            });
            prop_assert_eq!(stage.law.identity.and_then(|who| stage.keys.iter().position(|&key| key == who)), is_now);
        }
    }
}

/// So that the tests above mean something: each kind of thing that can happen does, and not only by chance.
#[test]
#[ignore = "needs the game's files"]
fn everything_happens_in_these_scenes() {
    let mut counts = BTreeMap::<String, usize>::new();
    let acts = [attack, murder, murder, steal, pick_pocket, trespass, react, react, react, wait, leave];
    for seed in 0..5_000 {
        let random = &mut Random::new(seed);
        let mut stage = Stage::new(random);
        for _ in 0..6 {
            acts[random.below(acts.len() as u32) as usize](&mut stage, random);
            stage.events_there();
        }
        for event in stage.events_here() {
            let name = match event {
                Event::Said { line, .. } => format!("said {line}"),
                Event::Read(kind, _) => format!("read {kind}"),
                Event::Attacked(.., is_crime) => format!("attacked {is_crime}"),
                Event::Killed(.., is_crime, _) => format!("killed {is_crime}"),
                event => format!("{event:?}").split(['(', ' ']).next().unwrap_or_default().to_owned(),
            };
            *counts.entry(name).or_default() += 1;
        }
    }
    println!("{counts:#?}");
    // Nine lines about crimes that are seen and minded or not, one about a friend who died, and 20 other things.
    assert_eq!(counts.len(), 30);
    assert!(counts.values().all(|&count| count > 2), "{counts:?}");
}

/// The original leaves some crimes in a list after their memory is free, which ours does not.
#[test]
#[ignore = "needs the game's files"]
fn the_game_forgets_to_take_some_crimes_out() {
    let lost = (0..1_000).map(|seed| {
        let random = &mut Random::new(seed);
        let mut stage = Stage::new(random);
        for _ in 0..3 {
            steal(&mut stage, random);
        }
        wait(&mut stage, random);
        let is_remembered = |offense: &Offense| offense.suffered.iter().all(|&key| stage.law.crimes.get(key).is_some());
        assert!(stage.keys.iter().filter_map(|&who| stage.law.offenses.get(who)).all(is_remembered));
        stage.lost_crimes()
    });
    assert!(lost.sum::<usize>() > 0);
}

/// What the game is told about the player and somebody else whom they want to persuade.
#[derive(Default)]
struct Persuasion {
    player_base: usize,
    levels: [u16; 2],
    morality: f32,
    confidence: u8,
}

static PERSUASION: Mutex<Persuasion> =
    Mutex::new(Persuasion { player_base: 0, levels: [0; 2], morality: 0.0, confidence: 0 });

/// The functions for actor values, of which only the one that gives the value as it is now is called.
static FUNCTIONS: [extern "win64" fn(usize, usize) -> f32; 2] = [morality; 2];

extern "win64" fn morality(_: usize, _: usize) -> f32 {
    PERSUASION.lock().unwrap().morality
}

extern "win64" fn level(base_data: usize) -> u16 {
    /// Where a base has what its level is in.
    const BASE_DATA: usize = 0x68;
    let told = PERSUASION.lock().unwrap();
    told.levels[usize::from(base_data != told.player_base + BASE_DATA)]
}

extern "win64" fn confidence(_: usize) -> u32 {
    PERSUASION.lock().unwrap().confidence.into()
}

/// Whether guards fight or are alarmed, and whether the player refuses to come with them, for [`arrests`].
static IS_BUSY: AtomicBool = AtomicBool::new(false);
static RESISTS: AtomicBool = AtomicBool::new(false);

extern "win64" fn is_busy(_: usize) -> bool {
    IS_BUSY.load(Ordering::Relaxed)
}

extern "win64" fn resists(_: usize) -> bool {
    RESISTS.load(Ordering::Relaxed)
}

/// Whether a guard arrests the player, here and in the game.
fn arrests(stage: &mut Stage, guard: usize, random: &mut Random) -> [bool; 2] {
    let (resists, days_in_jail) = (random.below(4) == 0, u32::from(random.below(4) == 0));
    RESISTS.store(resists, Ordering::Relaxed);
    let condition = stage.scene().people.condition(stage.keys[guard]);
    IS_BUSY.store(condition.is_in_combat || condition.is_alarmed, Ordering::Relaxed);
    let who = stage.keys[guard];
    let ours = stage.act(|law, scene| law.arrests(who, resists, days_in_jail != 0, scene));
    let theirs = stage.act_there(|game, people| {
        town::write(people[0], 0xa30, days_in_jail);
        call!(game, 0x1_40e6_49b0, fn(usize, usize) -> bool, people[guard], people[0])
    });
    [ours, theirs]
}

proptest! {
    #![proptest_config(few_cases())]

    #[test]
    #[ignore = "needs the game's files"]
    fn people_have_the_same_opinion_of_the_player(seed: u32) {
        let random = &mut Random::new(seed);
        let mut stage = Stage::new(random);
        // SAFETY: the signatures are those of the originals.
        unsafe {
            stage.town.game.replace(0x1_40d7_2590, is_busy as *const c_void);
            stage.town.game.replace(0x1_40d8_4fe0, resists as *const c_void);
        }
        if random.below(2) == 0 {
            stage.rules.tolerance = stage.town.game.settings(seed);
            stage.rules.values = stage.town.game.settings(seed);
        }
        let acts = [attack, steal, pick_pocket, murder];
        for _ in 0..random.below(3) {
            acts[random.below(4) as usize](&mut stage, random);
        }
        // Without an angry faction, it counts what somebody stole.
        if random.below(2) == 0 {
            for faction in stage.factions() {
                stage.law.make_peace(faction);
                let faction = stage.town.game_faction(faction);
                call!(stage.town.game, 0x1_405a_55c0, fn(usize, bool, bool), faction, false, false);
            }
        }
        // What the settings above make of these is for the other tests.
        stage.events_here();
        stage.events_there();
        let count = stage.keys.len();
        for who in 1..count {
            let level = if random.below(2) == 0 { random.below(9) } else { Level::Acquaintance as u32 };
            stage.town.relate([0, who], Level::ALL[level as usize]);
            let reason = [None, Some(Reason::Bribed), Some(Reason::Intimidated)][random.below(3) as usize];
            let (key, now, rules) = (stage.keys[who], stage.now, stage.rules);
            stage.law.set_favor(key, reason, now, &rules);
            stage.act_there(|game, people| match reason {
                Some(Reason::Intimidated) => call!(game, 0x1_40d7_3660, fn(usize, bool), people[who], true),
                reason => call!(game, 0x1_40d7_3710, fn(usize, bool), people[who], reason.is_some()),
            });
        }
        let identity = (random.below(3) == 0).then(|| 1 + random.below(count as u32 - 1) as usize);
        stage.pretend(identity);
        if random.below(3) == 0 {
            let mut now = stage.now;
            now.date.day += 1 + random.below(2);
            stage.set_time(now.seconds, now.day, now.date);
        }
        for who in 1..count {
            let key = stage.keys[who];
            for is_major in [false, true] {
                let ours = stage.law.crimes_against(key, is_major, &stage);
                let theirs = stage.act_there(|game, people| if is_major {
                    call!(game, 0x1_40da_2c40, fn(usize) -> i32, people[who])
                } else {
                    call!(game, 0x1_40da_2b30, fn(usize) -> i32, people[who])
                });
                prop_assert_eq!(ours, theirs);
            }
            let other = random.below(count as u32) as usize;
            for (whom, is_lenient) in [(0, false), (0, true), (other, false)] {
                let ours = stage.law.attitude(key, stage.keys[whom], is_lenient, stage.scene());
                let theirs = stage.act_there(|game, people| {
                    call!(
                        game, 0x1_40da_3190, fn(usize, usize, bool) -> i32,
                        people[who], people[whom], is_lenient
                    )
                });
                prop_assert_eq!(number_of(ours), theirs, "{} of {} {}", who, whom, is_lenient);
            }
            let anger = stage.law.anger(key, stage.scene());
            let is_angry = stage.act_there(|game, people| {
                call!(game, 0x1_40d9_6510, fn(usize) -> bool, people[who])
            });
            prop_assert_eq!(anger.is_some(), is_angry, "{:?}", anger);
            let [ours, theirs] = arrests(&mut stage, who, random);
            prop_assert_eq!(ours, theirs, "arrests");
            for (reason, address) in [(Reason::Bribed, 0x1_40d7_36b0), (Reason::Intimidated, 0x1_40d7_3610)] {
                let ours = stage.law.does_favor(key, reason, stage.now);
                let theirs = stage.act_there(|game, people| {
                    // SAFETY: both take somebody and say yes or no.
                    unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(address)(people[who]) }
                });
                prop_assert_eq!(ours, theirs, "{:?}", reason);
            }
            let faction = stage.town.any_faction_of(who, random);
            let theirs = stage.town.game_faction(faction);
            let is_in = stage.act_there(|game, people| {
                call!(game, 0x1_40eb_7c50, fn(usize, usize) -> bool, people[0], theirs)
            });
            prop_assert_eq!(stage.law.player_is_in(faction, &stage), is_in);
        }
    }

    #[test]
    #[ignore = "needs the game's files"]
    fn crimes_are_found_alike(seed: u32) {
        let random = &mut Random::new(seed);
        let mut stage = Stage::new(random);
        let acts = [attack, steal, pick_pocket, murder];
        for _ in 0..1 + random.below(5) {
            acts[random.below(4) as usize](&mut stage, random);
        }
        let lists = stage.lists_there();
        let number = |key: Option<CrimeKey>| key.and_then(|key| stage.law.crimes.get(key)).map(|crime| crime.number);
        let number_there = |crime: usize| (crime != 0).then(|| town::read::<u32>(crime, 0x48));
        for (place, kind) in CrimeKind::ALL.into_iter().enumerate() {
            let kind_there = place as i32;
            let count = stage.law.crimes.of_kind(kind).len();
            let crimes = &stage.law.crimes;
            stage.act_there(|game, people| {
                let theirs = call!(game, 0x1_40f0_afb0, fn(usize, i32, usize) -> i32, lists, kind_there, people[0]);
                prop_assert_eq!(count as i32, theirs);
                for place in 0..=count {
                    let ours = number(crimes.of_kind(kind).get(place).copied());
                    let crime =
                        call!(game, 0x1_40f0_b260, fn(usize, i32, u16) -> usize, lists, kind_there, place as u16);
                    prop_assert_eq!(ours, number_there(crime));
                    if crime != 0 {
                        let index =
                            call!(game, 0x1_40f0_b210, fn(usize, i32, usize) -> u16, lists, kind_there, crime);
                        prop_assert_eq!(usize::from(index), place);
                    }
                }
                for number_of_crime in 0..8 {
                    let ours = number(crimes.numbered(kind, number_of_crime));
                    let theirs =
                        call!(game, 0x1_40f0_b080, fn(usize, i32, u32) -> usize, lists, kind_there, number_of_crime);
                    prop_assert_eq!(ours, number_there(theirs));
                }
                for (target, &address) in people.iter().enumerate() {
                    let ours = crimes.against(kind, Some(stage.keys[0]), Some(stage.keys[target].into()));
                    let theirs = call!(
                        game, 0x1_40f0_b0d0, fn(usize, usize, usize, i32) -> usize,
                        lists, people[0], address, kind_there
                    );
                    prop_assert_eq!(number(ours), number_there(theirs));
                    for (witness, &address_of_witness) in people.iter().enumerate() {
                        let target = Some(ReferenceKey::from(stage.keys[target]));
                        let ours = crimes.is_known_to(kind, stage.keys[0], target, stage.keys[witness]);
                        let theirs = call!(
                            game, 0x1_40f0_a9b0, fn(usize, usize, usize, usize, i32, usize, u32) -> bool,
                            lists, address, people[0], address_of_witness, kind_there, 0, u32::MAX
                        );
                        prop_assert_eq!(ours, theirs);
                    }
                }
                Ok(())
            })?;
        }
        for (key, crime) in stage.law.crimes.listed() {
            let Some(faction) = crime.faction else { continue };
            let (theirs, in_game) = (stage.crime_there(crime.number), stage.town.game_faction(faction));
            let theirs = stage.act_there(|game, _| {
                call!(game, 0x1_40f0_af10, fn(usize, usize, usize) -> bool, lists, in_game, theirs)
            });
            prop_assert_eq!(stage.law.crimes.has_other_violence(faction, key), theirs);
        }
    }

    #[test]
    #[ignore = "needs the game's files"]
    fn crimes_cost_the_same(seed: u32, value in prop_oneof![0_u32..2000, any::<u32>()]) {
        let random = &mut Random::new(seed);
        let town = town();
        let link = town::any_faction(random);
        let values = Fines::default().of(&owners().get(link).unwrap().data);
        for (number, kind) in CrimeKind::ALL.into_iter().enumerate() {
            let theirs = call!(
                town.game, 0x1_40da_4150, fn(usize, i32, usize, u32) -> u16,
                0, number as i32, town.game_faction(link), value
            );
            prop_assert_eq!(fine(kind, value, &values), theirs, "{:?}", kind);
            let theirs = call!(
                town.game, 0x1_405a_5690, fn(usize, i32) -> bool,
                town.game_faction(link), number as i32
            );
            prop_assert_eq!(ignores(&owners().get(link).unwrap().data, kind), theirs, "{:?}", kind);
        }
    }

    #[test]
    #[ignore = "needs the game's files"]
    fn bribes_and_threats_work_alike(
        seed: u32,
        levels in any::<[u16; 2]>(),
        morality in number(),
        confidence in 0_u8..8,
        factor in number(),
        bonus in number(),
    ) {
        static SOMEBODY: OnceLock<usize> = OnceLock::new();
        let mut town = town();
        let player = player::player(&mut town);
        let somebody = *SOMEBODY.get_or_init(|| {
            /// Where an actor has the functions that give their actor values.
            const VALUES: usize = 0x58;
            let first = town.add(owners().people.iter().next().unwrap());
            let somebody = town.people[first].address;
            town::write(somebody, VALUES, FUNCTIONS.as_ptr().expose_provenance());
            somebody
        });
        // SAFETY: the signatures are those of the originals.
        unsafe {
            town.game.replace(0x1_4014_97f0, level as *const c_void);
            town.game.replace(0x1_4014_cbf0, self::confidence as *const c_void);
        }
        *PERSUASION.lock().unwrap() = Persuasion {
            player_base: town::read(player, 0xe0),
            levels,
            morality,
            confidence,
        };
        let (bribes, threats): (Bribes, Threats) = (town.game.settings(seed), town.game.settings(seed));
        let perk = Perk { entry_point: 0x2e, before_value: 1, factor, bonus };
        town.game.set_perk(perk);
        let theirs = call!(town.game, 0x1_40d8_bdc0, fn(usize) -> u32, somebody);
        prop_assert_eq!(bribes.price(levels[0], levels[1], morality, |price| perk.change(price)), theirs);
        let perk = Perk { entry_point: 0x2b, ..perk };
        town.game.set_perk(perk);
        let theirs = call!(town.game, 0x1_40d8_bee0, fn(usize) -> bool, somebody);
        prop_assert_eq!(threats.work(levels[0], levels[1], confidence, |level| perk.change(level)), theirs);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn levels_are_worth_the_same() {
    let town = town();
    for seed in 0..20 {
        let (values, favors): (Values, Favors) = (town.game.settings(seed), town.game.settings(seed));
        for (number, level) in Level::ALL.into_iter().enumerate() {
            let number = number as i32;
            assert_eq!(values.value(level), call!(town.game, 0x1_4058_8d10, fn(i32) -> i32, number));
            assert_eq!(favors.value(level), call!(town.game, 0x1_4058_8d30, fn(i32) -> i32, number));
        }
    }
    for rank in -6..=6 {
        let theirs = call!(town.game, 0x1_4058_88d0, fn(i32) -> i32, rank);
        assert_eq!(Level::from_rank(rank) as i32, theirs);
    }
}

/// So that the tests above mean something.
#[test]
#[ignore = "needs the game's files"]
fn pairs_of_people_have_every_attitude() {
    let mut town = town();
    let random = &mut Random::new(1);
    let mut counts = [0; 4];
    for _ in 0..2_000 {
        let [one, other] = town.pair(random);
        let attitude = town.member(one).attitude(&town.member(other), 0, &Values::default(), owners());
        counts[number_of(attitude) as usize] += 1;
    }
    println!("neutral, enemies, allies, friends: {counts:?}");
    assert!(counts.iter().all(|&count| count > 20), "{counts:?}");
}
