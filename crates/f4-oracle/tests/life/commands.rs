//! Who commands whom.

use f4_ai::life::{CommandLimit, Commands, Effects, Follower};
use f4_core::random::Random;
use f4_oracle::game::game;
use f4_world::ActorKey;
use std::cell::{Cell, RefCell};

use super::{
    original::{Patch, at, place, prepare, write, zeros},
    stage::{PEOPLE, Stage, chance, random_life, set_stage},
};

/// How many effects there are.
const EFFECTS: usize = 5;

thread_local! {
    static DISPELLED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static FACTOR: Cell<f32> = const { Cell::new(1.0) };
}

extern "win64" fn dispel(effect: usize, _: bool) {
    DISPELLED.with_borrow_mut(|dispelled| dispelled.push(effect));
}

/// The perks of a commander, which are asked with the magic of the new one.
extern "win64" fn ask_perks(which: u32, _owner: usize, _magic: usize, limit: &mut f32) {
    assert_eq!(which, 0x44);
    *limit *= FACTOR.get();
}

struct World {
    ages: [f32; EFFECTS],
    limit: CommandLimit,
}

impl Effects<usize> for World {
    fn age(&self, effect: usize) -> f32 {
        self.ages[effect]
    }

    fn limit(&self, _: ActorKey, _: Option<usize>) -> f32 {
        self.limit.before_perks() * FACTOR.get()
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_people_obey() {
    const SET_COMMANDER: usize = 0x1_40e7_7ba0;
    const FORGET_EFFECT: usize = 0x1_40e7_7d90;
    /// Places in the part of a process for people near: who is commanded, and who commands.
    const FOLLOWERS: usize = 0x108;
    const FOLLOWER_COUNT: usize = 0x118;
    const COMMANDER: usize = 0x3b8;

    let mut game = game();
    let cast = prepare(&mut game);
    let _patch = Patch::stand_ins(&mut game, &[(0x1_40c4_ede0, dispel as _), (0x1_4056_0d00, ask_perks as _)]);
    let mut random = Random::new(7);
    let stage = Stage::random(&mut random);
    let life = random_life(&mut random, &stage);
    set_stage(stage.clone());
    cast.set(&game, &stage, &life);

    let actors = cast.addresses();
    let effects: [usize; EFFECTS] = std::array::from_fn(|_| zeros(0x100));
    let effect_at = |address: usize| effects.iter().position(|effect| *effect == address);
    let (mut dispelled, mut moved) = (0, 0);
    for case in 0..4_000 {
        let middle_highs: [usize; PEOPLE] = std::array::from_fn(|_| zeros(0x4c0));
        let processes: [usize; PEOPLE] = std::array::from_fn(|_| zeros(0xe8));
        for ((actor, process), middle_high) in actors.iter().zip(processes).zip(middle_highs) {
            // SAFETY: the places of the original's fields.
            unsafe {
                write(process + 0x8, middle_high);
                write(actor + place::PROCESS, process);
            }
        }
        let seed = if case % 3 == 0 { 0 } else { case };
        let world =
            World { ages: std::array::from_fn(|_| random.between(0.0, 9.0).round()), limit: game.settings(seed) };
        for (effect, age) in effects.iter().zip(world.ages) {
            // SAFETY: an active effect has the seconds that it has lasted there.
            unsafe { write(effect + 0x78, age) };
        }
        // With a limit far below 0, the game counts down to it for seconds.
        let is_plain = chance(&mut random, 2) || world.limit.before_perks() > 1_000.0;
        let factor = random.between(-0.5, 4.0);
        // Often one half, which both have to round the same way.
        let factor = if chance(&mut random, 2) { (factor * 2.0).round() / 2.0 } else { factor };
        FACTOR.set(if is_plain { 1.0 } else { factor });
        let mut ours = Commands::<usize>::default();
        for step in 0..30 {
            DISPELLED.take();
            let follower = random.below(PEOPLE as u32) as usize;
            let effect = (!chance(&mut random, 4)).then(|| random.below(EFFECTS as u32) as usize);
            let expected = if chance(&mut random, 8) {
                let effect = effect.unwrap_or_default();
                // SAFETY: the function has this signature.
                unsafe {
                    let forget = game.function::<unsafe extern "win64" fn(usize, usize)>(FORGET_EFFECT);
                    forget(processes[follower], effects[effect]);
                }
                ours.forget_effect(stage.keys[follower], effect);
                Vec::new()
            } else {
                let commander = (!chance(&mut random, 4)).then(|| random.below(PEOPLE as u32) as usize);
                let handle = commander.map_or(0, |place| place as u32 + 1);
                // SAFETY: as above.
                unsafe {
                    let set = game.function::<unsafe extern "win64" fn(usize, &u32, usize, usize)>(SET_COMMANDER);
                    set(processes[follower], &handle, actors[follower], effect.map_or(0, |effect| effects[effect]));
                }
                moved += 1;
                let follower = Follower { actor: stage.keys[follower], effect };
                ours.set_commander(follower, commander.map(|place| stage.keys[place]), &world)
            };
            let about = format!("case {case}, step {step}");
            let theirs: Vec<_> = DISPELLED.take().into_iter().filter_map(effect_at).collect();
            dispelled += theirs.len();
            assert_eq!(theirs, expected, "{about}");
            for (place_, key) in stage.keys.iter().enumerate() {
                let middle_high = middle_highs[place_];
                // SAFETY: the list has this many pairs of a handle and an effect.
                let theirs: Vec<_> = unsafe {
                    let count: u32 = at(middle_high + FOLLOWER_COUNT);
                    let list: *const [usize; 2] = at(middle_high + FOLLOWERS);
                    (0..count as usize).map(|index| *list.add(index)).collect()
                };
                let theirs: Vec<_> = theirs
                    .into_iter()
                    .map(|[handle, effect]| Follower {
                        actor: stage.keys[handle as u32 as usize - 1],
                        effect: effect_at(effect),
                    })
                    .collect();
                assert_eq!(theirs, ours.followers(*key), "{about}");
                // SAFETY: as above.
                let (commander, flags): (u32, u32) =
                    unsafe { (at(middle_high + COMMANDER), at(actors[place_] + place::OTHER_FLAGS)) };
                let commander = (commander != 0).then(|| stage.keys[commander as usize - 1]);
                assert_eq!(commander, ours.commander(*key), "{about}");
                if commander.is_some() {
                    assert_ne!(flags & 1 << 16, 0, "{about}");
                }
            }
        }
    }
    assert!(dispelled > 1_000 && moved > 50_000, "{dispelled} of {moved}");
}
