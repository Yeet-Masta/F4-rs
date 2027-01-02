//! The game's side: its own code of commands, on things that it made, with stand-ins for what is far away.

use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_void},
    fmt::Write as _,
    sync::{Mutex, MutexGuard, OnceLock, PoisonError},
};

use f4_formats::plugin::Tag;
use f4_oracle::{
    game::{Game, game},
    records::GameForm,
};
use glam::Vec3;

use super::{
    super::asking::{self, Asked, Typed},
    forms::{self, CELLS, HEIGHTS, KINDS, MAP_MARKER, PEOPLE, RACE, ZONES},
};

/// An object of the game.
pub type Object = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

/// Writes into an object of the game.
pub fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: the tests only write numbers and addresses into fields of this type.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Reads from an object of the game.
pub fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: as for `write`.
    unsafe { GameForm { address: object }.get(offset) }
}

/// Room for something of the game, which is never freed.
fn room(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// Text that ends with a zero.
fn text(text: *const c_char) -> String {
    // SAFETY: the game passes such text.
    if text.is_null() { String::new() } else { unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned() }
}

pub fn id_of(form: Object) -> u32 {
    if form == 0 { 0 } else { read(form, 0x14) }
}

/// What the stand-ins have to know and write down.
#[derive(Default)]
struct Shared {
    /// Forms and things by their number.
    known: HashMap<u32, Object>,
    /// What was noted for a save.
    changes: HashMap<Object, u32>,
    /// What the console printed, and what the game wanted of its other parts.
    said: Vec<String>,
    open: Vec<Object>,
    /// What something is only there with, and the handle of that.
    parents: HashMap<Object, (Object, u32)>,
    markers: HashMap<Object, Object>,
    places: HashMap<Object, Object>,
    /// Whether the player is in a world now, for `CenterOnExterior`.
    is_in_world: bool,
}

fn shared() -> MutexGuard<'static, Shared> {
    static SHARED: OnceLock<Mutex<Shared>> = OnceLock::new();
    SHARED.get_or_init(Mutex::default).lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn find(id: u32) -> Object {
    if id == 0 { 0 } else { shared().known[&id] }
}

const FLAGS: usize = 0x10;
const CELL: usize = 0xb8;
const ANGLE: usize = 0xc0;
const POSITION: usize = 0xd0;
const BASE: usize = 0xe0;
const EXTRA: usize = 0x100;
const SCALE: usize = 0x108;
const EXTRA_OF_CELL: usize = 0x48;

const PLAYER: usize = 0x1_45aa_4388;
const DATA_HANDLER: usize = 0x1_458c_f080;
const SHADERS: usize = 0x1_4672_1b70;
const PLAY_CREDITS: usize = 0x1_458d_3060;

/// Stand-ins for functions of the game.
mod stand_ins {
    use super::*;

    pub fn says(line: String) {
        shared().said.push(line);
    }

    pub extern "win64" fn nothing() -> usize {
        0
    }

    pub extern "win64" fn add_change(form: Object, changes: u32) -> bool {
        *shared().changes.entry(form).or_default() |= changes;
        true
    }

    /// Stands in for what prints a line. All arguments after the format are as wide as a pointer.
    pub extern "win64" fn print(_log: Object, format: *const c_char, a: u64, b: u64, c: u64, d: u64, e: u64) {
        says(format_line(&text(format), [a, b, c, d, e]));
    }

    /// The few formats that these commands have.
    fn format_line(format: &str, arguments: [u64; 5]) -> String {
        let (mut line, mut rest, mut arguments) = (String::new(), format, arguments.into_iter());
        while let Some(start) = rest.find('%') {
            line.push_str(&rest[..start]);
            let length = rest[start..].find(|letter: char| "sdiuXxf".contains(letter)).unwrap() + 1;
            let argument = arguments.next().unwrap();
            match &rest[start..start + length] {
                "%s" => line.push_str(&text(argument as *const c_char)),
                "%d" | "%i" => write!(line, "{}", argument as i32).unwrap(),
                "%08X" => write!(line, "{:08X}", argument as u32).unwrap(),
                other => panic!("no command here prints {other}"),
            }
            rest = &rest[start + length..];
        }
        line + rest
    }

    pub extern "win64" fn notice(line: *const c_char, _sound: Object, _a: bool, _b: bool) {
        says(text(line));
    }

    pub extern "win64" fn menu_message(_queue: Object, menu: &usize, kind: u32) -> usize {
        // SAFETY: the game reads the text of a `BSFixedString` so.
        let name = unsafe {
            let read: unsafe extern "win64" fn(&usize) -> *const c_char = std::mem::transmute(0x1_41b4_1fe0_usize);
            text(read(menu))
        };
        says(format!("tell {name} {kind}"));
        0
    }

    pub extern "win64" fn enable(thing: Object, _resets_inventory: bool) {
        set_disabled(thing, false);
    }

    pub extern "win64" fn disable(thing: Object) {
        set_disabled(thing, true);
    }

    fn set_disabled(thing: Object, is_disabled: bool) {
        const DISABLED: u32 = 1 << 11;
        let flags = read::<u32>(thing, FLAGS);
        let new = if is_disabled { flags | DISABLED } else { flags & !DISABLED };
        if new != flags {
            write(thing, FLAGS, new);
            add_change(thing, 1);
            // What is only there with it follows, as in the original.
            let parents = shared().parents.clone();
            let children = parents.iter().filter(|(_, parent)| parent.0 == thing);
            children.for_each(|(&child, _)| set_disabled(child, is_disabled));
        }
    }

    pub extern "win64" fn enable_parent(thing: Object, place: Object) -> Object {
        let handle = shared().parents.get(&thing).map(|parent| parent.1);
        write(place, 0, handle.unwrap_or_else(no_handle));
        place
    }

    pub extern "win64" fn does(thing: Object, action: u32) -> bool {
        // Nobody asks whether something does anything else than to be open.
        assert_eq!(action, 4);
        shared().open.contains(&thing)
    }

    pub extern "win64" fn set_open(thing: Object, is_open: bool, at_once: bool) {
        assert!(!is_open && at_once);
        shared().open.retain(|&other| other != thing);
    }

    /// The owner that a cell says itself.
    pub extern "win64" fn owner_in(extra: Object) -> Object {
        let has_owner = |&&(id, ..): &&(u32, bool, Option<u32>)| read::<Object>(find(id), EXTRA_OF_CELL) == extra;
        let cell = CELLS.iter().find(has_owner).unwrap();
        usize::from(cell.1)
    }

    pub extern "win64" fn zone_of(cell: Object) -> Object {
        CELLS.iter().find(|&&(id, ..)| id == id_of(cell)).unwrap().2.map_or(0, find)
    }

    /// Stands in for the title of what something is one of.
    pub extern "win64" fn title_of_kind(thing: Object) -> *const c_char {
        static TITLES: OnceLock<HashMap<u32, CString>> = OnceLock::new();
        let titles = || KINDS.map(|(_, id, _, title)| (id, CString::new(title).unwrap())).into();
        let title = TITLES.get_or_init(titles).get(&id_of(read(thing, BASE)));
        title.map_or(c"".as_ptr(), |title| title.as_ptr())
    }

    pub extern "win64" fn marker(thing: Object) -> Object {
        shared().markers.get(&thing).copied().unwrap_or(0)
    }

    pub extern "win64" fn marker_name(_marker: Object) -> *const c_char {
        c"".as_ptr()
    }

    /// Stands in for what lists the markers of a world. The game's own function for one cell fills the list.
    pub extern "win64" fn markers_of_world(world: Object, list: Object, only_own: bool) {
        assert!(!only_own);
        // SAFETY: the cell has such a list of things, and the other one is the game's own.
        unsafe {
            let add: unsafe extern "win64" fn(Object, Object) = std::mem::transmute(0x1_403b_93a0_usize);
            add(read(world, WORLD_CELL), list);
        }
    }

    pub extern "win64" fn world_of(thing: Object) -> Object {
        let place = shared().places.get(&thing).copied().unwrap_or(0);
        if id_of(place) == forms::SQUARE { find(forms::WORLD) } else { 0 }
    }

    /// Stands in for what puts something into another cell or world.
    pub extern "win64" fn enter(thing: Object, cell: Object, world: Object) {
        let to = if world == 0 { cell } else { find(forms::SQUARE) };
        write(thing, CELL, to);
        shared().places.insert(thing, to);
    }

    /// Stands in for what brings a person elsewhere, with what it changes of them.
    pub extern "win64" fn warp(
        who: Object,
        position: &[f32; 3],
        heading: f32,
        pitch: f32,
        cell: Object,
        world: Object,
        _updates: bool,
        _from_mount: bool,
        _ignores_rules: bool,
    ) {
        // SAFETY: both are the functions that the original uses for this.
        unsafe {
            let put: unsafe extern "win64" fn(Object, &[f32; 3]) = std::mem::transmute(0x1_4040_c060_usize);
            let turn: unsafe extern "win64" fn(Object, &[f32; 3]) = std::mem::transmute(0x1_4040_bd70_usize);
            put(who, position);
            turn(who, &[pitch, 0.0, heading]);
        }
        enter(who, cell, world);
    }

    /// Stands in for what brings the player elsewhere with the next frame.
    pub extern "win64" fn place_player(_player: Object, to: Object) {
        let [world, cell] = [0, 8].map(|at| id_of(read(to, at)));
        let [position, angle] = [0x18, 0x24].map(|at| read::<[f32; 3]>(to, at));
        says(format!("player in {cell:x} of {world:x} at {position:?} turned {angle:?}"));
    }

    pub extern "win64" fn link(thing: Object, to: Object, keyword: Object) {
        says(format!("link {:x} {:x} {:x}", id_of(thing), id_of(to), id_of(keyword)));
    }

    pub extern "win64" fn clear_location(location: Object, is_cleared: bool) {
        says(format!("cleared {:x} {is_cleared}", id_of(location)));
    }

    pub extern "win64" fn set_location_value(location: Object, keyword: Object, value: f32) {
        says(format!("value {:x} {:x} {:x}", id_of(location), id_of(keyword), value.to_bits()));
    }

    pub extern "win64" fn link_locations(one: Object, other: Object, keyword: Object) {
        says(format!("linked {:x} {:x} {:x}", id_of(one), id_of(other), id_of(keyword)));
    }

    pub extern "win64" fn change_weather(_sky: Object, weather: Object, is_forced: bool, hurries: bool) {
        says(format!("weather becomes {:x} {is_forced} {hurries}", id_of(weather)));
    }

    pub extern "win64" fn set_weather(_sky: Object, weather: Object, is_forced: bool) -> u32 {
        says(format!("weather is {:x} {is_forced}", id_of(weather)));
        0
    }

    pub extern "win64" fn release_weather(_sky: Object) {
        says("weather is free".to_owned());
    }

    pub extern "win64" fn add_to_list(list: Object, form: Object) {
        says(format!("list {:x} gets {:x}", id_of(list), id_of(form)));
    }

    pub extern "win64" fn revert_list(list: Object) {
        says(format!("list {:x} is as it was", id_of(list)));
    }

    pub extern "win64" fn change_statistic(name: &usize, amount: i32, _tells: bool) {
        // SAFETY: the game reads the text of a `BSFixedString` so.
        let name = unsafe {
            let read: unsafe extern "win64" fn(&usize) -> *const c_char = std::mem::transmute(0x1_41b4_1fe0_usize);
            text(read(name))
        };
        says(format!("statistic {} {amount}", name.to_ascii_lowercase()));
    }

    pub extern "win64" fn set_title(name: Object, title: *const c_char) {
        // The name is a part of the cell.
        says(format!("title of {:x}: {}", id_of(name - 0x20), text(title)));
    }

    pub extern "win64" fn world_of_player() -> Object {
        if shared().is_in_world { find(forms::WORLD) } else { 0 }
    }

    pub extern "win64" fn first_form(_handler: Object, kind: u8, place: u32) -> Object {
        const WORLDSPACE: u8 = 0x4a;
        assert_eq!((kind, place), (WORLDSPACE, 0));
        find(forms::WORLD)
    }

    /// Stands in for what finds a square of a world. Any place stands for the cell, as nobody looks into it.
    pub extern "win64" fn square(world: Object, key: u32) -> Object {
        says(format!("square {} {} of {:x}", (key >> 16) as i16, key as i16, id_of(world)));
        1
    }

    pub extern "win64" fn visit(_player: Object, name: *const c_char, cell: Object) -> bool {
        says(format!("visit '{}' {cell}", text(name)));
        true
    }

    /// Stands in for what makes a layer that can forbid things.
    pub extern "win64" fn new_layer(_layers: Object, place: Object, name: *const c_char) -> Object {
        assert_eq!(text(name), "Console/old script system");
        write(place, 0, room(0x10));
        place
    }

    pub extern "win64" fn allow_feature(_layers: Object, _layer: u32, feature: u32, is_allowed: bool, sender: u32) {
        says(format!("feature {feature} {is_allowed} {sender}"));
    }

    pub extern "win64" fn pass_time(_player: Object, hours: i32, saves: bool) {
        assert!(!saves);
        says(format!("rest {hours}"));
    }

    pub extern "win64" fn switch_radio(is_on: bool, clicks: bool) {
        says(format!("radio {is_on} {clicks}"));
    }

    pub extern "win64" fn tune_radio(frequency: f32, is_passing: bool) {
        says(format!("tune {frequency} {is_passing}"));
    }

    /// Stands in for what tells the story that something happened. The event is what the game made for it.
    pub extern "win64" fn tell_story(_story: Object, _kind: u32, event: Object) {
        const REFERENCES: usize = 0x10;
        const NUMBERS: usize = 0x18;
        let [keyword, place] = [0, 8].map(|at| id_of(read(event, at)));
        let player: Object = read(PLAYER, 0);
        let references = read::<[u32; 2]>(event, REFERENCES).map(|handle| {
            if handle == no_handle() {
                return 0;
            }
            // Only the player is there.
            let mut own = 0;
            // SAFETY: the game's own function gives the handle of something.
            unsafe {
                let handle_of: unsafe extern "win64" fn(Object, &mut u32) -> Object =
                    std::mem::transmute(0x1_4041_1410_usize);
                handle_of(player, &mut own);
            }
            assert_eq!(handle, own);
            id_of(player)
        });
        let [first, second] = references;
        let [one, other] = read::<[i32; 2]>(event, NUMBERS);
        says(format!("{keyword} {place} {first} {second} {one} {other}"));
    }

    pub extern "win64" fn rumble(motor: u32, strength: f32, seconds: f32) {
        says(format!("rumble {motor} {strength} {seconds}"));
    }

    pub extern "win64" fn shake_camera(strength: f32, from: &[f32; 3], seconds: f32, reach: f32) {
        assert_eq!(reach, 1.0);
        says(format!("shake {strength} {from:?} {seconds}"));
    }
}

/// Where the made-up world has the cell with its things.
const WORLD_CELL: usize = 0xc8;

/// What stands for no handle.
fn no_handle() -> u32 {
    const NOTHING: Object = 0x1_438c_ce04;
    read(NOTHING, 0)
}

/// The functions of the game that are stood in for.
fn replacements() -> Vec<(usize, *const c_void)> {
    use stand_ins::*;
    vec![
        (0x1_4015_2950, add_change as *const c_void),
        (0x1_4126_2e90, print as *const c_void),
        (0x1_40ae_1e90, notice as *const c_void),
        (0x1_4204_cb90, menu_message as *const c_void),
        (0x1_4040_da90, enable as *const c_void),
        (0x1_4048_1b10, enable_parent as *const c_void),
        (0x1_403f_9170, does as *const c_void),
        (0x1_4014_3720, set_open as *const c_void),
        (0x1_4008_afa0, owner_in as *const c_void),
        (0x1_403b_3420, zone_of as *const c_void),
        (0x1_4040_bc60, title_of_kind as *const c_void),
        (0x1_4047_fcc0, marker as *const c_void),
        (0x1_400d_e9e0, marker_name as *const c_void),
        (0x1_4049_6220, markers_of_world as *const c_void),
        (0x1_4040_f290, world_of as *const c_void),
        (0x1_4040_d170, enter as *const c_void),
        (0x1_40d7_7c50, warp as *const c_void),
        (0x1_40e9_c100, place_player as *const c_void),
        (0x1_4048_1020, link as *const c_void),
        (0x1_4037_f130, clear_location as *const c_void),
        (0x1_4037_fe10, set_location_value as *const c_void),
        (0x1_4038_10b0, link_locations as *const c_void),
        (0x1_4065_1a60, change_weather as *const c_void),
        (0x1_4065_1be0, set_weather as *const c_void),
        (0x1_4065_1c80, release_weather as *const c_void),
        (0x1_404b_0ac0, add_to_list as *const c_void),
        (0x1_404b_09d0, revert_list as *const c_void),
        (0x1_401e_1260, change_statistic as *const c_void),
        (0x1_4005_2af0, set_title as *const c_void),
        (0x1_400f_7a80, world_of_player as *const c_void),
        (0x1_4011_2760, first_form as *const c_void),
        (0x1_4006_6950, square as *const c_void),
        (0x1_40e9_a990, visit as *const c_void),
        (0x1_41b2_0a70, new_layer as *const c_void),
        (0x1_41b2_1fc0, allow_feature as *const c_void),
        (0x1_40e9_9870, pass_time as *const c_void),
        (0x1_40cc_1b90, switch_radio as *const c_void),
        (0x1_40cc_19d0, tune_radio as *const c_void),
        (0x1_407e_d840, tell_story as *const c_void),
        (0x1_4038_ad70, nothing as *const c_void),
        (0x1_41b2_6070, rumble as *const c_void),
        (0x1_4082_dbe0, shake_camera as *const c_void),
        // Casts to another class: nobody here has a body that could be moved.
        (0x1_4293_6c62, nothing as *const c_void),
        // Whether a cell is loaded, and what is only done for what is fixed in a world.
        (0x1_400f_73a0, nothing as *const c_void),
        (0x1_4049_5160, nothing as *const c_void),
        // Where something was at first, what quests point at, and who listens to locks and markers.
        (0x1_403f_88e0, nothing as *const c_void),
        (0x1_40ea_4b10, nothing as *const c_void),
        (0x1_4043_6740, nothing as *const c_void),
        (0x1_40e9_6e20, nothing as *const c_void),
        // Reading of plugins in between, and the sky as an object.
        (0x1_400f_9310, nothing as *const c_void),
        (0x1_400f_9340, nothing as *const c_void),
        (0x1_4012_8cb0, nothing as *const c_void),
    ]
}

/// A table of functions of the game, with some others in their places.
fn functions(from: Object, count: usize, others: &[(usize, *const c_void)]) -> Object {
    let table = room(count * 8);
    for place in 0..count {
        write(table, place * 8, read::<usize>(from, place * 8));
    }
    for &(offset, function) in others {
        write(table, offset, function);
    }
    table
}

/// What something is like when a test begins.
#[derive(Clone, Debug)]
pub struct Start {
    pub id: u32,
    pub base: u32,
    pub is_person: bool,
    pub cell: u32,
    pub position: Vec3,
    pub angle: Vec3,
    pub scale: u16,
    pub flags: u32,
    pub is_open: bool,
    /// Level, flags and how often somebody tried to open it.
    pub lock: Option<(u8, u8, u32)>,
    pub marker: Option<u8>,
}

/// What something is like now, as far as both sides have it.
#[derive(Clone, Debug, PartialEq)]
pub struct Now {
    pub position: [u32; 3],
    pub angle: [u32; 3],
    pub scale: u16,
    pub flags: u32,
    pub changes: u32,
    pub cell: u32,
    pub is_open: bool,
    pub lock: Option<(u8, u8, u32)>,
    pub marker: Option<u8>,
}

/// The flags of things that commands change.
pub const SEEN_FLAGS: u32 = 1 << 5 | 1 << 11 | 1 << 20 | 1 << 23;

/// The game with the forms of the plugin.
pub struct Original {
    pub game: MutexGuard<'static, Game>,
}

impl Original {
    pub fn new() -> Self {
        /// Whether the console prints, which each thread has for itself.
        const PRINTS: usize = 0x830;
        /// Whether other threads leave work to the main one.
        const QUEUES_TASKS: usize = 0x1_4379_05d8;
        let mut game = game();
        for (address, function) in replacements() {
            // SAFETY: the stand-ins have the signatures of the originals, and all tests here want the same.
            unsafe { game.replace(address, function) };
        }
        asking::replace_reader(&mut game);
        static IS_READY: OnceLock<()> = OnceLock::new();
        IS_READY.get_or_init(|| {
            // The game holds on to references by places in a table, which it only prepares when it starts.
            call!(game, 0x1_40d4_d320, fn());
            // Numbers that are the same each time are in a table, too.
            call!(game, 0x141b12b10, fn(u32), 5);
            make_forms(&game);
        });
        // SAFETY: the game has a flag there.
        unsafe { *game.thread_local::<bool>(PRINTS) = true };
        // SAFETY: as above. Everything that is queued is done at once then, as on the main thread.
        unsafe { *game.global::<bool>(QUEUES_TASKS) = false };
        let known = std::mem::take(&mut shared().known);
        *shared() = Shared { known, ..Shared::default() };
        Self { game }
    }

    fn global<T>(&self, address: usize, value: T) {
        // SAFETY: all of these are variables of the game with this type.
        unsafe { *self.game.global::<T>(address) = value };
    }

    /// Makes something in the world.
    pub fn add(&self, start: &Start) -> Object {
        const SIZE: usize = 0x490;
        const ACTOR: u8 = 0x41;
        /// Where the thread has whether new forms get no number.
        const HAS_NO_NUMBER: usize = 0x6fa;
        const IS_PERSISTENT: u32 = 1 << 10;

        let thing = room(SIZE);
        let has_no_number = self.game.thread_local::<bool>(HAS_NO_NUMBER);
        // SAFETY: the game has a flag there.
        let before = unsafe { has_no_number.replace(true) };
        call!(self.game, 0x1_403e_b590, fn(Object) -> Object, thing);
        // SAFETY: as above.
        unsafe { has_no_number.write(before) };
        static TABLE: OnceLock<Object> = OnceLock::new();
        let table = *TABLE.get_or_init(|| {
            let others = [
                (0x428, stand_ins::nothing as *const c_void),
                (0x460, stand_ins::nothing as *const c_void),
                // What somebody has in their hands.
                (0x488, stand_ins::nothing as *const c_void),
                (0x580, stand_ins::disable as *const c_void),
                (0x600, stand_ins::nothing as *const c_void),
            ];
            functions(read(thing, 0), 0x120, &others)
        });
        write(thing, 0, table);
        write(thing, FLAGS, start.flags | IS_PERSISTENT);
        write(thing, 0x14, start.id);
        write(thing, BASE, find(start.base));
        write(thing, POSITION, start.position.to_array());
        write(thing, ANGLE, start.angle.to_array());
        write(thing, SCALE, start.scale);
        if start.is_person {
            write(thing, 0x1a, ACTOR);
        }
        let cell = find(start.cell);
        write(thing, CELL, cell);
        if let Some((level, flags, tries)) = start.lock {
            let lock = call!(self.game, 0x1_4047_fd20, fn(Object) -> Object, thing);
            write(lock, 0, level);
            write(lock, 0x10, flags);
            write(lock, 0x14, tries);
        }
        if let Some(flags) = start.marker {
            let marker = room(0x20);
            write(marker, 0x10, flags);
            shared().markers.insert(thing, marker);
        }
        let mut shared = shared();
        shared.known.insert(start.id, thing);
        shared.places.insert(thing, cell);
        if start.is_open {
            shared.open.push(thing);
        }
        thing
    }

    fn handle(&self, thing: Object) -> u32 {
        let mut handle = 0;
        call!(self.game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, thing, &mut handle);
        handle
    }

    /// Lets a door lead to another one.
    pub fn lead(&self, from: Object, to: Object) {
        let teleport = room(0x28);
        call!(self.game, 0x1_400d_fe90, fn(Object) -> Object, teleport);
        write(teleport, 8, self.handle(to));
        call!(self.game, 0x1_4008_63c0, fn(Object, Object) -> Object, read::<Object>(from, EXTRA), teleport);
    }

    /// Lets something be there only with something else.
    pub fn depend(&self, thing: Object, parent: Object) {
        let handle = self.handle(parent);
        shared().parents.insert(thing, (parent, handle));
    }

    /// Lets one of the things be the player.
    pub fn set_player(&self, player: Object) {
        self.global(PLAYER, player);
    }

    pub fn set_in_world(&self, is_in_world: bool) {
        shared().is_in_world = is_in_world;
    }

    /// Puts all things that are outside into the made-up world, which then is the only one.
    fn fill_world(&self) {
        const THINGS: usize = 0x70;
        let things: Vec<Object> = {
            let shared = shared();
            let square = shared.known[&forms::SQUARE];
            shared.places.iter().filter(|place| *place.1 == square).map(|(&thing, _)| thing).collect()
        };
        let cell = room(0x200);
        write(cell, THINGS + 0x10, things.len() as u32);
        write(cell, THINGS, things.leak().as_ptr());
        let world = find(forms::WORLD);
        write(world, WORLD_CELL, cell);
        let handler = room(0x1000);
        write(handler, 0x758, vec![world].leak().as_ptr());
        write(handler, 0x768, 1_u32);
        self.global(DATA_HANDLER, handler);
    }

    /// Lets the game carry out a command, and what it has put off until the end of the frame. Gives back the value, if
    /// it did not fail, and what was said.
    pub fn carry_out(&self, command: &Asked, about: Object, given: &[Typed]) -> (Option<f32>, Vec<String>) {
        let needs_worlds = &*command.command.name == "ShowAllMapMarkers";
        if needs_worlds {
            self.fill_world();
        }
        let value = command.carry_out(&self.game, about, given);
        if needs_worlds {
            self.global::<Object>(DATA_HANDLER, 0);
        }
        call!(self.game, 0x1_404e_4d40, fn());
        (value, std::mem::take(&mut shared().said))
    }

    pub fn now(&self, thing: Object) -> Now {
        let bits = |at| read::<[u32; 3]>(thing, at);
        let extra = call!(self.game, 0x1_4004_36a0, fn(Object, u8) -> Object, read::<Object>(thing, EXTRA), 0x2a);
        let lock: Object = if extra == 0 { 0 } else { read(extra, 0x18) };
        let shared = shared();
        Now {
            position: bits(POSITION),
            angle: bits(ANGLE),
            scale: read(thing, SCALE),
            flags: read::<u32>(thing, FLAGS) & SEEN_FLAGS,
            changes: shared.changes.get(&thing).copied().unwrap_or(0),
            cell: id_of(read(thing, CELL)),
            is_open: shared.open.contains(&thing),
            lock: (lock != 0).then(|| (read(lock, 0), read(lock, 0x10), read(lock, 0x14))),
            marker: shared.markers.get(&thing).map(|&marker| read(marker, 0x10)),
        }
    }

    pub fn cell_flags(&self, cell: u32) -> u16 {
        read(find(cell), 0x40)
    }

    /// Sets the flags of a cell, and when the player left it.
    pub fn set_cell(&self, cell: u32, flags: u16, left_at: u32) {
        let cell = find(cell);
        write(cell, 0x40, flags);
        let extra = read::<Object>(cell, EXTRA_OF_CELL);
        call!(self.game, 0x1_4008_f9c0, fn(Object, u32), extra, left_at);
    }

    pub fn left_at(&self, cell: u32) -> u32 {
        let extra = read::<Object>(find(cell), EXTRA_OF_CELL);
        call!(self.game, 0x1_4008_f990, fn(Object) -> u32, extra)
    }

    /// How wet everything is for the shaders, and how strong the rain is.
    pub fn downpour(&self) -> [f32; 2] {
        // SAFETY: the game has a pointer to what all shaders share there.
        read(unsafe { *self.game.global::<Object>(SHADERS) }, 0x2f8)
    }

    /// Whether blocks for the game run while this many menus stop it, or without any menus yet.
    pub fn is_time_for_game(&self, menus: Option<u32>) -> bool {
        const MENUS: usize = 0x1_458d_0898;
        let ui = menus.map_or(0, |count| {
            let ui = room(0x400);
            write(ui, 0x1e0, count);
            ui
        });
        self.global(MENUS, ui);
        let mut value = 0.5;
        call!(
            self.game,
            0x1_404f_62e0,
            fn(Object, Object, Object, Object, Object, Object, &mut f32) -> bool,
            0,
            0,
            0,
            0,
            0,
            0,
            &mut value,
        );
        self.global::<Object>(MENUS, 0);
        value == 1.0
    }

    /// Whether the credits are wanted.
    pub fn plays_credits(&self) -> f32 {
        // SAFETY: the game has a pointer to a global there.
        read(unsafe { *self.game.global::<Object>(PLAY_CREDITS) }, 0x30)
    }
}

/// Makes the forms of the plugin, as far as commands look into them.
fn make_forms(game: &Game) {
    let keep = |id: u32, form: Object| {
        write(form, 0x14, id);
        shared().known.insert(id, form);
        form
    };
    let make = |tag: &[u8; 4], id: u32| keep(id, game.create_form(Tag(*tag)).unwrap().address);
    for (tag, id, flags, title) in KINDS {
        if title.is_empty() {
            let form = make(tag, id);
            write(form, FLAGS, read::<u32>(form, FLAGS) | flags);
        } else {
            keep(id, game.load_form_with(Tag(*tag), flags, 131, &forms::title(title)).address);
        }
    }
    let race = make(b"RACE", RACE);
    write(race, 0x180, HEIGHTS);
    for (id, height, is_female) in PEOPLE {
        let person = find(id);
        write(person, 0x284, height);
        write(person, 0x1b8, race);
        write(person, 0x70, u32::from(is_female));
    }
    let marker = make(b"STAT", MAP_MARKER);
    let global = |address: usize, value: Object| {
        // SAFETY: all of these are pointers.
        unsafe { *game.global::<Object>(address) = value };
    };
    global(0x1_459d_6f30, marker);
    global(0x1_459d_6f98, find(0x62));
    global(0x1_459d_6fa0, find(0x61));
    make(b"WRLD", forms::WORLD);
    for (id, ..) in CELLS {
        make(b"CELL", id);
    }
    let owner = make(b"FACT", forms::OWNER);
    for zone in ZONES {
        let form = make(b"ECZN", zone);
        write(form, 0x20, if zone == ZONES[1] { 0 } else { owner });
    }
    global(0x1_459d_6470, find(ZONES[2]));
    let message = game.load_form_with(Tag(*b"MESG"), 0, 131, &forms::title(forms::MESSAGE_TITLE)).address;
    keep(forms::MESSAGE, message);
    make(b"FLST", forms::LIST);
    make(b"WTHR", forms::WEATHER);
    make(b"KYWD", forms::KEYWORD);
    for location in forms::LOCATIONS {
        make(b"LCTN", location);
    }
    // What says whether a game is loaded just now, and how it is saved.
    global(0x1_45a7_3360, room(0x400));
    global(0x1_45aa_4278, room(0x100));
    global(PLAY_CREDITS, room(0x40));
    global(SHADERS, room(0x400));
}
