//! Appearing and vanishing.

use std::cell::{Cell, RefCell};

use f4_ai::life::{FadeTimes, Faded, Fader, Fading, Visibility};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};

use super::{
    original::{FRAME, Patch, at, prepare, write},
    stage::{Stage, chance, random_life, set_stage, stage},
};

const ALL: [Fading; 7] = [
    Fading::None,
    Fading::In,
    Fading::Out,
    Fading::Arriving,
    Fading::Leaving,
    Fading::OutAndDisable,
    Fading::OutAndDelete,
];

/// Places in the part of a process for people who are close.
const STATE: usize = 0x220;
const PART: usize = 0x224;
const DOOR: usize = 0x228;
const DRAWN: usize = 0x374;

thread_local! {
    static RESULT: RefCell<Faded<usize>> = RefCell::new(nothing());
    static STAYS_NEAR: Cell<bool> = const { Cell::new(false) };
    static IS_SUMMONED: Cell<bool> = const { Cell::new(false) };
}

fn nothing() -> Faded<usize> {
    Faded { goes_through: None, is_deleted: false, is_disabled: false, is_drawn_anew: false, prevents_actions: false }
}

fn result(change: impl FnOnce(&mut Faded<usize>)) {
    RESULT.with_borrow_mut(change);
}

extern "win64" fn go_through(door: usize, _: usize) -> bool {
    result(|result| result.goes_through = Some(door));
    true
}

extern "win64" fn wanted_level(_: usize) -> u32 {
    u32::from(!STAYS_NEAR.get())
}

extern "win64" fn disable(_: usize, _: bool) {
    result(|result| result.is_disabled = true);
}

extern "win64" fn is_summoned(_: usize) -> bool {
    IS_SUMMONED.get()
}

extern "win64" fn draw(_: usize) {
    result(|result| result.is_drawn_anew = true);
}

extern "win64" fn take_model(_: usize, _: usize, _: bool) {}

extern "win64" fn delete(_: usize, _: bool) {
    result(|result| result.is_deleted = true);
}

extern "win64" fn none() -> usize {
    0
}

/// What fading asks and tells others.
fn stand_ins(game: &mut Game) -> Patch {
    Patch::stand_ins(
        game,
        &[
            (0x1_4040_c750, go_through as _),
            (0x1_40d8_c710, wanted_level as _),
            (0x1_404e_4420, disable as _),
            (0x1_40e7_8180, is_summoned as _),
            (0x1_403f_4da0, none as _),
            (0x1_40d8_1290, none as _),
            (0x1_40da_eda0, none as _),
        ],
    )
}

/// Somebody random, with what the game has to know of them.
fn random_fader(random: &mut Random, world: &Stage, high: usize) -> Fader {
    let who = Fader {
        is_player: world.subject.is_player(),
        is_summoned: chance(random, 2),
        has_model: world.subject.has_model,
        is_drawn_in_part: chance(random, 2),
        stays_near: chance(random, 2),
    };
    STAYS_NEAR.set(who.stays_near);
    IS_SUMMONED.set(who.is_summoned);
    // SAFETY: a number of the process.
    unsafe { write(high + DRAWN, if who.is_drawn_in_part { 0.5f32 } else { 1.0 }) };
    who
}

/// Does one of the things that do not take time, in both.
fn act(game: &Game, [process, actor]: [usize; 2], random: &mut Random, which: u32, ours: &mut Visibility<usize>) {
    macro_rules! call {
        ($address:literal, fn($($type:ty),*), $($argument:expr),*) => {
            // SAFETY: the function has this signature.
            unsafe { game.function::<unsafe extern "win64" fn($($type),*)>($address)($($argument),*) }
        };
    }
    let door = chance(random, 2).then_some(0x88);
    let flag = chance(random, 2);
    match which {
        0 => {
            call!(0x1_40e4_4b20, fn(usize, usize, bool), process, actor, flag);
            ours.appear(flag);
        }
        1 => {
            call!(0x1_40e4_4b80, fn(usize, usize, usize, bool), process, actor, door.unwrap_or_default(), flag);
            ours.vanish(door, flag);
        }
        2 => {
            call!(0x1_40e4_4bf0, fn(usize, usize), process, actor);
            ours.vanish_and_disable();
        }
        3 => {
            call!(0x1_40e4_4c50, fn(usize, usize), process, actor);
            ours.vanish_and_delete();
        }
        4 => {
            call!(0x1_40e4_5120, fn(usize, usize), process, actor);
            assert_eq!(RESULT.take().is_drawn_anew, ours.skip_appearing());
        }
        _ => {
            call!(0x1_40e4_5170, fn(usize, usize), process, actor);
            ours.show();
        }
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn people_fade_the_same() {
    let mut game = game();
    let cast = prepare(&mut game);
    let _originals = Patch::originals(&[0x1_40e4_4ad0, 0x1_40e4_4b20]);
    let _stand_ins = stand_ins(&mut game);
    let mut random = Random::new(11);
    let mut kinds = [0; 7];
    for case in 0..40_000u32 {
        let world = loop {
            let world = Stage::random(&mut random);
            if world.subject.is_close() {
                break world;
            }
        };
        let life = random_life(&mut random, &world);
        set_stage(world.clone());
        cast.set(&game, &world, &life);
        let times: FadeTimes = game.settings(if case % 4 == 0 { 0 } else { case });
        let (actor, process) = (cast.actor(), cast.process());
        // SAFETY: the process of somebody close has the part, and the tables of the actor are copies.
        let (high, table): (usize, usize) = unsafe { (at(process + 0x10), at(actor)) };
        let mut ours = Visibility::<usize> {
            fading: ALL[random.below(7) as usize],
            part: [0.0, 1.0, random.between(0.0, 1.0)][random.below(3) as usize],
            door: chance(&mut random, 2).then_some(0x77),
        };
        // SAFETY: the places of the original's fields.
        unsafe {
            for (place, function) in [(0x7d8, draw as *const ()), (0x440, take_model as _), (0x140, delete as _)] {
                write(table + place, function);
            }
            write(high + STATE, ours.fading as u32);
            write(high + PART, ours.part);
            write(high + DOOR, ours.door.unwrap_or_default());
        }
        for step in 0..8 {
            let before = format!("case {case}, step {step}: {ours:?}");
            RESULT.set(nothing());
            match random.below(14) {
                which @ 0..6 => act(&game, [process, actor], &mut random, which, &mut ours),
                _ => {
                    // Not 0, as a setting can be that too, and then there is no number for how much to fade.
                    let seconds = [0.015625, 0.125, random.between(0.0625, 0.5)][random.below(3) as usize];
                    let duration = chance(&mut random, 3).then(|| random.between(0.0625, 3.0));
                    let who = random_fader(&mut random, &world, high);
                    kinds[ours.fading as usize] += 1;
                    // SAFETY: a number of the game, and the function has this signature.
                    let prevents = unsafe {
                        *game.global::<f32>(FRAME) = seconds;
                        let update =
                            game.function::<unsafe extern "win64" fn(usize, usize, f32) -> bool>(0x1_40e4_4cd0);
                        update(process, actor, duration.unwrap_or_default())
                    };
                    result(|result| result.prevents_actions = prevents);
                    let result = ours.update(seconds, duration, &who, &times);
                    assert_eq!(RESULT.with_borrow(|result| *result), result, "{before}, {who:?}");
                }
            }
            // SAFETY: as above.
            let (state, part, door): (u32, f32, usize) =
                unsafe { (at(high + STATE), at(high + PART), at(high + DOOR)) };
            let theirs = Visibility { fading: ALL[state as usize], part, door: (door != 0).then_some(door) };
            assert_eq!(theirs, ours, "after {before}");
            // SAFETY: the function has this signature.
            let prevents = unsafe { game.function::<unsafe extern "win64" fn(usize) -> bool>(0x1_40e4_4af0)(process) };
            assert_eq!(prevents, ours.fading.prevents_actions());
        }
        // Others use the same tables.
        // SAFETY: as above.
        unsafe { write(table + 0x140, super::original::undelete as *const ()) };
        stage(|stage| stage.notes.clear());
    }
    assert!(kinds.iter().all(|count| *count > 1_000), "{kinds:?}");
}
