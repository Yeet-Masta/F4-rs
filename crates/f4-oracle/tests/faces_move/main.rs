//! `f4_ai::faces` and `f4_ai::looking` against the game.

mod attention;
mod emotions;
mod eyes;
mod faces;
mod judging;

use f4_core::name::Name;
use f4_oracle::game::{Game, text};

/// Memory that the game takes for one of its objects. All of it is zero at first.
struct Object(Box<[u128]>);

impl Object {
    fn new(size: usize) -> Self {
        Self(vec![0; size.div_ceil(16)].into())
    }

    fn address(&self) -> usize {
        self.0.as_ptr().expose_provenance()
    }

    fn place<T>(&self, offset: usize) -> *mut T {
        assert!(offset + size_of::<T>() <= size_of_val(&*self.0));
        // The game changes the memory behind Rust's back, so that all goes through the exposed address.
        std::ptr::with_exposed_provenance_mut(self.address() + offset)
    }

    fn set<T: Copy>(&self, offset: usize, value: T) {
        // SAFETY: `place` has checked that it lies within the object, which only this thread uses.
        unsafe { self.place::<T>(offset).write_unaligned(value) };
    }

    fn get<T: Copy>(&self, offset: usize) -> T {
        // SAFETY: as in `set`. Tests only ask for numbers and arrays of them.
        unsafe { self.place::<T>(offset).read_unaligned() }
    }

    /// Lets the object have a table of virtual functions at `offset`, all of which are `function` at first.
    fn with_functions(self, offset: usize, table: &Object) -> Self {
        self.set(offset, table.address());
        self
    }
}

/// Changes a global variable of the game.
fn set_global<T>(game: &Game, address: usize, value: T) {
    // SAFETY: the tests give the address and type of a variable, and nothing else runs in the game.
    unsafe { *game.global::<T>(address) = value };
}

/// One of the game's own texts, as it keeps names.
fn game_name(game: &Game, name: &str) -> usize {
    let name = std::ffi::CString::new(name).unwrap();
    let mut entry = 0;
    // SAFETY: the signature of `BSFixedString::BSFixedString(const char*)`. The text is never freed.
    unsafe { game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(0x141b41d40)(&mut entry, name.as_ptr()) };
    entry
}

/// The text of a name of the game, which is given by the address of where the game has it.
///
/// # Safety
///
/// `name` has to point to such a name.
unsafe fn name_at(name: *const usize) -> Name {
    // SAFETY: the signature of `BSFixedString::QString`, and the caller vouches for the name. The tests have loaded the
    // game before it can call them.
    unsafe {
        let function: unsafe extern "win64" fn(*const usize) -> *const u8 = std::mem::transmute(0x1_41b4_1fe0usize);
        Name::new(&text(function(name)))
    }
}
