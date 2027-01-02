//! Which parts run, by who or what moves somebody.

use std::{cell::Cell, collections::BTreeMap, ffi::c_void};

use f4_ai::movement::controller::{
    modes::{Drive, Modes, Now},
    parts::{OldPart, Part, Stage},
    sets::{Seen, Set},
};
use f4_navigation::walk::{correction::Correction, saved::Saved};
use f4_oracle::game::{Game, game};

use super::{
    original::{Address, Choices, begin, call, get, memory, part, replace},
    people,
    saves::Tape,
    theirs::{self, Original},
};

/// Where a controller has its mode, the change that waits, and its flags.
const MODE: usize = 0x198;
const WAITING: usize = 0x19c;
const FLAGS: usize = 0x1a0;
/// The parts of it that take orders of scripts: steps, and where to go.
pub const FORCED: usize = 0x138;
pub const ORDERED: usize = 0x140;

thread_local! {
    static PLAYS_IDLE: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "win64" fn plays_idle(_: Address) -> bool {
    PLAYS_IDLE.get()
}

/// The functions that the game gets for its own.
pub fn prepare(game: &mut Game) {
    replace!(game, 0x1_40d7_d940 => plays_idle,);
}

/// The names of the parts of a set in a stage.
fn names(set: Set, stage: Stage) -> Vec<String> {
    set.parts(stage).iter().map(|part| part.name().to_owned()).collect()
}

/// Checks that the game runs the parts of a set, and that each of them sees somebody in the same way. The order only
/// counts for steps, as it depends on the past elsewhere.
fn assert_runs(original: &Original<'_>, set: Set, when: &str) {
    let lineup = original.lineup();
    let stages = if set.is_far() { &Stage::ALL[..2] } else { &Stage::ALL[..] };
    assert_eq!(lineup.len(), stages.len(), "{when}");
    for (&stage, (name, mut theirs)) in stages.iter().zip(lineup) {
        let mut ours = names(set, stage);
        if stage != Stage::Steps {
            ours.sort();
            theirs.sort();
        }
        assert_eq!(ours, theirs, "{name} of {set:?}, {when}");
    }
    let active: Vec<_> = original.active_parts();
    for part in Part::ALL {
        assert_eq!(set.has(part), active.iter().any(|name| name == part.name()), "{part:?} in {set:?}, {when}");
    }
    for (name, theirs) in original.views() {
        let part = Part::ALL.into_iter().find(|part| part.name() == name).unwrap();
        let ours = match set.seen_by(part) {
            Seen::AsTheyAre => None,
            Seen::Uncorrected => Some(Part::SeenUncorrected.name()),
            Seen::OnPath => Some(Part::SeenOnPath.name()),
        };
        assert_eq!(ours, theirs.as_deref(), "how {part:?} sees somebody in {set:?}, {when}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn parts_have_the_same_names_and_numbers() {
    let game = game();
    begin();
    theirs::make_sets(&game);
    // This signs up the parts that only old saves have.
    call!(game, 0x1_409c_2e90, (),);
    for number in 0..=u8::MAX {
        let name = |find: usize| {
            let name = memory(8);
            // SAFETY: both functions take a number and a place for a name.
            let is_known =
                unsafe { game.function::<unsafe extern "win64" fn(u8, Address) -> bool>(find)(number, name) };
            is_known.then(|| theirs::text(name))
        };
        let ours = Part::from_number(number).map(Part::name).or(OldPart::from_number(number).map(OldPart::name));
        assert_eq!(ours.map(str::to_owned), name(0x1_424e_6e30), "part {number}");
        assert_eq!(Stage::from_number(number).map(|stage| stage.name().to_owned()), name(0x1_4253_a440), "{number}");
    }
}

/// A controller of the game beside ours.
struct Pair<'g> {
    original: Original<'g>,
    ours: Modes,
    /// What ran last, if that is known.
    set: Option<Set>,
}

impl Pair<'_> {
    /// Does something in both. Gives whether a set began.
    fn act(&mut self, choices: &mut Choices, now: Now) -> String {
        let game = self.original.game;
        let controller = self.original.controller;
        let order = |place: usize| part(controller, place);
        let what = choices.0.below(15);
        let on = choices.one_in(2);
        let begun = match what {
            0 | 1 => {
                let (is_near, can_fly) = (choices.0.below(4) != 0, choices.one_in(2));
                self.original.load(is_near, can_fly);
                let is_new = if is_near { self.ours.come_near(can_fly) } else { self.ours.go_away(can_fly) };
                if is_new {
                    self.set = None;
                }
                None
            }
            2..=4 => {
                let (drive, place) =
                    [(Drive::Animation, 1), (Drive::Themselves, 2), (Drive::AnimationButTurning, 3)][what as usize - 2];
                self.original.motion(place);
                self.ours.drive(drive, now)
            }
            5 | 6 => {
                call!(game, 0x1_40f2_8e20, (Address, bool), controller, on);
                self.ours.set_flying(on, now)
            }
            7 | 8 => {
                if on {
                    call!(game, 0x1_40f2_8ce0, (Address), controller);
                } else {
                    call!(game, 0x1_40f2_8c40, (Address), controller);
                }
                self.ours.set_played(on, now)
            }
            9 | 10 => {
                if on {
                    call!(game, 0x1_40f2_9e10, (Address), order(FORCED));
                } else {
                    call!(game, 0x1_40f2_a1c0, (Address), order(FORCED));
                }
                self.ours.set_forced(on, now)
            }
            11 | 12 => {
                if on {
                    call!(game, 0x1_40f2_a280, (Address), order(ORDERED));
                } else {
                    call!(game, 0x1_40f2_a480, (Address), order(ORDERED));
                }
                self.ours.set_ordered(on, now)
            }
            13 => {
                call!(game, 0x1_40f2_a540, (Address, bool), controller, on);
                self.ours.set_fixed_path(on, now)
            }
            _ if on => {
                call!(game, 0x1_40f2_8db0, (Address), controller);
                self.ours.attach()
            }
            _ => {
                // Something wants a change while the parts run.
                call!(game, 0x1_40f2_ad30, (Address), controller);
                self.ours.begin_frame();
                self.original.motion(3);
                let none = self.ours.drive(Drive::AnimationButTurning, now);
                if choices.one_in(2) {
                    self.original.motion(1);
                    assert!(self.ours.drive(Drive::Animation, now).is_none());
                }
                call!(game, 0x1_40f2_ad40, (Address), controller);
                self.ours.end_frame(now).or(none)
            }
        };
        self.set = begun.or(self.set);
        format!("{what} {on}")
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_parts_run() {
    let mut game = game();
    prepare(&mut game);
    let mut seen = BTreeMap::new();
    for seed in 0..800 {
        begin();
        let choices = &mut Choices::new(seed);
        let original = Original::new(&game, people::state());
        let mut pair = Pair { original, ours: Modes::default(), set: None };
        for step in 0..60 {
            let kind = choices.0.below(4);
            pair.original.set_correction(kind);
            // Who has got new parts knows no correction until some of them run.
            let correction = pair.set.and_then(|_| correction(kind));
            let now = Now { plays_idle: choices.one_in(3), animated: Set::animated(correction.as_ref()) };
            PLAYS_IDLE.set(now.plays_idle);
            let did = pair.act(choices, now);
            let when = format!("{seed} {step}: {did}");
            let controller = pair.original.controller;
            assert_eq!(pair.ours.mode() as u32, get::<u32>(controller, MODE), "{when}");
            let mut tape = Tape::default();
            pair.ours.clone().visit(&mut tape);
            let flags: Vec<u8> = (0..7).map(|flag| get(controller, FLAGS + flag)).collect();
            assert_eq!(tape.flags(), flags, "{when}");
            let mode = pair.ours.mode();
            let asked = [4, 5, 6].map(|place| pair.original.motion(place));
            assert_eq!([mode.moves_freely(), mode.is_animated(), mode.turns_freely()], asked, "{when}");
            assert_eq!(get::<u32>(controller, WAITING), 0, "{when}");
            if let Some(set) = pair.set {
                assert_runs(&pair.original, set, &when);
                *seen.entry(set).or_insert(0) += 1;
            }
        }
    }
    println!("{seen:?}");
    assert!(Set::ALL.iter().all(|set| seen.get(set).is_some_and(|&count| count > 50)), "{seen:?}");
}

/// Any correction of a kind, as the game numbers them.
fn correction(kind: u32) -> Option<Correction> {
    let movement = Default::default();
    match kind {
        0 => None,
        2 => Some(Correction::By { translation: Default::default(), rotation: Default::default(), movement }),
        _ => Some(Correction::ToGoal { goal: Default::default(), keeps_facing: kind == 3, movement }),
    }
}
