//! Made-up memory for the game, and functions that stand in for its own.

use std::{
    ffi::{CStr, CString, c_char, c_void},
    io::Write,
};

use f4_core::name::Name;
use f4_oracle::game::Game;

/// Reads what an address in the game has.
///
/// # Safety
///
/// There has to be a `T`.
pub unsafe fn at<T: Copy>(address: usize) -> T {
    // SAFETY: as the caller says.
    unsafe { (address as *const T).read_unaligned() }
}

/// Writes to where the game has something.
///
/// # Safety
///
/// There has to be room for a `T`.
pub unsafe fn write<T>(address: usize, value: T) {
    // SAFETY: as the caller says.
    unsafe { (address as *mut T).write_unaligned(value) };
}

/// Memory with zeros that is never freed.
pub fn zeros(size: usize) -> usize {
    vec![0u128; size.div_ceil(16)].leak().as_mut_ptr().expose_provenance()
}

/// The place in a table of functions that nobody should call.
extern "win64" fn missing(this: usize) {
    // The test runner would keep what `eprintln!` says to itself. Nothing is left to do if even this fails.
    let _ = writeln!(std::io::stderr(), "a function that nobody expected, for {this:#x}");
    std::process::abort();
}

/// What frees an object, which the test keeps.
extern "win64" fn free(_: usize) {}

/// A table of virtual functions, which has only these.
pub fn table(functions: &[(usize, *const c_void)]) -> usize {
    const SLOTS: usize = 0x200;
    let table = zeros(SLOTS * 8);
    for slot in 0..SLOTS {
        // SAFETY: the table has this size.
        unsafe { write(table + slot * 8, missing as *const c_void) };
    }
    for (place, function) in [(0x0, free as *const c_void)].iter().chain(functions) {
        // SAFETY: as above.
        unsafe { write(table + place, *function) };
    }
    table
}

/// An object of a class with these virtual functions. So many know it that nobody frees it.
pub fn object(size: usize, functions: &[(usize, *const c_void)]) -> usize {
    let object = zeros(size.max(0x20));
    // SAFETY: the memory is that large.
    unsafe {
        write(object, table(functions));
        write(object + 8, 1_000_000u32);
    }
    object
}

/// Functions that take the place of some of the game, and a list of them with their addresses.
macro_rules! stand_ins {
    ($list:ident: $($address:literal $name:ident($($argument:tt: $type:ty),*) $(-> $result:ty)? $body:block)*) => {
        $(extern "win64" fn $name($($argument: $type),*) $(-> $result)? $body)*

        pub fn $list() -> Vec<(usize, *const std::ffi::c_void)> {
            vec![$(($address, $name as *const std::ffi::c_void)),*]
        }
    };
}
pub(super) use stand_ins;

/// How many bytes of a function a stand-in replaces.
const START: usize = 16;

/// Functions of the game that are replaced for as long as this lives.
pub struct Patch(Vec<(usize, [u8; START])>);

impl Patch {
    pub fn new(game: &mut Game, functions: &[(usize, *const c_void)]) -> Self {
        // SAFETY: each is the start of a function, which has this many bytes with the gap behind it.
        let patch = Self(functions.iter().map(|(address, _)| (*address, unsafe { at(*address) })).collect());
        for (address, function) in functions {
            // SAFETY: the stand-ins take the arguments of the originals that they look at.
            unsafe { game.replace(*address, *function) };
        }
        patch
    }
}

impl Drop for Patch {
    fn drop(&mut self) {
        for (address, start) in self.0.iter().rev() {
            // SAFETY: as in `new`.
            unsafe { write(*address, *start) };
        }
    }
}

/// A text of the game's pool, as an address of what has it. It is never freed.
pub fn pooled(game: &Game, text: &str) -> usize {
    let holder = zeros(8);
    let text = CString::new(text).expect("no zeros");
    super::call!(game, 0x1_41b4_1d40, fn(usize, *const c_char) -> usize, holder, text.as_ptr());
    holder
}

/// The text of a `BSFixedString`.
pub fn text(holder: usize) -> String {
    // SAFETY: the game's function for that, which only reads.
    unsafe {
        let text: unsafe extern "win64" fn(usize) -> *const c_char = std::mem::transmute(0x1_41b4_1fe0_usize);
        CStr::from_ptr(text(holder)).to_string_lossy().into_owned()
    }
}

/// The same as a name.
pub fn name(holder: usize) -> Name {
    Name::new(&text(holder))
}
