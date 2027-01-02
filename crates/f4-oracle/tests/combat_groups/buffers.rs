//! What the game writes saves to and reads them from.

use std::{ffi::c_void, ptr};

use f4_oracle::game::Game;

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
        const ROOM: usize = 0x1_0000;
        let mut room = vec![0; ROOM].into_boxed_slice();
        Self { functions: 0, data: room.as_mut_ptr(), size: ROOM as u32, position: 0, form: [0; 3], room }
    }

    /// Writes as the game does.
    pub fn push(&mut self, bytes: &[u8]) {
        let start = self.position as usize;
        self.room[start..][..bytes.len()].copy_from_slice(bytes);
        self.position += bytes.len() as u32;
    }

    pub fn written(&self) -> &[u8] {
        &self.room[..self.position as usize]
    }
}

/// `BGSLoadFormBuffer`, for data of one version.
#[repr(C)]
pub struct Loading<'a> {
    functions: *const [*const c_void; 8],
    data: *const u8,
    _a: [usize; 2],
    size: u32,
    pub position: u32,
    _form: [usize; 5],
    version: u32,
    _data: &'a [u8],
}

extern "win64" fn version(buffer: &Loading<'_>) -> u32 {
    buffer.version
}

struct Functions([*const c_void; 8]);

// SAFETY: these are only addresses of functions.
unsafe impl Sync for Functions {}

static FUNCTIONS: Functions = {
    let mut functions = [ptr::null(); 8];
    functions[1] = version as *const c_void;
    Functions(functions)
};

impl<'a> Loading<'a> {
    pub fn new(data: &'a [u8], version: u8) -> Self {
        Self {
            functions: &raw const FUNCTIONS.0,
            data: data.as_ptr(),
            _a: [0; 2],
            size: data.len() as u32,
            position: 0,
            _form: [0; 5],
            version: version.into(),
            _data: data,
        }
    }

    /// Reads as the game does.
    pub fn take<const N: usize>(&mut self) -> [u8; N] {
        let start = self.position as usize;
        self.position += N as u32;
        self._data[start..][..N].try_into().unwrap()
    }
}

/// Gives the game what it looks at while it writes and reads numbers of forms: an object that says that nothing went
/// wrong, and that no number has a place in the list of the save. Also its tables of shapes.
pub fn prepare(game: &mut Game) {
    const SAVE_FILE: usize = 0x1_45a7_35c8;
    static NOTHING: [u64; 0x100] = [0; 0x100];

    extern "win64" fn no_number() -> u32 {
        0
    }

    const SHAPES: usize = 0x1_45a5_cf50;
    // SAFETY: `CombatMathUtilities::Init`, which the game calls once. The pointer is its table.
    unsafe {
        if *game.global::<usize>(SHAPES) == 0 {
            game.function::<unsafe extern "win64" fn()>(0x1_408c_a090)();
        }
    }

    // SAFETY: the game has a pointer there. The functions add a number to the list and look for one.
    unsafe {
        *game.global::<*const u64>(SAVE_FILE) = (&raw const NOTHING).cast();
        game.replace(0x1_40cd_b160, no_number as *const c_void);
        game.replace(0x1_40cd_b310, no_number as *const c_void);
    }
}
