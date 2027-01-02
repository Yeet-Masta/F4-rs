//! The game's own radio, with stand-ins for what belongs to other parts of the game: sounds, ways through doors, what
//! a record says about a station, and whoever is told something.

use std::{
    collections::HashMap,
    ffi::c_void,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_formats::plugin::Tag;
use f4_gameplay::radio::Station;
use f4_oracle::{
    game::{self, Game},
    shading::Memory,
};

use super::{
    speakers::{Content, Event, Model, NONE, Speakers},
    world::{load_count, load_number},
};

/// Where an object of the game is, or 0.
pub type Object = usize;

/// The place of the player among all references.
pub const PLAYER: usize = 0;

/// What the radio tells others, as both sides do.
#[derive(Clone, Debug, PartialEq)]
pub enum Told {
    Message { name: String, is_found: bool },
    Frequency(u32, bool),
    Transmitter(usize, bool),
    Tuned(u32, bool),
    Click(bool),
    GameMusic(bool),
    Shown(usize, bool),
}

/// A search for a way: between which places, and how often its result is asked for in vain.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub length: Option<f32>,
    pub patience: u32,
}

/// What stands in for the rest of the game.
#[derive(Default)]
pub struct Stage {
    pub speakers: Speakers,
    pub told: Vec<Told>,
    pub stations: Vec<Option<Station>>,
    /// The references, with their handles.
    pub references: Vec<(Object, u32)>,
    /// Where each key of a hash table goes, so that the game goes through its tables in the order of the places.
    pub ranks: HashMap<u32, u32>,
    pub ways: HashMap<(usize, usize), Way>,
    /// The searches that go on, by the queue for the result: from where to where, the request, and the patience left.
    searches: HashMap<Object, (usize, usize, Object, u32)>,
    found_length: f32,
    /// The doors of the room that the player enters.
    pub doors: Vec<usize>,
    /// Which doors are how far from which transmitter.
    pub door_distances: HashMap<(usize, usize), f32>,
    /// The markers of locations, by the reference that is in them.
    pub markers: HashMap<usize, usize>,
}

static STAGE: Mutex<Option<Stage>> = Mutex::new(None);

/// Does something with the stand-ins. The game must not be called meanwhile.
pub fn stage<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    action(STAGE.lock().unwrap_or_else(PoisonError::into_inner).get_or_insert_default())
}

impl Stage {
    pub fn place(&self, object: Object) -> usize {
        self.references.iter().position(|&(known, _)| known == object).expect("an unknown reference")
    }
}

pub fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: the tests only read numbers and addresses of objects that the game or the tests made.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

pub fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
pub(crate) use call;

/// Default objects of the game, of which only the address counts.
mod default_object {
    use super::Object;

    pub const WORLD_OUTPUT: Object = 0x1000;
    pub const PIP_BOY_OUTPUT: Object = 0x2000;
    pub const PIP_BOY_VOICE: Object = 0x3000;
    pub const WORLD_CATEGORY: Object = 0x4000;
    pub const PIP_BOY_CATEGORY: Object = 0x5000;
    pub const NOISE: Object = 0x6000;
    pub const SILENCE: Object = 0x7000;
    pub const TAPE_OUTPUT: Object = 0x9000;
    pub const TAPE_CATEGORY: Object = 0xa000;
}
use default_object::{NOISE, PIP_BOY_CATEGORY, PIP_BOY_OUTPUT, PIP_BOY_VOICE, SILENCE, WORLD_CATEGORY, WORLD_OUTPUT};
pub use default_object::{TAPE_CATEGORY, TAPE_OUTPUT};

/// Where a sound record or an output has the part that sounds are made with, and its number.
const PART: usize = 0x20;
const NUMBER: usize = 0x14;

/// An empty form with a number, of which only that counts. The same number always gives the same one.
pub fn form(number: u32) -> Object {
    static FORMS: Mutex<Vec<(u32, Object)>> = Mutex::new(Vec::new());
    let mut forms = FORMS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(&(_, form)) = forms.iter().find(|&&(known, _)| known == number) {
        return form;
    }
    let form = Box::leak(Box::new([0_u64; 0x20])).as_ptr().addr();
    write(form, NUMBER, number);
    forms.push((number, form));
    form
}

extern "win64" fn world_output() -> Object {
    WORLD_OUTPUT
}
extern "win64" fn pip_boy_output() -> Object {
    PIP_BOY_OUTPUT
}
extern "win64" fn pip_boy_voice() -> Object {
    PIP_BOY_VOICE
}
extern "win64" fn world_category() -> Object {
    WORLD_CATEGORY
}
extern "win64" fn pip_boy_category() -> Object {
    PIP_BOY_CATEGORY
}
extern "win64" fn noise() -> Object {
    NOISE
}
extern "win64" fn silence() -> Object {
    SILENCE
}
extern "win64" fn tape_output() -> Object {
    TAPE_OUTPUT
}
extern "win64" fn tape_category() -> Object {
    TAPE_CATEGORY
}
extern "win64" fn manager() -> Object {
    0x8000
}

extern "win64" fn make_sound(_: Object, handle: &mut u32, sound: Object, _: f32, _: u32, _: Object) {
    let sound = sound - PART;
    let content = if sound == NOISE { Content::Noise } else { Content::Sound(read(sound, NUMBER)) };
    *handle = stage(|stage| stage.speakers.make(content)).unwrap_or(NONE);
}

extern "win64" fn make_voice(_: Object, handle: &mut u32, _: Object, _: u32, _: u8, name: *const u8) {
    // SAFETY: the test passes the name.
    let name = unsafe { game::text(name) };
    *handle = stage(|stage| stage.speakers.make(Content::Voice(name))).unwrap_or(NONE);
}

extern "win64" fn make_same(_: Object, handle: &mut u32, other: &u32, _: u32) {
    *handle = stage(|stage| stage.speakers.make(Content::Same(*other))).unwrap_or(NONE);
}

/// The tape recorder of the player, of whose object there is not enough in the tests.
pub const TAPE: usize = 0xa48;
/// Whether it is heard.
pub static IS_TAPE_THERE: Mutex<bool> = Mutex::new(false);
static TAPE_HANDLE: OnceLock<Object> = OnceLock::new();

extern "win64" fn is_valid(handle: *const u32) -> bool {
    if Some(&handle.addr()) == TAPE_HANDLE.get() {
        return *IS_TAPE_THERE.lock().unwrap_or_else(PoisonError::into_inner);
    }
    let sound: u32 = read(handle.addr(), 0);
    stage(|stage| stage.speakers.is_valid(sound))
}

extern "win64" fn is_playing(sound: &u32) -> bool {
    stage(|stage| stage.speakers.is_heard(*sound))
}

extern "win64" fn is_paused(sound: &u32) -> bool {
    stage(|stage| stage.speakers.is_held(*sound))
}

extern "win64" fn length(sound: &u32) -> u64 {
    stage(|stage| stage.speakers.length_of(*sound)).into()
}

fn note(sound: u32, event: Event) -> bool {
    stage(|stage| stage.speakers.note(sound, event));
    true
}

extern "win64" fn play(sound: &u32) -> bool {
    note(*sound, Event::Begun)
}

extern "win64" fn release(sound: &mut u32, _: bool) -> bool {
    note(std::mem::replace(sound, NONE), Event::Ended(0))
}

extern "win64" fn fade_out(sound: &mut u32, time: u16) -> bool {
    note(std::mem::replace(sound, NONE), Event::Ended(time.into()))
}

extern "win64" fn fade_in(sound: &u32, time: u16) -> bool {
    note(*sound, Event::FadedIn(time.into()))
}

extern "win64" fn set_volume(sound: &u32, volume: f32) -> bool {
    note(*sound, Event::Volume(volume.to_bits()))
}

extern "win64" fn seek(sound: &u32, time: u64) {
    note(*sound, Event::Seek(time as u32));
}

extern "win64" fn set_output(sound: &u32, output: Object) {
    const WORLD: Object = WORLD_OUTPUT + PART;
    const PIP_BOY: Object = PIP_BOY_OUTPUT + PART;
    const VOICE: Object = PIP_BOY_VOICE + PART;
    let model = match output {
        WORLD => Model::WorldRadio,
        PIP_BOY => Model::PipBoy,
        VOICE => Model::PipBoyVoice,
        _ => Model::Of(read(output - PART, NUMBER)),
    };
    stage(|stage| stage.speakers.made.get_mut(*sound as usize).map(|made| made.model = Some(model)));
}

extern "win64" fn set_category(sound: &u32, category: Object, _: u16) {
    let is_pip_boy = category == PIP_BOY_CATEGORY + 0x30;
    assert!(is_pip_boy || category == WORLD_CATEGORY + 0x30);
    stage(|stage| stage.speakers.made.get_mut(*sound as usize).map(|made| made.is_pip_boy = is_pip_boy));
}

/// Where a reference has its position.
const POSITION: usize = 0xd0;

extern "win64" fn set_position(sound: &u32, position: Object) -> bool {
    stage(|stage| {
        let place = stage.place(position - POSITION);
        if let Some(made) = stage.speakers.made.get_mut(*sound as usize) {
            made.from = Some(place);
        }
    });
    true
}

extern "win64" fn hash(result: &mut u32, key: u32, _: u32) {
    *result = stage(|stage| stage.ranks.get(&key).copied()).unwrap_or(key);
}

/// Like the game's function, but with what the test says about the station.
extern "win64" fn station(reference: Object, data: &mut [u32; 4]) -> bool {
    let station = stage(|stage| stage.stations[stage.place(reference)]);
    let Some(station) = station else { return false };
    let Station { frequency, weak_from, weak_to, is_everywhere, .. } = station;
    *data = [frequency.to_bits(), weak_from.to_bits(), weak_to.to_bits(), is_everywhere.into()];
    true
}

/// Where the tests note whose list of extra data it is, behind what the game uses.
const OWNER: usize = 0x80;
/// Where such a list has what is in it.
const LIST: usize = 8;

/// Says whether a reference has a station of its own, and nothing else that is extra.
extern "win64" fn has_extra(list: Object, kind: u8) -> bool {
    kind == 0x64
        && stage(|stage| stage.stations[stage.place(read(list - LIST, OWNER))])
            .is_some_and(|station| !station.is_repeater)
}

/// What a reference is called.
pub fn name(place: usize) -> String {
    if place == 3 { String::new() } else { format!("Station {place}") }
}

extern "win64" fn display_name(reference: Object) -> *const u8 {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    let names = NAMES.get_or_init(|| (0..256).map(|place| name(place) + "\0").collect());
    names[stage(|stage| stage.place(reference))].as_ptr()
}

fn tell(told: Told) {
    stage(|stage| stage.told.push(told));
}

extern "win64" fn show_message(message: *const u8) {
    // SAFETY: the game passes text.
    let message = unsafe { game::text(message) };
    let (name, what) = message.rsplit_once(" signal ").unwrap();
    tell(Told::Message { name: name.to_owned(), is_found: what == "found." });
}

extern "win64" fn tell_frequency(_: Object, event: &(u32, u8)) {
    tell(Told::Frequency(event.0, event.1 != 0));
}

extern "win64" fn tell_transmitter(_: Object, event: &(Object, u8)) {
    tell(Told::Transmitter(stage(|stage| stage.place(event.0)), event.1 != 0));
}

extern "win64" fn tell_tuning(_: Object, event: &(u32, u8)) {
    tell(Told::Tuned(event.0, event.1 != 0));
}

extern "win64" fn menu_sound(name: *const u8) {
    // SAFETY: the game passes text.
    match unsafe { game::text(name) }.as_str() {
        "UIPipboyRadioOn" | "UIPipBoyRadioOn" => tell(Told::Click(true)),
        "UIPipboyRadioOff" | "UIPipBoyRadioOff" => tell(Told::Click(false)),
        other => unreachable!("an unknown sound {other}"),
    }
}

extern "win64" fn music_event(event: Object) {
    assert_eq!(read::<Object>(event, 0), SILENCE + PART);
    tell(Told::GameMusic(read::<u32>(event, 8) == 0));
}

extern "win64" fn set_open(reference: Object, is_open: bool, _: bool) {
    tell(Told::Shown(stage(|stage| stage.place(reference)), is_open));
}

/// Stands for a position where somebody can walk: only the reference is kept.
extern "win64" fn walking_position(_: Object, position: Object, reference: Object) -> Object {
    write(position, 0, reference);
    position
}

extern "win64" fn copy_position(position: Object, other: Object) -> Object {
    write(position, 0, read::<Object>(other, 0));
    position
}

extern "win64" fn nothing(_: Object) {}

/// Gives the marker that stands for the location of a reference.
extern "win64" fn marker(reference: Object) -> Object {
    stage(|stage| {
        let marker = stage.markers.get(&stage.place(reference)).copied();
        marker.map_or(0, |marker| stage.references[marker].0)
    })
}

static FALLBACK: Mutex<Option<(Object, Object)>> = Mutex::new(None);

extern "win64" fn set_fallback(_: Object, start: Object, goal: Object) {
    *FALLBACK.lock().unwrap() = Some((read(start, 0), read(goal, 0)));
}

extern "win64" fn build_path(_: Object, request: &Object, queue: &Object, _: bool) {
    let (request, queue) = (*request, *queue);
    let (start, goal): (Object, Object) = (read(request, 0x10), read(request, 0x58));
    let fallback = FALLBACK.lock().unwrap().take();
    // It stays until it was given back.
    write(request, 8, read::<u32>(request, 8) + 1);
    stage(|stage| {
        let (from, to) = (stage.place(start), stage.place(goal));
        let marker = |place| stage.markers.get(&place).map(|&marker| stage.references[marker].0);
        let (start_marker, goal_marker) = (marker(from), marker(to));
        let expected =
            start_marker.or(goal_marker).map(|_| (start_marker.unwrap_or(start), goal_marker.unwrap_or(goal)));
        assert_eq!(fallback, expected);
        let patience = stage.ways.get(&(from, to)).map_or(0, |way| way.patience);
        stage.searches.insert(queue, (from, to, request, patience));
    });
}

extern "win64" fn take_message(queue: Object, message: Object) -> bool {
    stage(|stage| {
        let search = stage.searches.get_mut(&queue).expect("no search goes on");
        if search.3 > 0 {
            search.3 -= 1;
            return false;
        }
        let (from, to, request, _) = stage.searches.remove(&queue).unwrap();
        let length = stage.ways.get(&(from, to)).and_then(|way| way.length);
        stage.found_length = length.unwrap_or(f32::NAN);
        write(message, 0, u32::from(length.is_none()));
        write(message, 8, request);
        true
    })
}

extern "win64" fn way_length(_: Object) -> f32 {
    stage(|stage| stage.found_length)
}

extern "win64" fn door_distance(_: Object, from: &Object, door: &Object, _: f32, _: Object, _: u32) -> f32 {
    stage(|stage| stage.door_distances[&(stage.place(*from), stage.place(*door))])
}

extern "win64" fn list_doors(_: Object, list: Object) {
    let doors = stage(|stage| stage.doors.iter().map(|&door| stage.references[door].0).collect::<Vec<_>>());
    let block = Box::leak(Box::new([0_usize; 33]));
    block[..doors.len()].copy_from_slice(&doors);
    let start = block.as_ptr().addr();
    for (field, value) in [(0x8, start), (0x18, start), (0x30, start), (0x28, start + 8 * doors.len())] {
        write(list, field, value);
    }
}

/// The player, as an object, as a handle, and as somebody whom scripts know.
const THE_PLAYER: [usize; 3] = [0x1_45aa_4388, 0x1_45aa_4390, 0x1_459d_6fd0];

/// The game, in which others answer as above, with so many references. The first is the player, and the first
/// `receivers` are in the table of receivers.
pub fn prepare(count: usize, receivers: usize) -> MutexGuard<'static, Game> {
    let mut game = game::game();
    for (address, stand_in) in [
        (0x1_4082_fe20, world_output as *const c_void),
        (0x1_4082_fe40, pip_boy_output as *const c_void),
        (0x1_4082_fe60, pip_boy_voice as *const c_void),
        (0x1_4082_fb50, world_category as *const c_void),
        (0x1_4082_fb30, pip_boy_category as *const c_void),
        (0x1_4082_fab0, noise as *const c_void),
        (0x1_4082_fd10, silence as *const c_void),
        (0x1_4082_fe80, tape_output as *const c_void),
        (0x1_4082_fc50, tape_category as *const c_void),
        (0x1_41ac_9a70, manager as *const c_void),
        (0x1_41ac_a5d0, make_sound as *const c_void),
        (0x1_41ac_a3d0, make_voice as *const c_void),
        (0x1_41ac_a860, make_same as *const c_void),
        (0x1_41ac_81f0, is_valid as *const c_void),
        (0x1_41ac_8150, is_playing as *const c_void),
        (0x1_41ac_81a0, is_paused as *const c_void),
        (0x1_41ac_8600, length as *const c_void),
        (0x1_41ac_8040, play as *const c_void),
        (0x1_41ac_88c0, release as *const c_void),
        (0x1_41ac_8a60, fade_out as *const c_void),
        (0x1_41ac_89f0, fade_in as *const c_void),
        (0x1_41ac_8450, set_volume as *const c_void),
        (0x1_41ac_87a0, seek as *const c_void),
        (0x1_41ac_8360, set_output as *const c_void),
        (0x1_41ac_8310, set_category as *const c_void),
        (0x1_41ac_8680, set_position as *const c_void),
        (0x1_41b1_07a0, hash as *const c_void),
        (0x1_4047_d030, station as *const c_void),
        (0x1_4008_0710, has_extra as *const c_void),
        (0x1_4040_b760, display_name as *const c_void),
        (0x1_40ae_2af0, show_message as *const c_void),
        (0x1_40cd_2830, tell_frequency as *const c_void),
        (0x1_40cd_2e30, tell_transmitter as *const c_void),
        (0x1_40cd_2b30, tell_tuning as *const c_void),
        (0x1_412b_e320, menu_sound as *const c_void),
        (0x1_4248_6d40, music_event as *const c_void),
        (0x1_4014_3720, set_open as *const c_void),
        (0x1_4076_8620, walking_position as *const c_void),
        (0x1_4248_8de0, copy_position as *const c_void),
        (0x1_4248_91f0, copy_position as *const c_void),
        (0x1_4248_91c0, nothing as *const c_void),
        (0x1_403f_7410, marker as *const c_void),
        (0x1_4028_8a60, set_fallback as *const c_void),
        (0x1_424a_4ab0, build_path as *const c_void),
        (0x1_424a_4760, take_message as *const c_void),
        (0x1_4078_0160, way_length as *const c_void),
        (0x1_4076_acd0, door_distance as *const c_void),
        (0x1_403b_aab0, list_doors as *const c_void),
        (0x1_4023_94e0, nothing as *const c_void),
        (0x1_40d0_6dc0, load_count as *const c_void),
        (0x1_40d0_6e20, load_number as *const c_void),
    ] {
        // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
        unsafe { game.replace(address, stand_in) };
    }
    // The game holds on to references by places in a table, which it only prepares when it starts.
    static IS_PREPARED: OnceLock<()> = OnceLock::new();
    IS_PREPARED.get_or_init(|| {
        call!(game, 0x1_40d4_d320, fn());
        // Infinity, which the game takes from the C++ library.
        write(0x1_42c1_7790, 0, (&raw const *Box::leak(Box::new(f32::INFINITY))).addr());
        // The object that is there while the game saves and loads.
        write(0x1_45a7_35c8, 0, blank());
    });

    stage(|stage| *stage = Stage::default());
    for place in 0..count {
        add_reference(&game, place, receivers);
    }
    let (player, handle) = stage(|stage| stage.references[PLAYER]);
    write(THE_PLAYER[0], 0, player);
    write(THE_PLAYER[1], 0, handle);
    write(THE_PLAYER[2], 0, player);
    // It is the same object in all tests.
    TAPE_HANDLE.get_or_init(|| player + TAPE);
    game
}

/// Makes a reference once for all tests, as the game cannot take them away again.
fn add_reference(game: &Game, place: usize, receivers: usize) {
    /// Where an object counts who uses it. The game would remove what nobody does.
    const USES: usize = 0x28;
    const EXTRA: usize = 0x100;
    static MADE: Mutex<Vec<(Object, u32)>> = Mutex::new(Vec::new());

    let mut made = MADE.lock().unwrap_or_else(PoisonError::into_inner);
    if made.len() == place {
        let tag = if place == PLAYER { Tag(*b"ACHR") } else { Tag(*b"REFR") };
        let object = game.create_form(tag).unwrap().address;
        write(object, USES, 100_u32);
        let extra = Box::leak(Box::new([0_u64; 0x20])).as_ptr().addr();
        write(extra, OWNER, object);
        write(object, EXTRA, extra);
        write(object, NUMBER, 0x800 + place as u32);
        let mut handle = 0;
        call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, object, &mut handle);
        assert_ne!(handle, 0);
        made.push((object, handle));
    }
    let (object, handle) = made[place];
    let rank = if place < receivers { place } else { place - receivers };
    stage(|stage| {
        stage.references.push((object, handle));
        stage.stations.push(None);
        stage.ranks.insert(handle, rank as u32);
    });
}

/// Makes an object that is all 0 and stays for ever.
pub fn blank() -> Object {
    Box::leak(Memory::new()).0.as_ptr().addr()
}
