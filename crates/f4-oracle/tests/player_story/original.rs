//! The player of the game: made by its own constructor, with the camera and its views, and with functions that stand in for
//! what lies outside of the player.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{LazyLock, Mutex, MutexGuard, PoisonError},
};

use f4_gameplay::player::SavedPlayer;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};

use crate::{devices, resting, senses};

/// The version of the layout that the last versions of the game write.
pub const LAYOUT: u8 = 68;

/// Where the player has what the test reads and writes.
mod place {
    pub const USERS: usize = 0x28;
    pub const EXTRA_DATA: usize = 0x100;
    pub const RACE: usize = 0x418;
    pub const NEAREST_TALK: usize = 0x9f8;
    pub const RUNNING_TALK: usize = 0xa00;
    pub const LIGHT: usize = 0xc38;
    pub const POWER_ARMOR: usize = 0xd90;
    pub const AMMO: usize = 0xd80;
    /// A byte of flags, and the one for the whole body.
    pub const SHOWS_BODY: usize = 0xdfe;
    pub const SHOWS_BODY_BIT: u8 = 1 << 4;
}

/// What the game gives to functions outside of the player, and gets from them.
#[derive(Default)]
struct Outside {
    /// Forms by their numbers, which are also their handles.
    forms: HashMap<u32, usize>,
    /// The person that the player is.
    person: usize,
    sex: u32,
    shows_body: bool,
    marker: ([f32; 3], u32),
    frequency: f32,
    was_modded: bool,
}

static OUTSIDE: LazyLock<Mutex<Outside>> = LazyLock::new(Mutex::default);

fn outside() -> MutexGuard<'static, Outside> {
    OUTSIDE.lock().unwrap_or_else(PoisonError::into_inner)
}

/// An object that stays until the process ends, as the game keeps addresses of it.
pub fn lasting() -> &'static mut Memory {
    Box::leak(Memory::new())
}

/// The methods of a made-up object.
pub struct FunctionTable;

impl FunctionTable {
    /// Makes a table with these methods, by their places. All others do nothing.
    pub fn leak(methods: &[(usize, *const c_void)]) -> usize {
        let mut table = vec![nothing as *const c_void; 0x200];
        for &(place, method) in methods {
            table[place] = method;
        }
        table.leak().as_ptr().addr()
    }
}

/// The form with a number. Any will do for the game here, as it only hands it on.
extern "win64" fn form(number: u32) -> usize {
    if number == 0 {
        return 0;
    }
    *outside().forms.entry(number).or_insert_with(|| {
        let form = lasting();
        form.set(0x14, number);
        // Enough that nobody lets go of the last one.
        form.set(place::USERS, 1_u32);
        form.address()
    })
}

/// The number of a form, or 0.
unsafe fn number_of(form: usize) -> u32 {
    // SAFETY: the callers pass what `form` gave.
    if form == 0 { 0 } else { unsafe { *((form + 0x14) as *const u32) } }
}

pub extern "win64" fn nothing() -> usize {
    0
}

/// What the game answers if it does not find a file.
extern "win64" fn not_found() -> u32 {
    3
}

pub extern "win64" fn itself(object: usize) -> usize {
    object
}

/// Reads the three bytes that stand for a form. Here they are its number.
unsafe extern "win64" fn read_number(buffer: *mut Memory, number: &mut u32) -> bool {
    // SAFETY: the buffer is that of `Original::load`.
    unsafe {
        let position = (*buffer).get::<u32>(0x24);
        let bytes = (*buffer).get::<*const u8>(0x08).add(position as usize).cast::<[u8; 3]>().read();
        (*buffer).set(0x24, position + 3);
        *number = u32::from_be_bytes([0, bytes[0], bytes[1], bytes[2]]);
    }
    true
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
            *((form + place::USERS) as *mut u32) = 2;
        }
        form != 0
    }
}

extern "win64" fn show_first_person(_tasks: usize, is_first_person: bool) {
    outside().shows_body = !is_first_person;
}

unsafe extern "win64" fn set_marker(position: *const [f32; 3], space: usize, _handle: usize, _path: usize) {
    // SAFETY: the game passes a place and a form.
    outside().marker = unsafe { (position.read(), number_of(space)) };
}

extern "win64" fn person(_actor: usize) -> usize {
    outside().person
}

extern "win64" fn sex(_person: usize) -> u32 {
    outside().sex
}

extern "win64" fn tune(frequency: f32, _: bool) {
    outside().frequency = frequency;
}

extern "win64" fn frequency() -> f32 {
    outside().frequency
}

/// Whether the radio is on, which waits for the next frame after loading.
extern "win64" fn radio_is_on() -> bool {
    // SAFETY: a byte of the game.
    unsafe { *(RADIO_WAITS as *const bool) }
}
pub const RADIO_WAITS: usize = 0x1_45ac_7baa;
/// What says that the light of the Pip-Boy goes on in the next frame.
pub const LIGHT_WAITS: usize = 0x1_45ac_7ba9;

extern "win64" fn has_mods(_: usize, _: bool) -> bool {
    outside().was_modded
}

/// A crime, by its kind and place.
extern "win64" fn crime(_: usize, kind: i8, place: u16) -> usize {
    let crime = lasting();
    crime.set(0x04, u32::from(kind.cast_unsigned()));
    crime.set(0x80, place);
    crime.address()
}

unsafe extern "win64" fn place_of_crime(_: usize, _kind: u32, crime: *const Memory) -> u16 {
    // SAFETY: crimes are from `crime`.
    unsafe { (*crime).get(0x80) }
}

/// A group of people who fight, which begins with its number.
extern "win64" fn combat_group(_: usize, number: u32) -> usize {
    let group = lasting();
    group.set(0x00, number);
    group.address()
}

/// A stage of a quest, which knows both.
extern "win64" fn stage(quest: usize, number: u16) -> usize {
    let stage = lasting();
    stage.set(0x00, quest);
    stage.set(0x80, number);
    stage.address()
}

unsafe extern "win64" fn entry(stage: *const Memory, number: u8) -> usize {
    let entry = lasting();
    entry.set(0x15, number);
    // SAFETY: stages are from `stage`.
    unsafe {
        entry.set(0x18, (*stage).get::<usize>(0x00));
        entry.set(0x80, (*stage).get::<u16>(0x80));
    }
    entry.address()
}

unsafe extern "win64" fn stage_of_entry(_quest: usize, entry: *const Memory) -> u16 {
    // SAFETY: entries are from `entry`.
    unsafe { (*entry).get(0x80) }
}

extern "win64" fn objective(quest: usize, number: u32) -> usize {
    let objective = lasting();
    objective.set(0x08, quest);
    objective.set(0x1c, number as u16);
    objective.address()
}

unsafe extern "win64" fn set_power_armor(player: *mut Memory, handle: *const u32) {
    // SAFETY: the game passes the player and a handle.
    unsafe { (*player).set(place::POWER_ARMOR, handle.read()) };
}

/// An empty list of things, whose layout is compared elsewhere.
unsafe extern "win64" fn read_nothing(_: usize, buffer: *mut Memory) {
    // SAFETY: the buffer is that of `Original::load`.
    unsafe {
        let position = (*buffer).get::<u32>(0x24);
        let count = (*buffer).get::<*const u8>(0x08).add(position as usize).cast::<u32>().read_unaligned();
        assert_eq!(count, 0, "only empty lists are expected");
        (*buffer).set(0x24, position + 4);
    }
}

unsafe extern "win64" fn write_nothing(_: usize, buffer: *mut Memory) {
    // SAFETY: the buffer is that of `Original::save`, which has enough room.
    unsafe {
        let position = (*buffer).get::<u32>(0x14);
        (*buffer).get::<*mut u8>(0x08).add(position as usize).cast::<u32>().write_unaligned(0);
        (*buffer).set(0x14, position + 4);
    }
}

/// Changes the view without beginning it, which would move the camera.
unsafe extern "win64" fn set_view(camera: *mut Memory, view: usize) {
    // SAFETY: the camera knows its view there, which lasts.
    unsafe { ((camera.addr() + 0x28) as *mut usize).write(view) };
}

/// The functions that are replaced: what they are for, and by what.
const STAND_INS: &[(usize, *const c_void)] = &[
    // What an actor does, which is not about the player alone: constructor, process, mover, loading and saving.
    (0x1_40d6_e9a0, itself as *const c_void),
    (0x1_40e3_4d00, nothing as *const c_void),
    (0x1_40d7_3dd0, nothing as *const c_void),
    (0x1_40d8_9690, itself as *const c_void),
    (0x1_40f0_3950, nothing as *const c_void),
    (0x1_40dc_24e0, nothing as *const c_void),
    (0x1_4047_f540, nothing as *const c_void),
    (0x1_40d9_f8b0, nothing as *const c_void),
    (0x1_40d9_efb0, nothing as *const c_void),
    (0x1_40d8_a1f0, nothing as *const c_void),
    // Events that the player and the camera wait for.
    (0x1_4043_6010, nothing as *const c_void),
    (0x1_4015_3d70, nothing as *const c_void),
    (0x1_405d_12a0, nothing as *const c_void),
    (0x1_40aa_5400, nothing as *const c_void),
    (0x1_40c1_b510, nothing as *const c_void),
    (0x1_41b2_0890, nothing as *const c_void),
    (0x1_41b2_0930, nothing as *const c_void),
    (0x1_40b9_7fe0, nothing as *const c_void),
    (0x1_40ac_3220, itself as *const c_void),
    (0x1_40a5_7220, itself as *const c_void),
    (0x1_40ef_1ec0, nothing as *const c_void),
    (0x1_40ef_1d10, nothing as *const c_void),
    (0x1_40de_9150, nothing as *const c_void),
    (0x1_41c9_1e10, nothing as *const c_void),
    // `ViewCaster::ViewCaster` and `PlayerCamera::SetCameraTarget`.
    (0x1_409d_e1f0, itself as *const c_void),
    (0x1_4124_d2f0, nothing as *const c_void),
    (0x1_4082_e930, set_view as *const c_void),
    // Forms, handles and casts.
    (0x1_4015_2c90, form as *const c_void),
    (0x1_4293_6c62, itself as *const c_void),
    (0x1_40d0_6bc0, read_number as *const c_void),
    (0x1_40cf_f4e0, write_number as *const c_void),
    (0x1_4000_a8a0, make_handle as *const c_void),
    (0x1_4002_29c0, make_handle as *const c_void),
    (0x1_4000_ab60, resolve_handle as *const c_void),
    (0x1_4002_3740, resolve_handle as *const c_void),
    // `BSModelDB::Demand`, as a view has a model.
    (0x1_41c8_df60, not_found as *const c_void),
    // `ExtraDataList::HasType`, which the camera asks for a mount.
    (0x1_4008_0710, nothing as *const c_void),
    // The person: `GetNPC`, `GetActorBase`, `GetSex`, and repairs of a face.
    (0x1_40da_4320, person as *const c_void),
    (0x1_40d7_02a0, person as *const c_void),
    (0x1_405a_2560, sex as *const c_void),
    (0x1_40d7_4610, sex as *const c_void),
    (0x1_405b_a2e0, nothing as *const c_void),
    (0x1_405b_a1b0, nothing as *const c_void),
    // The rest of the world.
    (0x1_40d5_d3f0, show_first_person as *const c_void),
    (0x1_40ec_6040, set_marker as *const c_void),
    (0x1_40ee_1170, nothing as *const c_void),
    (0x1_40ea_72f0, set_power_armor as *const c_void),
    (0x1_4028_b790, set_region_weather as *const c_void),
    (0x1_40cc_19d0, tune as *const c_void),
    (0x1_40cc_1a60, frequency as *const c_void),
    (0x1_40cc_1cf0, radio_is_on as *const c_void),
    (0x1_4011_7d00, has_mods as *const c_void),
    (0x1_40f0_b260, crime as *const c_void),
    (0x1_40f0_b210, place_of_crime as *const c_void),
    (0x1_4108_6e90, combat_group as *const c_void),
    (0x1_405d_7f80, stage as *const c_void),
    (0x1_405f_8f10, entry as *const c_void),
    (0x1_405d_6dc0, stage_of_entry as *const c_void),
    (0x1_405d_5fc0, objective as *const c_void),
    (0x1_403f_0400, read_nothing as *const c_void),
    (0x1_403f_0390, write_nothing as *const c_void),
];

unsafe extern "win64" fn set_region_weather(region: *mut Memory, weather: usize) {
    // SAFETY: regions are from `form`.
    unsafe { (*region).set(0x38, weather) };
}

/// The game with its player.
pub struct Original {
    pub game: MutexGuard<'static, Game>,
    pub player: &'static mut Memory,
}

impl Original {
    /// Makes a player as the game does when it starts.
    pub fn new() -> Self {
        /// `BSTSingletonSDMBase<PlayerRegionState>::pInstance`, and those of the manager of saves and of the player.
        const REGIONS: usize = 0x1_458d_3300;
        const SAVES: usize = 0x1_45a7_35c8;
        const PLAYER: usize = 0x1_45aa_4388;
        const CAMERA: usize = 0x1_458c_eb28;
        const CONSTRUCTOR: usize = 0x1_40e9_7440;
        /// `PlayerCamera::SetCameraRoot`, which makes the views.
        const MAKE_VIEWS: usize = 0x1_4124_8ee0;

        /// What the game keeps outside of the player and the camera: how the camera shakes, what a talk forbids, and
        /// how long a list for magic is.
        const SET_SHAKING: usize = 0x1_4082_e050;
        const DIALOGUE_LAYER: usize = 0x1_4374_d160;
        const NO_LAYER: u32 = 0x7fff_ffff;
        const CROSSHAIRS: usize = 0x1_4378_6528 + 0x10;

        let mut game = game();
        let all = [STAND_INS, devices::STAND_INS, resting::STAND_INS, senses::STAND_INS];
        for &(address, function) in all.into_iter().flatten() {
            // SAFETY: the signatures are those of the original. `nothing` and `itself` stand for functions whose result
            // is not used, or may be 0.
            unsafe { game.replace(address, function) };
        }
        let player = lasting();
        // SAFETY: the signatures are those of the original. All objects last, and nobody else uses the game.
        unsafe {
            for global in [REGIONS, SAVES] {
                game.global::<usize>(global).write(lasting().address());
            }
            game.global::<usize>(PLAYER).write(player.address());
            game.global::<usize>(CAMERA).write(0);
            for waits in [RADIO_WAITS, LIGHT_WAITS] {
                game.global::<bool>(waits).write(false);
            }
            // A player whom an earlier test loaded left these behind.
            game.function::<unsafe extern "win64" fn(f32, f32)>(SET_SHAKING)(0.0, 0.0);
            game.global::<u32>(DIALOGUE_LAYER).write(NO_LAYER);
            game.global::<u32>(CROSSHAIRS).write(0);
            type Construct = unsafe extern "win64" fn(*mut Memory) -> usize;
            game.with_actor_values(|| game.function::<Construct>(CONSTRUCTOR)(&raw mut *player));
            let camera = game.global::<usize>(CAMERA).read();
            type SetRoot = unsafe extern "win64" fn(usize, usize);
            game.function::<SetRoot>(MAKE_VIEWS)(camera, 0);
        }
        player.set(place::AMMO, lasting().address());
        player.set(place::EXTRA_DATA, lasting().address());
        *outside() = Outside { person: lasting().address(), ..Outside::default() };
        Self { game, player }
    }

    /// Writes the player as the game does, without what every actor has.
    pub fn save(&mut self) -> Vec<u8> {
        const SAVE: usize = 0x1_40ea_75b0;
        const CONSTRUCT_BUFFER: usize = 0x1_40d0_9300;
        let mut bytes = vec![0_u8; 1 << 20];
        let mut buffer = Memory::new();
        // SAFETY: the signatures are those of the original, and the buffer has enough room.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory) -> usize>(CONSTRUCT_BUFFER)(&raw mut *buffer);
            buffer.set(0x08, bytes.as_mut_ptr());
            buffer.set(0x10, bytes.len() as u32);
            type Save = unsafe extern "win64" fn(*mut Memory, *mut Memory);
            self.game.function::<Save>(SAVE)(&raw mut *self.player, &raw mut *buffer);
        }
        bytes.truncate(buffer.get::<u32>(0x14) as usize);
        bytes
    }

    /// Reads a player as the game does, and says how many bytes that took.
    ///
    /// `ours` has the same player. What loading leaves to others is taken from there, and `races` has the numbers of the
    /// former race and the one now, as the bytes have them.
    pub fn load(&mut self, bytes: &[u8], ours: &SavedPlayer, races: [u32; 2]) -> usize {
        const LOAD: usize = 0x1_40ea_9650;
        const CONSTRUCT_BUFFER: usize = 0x1_4012_3f00;
        /// Where a person has the race that they had before.
        const FORMER_RACE: usize = 0x268;

        {
            let former = form(races[0]);
            let mut outside = outside();
            // SAFETY: the person is as large as any object here.
            unsafe { ((outside.person + FORMER_RACE) as *mut usize).write(former) };
            outside.sex = ours.sex;
            outside.was_modded = ours.was_modded;
        }
        let mut buffer = Memory::new();
        // SAFETY: the signatures are those of the original, and the buffer stays until the end.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory)>(CONSTRUCT_BUFFER)(&raw mut *buffer);
            buffer.set(0x08, bytes.as_ptr());
            buffer.set(0x20, bytes.len() as u32);
            buffer.set(0x28 + 0x10, self.player.address());
            buffer.set(0x28 + 0x23, LAYOUT);
            type Load = unsafe extern "win64" fn(*mut Memory, *mut Memory);
            self.game.function::<Load>(LOAD)(&raw mut *self.player, &raw mut *buffer);
        }
        // What `InitLoadGame` does: these two are still numbers.
        for talk in [place::NEAREST_TALK, place::RUNNING_TALK] {
            self.player.set(talk, form(self.player.get(talk)));
        }
        self.player.set(place::RACE, form(races[1]));
        // SAFETY: a byte of the game.
        let light = unsafe { self.game.global::<u8>(LIGHT_WAITS).read() };
        self.player.set(place::LIGHT, u64::from(light));
        let flags = self.player.get::<u8>(place::SHOWS_BODY) & !place::SHOWS_BODY_BIT;
        let shows_body = if outside().shows_body { place::SHOWS_BODY_BIT } else { 0 };
        self.player.set(place::SHOWS_BODY, flags | shows_body);
        buffer.get::<u32>(0x24) as usize
    }

    /// Where the game was told that the player's marker is, and in which world or cell.
    pub fn marker(&self) -> ([f32; 3], u32) {
        outside().marker
    }
}
