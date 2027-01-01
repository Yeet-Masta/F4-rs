//! Factions, relationships and crimes: the game's own functions say the same about the same people.
//!
//! The game constructs the people, the player and its lists itself, and its own functions fill them. What it would ask
//! the rest of the world about, such as who sees whom, comes from stand-ins that both sides ask.

#[path = "factions/town.rs"]
mod town;

use f4_core::random::Random;
use f4_gameplay::factions::{
    Attitude,
    relationships::{Favors, Level, Values},
};
use proptest::prelude::*;

use town::{call, owners, town};

/// Settings of a test whose cases make people, whom the game never frees.
fn few_cases() -> ProptestConfig {
    ProptestConfig { cases: 2_000, ..ProptestConfig::default() }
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
