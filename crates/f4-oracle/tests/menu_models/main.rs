//! Things that menus show as models: the game's functions and ours put them at the same places, with the same size,
//! turn, camera and lights.
//!
//! The game makes its own `Interface3D::Renderer` and `Inventory3DManager` here, and loads the owner's meshes itself.
//! Nothing is drawn.

#[cfg(any())]
mod choice;
mod items;
mod lock;
mod meshes;
#[path = "../plugin_scene/original.rs"]
#[expect(dead_code, reason = "other tests need more of it")]
mod original;
#[cfg(any())]
mod pictures;
mod showcase;
mod stages;

use std::sync::{Mutex, MutexGuard, PoisonError};

/// An object of the game.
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
