//! What several tests do to the game: a workbench where the player builds, things that have what a test wants, and
//! functions that only write down that they were called.

use std::{
    ffi::c_void,
    fmt::Debug,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_forms::FormId;
use f4_oracle::game::Game;

use crate::original::{Object, call, extra, known, known_form, read, room, world, write};

/// Where the type of a form is, and its flags.
pub const TYPE: usize = 0x1a;
pub const FLAGS: usize = 0x10;
pub const ACTOR: u8 = 0x41;
pub const IS_DESTROYED: u32 = 1 << 23;

pub const WORKSHOP: FormId = FormId(0xff00_0100);
pub const THING: FormId = FormId(0xff00_0800);

/// Where the game has the workbench where the player builds.
pub const CURRENT_WORKSHOP: Object = 0x1_458d_fdbc;

/// The extra data of a settlement, which a workbench gets.
pub fn add_settlement(game: &Game, workbench: Object) -> Object {
    const MAKE_EXTRA: usize = 0x1_400a_9190;
    const ADD_EXTRA: usize = 0x1_4004_2fa0;
    let data = room(0x58);
    call!(game, MAKE_EXTRA, fn(Object) -> Object, data);
    call!(game, ADD_EXTRA, fn(Object, Object), extra(workbench), data);
    world().keywords.insert((workbench, known_form(known::WORKSHOP)));
    data
}

/// Lets the player build at this workbench.
pub fn build_at(game: &Game, workbench: Object) {
    write_handle(game, workbench, CURRENT_WORKSHOP);
}

/// Writes the handle of a reference to a place.
pub fn write_handle(game: &Game, thing: Object, place: Object) {
    call!(game, 0x1_4041_1410, fn(Object, Object) -> Object, thing, place);
}

/// Links a thing to another one for what the keyword says.
pub fn link(game: &Game, thing: Object, to: Object, keyword: Object) {
    call!(game, 0x1_4048_1020, fn(Object, Object, Object), thing, to, keyword);
}

/// Runs `action` while the game calls all of these functions instead of its own.
pub fn with_all(game: &mut Game, functions: &[(usize, *const c_void)], action: impl FnOnce(&Game)) {
    /// More than what a jump to a stand-in takes.
    const SIZE: usize = 16;
    /// Puts the starts of the game's functions back, the last one first, also if `action` panics.
    struct Originals(Vec<(usize, [u8; SIZE])>);
    impl Drop for Originals {
        fn drop(&mut self) {
            for (address, start) in self.0.drain(..).rev() {
                write(address, 0, start);
            }
        }
    }

    let mut originals = Originals(Vec::new());
    for &(address, function) in functions {
        originals.0.push((address, read(address, 0)));
        // SAFETY: the stand-ins of these tests have the signatures of the originals, or read none of their arguments.
        unsafe { game.replace(address, function) };
    }
    action(game);
}

/// What the game did, in its order.
static DEEDS: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn deeds() -> MutexGuard<'static, Vec<String>> {
    DEEDS.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes down that the game did something.
pub fn note(deed: impl Debug) {
    deeds().push(format!("{deed:?}"));
}

/// What the game did since this was last asked.
pub fn take_deeds() -> Vec<String> {
    std::mem::take(&mut deeds())
}

/// The same for what the port wants to have done.
pub fn named<T: Debug>(steps: impl IntoIterator<Item = T>) -> Vec<String> {
    steps.into_iter().map(|step| format!("{step:?}")).collect()
}

/// A function of the game that only writes down a step.
macro_rules! noting {
    ($step:expr) => {{
        extern "win64" fn note() -> usize {
            crate::stage::note($step);
            0
        }
        note as *const std::ffi::c_void
    }};
}
pub(crate) use noting;

/// One of these, as likely as another.
pub fn pick<T: Copy>(random: &mut Random, items: &[T]) -> T {
    items[random.below(items.len() as u32) as usize]
}

/// Once in so many times.
pub fn rarely(random: &mut Random, times: u32) -> bool {
    random.below(times) == 0
}

/// Sets or takes away a flag of a form.
pub fn set_flag(form: Object, flag: u32, is_set: bool) {
    let flags: u32 = read(form, FLAGS);
    write(form, FLAGS, if is_set { flags | flag } else { flags & !flag });
}
