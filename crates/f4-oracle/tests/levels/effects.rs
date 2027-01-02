//! Made-up effects come and go in the lists of the game and in ours.

use std::cell::RefCell;

use f4_ai::lists::{EffectKind, EffectLists, Effects};
use f4_core::random::Random;
use f4_oracle::game::game;

use super::{
    original::{Replaced, read, write, zeros},
    stage::chance,
};

const COUNT: usize = 16;
const KINDS: [EffectKind; 3] = [EffectKind::Loose, EffectKind::Attached, EffectKind::InMenu];
/// Where `ProcessLists` has the effects of each kind.
const PLACES: [usize; 3] = [0xf8, 0x118, 0x138];
const TASKS: usize = 0x1_45ac_64f0;
const LISTS: usize = 0x1_458c_ee98;
const DECALS: usize = 0x1_458d_4660;

/// What happened to an effect, by its place.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Note {
    Updated(usize, f32),
    Detached(usize),
    Covered(usize),
    Uncovered(usize),
    Gone(usize),
}

#[derive(Clone, Copy, Debug)]
struct Effect {
    /// As the game counts kinds: 8 to 11 are attached to something.
    kind: u32,
    is_in_menu: bool,
    goes_on: bool,
    can_be_covered: bool,
    body: u32,
    cell: Option<usize>,
    goes_with_cell: bool,
}

#[derive(Clone, Debug, Default)]
struct Stage {
    effects: Vec<Effect>,
    notes: Vec<Note>,
}

impl Effects for Stage {
    type Key = usize;
    type Cell = usize;

    fn kind(&self, effect: usize) -> EffectKind {
        match self.effects[effect] {
            Effect { kind: 8..=11, is_in_menu: true, .. } => EffectKind::InMenu,
            Effect { kind: 8..=11, .. } => EffectKind::Attached,
            _ => EffectKind::Loose,
        }
    }

    fn update(&mut self, effect: usize, seconds: f32) -> bool {
        self.notes.push(Note::Updated(effect, seconds));
        self.effects[effect].goes_on
    }

    fn detach(&mut self, effect: usize) {
        self.notes.push(Note::Detached(effect));
    }

    fn gives_way(&self, effect: usize, other: usize) -> bool {
        self.effects[effect].can_be_covered && self.effects[effect].body == self.effects[other].body
    }

    fn cover(&mut self, effect: usize) {
        self.notes.push(Note::Covered(effect));
    }

    fn uncover(&mut self, effect: usize) {
        self.notes.push(Note::Uncovered(effect));
    }

    fn cell(&self, effect: usize) -> Option<usize> {
        self.effects[effect].cell
    }

    fn leave_cell(&mut self, effect: usize) -> bool {
        self.effects[effect].cell = None;
        self.effects[effect].goes_with_cell
    }
}

thread_local! {
    static THEIRS: RefCell<Stage> = RefCell::default();
    static ADDRESSES: [usize; COUNT] = std::array::from_fn(|_| zeros(0x40));
}

fn place(address: usize) -> usize {
    ADDRESSES.with(|all| all.iter().position(|other| *other == address)).expect("an effect from here")
}

fn theirs<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    THEIRS.with_borrow_mut(action)
}

extern "win64" fn kind(effect: usize) -> u32 {
    theirs(|stage| stage.effects[place(effect)].kind)
}

extern "win64" fn is_in_menu(effect: usize) -> bool {
    theirs(|stage| stage.effects[place(effect)].is_in_menu)
}

extern "win64" fn update(effect: usize, seconds: f32) -> bool {
    theirs(|stage| stage.update(place(effect), seconds))
}

extern "win64" fn can_be_covered(effect: usize) -> bool {
    theirs(|stage| stage.effects[place(effect)].can_be_covered)
}

extern "win64" fn is_on_same(effect: usize, other: usize) -> bool {
    theirs(|stage| stage.effects[place(effect)].body == stage.effects[place(other)].body)
}

extern "win64" fn cover(effect: usize) {
    theirs(|stage| stage.cover(place(effect)));
}

extern "win64" fn uncover(effect: usize) {
    theirs(|stage| stage.uncover(place(effect)));
}

extern "win64" fn goes_with_cell(effect: usize) -> bool {
    theirs(|stage| stage.effects[place(effect)].goes_with_cell)
}

extern "win64" fn detach(effect: usize) {
    theirs(|stage| stage.detach(place(effect)));
}

extern "win64" fn queue_detach(_tasks: usize, effect: usize) {
    detach(effect);
}

extern "win64" fn throw_away(effect: &usize) {
    theirs(|stage| stage.notes.push(Note::Gone(place(*effect))));
}

extern "win64" fn nothing() {}

fn random_effect(random: &mut Random) -> Effect {
    Effect {
        kind: if chance(random, 3) { random.below(8) } else { 7 + random.below(6) },
        is_in_menu: chance(random, 4),
        goes_on: !chance(random, 4),
        can_be_covered: !chance(random, 4),
        body: random.below(3),
        cell: (!chance(random, 4)).then(|| 1 + random.below(3) as usize),
        goes_with_cell: !chance(random, 3),
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_effects_end() {
    const TABLE: [(usize, *const std::ffi::c_void); 10] = [
        (0x150, detach as _),
        (0x158, update as _),
        (0x170, goes_with_cell as _),
        (0x178, kind as _),
        (0x198, is_in_menu as _),
        (0x1a8, can_be_covered as _),
        (0x1b0, is_on_same as _),
        (0x1b8, cover as _),
        (0x1c0, uncover as _),
        (0x1d8, nothing as _),
    ];
    let mut game = game();
    let lists = zeros(0x400);
    let _replaced = Replaced::new(
        &mut game,
        &[
            (0x1_40d5_d630, queue_detach as _),
            (0x1_40d2_4370, throw_away as _),
            (0x1_4018_1ee0, nothing as _),
            (0x1_40d5_d000, nothing as _),
        ],
        &[(LISTS, lists), (TASKS, 0), (DECALS, 0)],
    );
    let table = zeros(0x400);
    for (at, function) in TABLE {
        write(table + at, function);
    }
    for effect in ADDRESSES.with(|all| *all) {
        write(effect, table);
    }
    let mut random = Random::new(7);
    let mut happened = [0usize; 5];
    let mut moved = 0;
    for case in 0..400 {
        let effects: Vec<Effect> = (0..COUNT).map(|_| random_effect(&mut random)).collect();
        let mut stage = Stage { effects: effects.clone(), notes: Vec::new() };
        THEIRS.set(stage.clone());
        let mut ours = EffectLists::<usize>::default();
        for (effect, traits) in ADDRESSES.with(|all| *all).into_iter().zip(&effects) {
            // Counted so often that the game never frees it.
            write(effect + 0x8, 1_000_000u32);
            write(effect + 0x18, traits.cell.unwrap_or(0));
        }
        for place in PLACES {
            write(lists + place + 0x10, 0u32);
        }
        for step in 0..60 {
            let which = random.below(COUNT as u32) as usize;
            let address = ADDRESSES.with(|all| all[which]);
            let seconds = random.between(0.0, 1.0);
            let is_listed = KINDS.iter().any(|kind| ours.of_kind(*kind).contains(&which));
            // SAFETY: the signatures were compared with what the original's callers pass.
            unsafe {
                match random.below(20) {
                    0..=8 if !is_listed => {
                        game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_40f1_1390)(lists, address);
                        ours.add(which, &mut stage);
                    }
                    9..=11 => {
                        game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_40f1_14a0)(lists, address);
                        ours.remove(which, &mut stage);
                    }
                    12..=17 => {
                        let kind = random.below(3) as usize;
                        let update = [0x1_40f0_db90, 0x1_40f0_dc80, 0x1_40f0_dd80][kind];
                        game.function::<unsafe extern "win64" fn(usize, f32)>(update)(lists, seconds);
                        ours.update(KINDS[kind], seconds, &mut stage);
                    }
                    18 => {
                        let cell = 1 + random.below(3) as usize;
                        game.function::<unsafe extern "win64" fn(usize, usize)>(0x1_40f0_d960)(lists, cell);
                        let gone = ours.leave_cell(cell, &mut stage);
                        stage.notes.extend(gone.into_iter().map(Note::Gone));
                    }
                    19 if chance(&mut random, 4) => {
                        let at_once = chance(&mut random, 2);
                        game.function::<unsafe extern "win64" fn(usize, bool)>(0x1_40f0_e380)(lists, at_once);
                        ours.clear(&mut stage);
                    }
                    _ => {}
                }
            }
            // That an effect is thrown away when its time is over is no call here: it is out of the list.
            let is_end = |note: &Note| !matches!(note, Note::Gone(_));
            let notes = theirs(|stage| std::mem::take(&mut stage.notes));
            let has_left = notes.iter().any(|note| matches!(note, Note::Updated(..)));
            let notes: Vec<Note> = notes.into_iter().filter(|note| !has_left || is_end(note)).collect();
            assert_eq!(stage.notes, notes, "case {case}, step {step}");
            for note in std::mem::take(&mut stage.notes) {
                let place = match note {
                    Note::Updated(..) => 0,
                    Note::Detached(_) => 1,
                    Note::Covered(_) => 2,
                    Note::Uncovered(_) => 3,
                    Note::Gone(_) => 4,
                };
                happened[place] += 1;
            }
            for (kind, place) in KINDS.into_iter().zip(PLACES) {
                let count = read::<u32>(lists + place + 0x10) as usize;
                let data = read::<usize>(lists + place);
                let members: Vec<usize> = (0..count).map(|at| self::place(read(data + 8 * at))).collect();
                assert_eq!(ours.of_kind(kind), members, "case {case}, step {step}: {kind:?}");
                moved += members.len();
            }
            for (effect, address) in stage.effects.iter().zip(ADDRESSES.with(|all| *all)) {
                assert_eq!(effect.cell.unwrap_or(0), read::<usize>(address + 0x18), "case {case}, step {step}");
            }
        }
    }
    assert!(happened.iter().all(|count| *count > 300) && moved > 50_000, "{happened:?}, {moved}");
}
