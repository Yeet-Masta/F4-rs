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

/// The constructor of a `BSFixedString`.
pub type CreateText = unsafe extern "win64" fn(*mut Text, *const c_char);

/// A `BSFixedString`, which the game keeps for as long as somebody uses it. We never say that we do not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(transparent)]
pub struct Text(Address);

impl Text {
    pub fn new(game: &Game, text: &str) -> Self {
        // SAFETY: the signature of its constructor.
        Self::with(unsafe { game.function(0x1_41b4_1d40) }, text)
    }

    /// The same for stand-ins, which do not have the game. The game takes each name away once that they give it.
    pub fn with(create: CreateText, text: &str) -> Self {
        let text = CString::new(text).unwrap();
        let mut name = Self(0);
        // SAFETY: the signature of the constructor.
        unsafe { create(&raw mut name, text.as_ptr()) };
        name
    }

    pub fn read(self, game: &Game) -> String {
        // SAFETY: the signature of `QString`, and the name is one that the game has made.
        unsafe {
            let letters: unsafe extern "win64" fn(*const Self) -> *const u8 = game.function(0x1_41b4_1fe0);
            let letters = letters(&raw const self);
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
