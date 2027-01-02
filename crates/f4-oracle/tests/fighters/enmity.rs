//! Who attacks and helps whom.

use f4_ai::combat::actor::enmity::{Cause, Society, can_attack, is_hostile, should_attack, should_help};
use f4_core::random::Random;

use super::{crowd::Crowd, town::call};

/// How many crowds are made up. `F4_FIGHTER_CASES` is for more.
pub fn cases(usual: u32) -> u32 {
    std::env::var("F4_FIGHTER_CASES").map_or(usual, |cases| cases.parse().unwrap())
}

#[test]
#[ignore = "needs the game's files"]
fn the_same_people_are_enemies_and_friends() {
    let mut yes = [0_u32; 6];
    let mut asked = 0;
    for seed in 0..cases(1_000) {
        let crowd = Crowd::new(&mut Random::new(seed));
        for who in 0..crowd.people.len() {
            for whom in 0..crowd.people.len() {
                let [one, other] = [who, whom].map(|place| crowd.keys[place]);
                let [here, there] = [who, whom].map(|place| crowd.address(place));
                let game = &crowd.town.game;
                let attack = |cause: i8| {
                    crowd.pass_time();
                    call!(game, 0x1_40d9_06e0, fn(usize, usize, i8) -> bool, here, there, cause)
                };
                let theirs = [
                    attack(-1),
                    attack(1),
                    attack(0),
                    call!(game, 0x1_40d9_0600, fn(usize, usize) -> bool, here, there),
                    call!(game, 0x1_40d9_1080, fn(usize, usize) -> bool, here, there),
                    call!(game, 0x1_40d9_0cc0, fn(usize, usize) -> bool, here, there),
                ];
                let ours = [
                    should_attack(one, other, Cause::Sight, &crowd),
                    should_attack(one, other, Cause::Provoked, &crowd),
                    should_attack(one, other, Cause::Other, &crowd),
                    can_attack(one, other, &crowd),
                    is_hostile(one, other, &crowd),
                    should_help(one, other, &crowd),
                ];
                let reaction = call!(game, 0x1_40da_2fb0, fn(usize, usize) -> i32, here, there);
                assert_eq!(crowd.reaction(one, other) as i32, reaction, "seed {seed}: {who} about {whom}");
                assert_eq!(
                    ours,
                    theirs,
                    "seed {seed}: {who} and {whom}: {:?}",
                    [who, whom].map(|who| &crowd.people[who])
                );
                asked += 1;
                for (count, is_so) in yes.iter_mut().zip(ours) {
                    *count += u32::from(is_so);
                }
            }
        }
    }
    // Neither answer may be rare.
    assert!(yes.iter().all(|&yes| yes * 20 > asked && yes * 20 < asked * 19), "{yes:?} of {asked}");
}
