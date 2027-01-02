//! What the game's functions for idles are given, and what they give back.

use std::{
    ffi::{CString, c_char, c_void},
    ptr,
};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, text},
    shading::Memory,
};

/// An address of something of the game.
pub type Address = usize;

/// Reads a field of an object of the game.
///
/// # Safety
///
/// There must be a `T` at this offset.
pub unsafe fn field<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { ptr::with_exposed_provenance::<T>(object + offset).read_unaligned() }
}

/// Writes a field of an object of the game.
///
/// # Safety
///
/// There must be a `T` at this offset.
pub unsafe fn set_field<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ptr::with_exposed_provenance_mut::<T>(object + offset).write_unaligned(value) };
}

/// A `BSFixedString`, which the game keeps for as long as somebody uses it. We never say that we do not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct Text(Address);

impl Text {
    /// Only for tests that have the game, and for stand-ins. The game takes each name away once that they give it.
    pub fn new(text: &str) -> Self {
        type Create = unsafe extern "win64" fn(*mut Text, *const c_char);
        let text = CString::new(text).unwrap();
        let mut name = Self(0);
        // SAFETY: the signature of the constructor.
        unsafe { function::<Create>(0x1_41b4_1d40)(&raw mut name, text.as_ptr()) };
        name
    }

    pub fn read(self) -> String {
        // SAFETY: the signature of `QString`, and the name is one that the game has made.
        unsafe {
            let letters =
                function::<unsafe extern "win64" fn(*const Self) -> *const u8>(0x1_41b4_1fe0)(&raw const self);
            if letters.is_null() { String::new() } else { text(letters) }
        }
    }
}

/// A `BSScrapArray`, which is an array with its heap before it.
#[repr(C)]
pub struct Scrap<T> {
    heap: Address,
    items: *const T,
    capacity: u32,
    _a: u32,
    length: u32,
    _b: u32,
}

impl<T: Copy> Scrap<T> {
    /// A list that the game only reads.
    pub fn of(items: &[T]) -> Self {
        let length = items.len().try_into().unwrap();
        Self { heap: 0, items: items.as_ptr(), capacity: length, _a: 0, length, _b: 0 }
    }

    /// An empty list, for the game to fill.
    pub const fn empty() -> Self {
        Self { heap: 0, items: ptr::null(), capacity: 0, _a: 0, length: 0, _b: 0 }
    }

    pub fn items(&self) -> &[T] {
        if self.length == 0 {
            return &[];
        }
        // SAFETY: either they come from `of`, or the game has put them there.
        unsafe { std::slice::from_raw_parts(self.items, self.length as usize) }
    }

    /// Puts items into a list for which the game has made enough room.
    ///
    /// # Safety
    ///
    /// The game must have made it, with room for all of them.
    pub unsafe fn fill(&mut self, items: &[T]) {
        assert!(items.len() <= self.capacity as usize, "no room");
        // SAFETY: the caller vouches for it.
        unsafe { ptr::copy_nonoverlapping(items.as_ptr(), self.items.cast_mut(), items.len()) };
        self.length = items.len().try_into().unwrap();
    }
}

/// Functions of the game that are replaced for as long as this is there. Others that run later get the originals.
pub struct Replaced(Vec<(Address, [u8; 16])>);

impl Replaced {
    /// Replaces the functions at these addresses.
    ///
    /// # Safety
    ///
    /// As for [`Game::replace`]. This has to go before the game is given to somebody else.
    pub unsafe fn new(game: &mut Game, functions: &[(Address, *const c_void)]) -> Self {
        // SAFETY: the caller vouches for the functions. Their code has at least as many bytes, or is followed by some.
        let starts = functions.iter().map(|&(address, _)| (address, unsafe { field(address, 0) })).collect();
        for &(address, function) in functions {
            // SAFETY: the caller vouches for it.
            unsafe { game.replace(address, function) };
        }
        Self(starts)
    }
}

impl Drop for Replaced {
    fn drop(&mut self) {
        for &(address, start) in &self.0 {
            // SAFETY: these bytes were there before, and the game does not run now.
            unsafe { set_field(address, 0, start) };
        }
    }
}

/// A function of the game for stand-ins, which do not have the game.
///
/// # Safety
///
/// As for [`Game::function`]. Only for what the game calls.
pub unsafe fn function<F: Copy>(address: Address) -> F {
    const { assert!(size_of::<F>() == size_of::<Address>(), "a function pointer") };
    // SAFETY: function pointers are addresses, and the caller vouches for the type.
    unsafe { std::mem::transmute_copy(&address) }
}

/// How many virtual functions our made-up objects have.
const FUNCTIONS: usize = 0x120;

/// A table of virtual functions that all do nothing and give 0, but for those that are given by their offsets.
pub fn functions(given: &[(usize, *const c_void)]) -> &'static [Address; FUNCTIONS] {
    extern "win64" fn nothing() -> usize {
        0
    }
    let mut functions = Box::new([nothing as *const () as Address; FUNCTIONS]);
    for &(offset, function) in given {
        functions[offset / 8] = function.expose_provenance();
    }
    Box::leak(functions)
}

/// Where a form has its type.
pub const KIND: usize = 0x1a;

/// An object of the game that is a form of this kind, with these virtual functions.
pub fn object(kind: u8, functions: &'static [Address; FUNCTIONS]) -> Box<Memory> {
    let mut object = Memory::new();
    object.set(0, functions);
    object.set(KIND, kind);
    object
}

/// What a made-up condition says: always the same for the same `seed` and `key`. About three of four are true.
pub fn is_true(seed: u32, key: u32) -> bool {
    Random::new(seed ^ key.wrapping_mul(0x9e37_79b9)).below(4) > 0
}

/// Some of these, in their order.
pub fn some<T: Copy>(random: &mut Random, all: &[T], one_of: u32) -> Vec<T> {
    all.iter().copied().filter(|_| random.below(one_of) == 0).collect()
}
