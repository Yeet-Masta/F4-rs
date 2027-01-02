//! Saves: what the game writes and reads of the same people.
//!
//! Ways, the use of an object and strolls are only numbers here, which both sides write in the same way. What they are
//! in real saves belongs to others.

use std::{cell::Cell as Shared, ffi::c_void};

use f4_ai::packages::{places::Area, tree::live::saves::Keepsakes};
use f4_formats::Result;
use f4_forms::{FormId, Link};
use f4_oracle::game::Game;
use f4_save::{FormNumbers, Reader, Writer};

use super::{
    original::{self, Object, get, put, room, usage},
    world::{FIRST_ID, ME, OUTDOORS, ROOMS, WORLDS, World},
};

/// What a save has for no way.
const NO_PATH: u32 = u32::MAX;

impl Keepsakes for World {
    type Path = u32;
    type Use = Option<u32>;
    type Stroll = ();

    fn now(&self) -> f32 {
        self.now
    }
    fn has_input(&self, number: u8) -> bool {
        self.has_input && number == 0
    }
    fn save_path(&self, path: Option<&u32>, writer: &mut Writer<'_>) {
        writer.bytes(path.copied().unwrap_or(NO_PATH).to_le_bytes());
    }
    fn load_path(&self, reader: &mut Reader<'_>) -> Result<Option<u32>> {
        Ok(Some(reader.read()?).filter(|&path| path != NO_PATH))
    }
    fn save_use(&self, usage: &Option<u32>, writer: &mut Writer<'_>) {
        self.save_path(usage.as_ref(), writer);
    }
    fn load_use(&self, reader: &mut Reader<'_>) -> Result<Option<u32>> {
        self.load_path(reader)
    }
    fn save_stroll(&self, (): &(), writer: &mut Writer<'_>) {
        writer.bytes(b"stroll");
    }
    fn load_stroll(&self, reader: &mut Reader<'_>) -> Result<()> {
        assert_eq!(reader.bytes(6)?, b"stroll");
        Ok(())
    }
}

/// Where the game's buffers have their data, and how far they are.
mod buffer {
    pub const DATA: usize = 8;
    pub const SIZE_TO_WRITE: usize = 0x10;
    pub const WRITTEN: usize = 0x14;
    pub const SIZE_TO_READ: usize = 0x20;
    pub const READ: usize = 0x24;
    pub const FLAGS: usize = 0x48;
    /// Among the flags.
    pub const IS_RESTORED: u8 = 1 << 5;
}

pub fn append(buffer: Object, bytes: &[u8]) {
    let (data, written): (Object, u32) = (get(buffer, buffer::DATA), get(buffer, buffer::WRITTEN));
    bytes.iter().enumerate().for_each(|(place, &byte)| put(data, written as usize + place, byte));
    put(buffer, buffer::WRITTEN, written + bytes.len() as u32);
}

fn take<const N: usize>(buffer: Object) -> [u8; N] {
    let (data, read): (Object, u32) = (get(buffer, buffer::DATA), get(buffer, buffer::READ));
    put(buffer, buffer::READ, read + N as u32);
    get(data, read as usize)
}

/// What we write.
pub fn our_bytes(write: impl FnOnce(&mut Writer<'_>)) -> Vec<u8> {
    let mut numbers = FormNumbers::default();
    let mut writer = Writer::new(&mut numbers);
    write(&mut writer);
    let bytes = writer.finish();
    assert!(numbers.numbers().is_empty(), "all forms are of the first plugin");
    bytes
}

/// What we read, which has to be all of it.
pub fn our_load<T>(bytes: &[u8], version: u8, load: impl FnOnce(&mut Reader<'_>) -> Result<T>) -> T {
    let numbers = FormNumbers::default();
    let mut reader = Reader::new(bytes, &numbers, version);
    let loaded = load(&mut reader).unwrap();
    reader.finish().unwrap();
    loaded
}

/// Stands for `BGSSaveGameBuffer::SaveFormID`. Idles are no objects here, but only their numbers.
extern "win64" fn save_form(buffer: Object, form: Object, _: u32) {
    let id = match u32::try_from(form) {
        Ok(number) => number,
        Err(_) => get(form, 0x14),
    };
    append(buffer, &our_bytes(|writer| writer.form(FormId(id))));
}
fn load_form(buffer: Object) -> FormId {
    our_load(&take::<3>(buffer), VERSION, |reader| reader.form())
}
/// Stands for `BGSLoadGameBuffer::LoadFormID` for handles.
extern "win64" fn load_handle(buffer: Object, out: &mut u32) -> bool {
    let id = load_form(buffer);
    let number = original::with_world(|world| {
        let number = id.0.checked_sub(FIRST_ID)? as usize;
        world.here(number).map(|_| number)
    });
    *out = original::handle(number);
    true
}
/// Stands for `TESForm::GetFormByNumericID`.
extern "win64" fn form_by_number(id: u32) -> Object {
    let link = Link::new(FormId(id));
    if ROOMS.contains(&id) || OUTDOORS.contains(&id) {
        return original::cell_object(Some(link));
    }
    if let Some(number) = WORLDS.iter().position(|&world| world == id) {
        return original::worldspace(number);
    }
    match super::eating::food_object(id) {
        0 => id as usize,
        food => food,
    }
}
/// Stands for `dynamic_cast`. All are what they are taken for here.
extern "win64" fn same(object: Object) -> Object {
    object
}
/// Stands for the list of numbers in a save, which only has the 0 here.
extern "win64" fn no_number(_: Object, number: u32) -> u32 {
    assert_eq!(number, 0);
    0
}
extern "win64" fn who_is_loaded(_: Object) -> Object {
    original::thing(ME)
}

extern "win64" fn write_path(stream: Object, path: &Object) -> bool {
    let path = original::path_number(*path).unwrap_or(NO_PATH);
    append(get(stream, 8), &path.to_le_bytes());
    true
}
extern "win64" fn read_path(stream: Object, out: &mut Object) -> bool {
    let path = u32::from_le_bytes(take(get(stream, 8)));
    *out = original::held_request(Some(path).filter(|&path| path != NO_PATH));
    true
}
extern "win64" fn save_use(usage: Object, buffer: Object, _: Object) {
    let path = original::path_number(get(usage, usage::PATH)).unwrap_or(NO_PATH);
    append(buffer, &path.to_le_bytes());
}
extern "win64" fn load_use(usage: Object, buffer: Object, _: Object) {
    let path = u32::from_le_bytes(take(buffer));
    put(usage, usage::PATH, original::held_request(Some(path).filter(|&path| path != NO_PATH)));
}
extern "win64" fn save_stroll(_: Object, buffer: Object, _: Object) {
    append(buffer, b"stroll");
}
extern "win64" fn load_stroll(_: Object, buffer: Object, _: Object) {
    assert_eq!(&take::<6>(buffer), b"stroll");
}

thread_local! {
    /// The only input that a package has here.
    static INPUT: Shared<Object> = const { Shared::new(0) };
}
/// Stands for `BGSPackageDataList::GetUIDForData`.
extern "win64" fn number_of_input(_: Object, input: Object) -> u8 {
    if input != 0 && input == INPUT.get() { 0 } else { u8::MAX }
}
/// Stands for `BGSPackageDataList::GetByUID`.
extern "win64" fn input_by_number(_: Object, number: u8) -> Object {
    if number == 0 && original::with_world(|world| world.has_input) { INPUT.get() } else { 0 }
}

/// Says what the input of the package is, by its second part.
pub fn set_input(input: Object) {
    INPUT.set(input);
}

/// The version of saves now, and the last one before they said whether people take reserved places.
pub const VERSION: u8 = 68;
pub const OLD_VERSION: u8 = 0x28;

thread_local!(static VERSION_READ: Shared<u8> = const { Shared::new(VERSION) });
extern "win64" fn version(_: Object) -> u8 {
    VERSION_READ.get()
}

/// Lets the game answer these questions of saves from the made-up world.
pub fn prepare(game: &mut Game) {
    /// Where the object is that is there while the game saves and loads.
    const SAVING: usize = 0x1_45a7_35c8;
    for (address, function) in [
        (0x1_4000_9f10, load_handle as *const c_void),
        (0x1_4015_2c90, form_by_number as _),
        (0x1_406a_7120, input_by_number as _),
        (0x1_406a_74d0, number_of_input as _),
        (0x1_406c_4060, save_use as _),
        (0x1_406c_42d0, load_use as _),
        (0x1_4071_5310, save_stroll as _),
        (0x1_4071_5460, load_stroll as _),
        (0x1_40cd_b160, no_number as _),
        (0x1_40cd_b310, no_number as _),
        (0x1_40d0_64c0, who_is_loaded as _),
        (0x1_40d0_9aa0, save_form as _),
        (0x1_40f3_fd60, read_path as _),
        (0x1_40f4_0290, write_path as _),
    ] {
        // SAFETY: the signatures are those of the originals.
        unsafe { game.replace(address, function) };
    }
    // SAFETY: a pointer of the game, which nothing else uses here.
    unsafe { *game.global::<usize>(SAVING) = room(0x80) };
}

/// What the game writes of this state.
pub fn their_bytes(game: &Game, save: Object, state: Object) -> Vec<u8> {
    const SIZE: usize = 0x1_0000;
    let (data, buffer, package) = (vec![0_u8; SIZE], room(0x80), room(0x40));
    put(buffer, buffer::DATA, data.as_ptr().expose_provenance());
    put(buffer, buffer::SIZE_TO_WRITE, SIZE as u32);
    // SAFETY: all `SaveGame` have this signature, and the buffer is as the game wants it.
    unsafe { game.function::<unsafe extern "win64" fn(Object, Object, Object)>(save)(state, buffer, package) };
    let address: *const u8 = std::ptr::with_exposed_provenance(get(buffer, buffer::DATA));
    // SAFETY: the game has written so much there.
    unsafe { std::slice::from_raw_parts(address, get::<u32>(buffer, buffer::WRITTEN) as usize) }.to_vec()
}

/// Lets the game read a state again into an empty one. Gives the buffer, for finishing it.
pub fn their_load(
    game: &mut Game,
    load: Object,
    state: Object,
    bytes: &[u8],
    version: u8,
    is_restored: bool,
) -> Object {
    const DYNAMIC_CAST: Object = 0x1_4293_6c62;
    thread_local!(static CLASS: Object = original::table(&[(8, self::version as _)]));

    VERSION_READ.set(version);
    let (buffer, package) = (room(0x80), room(0x40));
    put(buffer, 0, CLASS.with(|&class| class));
    put(buffer, buffer::DATA, bytes.as_ptr().expose_provenance());
    put(buffer, buffer::SIZE_TO_READ, bytes.len() as u32);
    put(buffer, buffer::FLAGS, if is_restored { buffer::IS_RESTORED } else { 0 });
    // SAFETY: all `LoadGame` have this signature, and the buffer is as the game wants it. The other function gets what
    // is to be cast first.
    unsafe {
        game.with_replaced(DYNAMIC_CAST, same as _, |game| {
            game.function::<unsafe extern "win64" fn(Object, Object, Object)>(load)(state, buffer, package);
        });
    }
    assert_eq!(get::<u32>(buffer, buffer::READ) as usize, bytes.len(), "the game reads another length");
    buffer
}

/// What an area has in a save behind its name.
pub fn area_bytes(area: &Area, world: &World) -> Vec<u8> {
    let bytes = our_bytes(|writer| Area::save(Some(area), world, writer));
    let name = u16::from_le_bytes([bytes[1], bytes[2]]);
    bytes[3 + usize::from(name)..].to_vec()
}

/// Whether something in the world goes away while the game is not running.
pub fn lose(world: &mut World, number: usize) {
    let lose = |world: &mut World| world.things[number].is_gone = true;
    lose(world);
    original::with_world(lose);
    original::update();
}

/// Finishes loading in the game.
pub fn finish(game: &Game, address: Object, state: Object, buffer: Object) {
    // SAFETY: all `InitLoadGame` have this signature.
    unsafe { game.function::<unsafe extern "win64" fn(Object, Object)>(address)(state, buffer) };
}
