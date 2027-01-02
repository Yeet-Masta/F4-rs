//! What the game writes saves into, and reads them from.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, PoisonError},
};

use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_save::{FormNumbers, Reader, Writer};

use super::stage::Object;

/// The newest version of saves.
pub const NEWEST: u8 = 0x44;

/// The numbers of forms, which both sides share.
static NUMBERS: Mutex<Option<FormNumbers>> = Mutex::new(None);

/// Does something with the numbers of forms.
pub fn numbers<R>(action: impl FnOnce(&mut FormNumbers) -> R) -> R {
    action(NUMBERS.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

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
        const ROOM: usize = 0x2_0000;
        let mut room = vec![0; ROOM].into_boxed_slice();
        Self { functions: 0, data: room.as_mut_ptr(), size: ROOM as u32, position: 0, form: [0; 3], room }
    }

    /// Writes as the game does.
    pub fn push(&mut self, bytes: &[u8]) {
        let start = self.position as usize;
        self.room[start..][..bytes.len()].copy_from_slice(bytes);
        self.position += bytes.len() as u32;
    }

    /// Writes the number of a form.
    pub fn push_form(&mut self, id: FormId) {
        let code = numbers(|numbers| {
            let mut writer = Writer::new(numbers);
            writer.form(id);
            writer.finish()
        });
        self.push(&code);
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
    /// What the buffer for changed forms has beside that, and the version for the function that is asked for it.
    _form: [usize; 5],
    version: u32,
    all: &'a [u8],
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
            all: data,
        }
    }

    /// Reads as the game does.
    pub fn take<const N: usize>(&mut self) -> [u8; N] {
        let start = self.position as usize;
        self.position += N as u32;
        self.all[start..][..N].try_into().unwrap()
    }

    /// Reads the number of a form.
    pub fn take_form(&mut self) -> FormId {
        let code: [u8; 3] = self.take();
        numbers(|numbers| Reader::new(&code, numbers, NEWEST).form().unwrap())
    }
}

/// The game's list of what was written or read for one fighter.
pub struct Manager(#[expect(dead_code, reason = "they only have to stay")] [Object; 2]);

impl Manager {
    pub fn new(game: &Game) -> Self {
        /// Where the end of each list in a hash table points to.
        const END: usize = 0x1_4378_9d2c;
        const OWN: usize = 0x8e8;
        /// The manager of all saves, which the game asks whether it may write.
        const SAVES: usize = 0x1_45a7_35c8;

        let mut manager = Object::new(0x40);
        manager.set(0x18, END);
        let saves = Object::new(0x200);
        // SAFETY: a variable of the thread, and a pointer in the image.
        unsafe {
            *game.thread_local::<usize>(OWN) = manager.address();
            *game.global::<usize>(SAVES) = saves.address();
        }
        Self([manager, saves])
    }
}
