//! References of the game, made up, with functions that find them.

use std::{ffi::c_void, sync::Mutex};

use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_world::{Reference, ReferenceKey, References};
use glam::Vec3;

use super::{
    player::Replaced,
    world::{Address, get, lock, memory, set},
};

/// Where a reference has its values. Those from `PASSAGE` on are only for the functions here.
mod place_of {
    pub const FLAGS: usize = 0x10;
    pub const TYPE: usize = 0x1a;
    pub const USERS: usize = 0x28;
    pub const KEYWORDS: usize = 0x50;
    pub const POSITION: usize = 0xd0;
    pub const PASSAGE: usize = 0x300;
    pub const MAP_DATA: usize = 0x308;
    pub const WORLD: usize = 0x310;
    pub const HAS_KEYWORD: usize = 0x318;
    pub const IS_DEAD: usize = 0x319;
    pub const FIGHTS: usize = 0x31a;
    pub const IS_RECON: usize = 0x31b;
    pub const HANDLE: usize = 0x31c;
}

/// All references of this test, by their handles, which count from 1.
static THINGS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// A reference for both.
#[derive(Clone, Copy, Debug)]
pub struct Thing {
    pub key: ReferenceKey,
    pub address: usize,
    pub handle: u32,
}

/// Makes references. Those of earlier tests are forgotten.
pub struct Things {
    references: References,
    table: Address,
    keywords: Address,
}

impl Things {
    pub fn new() -> Self {
        lock(&THINGS).clear();
        let (table, keywords) = (memory(0x800), memory(0x20));
        set(table, 0x3d8, shown_at as *const c_void);
        set(table, 0x600, is_dead as *const c_void);
        set(keywords, 0x8, has_keyword as *const c_void);
        Self { references: References::default(), table, keywords }
    }

    /// A reference at a place, which is no actor unless it gets the [type](Thing::become_actor).
    pub fn add(&mut self, position: Vec3) -> Thing {
        // The player has more than others.
        let address = memory(0x1000);
        let mut things = lock(&THINGS);
        things.push(address as usize);
        let handle = things.len() as u32;
        set(address, 0, self.table);
        set(address, place_of::KEYWORDS, self.keywords);
        set(address, place_of::HANDLE, handle);
        // So many that it is never let go.
        set(address, place_of::USERS, 0x100_u32);
        let key = self.references.add(Reference::object(FormId(handle))).unwrap();
        let thing = Thing { key, address: address as usize, handle };
        thing.move_to(position);
        thing
    }

    pub fn handle_of(&self, key: ReferenceKey) -> u32 {
        self.references.get(key).expect("nothing is taken away").id().0
    }
}

impl Thing {
    pub fn address(&self) -> Address {
        self.address as Address
    }

    pub fn move_to(&self, position: Vec3) {
        set(self.address(), place_of::POSITION, position.to_array());
    }

    pub fn become_actor(&self, is_dead: bool, is_unconscious: bool, fights: bool, is_recon: bool) {
        set(self.address(), place_of::TYPE, 0x41_u8);
        set(self.address(), 0x130, if is_unconscious { 3_u32 << 17 } else { 0 });
        set(self.address(), place_of::IS_DEAD, [is_dead, fights, is_recon]);
    }

    /// Gives it the one keyword that the game asks for.
    pub fn add_keyword(&self) {
        set(self.address(), place_of::HAS_KEYWORD, true);
    }

    pub fn become_passage(&self) {
        set(self.address(), place_of::PASSAGE, 1_usize);
    }

    /// Makes it a place on the map, with the number of its kind.
    pub fn become_place(&self, kind: u16, is_discovered: bool, is_hidden: bool) {
        let data = memory(0x20);
        set(data, 0x10, u8::from(is_discovered) << 1 | u8::from(is_hidden) << 2);
        set(data, 0x12, kind);
        set(self.address(), place_of::MAP_DATA, data);
    }

    pub fn set_world(&self, world: usize) {
        set(self.address(), place_of::WORLD, world);
    }

    pub fn disable(&self) {
        set(self.address(), place_of::FLAGS, 1_u32 << 11);
    }

    /// Nobody finds it any more.
    pub fn vanish(&self) {
        lock(&THINGS)[self.handle as usize - 1] = 0;
    }
}

/// `TESObjectREFR::GetDisplayLocation`
///
/// # Safety
///
/// Only for the game, as for the others here.
unsafe extern "win64" fn shown_at(thing: Address, result: *mut [f32; 3]) -> *mut [f32; 3] {
    let [x, y, z] = get::<[f32; 3]>(thing, place_of::POSITION);
    // SAFETY: the game has room for three numbers.
    unsafe { result.write([x + 1.0, y, z + 70.0]) };
    result
}

/// What [`shown_at`] says.
pub fn display(position: Vec3) -> Vec3 {
    position + Vec3::new(1.0, 0.0, 70.0)
}

extern "win64" fn is_dead(thing: Address, _: bool) -> bool {
    get(thing, place_of::IS_DEAD)
}

extern "win64" fn has_keyword(keywords: Address, _: usize, _: usize) -> bool {
    get(keywords, place_of::HAS_KEYWORD - place_of::KEYWORDS)
}

/// `BSPointerHandleManagerInterface::GetSmartPointer`
unsafe extern "win64" fn find(handle: *const u32, result: *mut usize) -> bool {
    // SAFETY: the game gives a handle and room for an address.
    let handle = unsafe { handle.read() };
    let found = handle.checked_sub(1).and_then(|index| lock(&THINGS).get(index as usize).copied()).unwrap_or(0);
    if found != 0 {
        let thing = found as Address;
        set(thing, place_of::USERS, get::<u32>(thing, place_of::USERS) + 1);
    }
    // SAFETY: as above.
    unsafe { result.write(found) };
    found != 0
}

/// `TESObjectREFR::GetHandle`, and `Actor::GetActorHandle`
unsafe extern "win64" fn handle_of(thing: Address, result: *mut u32) -> *mut u32 {
    // SAFETY: the game has room for a handle.
    unsafe { result.write(get(thing, place_of::HANDLE)) };
    result
}

extern "win64" fn passage(thing: Address) -> usize {
    get(thing, place_of::PASSAGE)
}

extern "win64" fn map_data(thing: Address) -> usize {
    get(thing, place_of::MAP_DATA)
}

extern "win64" fn world_of(thing: Address) -> usize {
    get(thing, place_of::WORLD)
}

extern "win64" fn fights(thing: Address, _: Address) -> bool {
    get(thing, place_of::FIGHTS)
}

extern "win64" fn is_recon(thing: Address) -> bool {
    get(thing, place_of::IS_RECON)
}

/// `TESObjectREFR::GetLocationOnActor`
extern "win64" fn location(thing: Address) -> Address {
    thing.wrapping_byte_add(place_of::POSITION)
}

/// Lets the game find these references, until this is dropped.
pub fn stand_ins(game: &mut Game) -> Replaced {
    // SAFETY: the signatures of the functions.
    unsafe {
        Replaced::new(
            game,
            [
                (0x1_4000_ab60, find as *const c_void),
                (0x1_4000_ac90, find as *const c_void),
                (0x1_4002_3740, find as *const c_void),
                (0x1_4002_3870, find as *const c_void),
                (0x1_4041_1410, handle_of as *const c_void),
                (0x1_40d8_9690, handle_of as *const c_void),
                (0x1_4047_fc20, passage as *const c_void),
                (0x1_4047_fcc0, map_data as *const c_void),
                (0x1_4040_f290, world_of as *const c_void),
                (0x1_40df_f960, fights as *const c_void),
                (0x1_40ca_5660, is_recon as *const c_void),
                (0x1_40d7_04e0, location as *const c_void),
            ],
        )
    }
}
