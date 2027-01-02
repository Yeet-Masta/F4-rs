//! What the game writes saves to, and reads them from.

use std::ffi::c_void;

use f4_ai::{
    combat::controller::{Class, Loaded, Saved, Thing, Things},
    packages::places::Space,
};
use f4_formats::Result;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use proptest::test_runner::Config;
use slotmap::{Key, KeyData};

/// `BGSSaveGameBuffer`, with room for more than a test writes.
#[repr(C)]
pub struct Saving {
    functions: usize,
    data: *mut u8,
    size: u32,
    position: u32,
    room: Box<[u8]>,
}

impl Saving {
    pub fn new() -> Self {
        const ROOM: usize = 0x1000;
        let mut room = vec![0; ROOM].into_boxed_slice();
        Self { functions: 0, data: room.as_mut_ptr(), size: ROOM as u32, position: 0, room }
    }

    pub fn written(&self) -> Vec<u8> {
        self.room[..self.position as usize].to_vec()
    }
}

/// `BGSLoadGameBuffer`, for data of the newest version.
#[repr(C)]
pub struct Loading<'a> {
    functions: *const [*const c_void; 8],
    data: *const u8,
    _a: [usize; 2],
    size: u32,
    pub position: u32,
    _rest: [usize; 6],
    _data: &'a [u8],
}

struct Functions([*const c_void; 8]);

// SAFETY: these are only addresses of functions.
unsafe impl Sync for Functions {}

extern "win64" fn newest() -> u32 {
    NEWEST.into()
}

static FUNCTIONS: Functions = Functions([newest as *const c_void; 8]);

const NEWEST: u8 = 24;

impl<'a> Loading<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            functions: &raw const FUNCTIONS.0,
            data: data.as_ptr(),
            _a: [0; 2],
            size: data.len() as u32,
            position: 0,
            _rest: [0; 6],
            _data: data,
        }
    }
}

/// Gives the game what it looks at while it writes and reads numbers of forms: an object that says that nothing went
/// wrong, and that no number has a place in the list of the save.
pub fn prepare(game: &mut Game) {
    const SAVE_FILE: usize = 0x1_45a7_35c8;
    static NOTHING: [u64; 0x100] = [0; 0x100];

    extern "win64" fn no_number() -> u32 {
        0
    }

    // SAFETY: the game has a pointer there. The functions add a number to the list and look for one.
    unsafe {
        *game.global::<*const u64>(SAVE_FILE) = (&raw const NOTHING).cast();
        game.replace(0x1_40cd_b160, no_number as *const c_void);
        game.replace(0x1_40cd_b310, no_number as *const c_void);
    }
}

/// The number that the first one of [`stage`](super::stage) has.
pub const FIRST: u32 = 0x101;

/// People and things with the numbers that the game's have here: 0x101, 0x102 and so on.
pub struct Names;

impl Things for Names {
    fn id(&self, reference: ReferenceKey) -> FormId {
        FormId(FIRST + reference.data().as_ffi() as u32 - 1)
    }

    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        let index = id.0.checked_sub(FIRST).filter(|&index| index < 10)?;
        Some(KeyData::from_ffi(1 << 32 | u64::from(index + 1)).into())
    }

    fn actor(&self, id: FormId) -> Option<ActorKey> {
        self.reference(id).map(|reference| reference.data().into())
    }

    fn space(&self, _: FormId) -> Option<Space> {
        None
    }

    fn class(&self, _: Thing) -> Class {
        unreachable!("nothing here has things of a fight")
    }

    fn save(&self, _: Thing, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}

    fn create(&mut self, _: Class) -> Option<Thing> {
        None
    }

    fn load(&mut self, _: Thing, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        unreachable!("nothing here has things of a fight")
    }
}

/// The bytes of a form in a save. Numbers of the first plugin are written as they are, with a bit that says so.
pub fn form(id: u32) -> [u8; 3] {
    let [_, code @ ..] = if id == 0 { 0 } else { 0x40_0000 | id }.to_be_bytes();
    code
}

/// What something of ours writes.
pub fn our_save(save: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    save(&mut writer);
    writer.finish()
}

/// Lets something of ours read all of the data.
pub fn our_load(data: &[u8], load: impl FnOnce(&mut Reader<'_>) -> Result<()>) {
    let numbers = FormNumbers::default();
    let mut reader = Reader::new(data, &numbers, NEWEST);
    load(&mut reader).unwrap();
    reader.finish().unwrap();
}

/// Runs as many cases, or as many as `PROPTEST_CASES` says.
pub fn cases(count: u32) -> Config {
    let cases = std::env::var("PROPTEST_CASES").ok().and_then(|cases| cases.parse().ok()).unwrap_or(count);
    Config { failure_persistence: None, cases, ..Config::default() }
}
