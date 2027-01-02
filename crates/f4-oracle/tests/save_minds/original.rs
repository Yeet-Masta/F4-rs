//! What people think in the game: objects of its own, with functions that stand in for what lies outside of a mind.

use std::{
    collections::HashMap,
    ffi::c_void,
    mem,
    sync::{
        atomic::{AtomicU8, Ordering}, LazyLock, Mutex, MutexGuard, Once, PoisonError},
};

use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};

use crate::made_up::LAYOUT;

/// Forms by their numbers, which are also their handles.
static FORMS: LazyLock<Mutex<HashMap<u32, usize>>> = LazyLock::new(Mutex::default);

/// Whoever is loaded.
const SOMEBODY: u32 = 0x800;

/// What saves have in the number of a form of the first plugin.
const OF_FIRST_PLUGIN: u32 = 0x40_0000;

/// The first actor values of both lists that somebody remembers. Their numbers follow each other here.
pub const FIRST_VALUE: u32 = 0x200;
pub const FIRST_PERMANENT_VALUE: u32 = 0x400;

/// How many there are in each list.
pub const REMEMBERED_VALUES: u32 = 8;

/// How many others hold on to a form, and a number that never gets to 0.
const USERS: usize = 0x28;
const ENOUGH_USERS: u32 = 0x200;

/// An object that stays until the process ends, as the game keeps addresses of it.
pub fn lasting() -> &'static mut Memory {
    Box::leak(Memory::new())
}

/// The kind of form that all are which the game asks for from now on. A few functions look at it.
static KIND: AtomicU8 = AtomicU8::new(FormKind::Person as u8);

/// The kinds of forms that matter here, by their numbers in the original.
#[derive(Clone, Copy, Debug)]
pub enum FormKind {
    Person = 0x41,
    Idle = 0x51,
}

/// The form with a number. Any will do for the game here, as it only hands it on.
pub extern "win64" fn form(number: u32) -> usize {
    if number == 0 {
        return 0;
    }
    *FORMS.lock().unwrap_or_else(PoisonError::into_inner).entry(number).or_insert_with(|| {
        /// Where the functions of a form say whether it is a reference, by giving it back.
        const AS_REFERENCE: usize = 0x198 / 8;

        let form = lasting();
        form.set(0x14, number);
        form.set(0x00, functions_with(AS_REFERENCE, itself as *const c_void));
        form.set(0x1a, KIND.load(Ordering::Relaxed));
        form.set(PATHING_PART, functions_with(1, number_of_part as *const c_void));
        // Enough that nobody lets go of the last one.
        form.set(USERS, ENOUGH_USERS);
        // Where an actor value stands among those that are remembered, with and without what changes it for a while.
        for (place, first) in [(0x17c, FIRST_VALUE), (0x180, FIRST_PERMANENT_VALUE)] {
            form.set(place, number.wrapping_sub(OF_FIRST_PLUGIN | first) as i32);
        }
        form.address()
    })
}

/// Where an actor has the part that says its number to whoever finds paths, which is the second of its functions.
const PATHING_PART: usize = 0x128;

unsafe extern "win64" fn number_of_part(part: usize) -> u32 {
    // SAFETY: the game passes that part of a form of `form`.
    unsafe { number_of(part - PATHING_PART) }
}

/// A table of functions that do nothing, but for the one at `place`.
fn functions_with(place: usize, function: *const c_void) -> usize {
    let mut functions = vec![nothing as *const c_void; 0x40];
    functions[place] = function;
    functions.leak().as_ptr().addr()
}

/// `Actor::GetActorHandle`.
unsafe extern "win64" fn handle_of(actor: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: as for `make_handle`.
    unsafe { make_handle(handle, actor) }
}

/// The number of a form, or 0.
unsafe fn number_of(form: usize) -> u32 {
    // SAFETY: the callers pass what `form` gave.
    if form == 0 { 0 } else { unsafe { *((form + 0x14) as *const u32) } }
}

pub extern "win64" fn nothing() -> usize {
    0
}

pub extern "win64" fn itself(object: usize) -> usize {
    object
}

/// Reads the three bytes that stand for a form. Here they are its number.
unsafe extern "win64" fn read_number(buffer: *mut Memory, number: &mut u32) -> bool {
    // SAFETY: the buffer is that of `load`.
    unsafe {
        let position = (*buffer).get::<u32>(0x24);
        let bytes = (*buffer).get::<*const u8>(0x08).add(position as usize).cast::<[u8; 3]>().read();
        (*buffer).set(0x24, position + 3);
        *number = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
        // Whether a form is named at all.
        *number != 0
    }
}

unsafe extern "win64" fn write_number(bytes: *mut [u8; 3], number: u32) -> u32 {
    let [_, high, middle, low] = number.to_be_bytes();
    // SAFETY: the game passes a place for three bytes.
    unsafe { bytes.write([high, middle, low]) };
    0
}

unsafe extern "win64" fn make_handle(handle: *mut u32, form: usize) -> *mut u32 {
    // SAFETY: the game passes a place for a handle, and a form of ours.
    unsafe { handle.write(number_of(form)) };
    handle
}

unsafe extern "win64" fn resolve_handle(handle: *const u32, found: *mut usize) -> bool {
    // SAFETY: as above. The caller lets go of the form again.
    unsafe {
        let form = form(handle.read());
        found.write(form);
        if form != 0 {
            *((form + USERS) as *mut u32) = ENOUGH_USERS;
        }
        form != 0
    }
}

/// Skips `count` bytes of a buffer, and gives those in front of that.
unsafe fn take<T: Copy>(buffer: *mut Memory) -> T {
    // SAFETY: the buffer is that of `load`, and the callers read what is there.
    unsafe {
        let position = (*buffer).get::<u32>(0x24);
        (*buffer).set(0x24, position + size_of::<T>() as u32);
        (*buffer).get::<*const u8>(0x08).add(position as usize).cast::<T>().read_unaligned()
    }
}

/// Puts bytes into a buffer of `save`.
unsafe fn put<const N: usize>(buffer: *mut Memory, bytes: [u8; N]) {
    // SAFETY: the buffer is that of `save`, which has enough room.
    unsafe {
        let position = (*buffer).get::<u32>(0x14);
        (*buffer).get::<*mut u8>(0x08).add(position as usize).cast::<[u8; N]>().write(bytes);
        (*buffer).set(0x14, position + N as u32);
    }
}

/// Where the made-up instance of a thing has its stack.
const STACK: usize = 0x800;

/// Something that somebody has: the thing, and its instance, which only knows its stack here.
unsafe extern "win64" fn read_thing(thing: *mut [usize; 2], buffer: *mut Memory) {
    // SAFETY: the game passes a place for both, and the rest is as in `take`.
    unsafe {
        let mut number = 0;
        read_number(buffer, &mut number);
        let instance = lasting();
        instance.set(STACK, take::<u32>(buffer));
        *thing = [form(number), instance.address()];
    }
}

unsafe extern "win64" fn write_thing(thing: *const [usize; 2], buffer: *mut Memory) {
    // SAFETY: as above.
    unsafe {
        let [thing, instance] = *thing;
        let [_, number @ ..] = number_of(thing).to_be_bytes();
        put(buffer, number);
        put(buffer, ((instance + STACK) as *const [u8; 4]).read());
    }
}

/// Magic that works on somebody, of which tests have none: its own functions depend on records.
unsafe extern "win64" fn read_no_list(_: usize, buffer: *mut Memory) {
    // SAFETY: as in `take`.
    assert_eq!(unsafe { take::<u8>(buffer) }, 0, "only empty lists are expected");
}

unsafe extern "win64" fn write_no_list(_: usize, buffer: *mut Memory) {
    // SAFETY: as in `put`.
    unsafe { put(buffer, [0]) };
}

/// What the game puts aside until bodies are there. Here there never is a body, so there is only the layout and a 0.
unsafe extern "win64" fn read_no_body(_: usize, _kind: u32, buffer: *mut Memory, _: bool) {
    // SAFETY: as in `take`.
    assert_eq!(unsafe { take::<[u8; 2]>(buffer) }[1], 0, "no body is expected");
}

/// The attack of an event. It only has to know the event.
unsafe extern "win64" fn find_attack(_: usize, event: *const usize, attack: *mut usize) {
    /// `BSFixedString::QString`, and the constructor from a text.
    const TEXT: usize = 0x1_41b4_1fe0;
    const CONSTRUCT: usize = 0x1_41b4_1d40;
    /// Where an attack has its event.
    const EVENT: usize = 0x10;

    let found = lasting();
    // SAFETY: the game passes a text of its own and a place for the attack, and both functions have these signatures.
    unsafe {
        let text = mem::transmute::<usize, unsafe extern "win64" fn(*const usize) -> *const u8>(TEXT);
        let construct = mem::transmute::<usize, unsafe extern "win64" fn(usize, *const u8) -> usize>(CONSTRUCT);
        construct(found.address() + EVENT, text(event));
        attack.write(found.address());
    }
}

extern "win64" fn attack_map(_: usize) -> usize {
    lasting().address()
}

extern "win64" fn yes() -> usize {
    1
}

/// Who is loaded.
extern "win64" fn somebody(_: usize) -> usize {
    form(SOMEBODY)
}

extern "win64" fn remembered_value(place: u32) -> usize {
    form(OF_FIRST_PLUGIN | (FIRST_VALUE + place))
}

extern "win64" fn remembered_permanent_value(place: u32) -> usize {
    form(OF_FIRST_PLUGIN | (FIRST_PERMANENT_VALUE + place))
}

/// The helpers and what brings their work together, as the game made them while it loaded somebody.
static MADE: Mutex<[Vec<usize>; 2]> = Mutex::new([Vec::new(), Vec::new()]);
/// What makes them: two tables by name, and where each has the address of its places.
const MAKERS: [[usize; 2]; 2] = [[0x1_40f2_f950, 0x320], [0x1_4028_2470, 0x620]];

/// Stands for the search among those that somebody has: makes a new one, as the game does for somebody who lacks it.
unsafe fn make(list: usize, name: *const usize, found: *mut usize) -> bool {
    /// Where a table has its number of places. Each has a name, what makes the thing, and a link that is only 0 if it is
    /// free.
    const ROOM: usize = 0x0c;

    let [table, places] = MAKERS[list];
    // SAFETY: the function gives the table, which has as many places as it says. The makers have a function for it in
    // the second place, and things count their users behind their functions.
    unsafe {
        let table = mem::transmute::<usize, unsafe extern "win64" fn() -> usize>(table)();
        let room = ((table + ROOM) as *const u32).read() as usize;
        let places = ((table + places) as *const *const [usize; 3]).read();
        let maker = (0..room).map(|place| places.add(place).read()).find(|&[key, _, link]| link != 0 && key == *name);
        let Some([_, maker, _]) = maker else { return false };
        let functions = (maker as *const *const unsafe extern "win64" fn(usize) -> usize).read();
        let thing = functions.add(1).read()(maker);
        // One user is the caller, and another one keeps it.
        *((thing + 0x08) as *mut u32) += 0x200;
        found.write(thing);
        MADE.lock().unwrap_or_else(PoisonError::into_inner)[list].push(thing);
    }
    true
}

unsafe extern "win64" fn make_stage(_: usize, name: *const usize, found: *mut usize) -> bool {
    // SAFETY: the game passes a name and a place.
    unsafe { make(0, name, found) }
}

unsafe extern "win64" fn make_helper(_: usize, name: *const usize, found: *mut usize) -> bool {
    // SAFETY: as above.
    unsafe { make(1, name, found) }
}

/// The functions that are replaced: what they are for, and by what.
const STAND_INS: &[(usize, *const c_void)] = &[
    // Forms, handles and casts.
    (0x1_4015_2c90, form as *const c_void),
    (0x1_4293_6c62, itself as *const c_void),
    (0x1_40d0_6bc0, read_number as *const c_void),
    (0x1_40cf_f4e0, write_number as *const c_void),
    (0x1_4000_a8a0, make_handle as *const c_void),
    (0x1_4002_29c0, make_handle as *const c_void),
    (0x1_4000_ab60, resolve_handle as *const c_void),
    (0x1_4000_ac90, resolve_handle as *const c_void),
    (0x1_4002_3740, resolve_handle as *const c_void),
    (0x1_4002_3870, resolve_handle as *const c_void),
    (0x1_40d8_9690, handle_of as *const c_void),
    // `BGSObjectInstance::LoadGame` and `SaveGame`.
    (0x1_402f_8100, read_thing as *const c_void),
    (0x1_402f_80c0, write_thing as *const c_void),
    // `ActiveEffectList::Load` and `Save`.
    (0x1_40c6_ae50, read_no_list as *const c_void),
    (0x1_40c6_add0, write_no_list as *const c_void),
    // `BGSSaveLoadGame::QueueSubBuffer` and `AIProcess::SaveCharController`.
    (0x1_40cd_df50, read_no_body as *const c_void),
    (0x1_40e7_9f30, nothing as *const c_void),
    // `Actor::GetAttackDataMap` and `BGSAttackDataMap::FindAttackData`.
    (0x1_40df_f920, attack_map as *const c_void),
    (0x1_406a_4a30, find_attack as *const c_void),
    // `ActorValue::FromFullCacheIndex` and `FromPermanentCacheIndex`.
    (0x1_4069_b280, remembered_value as *const c_void),
    (0x1_4069_b310, remembered_permanent_value as *const c_void),
    // `MovementControllerNPC::ForceCurrentMovementType`, which changes the helpers that are about to be loaded.
    (0x1_40f2_aa30, nothing as *const c_void),
    // `BSPathingSolution::IsValid`, without which a path is forgotten, and `BSPathManager::BuildPath`.
    (0x1_4249_ca00, yes as *const c_void),
    (0x1_424a_4ab0, yes as *const c_void),
    // `Actor::CanWarpOnPathFailure`.
    (0x1_40d7_2760, yes as *const c_void),
    // `MovementControllerAI::GetMovementArbiter` and `GetMovementAgent`.
    (0x1_424e_e570, make_stage as *const c_void),
    (0x1_424e_e660, make_helper as *const c_void),
    // `BGSLoadFormData::GetActor`.
    (0x1_40d0_64c0, somebody as *const c_void),
];

/// What registers the classes of messages, requests, things of a fight and helpers when the game starts.
#[rustfmt::skip]
const REGISTRATIONS: &[usize] = &[
    0x1_429b_f540, 0x1_42a6_54c0, 0x1_42a6_56f0, 0x1_42a6_5930, 0x1_42a6_5a80, 0x1_42a6_5e50, 0x1_42a6_5f30,
    0x1_42a6_6010, 0x1_42a6_60e0, 0x1_42a6_61a0, 0x1_42a6_6260, 0x1_42a6_62b0, 0x1_42a6_6370, 0x1_42a6_63c0,
    0x1_42a6_6410, 0x1_42a6_6460, 0x1_42a6_64b0, 0x1_42a6_6500, 0x1_42a6_6550, 0x1_42a6_65a0, 0x1_42a6_65f0,
    0x1_42a7_1120, 0x1_42a7_11c0, 0x1_42a7_12e0, 0x1_42a7_1530, 0x1_42a7_2430, 0x1_42a7_24a0, 0x1_42a7_2590,
    0x1_42a7_25b0, 0x1_42a7_2a30, 0x1_42a7_34b0, 0x1_42a7_3730, 0x1_42a7_3910, 0x1_42a7_3930, 0x1_42a7_3950,
    0x1_42aa_e0c0, 0x1_42aa_e110, 0x1_42aa_f660, 0x1_42ab_7510, 0x1_42ab_7530, 0x1_42ab_7550, 0x1_42ab_7570,
    0x1_42ab_7590, 0x1_42ab_75b0, 0x1_42ab_75d0, 0x1_42ab_7ab0, 0x1_42ab_7ad0, 0x1_42ab_7af0, 0x1_42ab_7b10,
    0x1_42ab_7f60, 0x1_42ab_8080, 0x1_42ab_80a0, 0x1_42ab_80c0, 0x1_42ab_80e0, 0x1_42ab_8100, 0x1_42ab_8120,
    0x1_42ab_8f70, 0x1_42ab_9360, 0x1_42ab_9380, 0x1_42ab_93a0, 0x1_42ab_93c0, 0x1_42ab_93e0, 0x1_42ab_9400,
    0x1_42ab_9420, 0x1_42ab_a230, 0x1_42ab_a250, 0x1_42ab_a270, 0x1_42ab_a290, 0x1_42ab_a2b0, 0x1_42ab_a2d0,
    0x1_42ab_a2f0, 0x1_42ab_a310, 0x1_42ab_a330, 0x1_42ab_a350, 0x1_42ab_a370, 0x1_42ab_a390, 0x1_42ab_a3b0,
    0x1_42ab_a3d0, 0x1_42ab_a3f0, 0x1_42ab_a410, 0x1_42ab_aae0, 0x1_42ab_ac60, 0x1_42ab_ac80, 0x1_42ab_aca0,
    0x1_42ab_af20, 0x1_42ab_af40, 0x1_42ab_af60, 0x1_42ab_af80, 0x1_42ab_b1c0, 0x1_42ab_b1e0, 0x1_42ab_b200,
    0x1_42ab_b220, 0x1_42ab_c780, 0x1_42ab_cb70, 0x1_42ab_d480, 0x1_42ab_d7a0, 0x1_42ab_d840, 0x1_42ab_d8e0,
    0x1_42ab_da00, 0x1_42ab_dc90, 0x1_42ab_e740, 0x1_42ab_e980, 0x1_42ab_ea20, 0x1_42ab_eb40, 0x1_42ab_f720,
    0x1_42ab_f7c0, 0x1_42ab_fd60, 0x1_42ab_fd80, 0x1_42ab_fec0, 0x1_42ac_02e0, 0x1_42ac_07e0, 0x1_42ac_0850,
    0x1_42ac_08c0, 0x1_42ac_0930, 0x1_42ac_09a0, 0x1_42ac_0a90, 0x1_42ac_0ab0, 0x1_42ac_0c30, 0x1_42ac_0c60,
    0x1_42ac_0d00, 0x1_42ac_0e80, 0x1_42ac_0ea0, 0x1_42ac_0ec0, 0x1_42ac_0f40, 0x1_42ac_0fc0, 0x1_42ac_1040,
    0x1_42ac_10c0, 0x1_42ac_1140, 0x1_42ac_11c0, 0x1_42ac_1240, 0x1_42ac_12c0, 0x1_42ac_1340, 0x1_42ac_13c0,
    0x1_42ac_1440, 0x1_42ac_14c0, 0x1_42ac_1540, 0x1_42ac_15c0, 0x1_42ac_1640, 0x1_42ac_16c0, 0x1_42b3_8bc0,
    0x1_42b3_9030, 0x1_42b3_a010, 0x1_42b3_b920, 0x1_42b3_c400, 0x1_42b3_c4b0, 0x1_42b3_c500, 0x1_42b3_c550,
    0x1_42b3_c6b0, 0x1_42b3_c700, 0x1_42b3_c790, 0x1_42b3_faf0, 0x1_42b3_fb40, 0x1_42b3_fb90, 0x1_429b_e800,
    0x1_429b_ea20, 0x1_429b_ed50, 0x1_42aa_eae0, 0x1_42aa_ed20, 0x1_42aa_efe0, 0x1_42aa_f3f0, 0x1_42aa_f700,
    0x1_42aa_f970, 0x1_42aa_fee0, 0x1_42b3_9620, 0x1_42b3_a100, 0x1_42b3_a380, 0x1_42b3_a8f0, 0x1_42b3_ab10,
    0x1_42b3_ae40, 0x1_42b3_bcb0, 0x1_42b3_c960, 0x1_42b3_cc10, 0x1_42b3_cf80, 0x1_42b3_d1b0, 0x1_42b3_d680,
    0x1_42b3_d890, 0x1_42b3_df60, 0x1_42b3_e200, 0x1_42b3_e3c0, 0x1_42b3_e580, 0x1_42b3_e700, 0x1_42b3_e880,
    0x1_42b3_eb80, 0x1_42b3_ef00, 0x1_42b3_f0c0, 0x1_42b3_f280, 0x1_42b3_f4c0, 0x1_42b3_f6c0, 0x1_409c_2e90,
    0x1_4252_f780,
];

/// Where the game has its objects that know meshes, by number and by cell, and the functions of these.
const MESH_MAP: usize = 0x1_45a0_5f90;
const MESHES: usize = 0x1_458c_eb18;

/// A `BSNavmeshInfo`, which begins with its number.
extern "win64" fn mesh(_: usize, number: u32) -> usize {
    let info = lasting();
    info.set(0x00, number);
    info.address()
}

/// An object whose functions do nothing, but for the one at `place`.
fn object_with(place: usize, function: *const c_void) -> usize {
    let object = lasting();
    object.set(0x00, functions_with(place, function));
    object.address()
}

/// Tables of the game with what makes things, by class.
#[derive(Clone, Copy, Debug)]
pub enum Classes {
    /// What helpers of somebody who moves tell each other.
    Messages,
    /// What is asked of paths.
    Requests,
    /// Cells of places.
    Cells,
    /// Doors on paths.
    Doors,
    /// Which doors somebody can open.
    Locks,
    /// How fast somebody can be.
    Speeds,
    /// Paths.
    Paths,
    /// Things of a fight.
    Things,
}

/// The game with the objects that it saves.
pub struct Original {
    pub game: MutexGuard<'static, Game>,
}

impl Original {
    pub fn new() -> Self {
        /// The singletons of saving: the game and the manager.
        const SAVES: [usize; 2] = [0x1_45a7_3360, 0x1_45a7_35c8];

        /// How many actor values are remembered, as the game counts while it loads its records.
        const VALUE_COUNTS: [usize; 2] = [0x1_45a0_1634, 0x1_45a0_1638];

        let mut game = game();
        for &(address, function) in STAND_INS {
            // SAFETY: the signatures are those of the original. `nothing` and `itself` stand for functions whose result
            // is not used, or may be 0.
            unsafe { game.replace(address, function) };
        }
        for global in SAVES {
            // SAFETY: both are pointers, and the objects last.
            unsafe { game.global::<usize>(global).write(lasting().address()) };
        }
        for (global, object) in
            [(MESH_MAP, object_with(2, mesh as *const c_void)), (MESHES, object_with(1, nothing as *const c_void))]
        {
            // SAFETY: as above.
            unsafe { game.global::<usize>(global).write(object) };
        }
        static REGISTERED: Once = Once::new();
        REGISTERED.call_once(|| {
            for &register in REGISTRATIONS {
                // SAFETY: the game calls each of them once when it starts.
                unsafe { game.function::<unsafe extern "win64" fn()>(register)() };
            }
        });
        for count in VALUE_COUNTS {
            // SAFETY: both are numbers.
            unsafe { game.global::<u32>(count).write(REMEMBERED_VALUES) };
        }
        let original = Self { game };
        original.let_forms_be(FormKind::Person);
        original
    }

    /// The classes of which the game can make something, in the order of their numbers.
    pub fn classes(&self, classes: Classes) -> Vec<u32> {
        /// Where a table has its number of places. Each has a class, what makes the thing, and a link that is only 0 if
        /// it is free.
        const ROOM: usize = 0x0c;

        let (table, places): (usize, usize) = match classes {
            Classes::Messages => (0x1_40f2_f870, 0x620),
            Classes::Requests => (0x1_4028_a410, 0x620),
            Classes::Cells => (0x1_4077_7450, 0x620),
            Classes::Doors => (0x1_4077_9780, 0x620),
            Classes::Locks => (0x1_4077_afb0, 0x620),
            Classes::Speeds => (0x1_40f2_3f40, 0x620),
            Classes::Paths => (0x1_40f4_13a0, 0x620),
            Classes::Things => (0x1_4087_9650, 0x3020),
        };
        // SAFETY: the function gives the table, which has as many places as it says.
        let mut classes: Vec<_> = unsafe {
            let table = self.game.function::<unsafe extern "win64" fn() -> usize>(table)();
            let room = ((table + ROOM) as *const u32).read() as usize;
            let places = ((table + places) as *const *const [usize; 3]).read();
            (0..room)
                .map(|place| places.add(place).read())
                .filter(|[.., link]| *link != 0)
                .map(|[class, ..]| class as u32)
                .collect()
        };
        classes.sort_unstable();
        classes
    }

    /// Lets all forms be of one kind.
    pub fn let_forms_be(&self, kind: FormKind) {
        FORMS.lock().unwrap_or_else(PoisonError::into_inner).clear();
        KIND.store(kind as u8, Ordering::Relaxed);
    }

    /// Forgets which paths, requests and results were there before, as the game does for each person.
    fn forget_shared(&self) {
        /// Where the thread has them, and the constructors of the three maps.
        const SHARED: usize = 0x8d8;
        const MAPS: [usize; 3] = [0x1_40de_1450, 0x1_40de_1480, 0x1_40de_14b0];
        const SIZE: usize = 0x20;

        let maps = lasting().address();
        // SAFETY: each constructor fills one of the maps, which follow each other.
        unsafe {
            for (place, construct) in MAPS.into_iter().enumerate() {
                type Construct = unsafe extern "win64" fn(usize) -> usize;
                self.game.function::<Construct>(construct)(maps + place * SIZE);
            }
            self.game.thread_local::<usize>(SHARED).write(maps);
        }

        // Things of a fight that only one person can have, and those that several can have. The second list stands behind
        // a table of functions.
        const OWN_THINGS: usize = 0x8e8;
        const SHARED_THINGS: usize = 0x1_45a7_3640;
        /// Where the end of each list in a hash table points to, and where that is in a table.
        const END: usize = 0x1_4378_9d2c;
        const PLACE_OF_END: usize = 0x18;
        let (own, shared) = (lasting(), lasting());
        own.set(PLACE_OF_END, END);
        shared.set(8 + PLACE_OF_END, END);
        // SAFETY: a variable of the thread and a pointer of the game. Both objects last.
        unsafe {
            self.game.thread_local::<usize>(OWN_THINGS).write(own.address());
            self.game.global::<usize>(SHARED_THINGS).write(shared.address());
        }
    }

    /// Lets `save` write something into a buffer of the game.
    pub fn save(&self, save: impl FnOnce(&Game, &mut Memory)) -> Vec<u8> {
        const CONSTRUCT: usize = 0x1_40d0_9300;
        /// Where the buffer has the layout, for parts that say it again.
        const VERSION: usize = 0x20;

        self.forget_shared();
        let mut bytes = vec![0_u8; 1 << 20];
        let mut buffer = Memory::new();
        // SAFETY: the constructor of `BGSSaveFormBuffer` fills an object that is large enough.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory) -> usize>(CONSTRUCT)(&raw mut *buffer) };
        buffer.set(0x08, bytes.as_mut_ptr());
        buffer.set(0x10, bytes.len() as u32);
        buffer.set(VERSION, LAYOUT);
        save(&self.game, &mut buffer);
        bytes.truncate(buffer.get::<u32>(0x14) as usize);
        bytes
    }

    /// Lets `load` read something from a buffer of the game, which it has to read to the end.
    pub fn load(&self, bytes: &[u8], load: impl FnOnce(&Game, &mut Memory)) {
        const CONSTRUCT: usize = 0x1_4012_3f00;
        self.forget_shared();
        let mut buffer = Memory::new();
        // SAFETY: the constructor of `BGSLoadFormBuffer` fills an object that is large enough.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(CONSTRUCT)(&raw mut *buffer) };
        buffer.set(0x08, bytes.as_ptr());
        buffer.set(0x20, bytes.len() as u32);
        buffer.set(0x28 + 0x10, form(SOMEBODY));
        buffer.set(0x28 + 0x23, LAYOUT);
        load(&self.game, &mut buffer);
        assert_eq!(buffer.get::<u32>(0x24) as usize, bytes.len(), "the game reads another length");
    }
}

/// What somebody thinks: an `AIProcess`, with as much as its level has.
pub struct Process(&'static mut Memory);

impl Process {
    /// Makes one whose level is a number of saves.
    pub fn new(original: &Original, level: i32) -> Self {
        const CONSTRUCT: usize = 0x1_40e2_8120;
        let process = lasting();
        // SAFETY: the constructor of `AIProcess` fills an object that is large enough.
        unsafe { original.game.function::<unsafe extern "win64" fn(*mut Memory) -> usize>(CONSTRUCT)(process) };
        // From what is there for the lowest level on. All of them are fine if they are 0 at first.
        for part in 0..3 - level {
            process.set(part as usize * 8, lasting().address());
        }
        Self(process)
    }

    pub fn load(&mut self, original: &Original, bytes: &[u8]) {
        const LOAD: usize = 0x1_40e3_f8b0;
        original.load(bytes, |game, buffer| {
            // SAFETY: the signature is that of the original. The actor is only handed on.
            unsafe {
                type Load = unsafe extern "win64" fn(*mut Memory, usize, *mut Memory);
                game.function::<Load>(LOAD)(self.0, form(SOMEBODY), buffer);
            }
        });
    }

    pub fn save(&mut self, original: &Original) -> Vec<u8> {
        const SAVE: usize = 0x1_40e3_d1c0;
        original.save(|game, buffer| {
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(*mut Memory, *mut Memory)>(SAVE)(self.0, buffer) };
        })
    }
}

/// How somebody moves: a `MovementControllerNPC`.
pub struct Mover(&'static mut Memory);

impl Mover {
    pub fn new(original: &Original) -> Self {
        const CONSTRUCT: usize = 0x1_40f2_7500;
        let mover = lasting();
        // SAFETY: the constructor fills an object that is large enough, and only keeps the actor.
        unsafe {
            type Construct = unsafe extern "win64" fn(*mut Memory, usize) -> usize;
            original.game.function::<Construct>(CONSTRUCT)(mover, form(SOMEBODY));
        }
        Self(mover)
    }

    pub fn load(&mut self, original: &Original, bytes: &[u8]) {
        const LOAD: usize = 0x1_40f2_9510;
        /// Where somebody has both lists: how much room there is, the address, and the length. The highest bit of the
        /// room says that the things are in place of the address.
        const LISTS: [[usize; 3]; 2] = [[0x10, 0x18, 0x28], [0x30, 0x38, 0x40]];
        original.load(bytes, |game, buffer| {
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(*mut Memory, *mut Memory)>(LOAD)(self.0, buffer) };
        });
        let made = mem::take(&mut *MADE.lock().unwrap_or_else(PoisonError::into_inner));
        for (things, [room, address, length]) in made.into_iter().zip(LISTS) {
            self.0.set(room, things.len() as u32);
            self.0.set(length, things.len() as u32);
            self.0.set(address, things.leak().as_ptr());
        }
    }

    pub fn save(&mut self, original: &Original) -> Vec<u8> {
        const SAVE: usize = 0x1_40f2_8eb0;
        original.save(|game, buffer| {
            // SAFETY: as above.
            unsafe { game.function::<unsafe extern "win64" fn(*mut Memory, *mut Memory)>(SAVE)(self.0, buffer) };
        })
    }
}
