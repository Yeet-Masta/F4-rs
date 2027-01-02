//! Objects of the game, as far as it reads them here.

use std::{cell::RefCell, ffi::c_void};

use f4_oracle::game::Game;

pub type Address = usize;

thread_local! {
    /// All objects since the last [`forget`].
    static OBJECTS: RefCell<Vec<Box<[u128]>>> = const { RefCell::new(Vec::new()) };
}

/// Frees the objects of the test before.
pub fn forget() {
    OBJECTS.take();
}

/// Room for an object, which is all 0.
pub fn object(size: usize) -> Address {
    let mut words = vec![0_u128; size.div_ceil(16)].into_boxed_slice();
    let address = words.as_mut_ptr().expose_provenance();
    OBJECTS.with_borrow_mut(|objects| objects.push(words));
    address
}

/// Writes a value into an object.
pub fn put<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the objects here are larger than all offsets that are used with them, and only one thread has them.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Reads a value from an object.
pub fn get<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// A table of virtual functions, of which only these are there. The others have small addresses, so a crash names them.
pub fn class(functions: &[(usize, *const c_void)]) -> Address {
    const SLOTS: usize = 0x120;
    let class = object(SLOTS * 8);
    for slot in 0..SLOTS {
        put(class, slot * 8, 0x10_0000 + slot * 8);
    }
    for &(offset, function) in functions {
        put(class, offset, function);
    }
    class
}

/// Makes the game call these functions instead of its own, for as long as the process runs.
///
/// # Safety
///
/// Each must have the signature of the one that it replaces.
pub unsafe fn replace_all(game: &mut Game, functions: &[(usize, *const c_void)]) {
    for &(address, function) in functions {
        // SAFETY: the caller vouches for the signatures.
        unsafe { game.replace(address, function) };
    }
}
