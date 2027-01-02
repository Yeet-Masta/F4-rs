//! What a hit does, whom explosions and hazards reach, and what saves have of them: ours against the game's own
//! functions, with the weapons, bodies, explosions and hazards of the owner's plugins.

use std::{
    ffi::c_void,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_core::random::Random;
use f4_oracle::game::Game;
use glam::Vec3;

mod blasting;
#[path = "../limbs/records.rs"]
#[expect(dead_code, reason = "another test needs more of it")]
mod bodies;
mod bursts;
mod dangers;
mod hits;
#[path = "../impacts/forms.rs"]
#[expect(dead_code, reason = "another test needs more of it")]
mod impacts;
#[path = "../item_cards/loaded.rs"]
#[expect(dead_code, reason = "another test needs more of it")]
mod loaded;
mod people;
mod room;
mod weapons;

type Address = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own or
        // have what the function reads.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
use call;

/// Lets the game call these functions in place of its own.
///
/// # Safety
///
/// Each has the signature of the one that it stands for.
unsafe fn replace_all(game: &mut Game, functions: &[(usize, *const c_void)]) {
    for &(address, function) in functions {
        // SAFETY: the caller vouches for it.
        unsafe { game.replace(address, function) };
    }
}

/// Chance for the situations, apart from that of the game.
struct Dice(Random);

impl Dice {
    fn is(&mut self, one_in: u32) -> bool {
        self.0.below(one_in) == 0
    }

    fn of<T: Copy>(&mut self, things: &[T]) -> T {
        one_of(self.0.below(things.len() as u32), things)
    }

    fn vector(&mut self, most: f32) -> Vec3 {
        Vec3::from_array([(); 3].map(|()| self.0.between(-most, most)))
    }

    /// A place whose numbers have few digits, so that distances are the same in any order of adding.
    fn place(&mut self) -> Vec3 {
        Vec3::from_array([(); 3].map(|()| self.0.integer_between(-1_000, 1_000) as f32 * 2.0))
    }

    fn number(&mut self) -> f32 {
        let any = self.0.between(0.0, 200.0);
        self.of(&[any, any, 0.0, 1.0, 25.0])
    }
}

/// What was changed in the game for one test. It is as before when this is dropped, for the other tests in the process.
#[derive(Default)]
struct Changes(Vec<(Address, [u8; 12])>);

impl Changes {
    /// Lets the game call other functions.
    ///
    /// # Safety
    ///
    /// Each has the signature of the one that it stands for.
    unsafe fn replace(&mut self, game: &mut Game, functions: &[(usize, *const c_void)]) {
        self.0.extend(functions.iter().map(|&(address, _)| (address, read(address, 0))));
        // SAFETY: the caller vouches for it.
        unsafe { replace_all(game, functions) };
    }

    /// Writes an address into a variable of the game.
    fn set(&mut self, place: Address, value: Address) {
        self.0.push((place, read(place, 0)));
        write(place, 0, value);
    }
}

impl Drop for Changes {
    fn drop(&mut self) {
        for (address, before) in self.0.drain(..).rev() {
            write(address, 0, before);
        }
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Writes into an object of the game.
fn write<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn read<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// An object full of zeros, which is never freed.
fn zeros(size: usize) -> Address {
    vec![0_u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// How many situations a test makes up: fewer without optimization, and as many as `F4_HITS` says if it is set.
fn rounds(usual: u32) -> u32 {
    let wanted = std::env::var("F4_HITS").ok().and_then(|count| count.parse().ok());
    wanted.unwrap_or(if cfg!(debug_assertions) { usual / 5 } else { usual })
}

/// A number that depends on all of these, and on nothing else.
fn mixed(numbers: &[u32]) -> u32 {
    numbers.iter().fold(0x811c_9dc5, |sum, &number| {
        let sum = (sum ^ number).wrapping_mul(0x0100_0193);
        (sum ^ sum >> 15).wrapping_mul(0x2c1b_3c6d) ^ sum >> 12
    })
}

/// One of these, as the number says.
fn one_of<T: Copy>(number: u32, things: &[T]) -> T {
    things[number as usize % things.len()]
}
