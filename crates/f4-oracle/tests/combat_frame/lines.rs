//! What is said in a fight: the game's table of lines, and how long everybody is quiet.

use std::{
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicBool, Ordering},
};

use f4_ai::combat::{
    board::{Board, Key, keys},
    controller::{Boards, Line, LineSettings},
};
use f4_core::random::Random;
use f4_oracle::game::{Game, game};
use f4_world::time::{Clock, Timer};
use proptest::prelude::*;

use super::{
    saves::cases,
    stage::{Actor, Object, replaced, set_time},
};

/// The timers of lines: where the game has their keys, and ours.
const TIMERS: [(usize, Key<Timer>); 13] = [
    (0x1_45ad_75c0, keys::SAY_ATTACK),
    (0x1_45ad_75d0, keys::SAY_FLEE),
    (0x1_45ad_75e0, keys::SAY_BLEEDOUT),
    (0x1_45ad_75f0, keys::SAY_AVOID_THREAT),
    (0x1_45ad_7600, keys::SAY_TAUNT),
    (0x1_45ad_7610, keys::SAY_ALLY_KILLED),
    (0x1_45ad_7620, keys::SAY_ORDER),
    (0x1_45ad_7630, keys::SAY_REQUEST_SUPPORT),
    (0x1_45ad_7640, keys::SAY_PROVIDE_SUPPORT),
    (0x1_45ad_7650, keys::SAY_SEARCHING),
    (0x1_45ad_7660, keys::SAY_SEARCH_BEGINS),
    (0x1_45ad_7670, keys::SAY_SEARCH_CHANGES),
    (0x1_45ad_7680, keys::SAY_SEARCH_ENDS),
];

/// The value of a timer on a board of the game.
fn timer(game: &Game, board: &Object, key: usize) -> [f32; 2] {
    let mut value = [0.0_f32; 2];
    // SAFETY: `CombatBlackboard::GetValue` for a timer.
    unsafe {
        *game.function::<unsafe extern "win64" fn(usize, &mut [f32; 2], usize) -> *const [f32; 2]>(0x1_409b_af30)(
            board.address(),
            &mut value,
            key,
        )
    }
}

/// How the game numbers the kind of a line: about fights, or about who was found and lost.
fn kind(line: Line) -> u32 {
    if (line as u32) < 63 { 3 } else { 5 }
}

static SPEAKS: AtomicBool = AtomicBool::new(false);

extern "win64" fn speaks() -> bool {
    SPEAKS.load(Ordering::Relaxed)
}
extern "win64" fn is_silent() -> bool {
    false
}

proptest! {
    #![proptest_config(cases(1_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn everybody_is_quiet_as_long(seed: u32, steps in 1_usize..50) {
        type IsDue = unsafe extern "win64" fn(usize, usize, u32, u32, f32) -> bool;
        type BeQuiet = unsafe extern "win64" fn(usize, usize, u32, u32, bool, f32);
        type Say = unsafe extern "win64" fn(usize, usize, usize, u32, u32, usize, f32) -> bool;
        const MANAGER: usize = 0x1_459d_9dc8;

        let mut game = game();
        let settings: LineSettings = game.settings(seed);
        let mut random = Random::new(seed);
        let mut chance = game.random(seed);

        let boards = [(); 3].map(|()| Object::new(0x50));
        for board in &boards {
            // SAFETY: the constructor of a board.
            unsafe { game.function::<unsafe extern "win64" fn(usize)>(0x1_4100_1430)(board.address()) };
        }
        let [(mut controller, mut group), (mut all, lines)] =
            [(Object::new(0x190), Object::new(0x130)), (Object::new(0x60), Object::new(0x10))];
        controller.set(0x40, group.address());
        controller.set(0x58, boards[0].address());
        group.set(0x78, boards[1].address());
        all.set(0x28, boards[2].address());
        let mut speaker = Actor::new(&game, 1);
        speaker.actor.set(0x328, controller.address());
        speaker.functions[0x270 / 8] = is_silent as *const c_void;
        let words = Object::new(0x40);
        // SAFETY: a pointer of the game.
        unsafe { *game.global::<usize>(MANAGER) = all.address() };

        let [mut own, mut of_group, mut of_all] = [(); 3].map(|()| Board::default());
        let mut now = 10.0;
        for step in 0..steps {
            now += random.between(0.0, 2.0);
            let clock = set_time(&game, now);
            let line = Line::ALL[random.index_between(0, 32) as usize];
            let (kind, number) = (kind(line), line as u32);
            let mut ours = Boards { own: &mut own, group: &mut of_group, all: &mut of_all };
            let seconds = [None, Some(0.0), Some(2.0)][random.below(3) as usize];
            let theirs = seconds.unwrap_or(-1.0);
            let coin = random.below(2) == 0;
            // SAFETY: the methods of `CombatDialogueManager` that the steps are named after, and a stand-in for the one
            // that lets somebody speak.
            unsafe {
                match random.below(3) {
                    0 => {
                        let is_due = game.function::<IsDue>(0x1_4102_33b0)(lines.address(), controller.address(), kind, number, theirs);
                        prop_assert_eq!(line.is_due(ours.own, ours.group, seconds, clock), is_due, "{}: {:?}", step, line);
                    }
                    1 => {
                        game.function::<BeQuiet>(0x1_4102_3410)(lines.address(), controller.address(), kind, number, coin, theirs);
                        line.be_quiet(coin, seconds, &mut ours, &settings, &mut chance, clock);
                    }
                    // The original looks for a timer that there is not, and crashes.
                    _ if line == Line::DetectFriendDeath => {}
                    _ => {
                        SPEAKS.store(coin, Ordering::Relaxed);
                        let has_words = random.below(4) > 0;
                        let pointer = ptr::from_ref(&*game);
                        let was_said = replaced(&mut game, &[(0x1_40e2_aaa0, speaks as *const c_void)], || {
                            (*pointer).function::<Say>(0x1_4102_2f20)(
                                lines.address(), speaker.address(), 0, kind, number,
                                if has_words { words.address() } else { 0 }, -1.0,
                            )
                        });
                        let words = has_words.then_some(coin);
                        let said = line.say(words, |speaks| speaks, &mut ours, &settings, &mut chance, clock);
                        prop_assert_eq!(said, was_said, "{}: {:?}", step, line);
                    }
                }
            }
            for (board, theirs) in [(&own, &boards[0]), (&of_group, &boards[1]), (&of_all, &boards[2])] {
                for (key, ours) in TIMERS {
                    prop_assert_eq!(board.value(ours).saved(Clock::default()), timer(&game, theirs, key), "{}: {:?}", step, line);
                }
            }
        }
    }

    /// For a board that belongs to nobody in particular.
    #[test]
    #[ignore = "needs the game's executable"]
    fn one_board_is_quiet_as_long(seed: u32, index in 0_usize..33, is_planned: bool) {
        type Set = unsafe extern "win64" fn(usize, usize, u32, u32, f32);

        let game = game();
        let settings: LineSettings = game.settings(seed);
        let clock = set_time(&game, 7.0);
        let line = Line::ALL[index];
        let theirs = Object::new(0x50);
        let seconds = is_planned.then_some(3.0);
        let mut chance = game.random(seed);
        // SAFETY: the constructor of a board, and `CombatDialogueManager::SetDialogueTimer` for one.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize)>(0x1_4100_1430)(theirs.address());
            game.function::<Set>(0x1_4102_3480)(0, theirs.address(), kind(line), line as u32, seconds.unwrap_or(-1.0));
        }
        let mut ours = Board::default();
        line.keep_quiet(seconds, &mut ours, &settings, &mut chance, clock);
        for (key, name) in TIMERS {
            prop_assert_eq!(ours.value(name).saved(Clock::default()), timer(&game, &theirs, key), "{:?}", line);
        }
    }
}

/// How far each line can be heard. The game asks the quests right after it, so its table is read here instead.
#[test]
#[ignore = "needs the game's executable"]
fn lines_can_be_heard_as_far() {
    /// The tables of both kinds of lines, and the number of the first line in each.
    const TABLES: [(usize, u32); 2] = [(0x1_437b_7c40, 25), (0x1_437b_80e0, 63)];
    const ENTRY: usize = 0x38;
    const AUDIBLE: f32 = 1000.0;

    let game = game();
    for seed in 0..20 {
        let settings: LineSettings = game.settings(seed);
        for line in Line::ALL {
            let (table, first) = TABLES[usize::from(kind(line) == 5)];
            let entry = table + (line as u32 - first) as usize * ENTRY;
            // SAFETY: the table has a pointer to the setting there, whose value is behind its functions.
            let part = unsafe { *((*game.global::<usize>(entry + 0x28) + 8) as *const f32) };
            let (mut own, mut group, mut all) = (Board::default(), Board::default(), Board::default());
            let boards = Boards { own: &mut own, group: &mut group, all: &mut all };
            let limit = (AUDIBLE * part).powi(2);
            let is_heard = |squared| line.can_be_heard(&boards, None, squared, AUDIBLE, &settings, Clock::default());
            assert_eq!([is_heard(limit), is_heard(limit.next_up())], [true, false], "{line:?}");
        }
    }
}
