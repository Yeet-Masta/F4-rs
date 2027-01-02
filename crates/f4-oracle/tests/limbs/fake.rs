//! Objects that stand for actors, races and the like, where the game only asks them a few questions.

use std::{
    ffi::c_void,
    ops::{Deref, DerefMut},
};

use f4_oracle::{
    game::Game,
    shading::{Memory, nothing},
};

/// An object with virtual functions of ours. Those that are not given do nothing, with 0 as their result.
pub struct Fake {
    memory: Box<Memory>,
    /// The object has its address.
    _functions: Box<[*const c_void; 256]>,
}

impl Fake {
    /// An object that is otherwise all 0. The functions are given with their numbers.
    pub fn new(functions: &[(usize, *const c_void)]) -> Self {
        let mut table = Box::new([nothing as *const c_void; 256]);
        for &(number, function) in functions {
            table[number] = function;
        }
        let mut memory = Memory::new();
        memory.set(0, &raw const *table);
        Self { memory, _functions: table }
    }

    /// A reference whose form has the type of actors.
    pub fn actor(functions: &[(usize, *const c_void)]) -> Self {
        const FORM_TYPE: usize = 0x1a;
        const ACTOR: u8 = 0x41;
        /// How many refer to it. The game frees objects when none does any more.
        const COUNT: usize = 0x28;
        let mut actor = Self::new(functions);
        actor.set(FORM_TYPE, ACTOR);
        actor.set(COUNT, 0x200_u32);
        actor
    }
}

/// Runs `action` while the game calls these functions instead of its own at the addresses.
///
/// # Safety
///
/// As for [`Game::replace`].
pub unsafe fn with_replaced<R>(
    game: &mut Game,
    functions: &[(usize, *const c_void)],
    action: impl FnOnce(&Game) -> R,
) -> R {
    /// How much of a function is written over.
    const JUMP: usize = 12;
    /// Puts back what was there, also if `action` panics.
    struct Originals(Vec<(usize, [u8; JUMP])>);
    impl Drop for Originals {
        fn drop(&mut self) {
            for &(address, start) in &self.0 {
                // SAFETY: the image is writable, and no other thread runs its code.
                unsafe { (address as *mut [u8; JUMP]).write(start) };
            }
        }
    }
    // SAFETY: the caller vouches for the addresses of functions.
    let start = |address: usize| unsafe { (address as *const [u8; JUMP]).read() };
    let _originals = Originals(functions.iter().map(|&(address, _)| (address, start(address))).collect());
    for &(address, function) in functions {
        // SAFETY: the caller vouches for the signature.
        unsafe { game.replace(address, function) };
    }
    action(game)
}

impl Deref for Fake {
    type Target = Memory;

    fn deref(&self) -> &Memory {
        &self.memory
    }
}

impl DerefMut for Fake {
    fn deref_mut(&mut self) -> &mut Memory {
        &mut self.memory
    }
}
