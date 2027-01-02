//! The buffers that the game saves into and loads from.

use std::ptr;

use f4_oracle::game::Game;

/// `BGSSaveGameBuffer`, with room for more than a test writes.
#[repr(C)]
pub struct Saving {
    functions: usize,
    data: *mut u8,
    size: u32,
    position: u32,
    /// What the buffer for changed forms has beside that.
    form: [usize; 3],
    room: Box<[u8]>,
}

impl Saving {
    pub fn new() -> Self {
        let mut room = vec![0; 0x4000].into_boxed_slice();
        Self { functions: 0, data: room.as_mut_ptr(), size: 0x4000, position: 0, form: [0; 3], room }
    }

    pub fn written(&self) -> &[u8] {
        &self.room[..self.position as usize]
    }
}

/// `BGSLoadFormBuffer`.
#[repr(C)]
pub struct Loading<'a> {
    functions: usize,
    data: *const u8,
    _a: [usize; 2],
    size: u32,
    pub position: u32,
    _form: [usize; 5],
    _data: &'a [u8],
}

impl<'a> Loading<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        let size = data.len() as u32;
        Self { functions: 0, data: data.as_ptr(), _a: [0; 2], size, position: 0, _form: [0; 5], _data: data }
    }
}

/// Gives the game what it looks at while it writes numbers of forms: an object that says that nothing went wrong.
pub fn prepare(game: &Game) {
    const SAVE_FILE: usize = 0x1_45a7_35c8;
    static NOTHING: [u64; 0x100] = [0; 0x100];

    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<*const u64>(SAVE_FILE) = ptr::from_ref(&NOTHING).cast() };
}
