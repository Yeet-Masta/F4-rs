//! The buffers of the game for saves.

use std::{ffi::c_void, ptr};

use f4_oracle::game::Game;

use super::stage::Object;

/// Nothing about fights in saves has changed since this version.
pub const NEWEST: u8 = 24;

/// `BGSSaveGameBuffer`, with room for more than a test writes.
#[repr(C)]
pub struct Saving {
    functions: usize,
    data: *mut u8,
    size: u32,
    position: u32,
    form: [usize; 3],
    room: Box<[u8]>,
}

impl Saving {
    pub fn new() -> Self {
        const ROOM: usize = 0x4000;
        let mut room = vec![0; ROOM].into_boxed_slice();
        Self { functions: 0, data: room.as_mut_ptr(), size: ROOM as u32, position: 0, form: [0; 3], room }
    }

    pub fn written(&self) -> &[u8] {
        &self.room[..self.position as usize]
    }
}

/// `BGSLoadFormBuffer`.
#[repr(C)]
pub struct Loading<'a> {
    functions: *const [*const c_void; 8],
    data: *const u8,
    _a: [usize; 2],
    size: u32,
    pub position: u32,
    _form: [usize; 5],
    _data: &'a [u8],
}

struct Functions([*const c_void; 8]);

// SAFETY: these are only addresses of functions.
unsafe impl Sync for Functions {}

static FUNCTIONS: Functions = {
    extern "win64" fn version() -> u32 {
        NEWEST as u32
    }
    let mut functions = [ptr::null(); 8];
    functions[1] = version as *const c_void;
    Functions(functions)
};

impl<'a> Loading<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            functions: &raw const FUNCTIONS.0,
            data: data.as_ptr(),
            _a: [0; 2],
            size: data.len() as u32,
            position: 0,
            _form: [0; 5],
            _data: data,
        }
    }
}

/// Gives the game what it looks at while it writes numbers of forms: an object that says that nothing went wrong.
pub fn prepare(game: &Game) {
    const SAVE_FILE: usize = 0x1_45a7_35c8;
    static NOTHING: [u64; 0x100] = [0; 0x100];

    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<*const u64>(SAVE_FILE) = (&raw const NOTHING).cast() };
}

extern "win64" fn no_number() -> u32 {
    0
}

/// The functions that add a number to the list of the save and look for one. No number has a place there.
pub const NUMBERS: [(usize, *const c_void); 2] =
    [(0x1_40cd_b160, no_number as *const c_void), (0x1_40cd_b310, no_number as *const c_void)];

/// Empty lists of what was written or read, for one fighter and for a whole save. They have to stay while the game
/// writes or reads.
pub struct Lists(#[expect(dead_code, reason = "they only have to stay")] [Object; 2]);

impl Lists {
    pub fn new(game: &Game) -> Self {
        /// Where the end of each list in a hash table points to.
        const END: usize = 0x1_4378_9d2c;
        const SHARED: usize = 0x1_45a7_3640;
        const OWN: usize = 0x8e8;

        let mut lists = [Object::new(0x40), Object::new(0x40)];
        let [own, shared] = &mut lists;
        own.set(0x18, END);
        // This one has a table of functions in front.
        shared.set(8 + 0x18, END);
        // SAFETY: a variable of the thread and a pointer in the image.
        unsafe {
            *game.thread_local::<usize>(OWN) = own.address();
            *game.global::<usize>(SHARED) = shared.address();
        }
        Self(lists)
    }
}
