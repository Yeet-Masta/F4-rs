//! What saves have of a fight: bytes that the game writes are read by ours, and the other way around.

use std::{ffi::c_void, ptr};

use f4_ai::{
    combat::{
        controller::{Class, Loaded, Saved, Thing, Things},
        state::State,
    },
    packages::places::Space,
};
use f4_formats::Result;
use f4_forms::{FormId, Link};
use f4_oracle::game::Game;
use f4_save::{FormNumbers, Reader, Writer};
use f4_world::{ActorKey, ReferenceKey, time::Clock};
use slotmap::{Key, KeyData};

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
        const ROOM: usize = 0x4000;
        let mut room = vec![0; ROOM].into_boxed_slice();
        Self { functions: 0, data: room.as_mut_ptr(), size: ROOM as u32, position: 0, form: [0; 3], room }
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

/// The number of the first thing in the world.
pub const FIRST: u32 = 0x101;
/// Rooms have numbers from here on.
pub const ROOMS: u32 = 0x200;

/// People and things with the numbers that the game's have here: 0x101, 0x102 and so on. There are ten.
#[derive(Default)]
pub struct Names {
    /// What was written or made for the things of a fight.
    pub made: Vec<Thing>,
}

fn by_id(id: FormId) -> Option<KeyData> {
    let index = id.0.checked_sub(FIRST).filter(|&index| index < 10)?;
    Some(KeyData::from_ffi(1 << 32 | u64::from(index + 1)))
}

impl Things for Names {
    fn id(&self, reference: ReferenceKey) -> FormId {
        FormId(FIRST + reference.data().as_ffi() as u32 - 1)
    }

    fn reference(&self, id: FormId) -> Option<ReferenceKey> {
        by_id(id).map(ReferenceKey::from)
    }

    fn actor(&self, id: FormId) -> Option<ActorKey> {
        by_id(id).map(ActorKey::from)
    }

    fn space(&self, id: FormId) -> Option<Space> {
        (id.0 >= ROOMS).then(|| Space::Room(Link::new(id)))
    }

    fn class(&self, _: Thing) -> Class {
        Class::named("CombatSuppressiveFireBehavior")
    }

    fn save(&self, _: Thing, _: &mut Saved, _: Clock, _: &mut Writer<'_>) {}

    fn create(&mut self, _: Class) -> Option<Thing> {
        None
    }

    fn load(&mut self, _: Thing, _: &mut Loaded, _: Clock, _: &mut Reader<'_>) -> Result<()> {
        Ok(())
    }
}

/// The bytes that we write for the state of a fight.
pub fn saved_state(state: &State, clock: Clock) -> Vec<u8> {
    let mut forms = FormNumbers::default();
    let mut writer = Writer::new(&mut forms);
    state.save(&Names::default(), clock, &mut writer);
    writer.finish()
}
