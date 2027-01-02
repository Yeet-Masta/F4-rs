//! What people remember who escort others.

use std::ffi::c_void;

use f4_ai::packages::{
    made::{Duty, EscortDuty},
    rules::kind::Kind,
};
use f4_core::random::Random;

use super::{
    doings::FOLLOWS,
    stage::{ME, Object, PEOPLE, World, apply, call, instead, key, read, room, seeds, stage, things},
    stubs::with_stubs,
};

/// What the game's escort remembers of those who follow.
fn theirs(duty: Object) -> EscortDuty {
    let (mut people, mut node) = (Vec::new(), duty + 0x20);
    while node != 0 {
        people.extend(things().key_of_handle(read(node, 0)));
        node = read(node, 8);
    }
    EscortDuty { package: None, people }
}

#[test]
#[ignore = "needs the game's executable"]
fn escorts_count_the_same_people() {
    const MAKE: usize = 0x1_40f5_3380;
    const ADD: usize = 0x1_40f5_34b0;
    const COUNT_OF_TYPE: usize = 0x1_40f5_3660;

    let mut game = stage();
    let (mut most, mut left) = (0, 0);
    let follows = [(FOLLOWS, instead::follows as *const c_void)];
    with_stubs(&mut game, &follows, |game| {
        for seed in seeds(1500) {
            let mut random = Random::new(seed);
            let mut world = World::new(&mut random);
            let duty = room(8);
            call!(game, MAKE, fn(Object) -> Object, duty);
            let Some(Duty::Escort(mut ours)) = Duty::new(Kind::Escort) else { unreachable!() };
            for step in 0..40 {
                world.change(&mut random);
                apply(&world);
                if random.below(4) > 0 {
                    let person = 1 + random.below(PEOPLE as u32 - 1) as usize;
                    call!(game, ADD, fn(Object, &u32), duty, &things().handles[person]);
                    ours.add(key(person));
                } else {
                    let before = ours.people.len();
                    // What they have to be one of does not matter, as the stage answers that.
                    let count = call!(
                        game,
                        COUNT_OF_TYPE,
                        fn(Object, Object, Object) -> i32,
                        duty,
                        things().objects[ME],
                        things().objects[ME]
                    );
                    let follows = |person| world.thing(person).map(|(_, thing)| !thing.is_deleted && thing.follows());
                    let counted = |person| world.thing(person).is_some_and(|(_, thing)| thing.arms.is_some());
                    assert_eq!(ours.count(follows, counted), count as usize, "seed {seed}, step {step}");
                    (most, left) = (most.max(count), left + before - ours.people.len());
                }
                assert_eq!(ours, theirs(duty), "seed {seed}, step {step}");
            }
        }
    });
    assert!(most >= 4 && left > 1000, "{most} {left}");
}
