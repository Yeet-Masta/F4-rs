//! Factions, relationships and crimes: the game's own functions say the same about the same people.
//!
//! The game constructs the people, the player and its lists itself, and its own functions fill them. What it would ask
//! the rest of the world about, such as who sees whom, comes from stand-ins that both sides ask.

#[path = "factions/player.rs"]
mod player;
#[path = "factions/stage.rs"]
mod stage;
#[path = "factions/town.rs"]
mod town;

use std::{ffi::c_void, sync::Mutex};

use f4_core::random::Random;
use f4_forms::{FormId, FormType, Link, item::MiscItem};
use f4_gameplay::{
    crime::{
        Bounties,
        alarm::{Loot, Theft},
        offenses::Offense,
    },
    factions::{
        Attitude,
        relationships::{Favors, Level, Values},
    },
};
use proptest::prelude::*;

use stage::Stage;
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
    let (value, weight) = (random.integer_between(0, 120), random.below(20) as f32);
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
        is_never_ignored: false,
    };
    let who = stage.keys[thief];
    stage.act(|law, scene| law.steal(who, theft, scene));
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
    // The game needs something that they come too close to, which can be anybody.
    let place = 1 + random.below(others) as usize;
    let member = stage.town.member(owner);
    let owner = match random.below(4) {
        0 => None,
        1 => member.crime_faction().map(|faction| (faction.id, stage.town.game_faction(faction))),
        _ => Some((member.person, town::read(stage.town.people[owner].address, 0xe0))),
    };
    let (id, address) = owner.unzip();
    let target = Some(stage.keys[place].into());
    let trespasser = stage.keys[who];
    stage.act(|law, scene| law.trespass(trespasser, target, id.map(Link::new), None, scene));
    stage.act_there(|game, people| {
        let owner = address.unwrap_or(0);
        call!(game, 0x1_40d8_4a60, fn(usize, usize, usize, i32), people[who], people[place], owner, -1);
    });
}

/// Lets witnesses react to what they saw, on both sides.
fn react(stage: &mut Stage, random: &mut Random) {
    let who = 1 + random.below(stage.keys.len() as u32 - 1) as usize;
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
    if random.below(3) == 0 {
        stage.kill(1 + random.below(stage.keys.len() as u32 - 1) as usize);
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
    ($name:ident: $($act:ident),*) => {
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

scenes!(attacks_have_the_same_consequences: attack);
scenes!(murders_have_the_same_consequences: murder);
scenes!(pickpockets_are_treated_alike: pick_pocket);
scenes!(thieves_are_treated_alike: steal);
scenes!(trespassers_are_treated_alike: trespass);
scenes!(witnesses_react_alike: attack, murder, steal, pick_pocket, react, react, react, react);
scenes!(crimes_are_forgotten_alike: attack, murder, steal, pick_pocket, wait, wait, react);

scenes!(factions_make_peace_alike: attack, murder, steal, wait_days);
scenes!(people_who_leave_are_forgotten_alike: attack, murder, steal, pick_pocket, leave);

/// The original leaves some crimes in a list after their memory is free, which ours does not.
#[test]
#[ignore = "needs the game's files"]
fn the_game_forgets_to_take_some_crimes_out() {
    let lost = (0..300).map(|seed| {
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
