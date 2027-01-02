//! People that the game's functions take for actors. Only what detection looks at is in them.

use std::{collections::HashMap, ffi::c_void, ptr};

use f4_core::settings::{Settings, Value};
use f4_oracle::game::Game;
use f4_world::time::Clock;
use glam::Vec3;

/// Memory for an object of the game, by offset. It stays where it is until it is dropped.
pub struct Object {
    words: Box<[u128]>,
}

impl Object {
    /// One with so many bytes, all 0.
    pub fn new(size: usize) -> Self {
        Self { words: vec![0; size.div_ceil(16)].into() }
    }

    /// Puts something at an offset.
    pub fn set<T: Copy>(&mut self, offset: usize, value: T) {
        assert!(offset + size_of::<T>() <= size_of_val(&*self.words));
        // SAFETY: it lies within the memory.
        unsafe { self.words.as_mut_ptr().byte_add(offset).cast::<T>().write_unaligned(value) };
    }

    /// What is at an offset.
    pub fn get<T: Copy>(&self, offset: usize) -> T {
        assert!(offset + size_of::<T>() <= size_of_val(&*self.words));
        // SAFETY: it lies within the memory, and tests only ask for numbers.
        unsafe { self.words.as_ptr().byte_add(offset).cast::<T>().read_unaligned() }
    }

    /// Its address.
    pub fn address(&self) -> usize {
        self.words.as_ptr().expose_provenance()
    }
}

/// Number of the virtual functions that an actor has, or more.
const FUNCTIONS: usize = 0x140;

/// Where the game keeps the objects that handles mean.
const HANDLES: usize = 0x1_438c_d030;
const IN_USE: u32 = 1 << 26;
const HAS_HANDLE: u32 = 1 << 10;

/// Offsets in an actor.
pub mod offset {
    /// Flags of the form. See [`DISABLED`](super::DISABLED).
    pub const FORM_FLAGS: usize = 0x10;
    /// The number.
    pub const FORM_ID: usize = 0x14;
    /// What keeps the object alive, and its handle.
    pub const REFERENCES: usize = 0x28;
    /// Where they stand.
    pub const LOCATION: usize = 0xd0;
    /// Their AI process.
    pub const PROCESS: usize = 0x300;
    /// In the part of the process for those who are near: the listener that they have for themselves.
    pub const OWN_LISTENER: usize = 0x4c0;
}

/// Says in the flags of a form that it is turned off.
pub const DISABLED: u32 = 1 << 11;

/// Somebody, with the parts of their AI process that are there for those near the player.
pub struct Actor {
    /// The actor.
    pub actor: Object,
    /// Their process.
    pub process: Object,
    /// Its part for those who are not far away.
    pub middle_high: Object,
    /// Its part for those who are near.
    pub high: Object,
    /// Their virtual functions. One that is missing ends the process with a message that has the caller.
    pub functions: Box<[*const c_void; FUNCTIONS]>,
    index: u32,
}

impl Actor {
    /// Somebody with a handle. `index` must not be 0, nor that of anybody else who is there.
    pub fn new(game: &Game, index: u32) -> Self {
        let mut this = Self {
            actor: Object::new(0xe10),
            process: Object::new(0xe8),
            middle_high: Object::new(0x4c0),
            high: Object::new(0x5a0),
            functions: Box::new([ptr::null(); FUNCTIONS]),
            index,
        };
        this.actor.set(0, this.functions.as_ptr());
        this.actor.set(offset::FORM_ID, 0x100 + index);
        // So many others hold on to them that the game never deletes them.
        this.actor.set(offset::REFERENCES, index << 11 | HAS_HANDLE | 500);
        this.actor.set(offset::PROCESS, this.process.address());
        this.process.set(8, this.middle_high.address());
        this.process.set(0x10, this.high.address());
        // SAFETY: the entry of a handle that nobody else uses.
        unsafe { this.entry(game).write((IN_USE, this.actor.address() + 0x20)) };
        this
    }

    /// Where they stand.
    pub fn place(&mut self, place: Vec3) {
        self.actor.set(offset::LOCATION, place.to_array());
    }

    /// Their handle.
    pub fn handle(&self) -> u32 {
        self.index
    }

    /// Their address.
    pub fn address(&self) -> usize {
        self.actor.address()
    }

    /// Makes their handle mean nobody.
    pub fn vanish(&mut self, game: &Game) {
        // SAFETY: as in `new`.
        unsafe { (*self.entry(game)).0 = 0 };
    }

    fn entry(&self, game: &Game) -> *mut (u32, usize) {
        game.global::<(u32, usize)>(HANDLES + self.index as usize * 16)
    }
}

/// Sets the time of the game's AI, and gives ours with the same.
pub fn set_time(game: &Game, seconds: f32) -> Clock {
    const TIME: usize = 0x1_45ac_7a08;

    // SAFETY: a number in the image.
    unsafe { *game.global::<f32>(TIME) = seconds };
    let mut clock = Clock::default();
    clock.advance(seconds);
    clock
}

/// Runs `action` while the game calls other functions instead of its own.
///
/// # Safety
///
/// As for [`Game::with_replaced`].
pub unsafe fn replaced<R>(game: &mut Game, functions: &[(usize, *const c_void)], action: impl FnOnce() -> R) -> R {
    /// Puts the start of each function back, also if `action` panics.
    struct Originals(Vec<(*mut [u8; START], [u8; START])>);
    /// More bytes than are replaced.
    const START: usize = 16;

    impl Drop for Originals {
        fn drop(&mut self) {
            for &(address, start) in self.0.iter().rev() {
                // SAFETY: the image is writable, and no other thread runs its code.
                unsafe { address.write(start) };
            }
        }
    }

    let mut originals = Originals(Vec::new());
    for &(address, function) in functions {
        let start = game.global::<[u8; START]>(address);
        // SAFETY: the caller vouches for both functions.
        unsafe {
            originals.0.push((start, start.read()));
            game.replace(address, function);
        }
    }
    action()
}

/// The player, whom the game finds in two places.
pub fn set_player(game: &Game, player: usize) {
    // SAFETY: pointers in the image.
    unsafe {
        *game.global::<usize>(0x1_459d_6fd0) = player;
        *game.global::<usize>(0x1_45aa_4388) = player;
    }
}

/// Groups of settings that the game has the same values of, also if some names are in more than one of them.
#[derive(Default)]
pub struct Shared(HashMap<String, u32>);

impl Shared {
    /// Gives a group and the game other values. Call it for all groups first.
    pub fn vary<T: Settings>(&mut self, game: &Game, seed: u32) -> T {
        let mut group: T = game.settings(seed);
        group.visit(&mut |_, name, value| {
            let bits = match value {
                Value::Bool(value) => u32::from(*value),
                Value::Integer(value) => *value as u32,
                Value::Unsigned(value) => *value,
                Value::Float(value) => value.to_bits(),
            };
            self.0.insert(name.to_owned(), bits);
        });
        group
    }

    /// Gives a group the values that a later one has left in the game.
    pub fn adjust<T: Settings>(&self, group: &mut T) {
        group.visit(&mut |_, name, value| {
            let bits = self.0[name];
            match value {
                Value::Bool(value) => *value = bits != 0,
                Value::Integer(value) => *value = bits as i32,
                Value::Unsigned(value) => *value = bits,
                Value::Float(value) => *value = f32::from_bits(bits),
            }
        });
    }
}
