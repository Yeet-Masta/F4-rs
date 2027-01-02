//! A game with made-up markers, people and quests in the owner's worlds, which the original and ours look at.
//!
//! The worlds are the game's own, read from the owner's plugins. Everything that is in them is memory with the fields
//! that the map reads; what it asks them is answered from there.

use std::{
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    ffi::{CString, c_char, c_void},
    fs,
    sync::{Mutex, OnceLock, PoisonError},
};

use f4_core::{name::Name, random::Random};
use f4_formats::plugin::{self, Header, Item, Tag};
use f4_forms::{
    Any, FormId, Forms, Link,
    cell::Cell,
    keyword::Keyword,
    load_order::{Found, LoadOrder, Plugin, Slot},
    placed::{self, PlacedObject},
    world::World,
    world_location::WorldLocation,
};
use f4_oracle::{
    data,
    game::{Game, text},
    records::GameForm,
};
use f4_ui::pipboy::{
    data::{Group, Tree, Value},
    map::{
        Change, Corners, Guide, Known, Objective, Player, SettlementValue,
        way::{Goal, Way, WayDoor},
    },
};
use f4_world::{
    Reference, ReferenceKey, References,
    door::Door,
    extra::{MapMarker, Role},
    places::{Atlas, linked::LocationLinks, locations::Locations},
    seen::SeenCells,
    world::Worldspace,
};
use glam::{Vec2, Vec3};
use slotmap::SecondaryMap;

use super::original::{Address, call, field, nothing, set_field};

/// An object of the game.
pub type Object = usize;

/// Where the game keeps the player, what is around them, and the camera.
pub const PLAYER: usize = 0x1_45aa_4388;
pub const SURROUNDINGS: usize = 0x1_45aa_4288;
pub const CAMERA: usize = 0x1_458c_eb28;
pub const MENUS: usize = 0x1_458d_0898;

/// Where all forms have their flags, their number and the number of their type.
const FLAGS: usize = 0x10;
const NUMBER: usize = 0x14;
const TYPE: usize = 0x1a;
/// Where a cell has its own flags, whether it is loaded, what is in it, and its world.
const CELL_FLAGS: usize = 0x40;
const CELL_STATE: usize = 0x44;
const CONTENTS: usize = 0x70;
const WORLD: usize = 0xc8;

/// Where references have what the map reads.
mod reference {
    pub const COUNT: usize = 0x28;
    pub const KEYWORDS: usize = 0x50;
    pub const VALUES: usize = 0x58;
    pub const CELL: usize = 0xb8;
    pub const PLACE: usize = 0xd0;
    pub const BASE: usize = 0xe0;
    pub const EXTRA: usize = 0x100;
    /// Behind the end of the original's object: what the functions of the game are told here.
    pub const LOCATION: usize = 0x180;
    pub const MARKER: usize = 0x188;
    pub const DOOR: usize = 0x190;
    pub const DOOR_NAME: usize = 0x198;
    pub const LABELS: usize = 0x1a0;
    pub const NUMBERS: usize = 0x1b0;
    pub const PLACE_ON_MAP: usize = 0x1c0;
    pub const SIZE: usize = 0x200;
}

/// The numbers of made-up forms, in a plugin behind all others.
const OURS: u32 = 0x2000_0000;
const RAIDERS: u32 = OURS + 0x800;
const VASSALS: u32 = OURS + 0x801;
const EXCLUDED: u32 = OURS + 0x802;
const CLEARABLE: u32 = OURS + 0x803;
const SHARE: u32 = OURS + 0x804;
const WORKBENCH: u32 = OURS + 0x805;
const OTHER_ROLE: u32 = OURS + 0x806;
const LOCATIONS: u32 = OURS + 0x810;
const LOCATION_COUNT: u32 = 24;
const ZONES: u32 = OURS + 0x840;
const DOORS: u32 = OURS + 0x870;
const DOOR_COUNT: u32 = 3;
const THING: u32 = OURS + 0x880;
const NAMES: u32 = OURS + 0x890;
const ROOMS: u32 = OURS + 0x8a0;
const ROOM_COUNT: u32 = 6;
const SQUARES: u32 = OURS + 0x900;
const SQUARES_IN_WORLD: u32 = 4;
const THINGS: u32 = OURS + 0x1000;
/// Bits in the made-up keywords of a reference.
const LABELS: [(u32, u32); 3] = [(RAIDERS, 1), (VASSALS, 2), (EXCLUDED, 4)];

/// So many bytes of 0, which are never freed.
pub fn zeros(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: the tests only read fields of this type, of objects of the game or of their own.
    unsafe { field(object, offset) }
}

pub fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: as for `read`.
    unsafe { set_field(object, offset, value) };
}

pub fn set_global<T>(game: &Game, address: usize, value: T) {
    // SAFETY: the tests only write variables of this type.
    unsafe { game.global::<T>(address).write(value) };
}

/// Text that ends with a zero and lives on.
fn chars(text: &str) -> Object {
    CString::new(text).expect("no zero bytes").into_raw().expose_provenance()
}

/// An array as the game has it: where its items are, and how many.
pub fn array<T>(items: Vec<T>) -> [usize; 3] {
    let count = items.len();
    [Box::leak(items.into_boxed_slice()).as_mut_ptr().expose_provenance(), count, count]
}

// What the game asks instead of its own objects.

/// A table of functions that do nothing, but for some.
fn table(functions: &[(usize, *const c_void)]) -> Object {
    let table = zeros(0x800);
    for place in 0..0x100 {
        write(table, place * 8, nothing as *const c_void);
    }
    for (offset, function) in functions {
        write(table, *offset, *function);
    }
    table
}

unsafe extern "win64" fn location_of(reference: Object) -> Object {
    read(reference, reference::LOCATION)
}
unsafe extern "win64" fn marker_of(reference: Object) -> Object {
    read(reference, reference::MARKER)
}
unsafe extern "win64" fn door_of(reference: Object) -> Object {
    read(reference, reference::DOOR)
}
unsafe extern "win64" fn door_name(reference: Object) -> Object {
    reference + reference::DOOR_NAME
}
unsafe extern "win64" fn reference_has(labels: Object, keyword: Object, _: usize) -> bool {
    let id: u32 = read(keyword, NUMBER);
    let bit = LABELS.iter().find(|(label, _)| *label == id).map_or(0, |(_, bit)| *bit);
    read::<u32>(labels - reference::KEYWORDS, reference::LABELS) & bit != 0
}
unsafe extern "win64" fn location_has(labels: Object, keyword: Object, _: usize) -> bool {
    const KEYWORDS: usize = 0x38;
    /// Behind the end of the original's object.
    const CAN_BE_CLEARED: usize = 0x180;
    read::<u32>(keyword, NUMBER) == CLEARABLE && read(labels - KEYWORDS, CAN_BE_CLEARED)
}
/// Which of the numbers of a workbench an actor value is.
fn number_of(value: Object) -> usize {
    match read::<u32>(value, NUMBER) {
        1 => 1,
        2 => 2,
        _ => 0,
    }
}
unsafe extern "win64" fn value_now(values: Object, value: Object) -> f32 {
    read(values - reference::VALUES, reference::NUMBERS + number_of(value) * 4)
}
unsafe extern "win64" fn base_value(values: Object, value: Object) -> f32 {
    assert_eq!(number_of(value), 1, "only the population");
    read(values - reference::VALUES, reference::NUMBERS + 12)
}
unsafe extern "win64" fn own_name(names: Object) -> *const u8 {
    const NAME: usize = 0x20;
    read(names, NAME)
}

thread_local! {
    static LOCATION_OF_CELL: RefCell<HashMap<Object, Object>> = RefCell::default();
    /// The player's cell, what they saw, the world of the map, and whether the camera is that of V.A.T.S.
    static NOW: RefCell<Now> = RefCell::default();
}

/// What the game is told of things that are not its own here.
#[derive(Debug, Default)]
pub struct Now {
    seen: SeenCells,
    place: Option<f4_world::cells::Place>,
    map_world: Object,
    has_other_camera: bool,
    corners: [[f32; 3]; 3],
    default_objects: Object,
}

unsafe extern "win64" fn location_of_cell(cell: Object) -> Object {
    LOCATION_OF_CELL.with_borrow(|all| all.get(&cell).copied().unwrap_or(0))
}
unsafe extern "win64" fn how_much_is_seen(place: *const [f32; 3]) -> u32 {
    // SAFETY: the game gives a place.
    let [x, y, _] = unsafe { *place };
    NOW.with_borrow(|now| match now.place {
        Some(f4_world::cells::Place::Square(world, _)) => {
            let square = f4_world::places::square_at(Vec2::new(x, y)).map(|number| number as i16);
            now.seen.brightness(f4_world::cells::Place::Square(world, square), Vec2::new(x, y))
        }
        Some(room) => now.seen.brightness(room, Vec2::new(x, y)),
        None => 0,
    })
}
unsafe extern "win64" fn map_world() -> Object {
    NOW.with_borrow(|now| now.map_world)
}
unsafe extern "win64" fn has_other_camera(_: usize, _: u32) -> bool {
    NOW.with_borrow(|now| now.has_other_camera)
}
unsafe extern "win64" fn local_corners(left: *mut [f32; 3], right: *mut [f32; 3], lower: *mut [f32; 3]) {
    let corners = NOW.with_borrow(|now| now.corners);
    // SAFETY: the game has places for all three.
    unsafe {
        *left = corners[0];
        *right = corners[1];
        *lower = corners[2];
    }
}
/// `TESWorldSpace::GetMapNameForLocation`, which needs the list of all regions. `places.rs` compares it with ours.
unsafe extern "win64" fn name_of_place(world: Object, place: *const [f32; 3]) -> Object {
    type Make = unsafe extern "win64" fn(*mut usize, *const c_char) -> Address;
    let forms = &RECORDS.get().expect("the records are read").forms;
    let world = Link::new(FormId(read(world, NUMBER)));
    // SAFETY: the game gives a place.
    let [x, y, _] = unsafe { *place };
    let point = Vec2::new(x, y);
    let cell = Worldspace::new(world, forms).and_then(|world| world.cell_at(point));
    let name = f4_world::places::regions::map_name(world, cell, point, forms);
    let name = CString::new(if name.is_empty() { "Wilderness" } else { name }).expect("no zero bytes");
    let made = Box::leak(Box::new(0_usize));
    // SAFETY: the signature of the constructor of `BGSLocalizedString`.
    unsafe { std::mem::transmute::<usize, Make>(0x1_41b4_2740)(made, name.as_ptr()) };
    std::ptr::from_mut(made).expose_provenance()
}
unsafe extern "win64" fn default_objects() -> Object {
    NOW.with_borrow(|now| now.default_objects)
}
/// `SetLocationOnReference`, without what follows from it in the world.
unsafe extern "win64" fn move_reference(reference: Object, place: *const [f32; 3]) {
    // SAFETY: the game gives a place.
    write(reference, reference::PLACE, unsafe { *place });
}
unsafe extern "win64" fn targets_of_quest(_: Object, quest: *const Object, targets: *mut usize) -> bool {
    const HAS_TARGETS: usize = 0x180;
    // SAFETY: the game gives a pointer to a quest, and wants to have one.
    unsafe {
        *targets = usize::from(read::<bool>(*quest, HAS_TARGETS));
        *targets != 0
    }
}
unsafe extern "win64" fn text_of_objective(objective: *const Object, text: Object) {
    const TEXT: usize = 0x40;
    type Set = unsafe extern "win64" fn(Object, *const c_char, u32) -> bool;
    // SAFETY: the signature of `BSString::Set`, and the game gives an objective and a text.
    unsafe { std::mem::transmute::<usize, Set>(0x1_4004_4040)(text, read(*objective, TEXT), 0) };
}
unsafe extern "win64" fn marker_of_workbench(handle: *mut u32, workbench: Object) -> *mut u32 {
    // SAFETY: the game has a place for a handle.
    unsafe { *handle = read(workbench, reference::PLACE_ON_MAP) };
    handle
}
unsafe extern "win64" fn no_workbenches() -> Object {
    static NONE: [u64; 3] = [0; 3];
    NONE.as_ptr().expose_provenance()
}

/// The forms that the game finds by number.
static KNOWN: Mutex<Option<HashMap<u32, Object>>> = Mutex::new(None);
/// How the numbers of the plugin that is read become those of the load order, by their highest byte.
static MASTERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

pub extern "win64" fn find_form(number: u32) -> Object {
    let known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.as_ref().and_then(|known| known.get(&number).copied()).unwrap_or(0)
}
fn add_form(number: u32, form: Object) {
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    known.get_or_insert_default().insert(number, form);
}
/// Stands in for `TESForm::AddCompileIndex`, as the game has no list of plugins here.
extern "win64" fn adjust_number(number: &mut u32, _: Object) {
    let masters = MASTERS.lock().unwrap_or_else(PoisonError::into_inner);
    if *number >= 0x800
        && let Some(&last) = masters.last()
    {
        *number = masters.get((*number >> 24) as usize).copied().unwrap_or(last) | *number & 0xff_ffff;
    }
}

/// All functions of the game that have others here.
pub fn replaced() -> Vec<(usize, *const c_void)> {
    let mut all: Vec<(usize, *const c_void)> = vec![
        (0x1_4015_2c90, find_form as *const c_void),
        (0x1_4015_49f0, adjust_number as *const c_void),
        (0x1_4047_fcc0, marker_of as *const c_void),
        (0x1_4047_fc20, door_of as *const c_void),
        (0x1_4008_b8c0, door_name as *const c_void),
        (0x1_403a_f4d0, location_of_cell as *const c_void),
        (0x1_403c_1b20, how_much_is_seen as *const c_void),
        (0x1_4084_1230, map_world as *const c_void),
        (0x1_4124_e7f0, has_other_camera as *const c_void),
        (0x1_40b8_8720, local_corners as *const c_void),
        (0x1_4006_b2a0, default_objects as *const c_void),
        (0x1_4049_39f0, name_of_place as *const c_void),
        (0x1_4040_c060, move_reference as *const c_void),
        (0x1_40ea_4cf0, targets_of_quest as *const c_void),
        (0x1_4056_84f0, text_of_objective as *const c_void),
        (0x1_401f_5860, marker_of_workbench as *const c_void),
        (0x1_401f_65e0, no_workbenches as *const c_void),
    ];
    // Listening to events, noting changes for a save, and the land of worlds far away.
    let others = [
        0x1_40e9_6dc0_usize,
        0x1_40c2_bf30,
        0x1_40c2_ef10,
        0x1_40c2_ed60,
        0x1_405d_4190,
        0x1_40e9_7310,
        0x1_40e9_5d70,
        0x1_40e9_65e0,
        0x1_40b8_5a30,
        0x1_4043_6650,
        0x1_4015_2950,
        0x1_4015_29b0,
        0x1_4015_3f00,
        0x1_407c_0ec0,
    ];
    all.extend(others.map(|address| (address, nothing as *const c_void)));
    all
}

// Records

fn bytes_field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}
fn numbers(tag: &[u8; 4], numbers: &[u32]) -> Vec<u8> {
    bytes_field(tag, &numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>())
}
fn words(tag: &[u8; 4], text: &str) -> Vec<u8> {
    bytes_field(tag, &[text.as_bytes(), &[0]].concat())
}
const VERSION: u32 = 131;
fn head(tag: &[u8; 4], size: usize, numbers: [u32; 4]) -> Vec<u8> {
    let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
    tag.iter().copied().chain((size as u32).to_le_bytes()).chain(numbers).collect()
}
fn record(tag: &[u8; 4], id: u32, flags: u32, fields: &[Vec<u8>]) -> Vec<u8> {
    let data = fields.concat();
    [head(tag, data.len(), [flags, id, 0, VERSION]), data].concat()
}
fn group(label: [u8; 4], kind: u32, records: &[Vec<u8>]) -> Vec<u8> {
    const HEAD: usize = 24;
    let contents = records.concat();
    [head(b"GRUP", HEAD + contents.len(), [u32::from_le_bytes(label), kind, 0, 0]), contents].concat()
}

/// A plugin of the owner with its worlds only, and nothing in them.
fn worlds_of(plugin: &Plugin, data: &[u8]) -> Vec<(FormId, u32, u16, Vec<u8>)> {
    let mut worlds = Vec::new();
    for item in plugin::read(data).unwrap().1 {
        let Item::Group(group) = item.unwrap() else { continue };
        if group.kind != f4_formats::plugin::GroupKind::Type(Tag(*b"WRLD")) {
            continue;
        }
        for item in group.items {
            if let Item::Record(record) = item.unwrap() {
                let data = record.data().unwrap().into_owned();
                // Heights and large things of whole worlds are of no use here.
                let fields = f4_formats::plugin::Fields::new(&data).map(Result::unwrap);
                let fields = fields.filter(|field| ![*b"RNAM", *b"OFST", *b"CLSZ", *b"MHDT"].contains(&field.tag.0));
                // Names are numbers in another file, which neither side has.
                let name = format!("World {:x}", record.id);
                // Some worlds are not on the map. Few of the owner's are.
                let is_hidden = record.id % 7 == 3;
                // Nobody can travel from some others.
                const NO_TRAVEL: u8 = 1 << 1;
                let flags = if record.id % 7 > 4 { NO_TRAVEL } else { 0 };
                let data = fields.flat_map(|field| match &field.tag.0 {
                    b"FULL" => words(b"FULL", &name),
                    b"DATA" => bytes_field(b"DATA", &[&[field.data[0] | flags], &field.data[1..]].concat()),
                    b"ONAM" if is_hidden => numbers(b"ONAM", &[-1.0_f32, 0.0, 0.0, 0.0].map(f32::to_bits)),
                    tag => bytes_field(tag, field.data),
                });
                let data = data.collect();
                worlds.push((plugin.form_id(record.id), record.id, record.version, data));
            }
        }
    }
    worlds
}

/// The records, which are read once, and the game's objects for them.
pub struct Records {
    pub forms: Forms,
    pub atlas: Atlas,
    /// The world of each square of land, and where it is.
    squares: Vec<(FormId, [i16; 2])>,
    objects: HashMap<u32, Object>,
}

static RECORDS: OnceLock<Records> = OnceLock::new();

impl Records {
    /// The game's object for a form.
    pub fn object(&self, id: u32) -> Object {
        find_form(id)
    }
}

/// The records for all tests: the worlds of the owner, and made-up places in them.
pub fn records(game: &Game) -> &'static Records {
    let records = RECORDS.get_or_init(|| read_records(game));
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some(records.objects.clone());
    records
}

fn owned_plugins() -> Vec<(Plugin, Vec<u8>)> {
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let header = plugin::read(&data).unwrap().0;
        contents.insert(name.clone(), data);
        Found { name, written: path.metadata().unwrap().modified().unwrap(), header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let plugins = order.plugins().iter().map(|plugin| {
        // The game takes the number of a translated text for a text here, so ours has to do the same.
        let header = Header { localized: false, ..plugin.header.clone() };
        (Plugin { header, ..plugin.clone() }, contents.remove(&plugin.name).unwrap())
    });
    plugins.collect()
}

fn read_records(game: &Game) -> Records {
    const LOCATION_OF_WORLD: u32 = 1;
    *KNOWN.lock().unwrap_or_else(PoisonError::into_inner) = Some(HashMap::new());
    let mut forms = Forms::default();
    let mut atlas = Atlas::default();
    let mut worlds: Vec<FormId> = Vec::new();
    let mut masters_of_world = HashMap::new();
    for (plugin, data) in owned_plugins() {
        let found = worlds_of(&plugin, &data);
        let masters: Vec<u32> =
            (0..=plugin.masters.len() as u32).map(|place| plugin.form_id(place << 24 | 0xfff).0 & !0xfff).collect();
        let mut bytes = Vec::new();
        for (id, raw, version, data) in found {
            bytes.push([head(b"WRLD", data.len(), [0, raw, 0, version.into()]), data.clone()].concat());
            let form = match find_form(id.0) {
                0 => {
                    let form = game.create_form(Tag(*b"WRLD")).unwrap().address;
                    write(form, NUMBER, id.0);
                    add_form(id.0, form);
                    worlds.push(id);
                    form
                }
                form => form,
            };
            game.load_form_again(&GameForm { address: form }, Tag(*b"WRLD"), version, &data);
            masters_of_world.insert(id, masters.clone());
        }
        let bytes = [head(b"TES4", 0, [1, 0, 0, VERSION]), group(*b"WRLD", 0, &bytes)].concat();
        forms.load(&plugin, &bytes, None).unwrap();
        atlas.follow(&plugin, &bytes, &forms).unwrap();
    }
    for id in &worlds {
        // The parent is all that matters of what a world links to.
        const PARENT: usize = 0x1b8;
        let parent = forms.get(Link::<World>::new(*id)).unwrap().data.parent;
        let _ = (PARENT, parent);
        *MASTERS.lock().unwrap_or_else(PoisonError::into_inner) = masters_of_world[id].clone();
        initialize(game, find_form(id.0));
    }
    MASTERS.lock().unwrap_or_else(PoisonError::into_inner).clear();

    let mut random = Random::new(99);
    let mut squares = Vec::new();
    let mut cells_of_worlds = Vec::new();
    for (place, world) in worlds.iter().enumerate() {
        let cells = (0..SQUARES_IN_WORLD).map(|index| {
            let id = SQUARES + place as u32 * SQUARES_IN_WORLD + index;
            let at = [index as i32 * 3 - 4, random.below(9) as i32 - 4];
            squares.push((*world, at.map(|number| number as i16)));
            let location = LOCATIONS + random.below(LOCATION_COUNT);
            let fields = [
                words(b"FULL", "a square"),
                bytes_field(b"DATA", &[0, 0]),
                numbers(b"XCLC", &[at[0] as u32, at[1] as u32, 0]),
                numbers(b"XLCN", &[location]),
            ];
            record(b"CELL", id, 0, &fields)
        });
        let cells: Vec<_> = cells.collect();
        cells_of_worlds.push(group(world.0.to_le_bytes(), LOCATION_OF_WORLD, &cells));
    }
    let made_up = made_up_records(&mut random);
    let bytes = [head(b"TES4", 0, [1, 0, 0, VERSION]), made_up, group(*b"WRLD", 0, &cells_of_worlds)].concat();
    let plugin = Plugin {
        name: "made up.esm".into(),
        header: Header::default(),
        slot: Slot::Normal(0x20),
        masters: (0..0x20).map(Slot::Normal).collect(),
    };
    forms.load(&plugin, &bytes, None).unwrap();
    atlas.follow(&plugin, &bytes, &forms).unwrap();

    for cell in &forms.cells {
        let object = game.create_form(Tag(*b"CELL")).unwrap().address;
        let title = cell.data.title.as_deref().unwrap_or_default();
        let fields = [words(b"FULL", title), bytes_field(b"DATA", &(u16::from(cell.data.is_room())).to_le_bytes())];
        game.load_form_again(&GameForm { address: object }, Tag(*b"CELL"), VERSION as u16, &fields.concat());
        write(object, NUMBER, cell.id.0);
        assert_eq!(read::<u16>(object, CELL_FLAGS) & 1, u16::from(cell.data.is_room()));
        write(object, WORLD, cell.data.world.filter(|_| !cell.data.is_room()).map_or(0, |world| find_form(world.id.0)));
        write(object, CELL_STATE, 8_u8);
        add_form(cell.id.0, object);
    }
    let objects = KNOWN.lock().unwrap_or_else(PoisonError::into_inner).clone().unwrap();
    Records { forms, atlas, squares, objects }
}

/// Lets the game link a form to others, as it does once all plugins are read.
fn initialize(game: &Game, form: Object) {
    const INITIALIZE: usize = 0x16 * 8;
    const SAVED_GAME: usize = 0x1_45a7_3360;
    const SAVED_GAME_FLAGS: usize = 0x360;
    const IS_SAVING: u32 = 1 << 1;
    static NO_SAVED_GAME: OnceLock<Object> = OnceLock::new();
    let saved = *NO_SAVED_GAME.get_or_init(|| zeros(0x1000));
    write(saved, SAVED_GAME_FLAGS, IS_SAVING);
    set_global(game, SAVED_GAME, saved);
    call!(game, read::<usize>(read(form, 0), INITIALIZE), (Object), form);
    write(saved, SAVED_GAME_FLAGS, 0_u32);
}

fn made_up_records(random: &mut Random) -> Vec<u8> {
    let named = [
        ("MapMarkerRaider_DO", RAIDERS),
        ("MapMarkerVassal_DO", VASSALS),
        ("MapMarkerAlwaysExclude_DO", EXCLUDED),
        ("WorkshopLocRefType_DO", WORKBENCH),
        ("WorkshopLocationShareResourcesKeyword", SHARE),
    ];
    let defaults: Vec<_> = named
        .iter()
        .zip(OURS + 0x7000..)
        .map(|((name, form), id)| record(b"DFOB", id, 0, &[words(b"EDID", name), numbers(b"DATA", &[*form])]))
        .collect();
    let list = [record(b"DOBJ", OURS + 0x7100, 0, &[numbers(b"DNAM", &[u32::from_le_bytes(*b"KWDO"), CLEARABLE])])];
    let keywords: Vec<_> = [RAIDERS, VASSALS, EXCLUDED, CLEARABLE, SHARE].map(|id| record(b"KYWD", id, 0, &[])).into();
    let roles: Vec<_> = [WORKBENCH, OTHER_ROLE].map(|id| record(b"LCRT", id, 0, &[])).into();
    let locations = (0..LOCATION_COUNT).map(|index| {
        let mut fields = vec![words(b"FULL", "a location")];
        if random.below(2) == 0 {
            fields.extend([numbers(b"KSIZ", &[1]), numbers(b"KWDA", &[CLEARABLE])]);
        }
        // What is special there: some other thing, then a workbench, which need not be in the world.
        let special = |role: u32, thing: u32| [role, thing, 0, 0];
        let mut all = Vec::new();
        if random.below(3) == 0 {
            all.extend(special(OTHER_ROLE, THINGS));
        }
        if index % 3 != 0 {
            all.extend(special(WORKBENCH, workbench_of(index)));
        }
        fields.push(numbers(b"LCSR", &all));
        if random.below(4) > 0 {
            fields.push(numbers(b"MNAM", &[THINGS + random.below(MARKERS)]));
        }
        record(b"LCTN", LOCATIONS + index, 0, &fields)
    });
    let locations: Vec<_> = locations.collect();
    let zones: Vec<_> = (0..LOCATION_COUNT)
        .map(|index| record(b"ECZN", ZONES + index, 0, &[numbers(b"DATA", &[0, LOCATIONS + index, 0])]))
        .collect();
    let doors: Vec<_> = (0..DOOR_COUNT)
        .map(|index| {
            let leads = if index == 1 { numbers(b"TNAM", &[THINGS]) } else { Vec::new() };
            record(b"DOOR", DOORS + index, 0, &[leads])
        })
        .chain([record(b"DOOR", 4, 0, &[])])
        .collect();
    let names = [words(b"FULL", "behind the curtain"), words(b"FULL", "")];
    let names: Vec<_> = names.into_iter().zip(NAMES..).map(|(name, id)| record(b"MESG", id, 0, &[name])).collect();
    let rooms: Vec<_> = (0..ROOM_COUNT)
        .map(|index| {
            let fields = [
                words(b"FULL", ["the cellar", "", "the attic"][index as usize % 3]),
                bytes_field(b"DATA", &[1, 0]),
                numbers(b"XLCN", &[LOCATIONS + random.below(LOCATION_COUNT)]),
            ];
            record(b"CELL", ROOMS + index, 0, &fields)
        })
        .collect();
    let all: [([u8; 4], &[Vec<u8>]); 9] = [
        (*b"KYWD", &keywords),
        (*b"LCRT", &roles),
        (*b"DFOB", &defaults),
        (*b"DOBJ", &list),
        (*b"LCTN", &locations),
        (*b"ECZN", &zones),
        (*b"DOOR", &doors),
        (*b"MESG", &names),
        (*b"CELL", &rooms),
    ];
    all.into_iter().flat_map(|(tag, records)| group(tag, 0, records)).collect()
}

/// How many references are markers, and how many are doors. The workbenches and a few other things come behind them.
pub const MARKERS: u32 = 30;
const PLACED_DOORS: u32 = 24;
const OTHERS: u32 = 8;

fn workbench_of(location: u32) -> u32 {
    THINGS + MARKERS + PLACED_DOORS + location
}

/// One thing of each side.
#[derive(Clone, Copy, Debug)]
pub struct Thing {
    pub key: ReferenceKey,
    pub object: Object,
    pub handle: u32,
}

/// The state of a game, for both.
pub struct Stage {
    pub records: &'static Records,
    pub references: References,
    placed: SecondaryMap<ReferenceKey, PlacedObject>,
    pub locations: Locations,
    location_objects: Vec<Object>,
    pub links: LocationLinks,
    pub seen: SeenCells,
    pub things: Vec<Thing>,
    pub player: Thing,
    pub state: Player,
    is_paused: bool,
    pub changes: Vec<Change>,
    pub map_world: Option<Link<World>>,
    markers: Vec<ReferenceKey>,
    around: Vec<Vec<ReferenceKey>>,
    objectives: Vec<Objective>,
    pub own_marker: Option<Goal>,
    power_armor: Option<Goal>,
    corners: Option<Corners>,
    quests: Vec<Object>,
    pub ways: HashMap<(ReferenceKey, ReferenceKey), Way>,
    pub way_out: Option<Way>,
}

fn coordinate(random: &mut Random, most: u32) -> f32 {
    random.below(most * 2) as f32 - most as f32 + random.below(8) as f32 / 8.0
}

impl Stage {
    pub fn new(game: &Game, random: &mut Random) -> Self {
        static IS_PREPARED: OnceLock<()> = OnceLock::new();
        IS_PREPARED.get_or_init(|| {
            // The places that references are known by, which the game only prepares when it starts.
            call!(game, 0x1_40d4_d320, (),);
        });
        let records = records(game);
        set_forms(game);
        let mut references = References::default();
        let player =
            Thing { key: references.add(Reference::actor(FormId(0x14))).unwrap(), object: zeros(0x1000), handle: 0 };
        let mut stage = Self {
            records,
            references,
            placed: SecondaryMap::new(),
            locations: Locations::default(),
            location_objects: Vec::new(),
            links: LocationLinks::default(),
            seen: SeenCells::default(),
            things: Vec::new(),
            player,
            state: Player { key: player.key, last_world: None, last_outside: None, heading: 0.0, north: 0.0 },
            is_paused: false,
            changes: Vec::new(),
            map_world: None,
            markers: Vec::new(),
            around: Vec::new(),
            objectives: Vec::new(),
            own_marker: None,
            power_armor: None,
            corners: None,
            quests: Vec::new(),
            ways: HashMap::new(),
            way_out: None,
        };
        stage.player.handle = make_reference(game, stage.player.object, 0x14, 0);
        set_global(game, PLAYER, stage.player.object);
        set_global(game, PLAYER_HANDLE, stage.player.handle);
        set_global(game, SURROUNDINGS, zeros(0x1000));
        set_global(game, CAMERA, zeros(0x1000));
        set_global(game, MENUS, zeros(0x1000));
        NOW.with_borrow_mut(|now| {
            let objects = zeros(0x1000);
            write(objects, 0x818, keyword(CLEARABLE));
            now.default_objects = objects;
        });
        stage.add_locations(random);
        stage.add_things(game, random);
        stage.add_links(random);
        stage.move_player(game, random);
        stage.change_markers(game, random);
        stage.change_goals(random);
        stage.change_quests(game, random);
        stage.change_corners(random);
        stage
    }

    fn add_locations(&mut self, random: &mut Random) {
        const MARKER: usize = 0x70;
        const KEYWORDS: usize = 0x38;
        const SPECIAL: usize = 0x80;
        const CAN_BE_CLEARED: usize = 0x180;
        let keywords = table(&[(8, location_has as *const c_void)]);
        LOCATION_OF_CELL.with_borrow_mut(HashMap::clear);
        for index in 0..LOCATION_COUNT {
            let link = Link::<WorldLocation>::new(FormId(LOCATIONS + index));
            let record = &self.records.forms.get(link).unwrap().data;
            let object = zeros(0x200);
            write(object, NUMBER, link.id.0);
            write(object, KEYWORDS, keywords);
            write(object, CAN_BE_CLEARED, record.keywords.0.contains(&Link::new(FormId(CLEARABLE))));
            write(object, MARKER, NO_HANDLE);
            let special = record.special_references.iter().map(|special| {
                let thing = special.reference.reference.map_or(0, |thing| thing.id.0);
                [keyword(special.kind.id.0), thing as usize, 0]
            });
            write(object, SPECIAL, array(special.collect::<Vec<_>>()));
            self.location_objects.push(object);
            add_form(link.id.0, object);
            if random.below(3) > 0 {
                self.locations.load_cell(link, &self.records.forms);
                write(object, FLAGS, 1_u32 << 11);
            }
        }
        for cell in &self.records.forms.cells {
            let location = cell.data.location.unwrap();
            let object = self.location_objects[(location.id.0 - LOCATIONS) as usize];
            LOCATION_OF_CELL.with_borrow_mut(|all| all.insert(find_form(cell.id.0), object));
        }
    }

    fn add_things(&mut self, game: &Game, random: &mut Random) {
        const MARKER_OF_LOCATION: usize = 0x70;
        let forms = &self.records.forms;
        let cells: Vec<Link<Cell>> = forms.cells.iter().map(|cell| Link::new(cell.id)).collect();
        for index in 0..MARKERS + PLACED_DOORS + LOCATION_COUNT + OTHERS {
            let id = THINGS + index;
            let object = zeros(reference::SIZE);
            // One is not in the world now and then. The markers of locations can be anywhere.
            const WORKBENCHES: u32 = MARKERS + PLACED_DOORS;
            let is_workbench = (WORKBENCHES..WORKBENCHES + LOCATION_COUNT).contains(&index);
            if is_workbench && random.below(6) == 0 {
                continue;
            }
            let cell = cells[random.below(cells.len() as u32) as usize];
            let position = self.place_in(cell, random);
            let base = match index {
                0..MARKERS => THING,
                _ if is_workbench => THING,
                _ if random.below(8) == 0 => 4,
                _ => DOORS + random.below(DOOR_COUNT),
            };
            let mut thing = Reference::object(FormId(id));
            thing.cell = Some(cell);
            thing.position = position;
            thing.base = Some(Link::new(FormId(base)));
            thing.flags = if random.below(8) == 0 { Reference::DISABLED } else { 0 };
            if random.below(12) == 0 {
                thing.flags |= 1 << 5;
            }
            let flags = thing.flags;
            let key = self.references.add(thing).unwrap();
            let handle = make_reference(game, object, id, flags);
            write(object, reference::CELL, find_form(cell.id.0));
            write(object, reference::PLACE, position.to_array());
            write(object, reference::BASE, base_object(base));
            self.things.push(Thing { key, object, handle });
            add_form(id, object);

            let mut record = PlacedObject::default();
            if index < MARKERS {
                let location = (random.below(5) > 0).then(|| random.below(LOCATION_COUNT));
                self.add_marker(key, object, location, &mut record, random);
            } else if is_workbench {
                let labels = if random.below(2) == 0 { 0 } else { 1 << random.below(3) };
                write(object, reference::LABELS, labels);
                write(object, reference::NUMBERS, settlement_numbers(random));
            }
            self.placed.insert(key, record);
        }
        for index in MARKERS as usize..self.things.len() {
            let thing = self.things[index];
            let base = self.references.get(thing.key).unwrap().base.unwrap().id.0;
            if base == THING {
                continue;
            }
            if random.below(3) == 0 {
                // The original crashes at a door that leads to a place by chance and says nothing about that.
                if base == DOORS + 1 {
                    self.placed[thing.key].teleport_name = Some(Link::new(FormId(NAMES)));
                    write(thing.object, reference::DOOR_NAME, shared_text(game, "behind the curtain"));
                }
                continue;
            }
            let other = &self.things[random.below(self.things.len() as u32) as usize];
            let (other, is_there) = (*other, random.below(5) > 0);
            let id = if is_there { self.references.get(other.key).unwrap().id() } else { FormId(1) };
            let door = Door { other: Some(Link::<Any>::new(id)), ..Door::default() };
            self.references.extra.doors.insert(thing.key, door);
            let teleport = zeros(0x40);
            write(teleport, 8, if is_there { other.handle } else { NO_HANDLE });
            write(thing.object, reference::DOOR, teleport);
            let name = random.below(4);
            if name < 2 {
                self.placed[thing.key].teleport_name = Some(Link::new(FormId(NAMES + name)));
            }
            write(
                thing.object,
                reference::DOOR_NAME,
                shared_text(game, if name == 0 { "behind the curtain" } else { "" }),
            );
        }
        for (object, place) in self.location_objects.iter().zip(0..) {
            let record = &forms.get(Link::<WorldLocation>::new(FormId(LOCATIONS + place))).unwrap().data;
            let marker = record.marker.and_then(|marker| self.references.key(marker.id));
            let marker = marker.and_then(|marker| self.things.iter().find(|thing| thing.key == marker));
            write(*object, MARKER_OF_LOCATION, marker.map_or(NO_HANDLE, |marker| marker.handle));
        }
        self.around = forms.cells.iter().map(|_| Vec::new()).collect();
        for (cell, contents) in forms.cells.iter().zip(&mut self.around) {
            let inside = self.things.iter().filter(|thing| {
                self.references.get(thing.key).is_some_and(|reference| reference.cell == Some(Link::new(cell.id)))
            });
            let inside: Vec<_> = inside.copied().collect();
            write(find_form(cell.id.0), CONTENTS, array(inside.iter().map(|thing| thing.object).collect::<Vec<_>>()));
            *contents = inside.iter().map(|thing| thing.key).collect();
        }
    }

    fn add_marker(
        &mut self,
        key: ReferenceKey,
        object: Object,
        location: Option<u32>,
        record: &mut PlacedObject,
        random: &mut Random,
    ) {
        thread_local!(static NAMED: Object = table(&[(0x40, own_name as *const c_void)]));
        const KINDS: [u16; 5] = [0, 12, 66, 67, 77];
        let marker = zeros(0x40);
        let (flags, kind) = (random.below(8) as u8, KINDS[random.below(5) as usize]);
        let name = ["Sanctuary", "Diamond City", "", "sanctuary"][random.below(4) as usize];
        write(marker, 0, NAMED.with(|table| *table));
        write(marker, 0x10, flags);
        write(marker, 0x12, kind);
        write(marker, 0x20, chars(name));
        write(object, reference::MARKER, marker);
        record.marker = Some(Box::new(placed::MapMarker { name: Some(name.to_owned()), flags, kind }));
        self.references.extra.map_markers.insert(key, MapMarker { flags });
        let role =
            Role { encounter_zone: location.map(|location| Link::new(FormId(ZONES + location))), ..Role::default() };
        // Without an area of its own, a marker belongs to where it is.
        let position = self.references.get(key).unwrap().position.truncate();
        self.references.extra.roles.insert(key, role);
        let location = self.records.atlas.first_location_of(key, position, &self.references, &self.records.forms);
        let location = location.map_or(0, |location| self.location_objects[(location.id.0 - LOCATIONS) as usize]);
        write(object, reference::LOCATION, location);
        self.markers.push(key);
    }

    fn add_links(&mut self, random: &mut Random) {
        for _ in 0..random.below(8) {
            let [one, other] = [0; 2].map(|_| Link::new(FormId(LOCATIONS + random.below(LOCATION_COUNT))));
            self.links.add(one, other, Link::new(FormId(SHARE)));
        }
    }

    /// A place in a cell.
    fn place_in(&self, cell: Link<Cell>, random: &mut Random) -> Vec3 {
        let corner = match (cell.id.0.checked_sub(SQUARES)).and_then(|index| self.records.squares.get(index as usize)) {
            Some((_, square)) => Vec2::from(square.map(f32::from)) * 4096.0 + 2048.0,
            None => Vec2::ZERO,
        };
        let height = [0.0, 249.0, 250.0, 251.0, 1024.0, 1025.0, -700.0][random.below(7) as usize];
        (corner + Vec2::from([0; 2].map(|_| coordinate(random, 2000)))).extend(height)
    }

    pub fn thing(&self, random: &mut Random) -> Thing {
        self.things[random.below(self.things.len() as u32) as usize]
    }

    /// Puts the player somewhere, and looks around.
    pub fn move_player(&mut self, game: &Game, random: &mut Random) {
        const LAST_WORLD: usize = 0x8b0;
        const LAST_PLACE: usize = 0x8b8;
        const YAW: usize = 0x194;
        const PAUSES: usize = 0x1e0;
        const ROOM: usize = 0x58;
        let forms = &self.records.forms;
        let cell = if random.below(4) == 0 { self.references.get(self.player.key).unwrap().cell } else { None };
        // Near the things, so that they are not all of another world.
        let cell = cell.or_else(|| self.references.get(self.thing(random).key).unwrap().cell).unwrap();
        let position = self.place_in(cell, random);
        let player = self.references.get_mut(self.player.key).unwrap();
        player.cell = Some(cell);
        player.position = position;
        let object = self.player.object;
        write(object, reference::CELL, find_form(cell.id.0));
        write(object, reference::PLACE, position.to_array());

        let record = forms.get(cell).unwrap();
        let world = record.data.world.filter(|_| !record.data.is_room());
        let any_world = forms.worlds.iter().nth(random.below(forms.worlds.len() as u32) as usize);
        self.state.last_world = any_world.map(|world| Link::new(world.id)).filter(|_| random.below(3) > 0);
        write(object, LAST_WORLD, self.state.last_world.map_or(0, |world| find_form(world.id.0)));
        let place = (random.below(2) == 0).then(|| Vec3::from([0; 3].map(|_| coordinate(random, 50_000))));
        self.state.last_outside = place;
        // SAFETY: what the game has for a place that there is not.
        let nowhere = unsafe { *game.global::<[f32; 3]>(NOWHERE) };
        write(object, LAST_PLACE, place.map_or(nowhere, Vec3::into));

        let is_whole_circle = random.below(20) == 0;
        self.state.heading = if is_whole_circle { std::f32::consts::TAU } else { coordinate(random, 20) };
        self.state.north = 0.0;
        // SAFETY: the test has put these objects there.
        let [camera, menus, around] =
            [CAMERA, MENUS, SURROUNDINGS].map(|address| unsafe { *game.global::<Object>(address) });
        write(camera, YAW, self.state.heading);
        self.is_paused = random.below(6) == 0;
        let is_menu = random.below(2) == 0;
        write(menus, PAUSES, u32::from(self.is_paused && is_menu));
        write(around, ROOM, if record.data.is_room() { find_form(cell.id.0) } else { 0 });

        // The squares around the player. That they are of other worlds does not matter.
        const GRID: usize = 0x18;
        const SIDE: usize = 9;
        let grid = zeros(0x20);
        let all: Vec<_> = forms.cells.iter().filter(|cell| !cell.data.is_room()).collect();
        let mut squares = vec![0_usize; SIDE * SIDE];
        for (square, cell) in squares.iter_mut().zip(&all) {
            *square = find_form(cell.id.0);
        }
        write(grid, 0x10, SIDE as u32);
        write(grid, 0x18, Box::leak(squares.into_boxed_slice()).as_ptr());
        write(around, GRID, grid);

        let place = match world {
            Some(world) => f4_world::cells::Place::Square(
                world,
                f4_world::places::square_at(position.truncate()).map(|number| number as i16),
            ),
            None => f4_world::cells::Place::Room(cell),
        };
        let outer = std::iter::successors(world.or(self.state.last_world), |world| forms.get(*world)?.data.parent);
        self.map_world = outer.last();
        for _ in 0..2 {
            let on_map = world.map_or(position, |world| Worldspace::new(world, forms).unwrap().to_map(position));
            self.seen.look(place, on_map.truncate(), false, &f4_world::seen::Sight { radius: 2500.0, enough: 300 });
        }
        NOW.with_borrow_mut(|now| {
            now.place = Some(place);
            now.seen = self.seen.clone();
            now.map_world = self.map_world.map_or(0, |world| find_form(world.id.0));
            now.has_other_camera = self.is_paused && !is_menu;
        });
    }

    /// Changes which markers the map has.
    pub fn change_markers(&mut self, _: &Game, random: &mut Random) {
        const MARKERS_OF_PLAYER: usize = 0x738;
        let all: Vec<_> =
            self.things.iter().filter(|thing| self.references.extra.map_markers.contains_key(thing.key)).collect();
        // A world may have no places at all.
        let has_any = random.below(8) > 0;
        let chosen: Vec<_> = all.into_iter().filter(|_| has_any && random.below(5) > 0).copied().collect();
        self.markers = chosen.iter().map(|thing| thing.key).collect();
        // One that is gone is in the list of the game sometimes.
        let handles = chosen.iter().map(|thing| thing.handle).chain([NO_HANDLE]).collect::<Vec<_>>();
        write(self.player.object, MARKERS_OF_PLAYER, array(handles));
    }

    /// Changes one marker, and gives it.
    pub fn change_marker(&mut self, random: &mut Random) -> Thing {
        let place = random.below(MARKERS) as usize;
        let thing = self.things[place];
        let flags = random.below(8) as u8;
        self.references.extra.map_markers.get_mut(thing.key).unwrap().flags = flags;
        write(read::<Object>(thing.object, reference::MARKER), 0x10, flags);
        let reference = self.references.get_mut(thing.key).unwrap();
        reference.flags = if random.below(4) == 0 { Reference::DISABLED } else { 0 };
        write(thing.object, FLAGS, reference.flags);
        let position = reference.position + Vec3::from([0; 3].map(|_| coordinate(random, 30)));
        // It stays in its square, as the location of a marker is that of its first place.
        if random.below(3) == 0 {
            reference.position = position;
            write(thing.object, reference::PLACE, position.to_array());
        }
        thing
    }

    /// Changes who has a settlement, or a number of it.
    pub fn change_settlement(&mut self, random: &mut Random) -> Option<(Thing, Thing, SettlementValue)> {
        let benches: Vec<_> = self.things.iter().filter(|thing| self.is_workbench(thing)).copied().collect();
        let bench = benches[random.below(benches.len() as u32) as usize];
        write(bench.object, reference::LABELS, if random.below(2) == 0 { 0 } else { 1_u32 << random.below(3) });
        write(bench.object, reference::NUMBERS, settlement_numbers(random));
        let marker = self.things[random.below(MARKERS) as usize];
        write(bench.object, reference::PLACE_ON_MAP, marker.handle);
        let values = [SettlementValue::Owned, SettlementValue::Population, SettlementValue::Happiness];
        Some((marker, bench, values[random.below(3) as usize]))
    }

    fn is_workbench(&self, thing: &Thing) -> bool {
        let id = self.references.get(thing.key).unwrap().id().0;
        (workbench_of(0)..workbench_of(LOCATION_COUNT)).contains(&id)
    }

    /// Clears a location, or brings its enemies back.
    pub fn change_location(&mut self, random: &mut Random) -> (Link<WorldLocation>, Object) {
        const IS_CLEARED: usize = 0x134;
        let index = random.below(LOCATION_COUNT);
        let (link, object) = (Link::new(FormId(LOCATIONS + index)), self.location_objects[index as usize]);
        let is_cleared = random.below(2) == 0;
        self.locations.get_or_add(link).set_cleared(is_cleared);
        write(object, IS_CLEARED, is_cleared);
        (link, object)
    }

    /// A way to something, and the game's object for it.
    pub fn any_way(&self, random: &mut Random) -> (Option<Way>, Object) {
        self.way_through(&self.things, 0, random)
    }

    /// A way through some of these things, and through so many spaces at least.
    pub fn way_through(&self, doors: &[Thing], least: u32, random: &mut Random) -> (Option<Way>, Object) {
        if random.below(8) == 0 {
            return (None, 0);
        }
        let forms = &self.records.forms;
        let count = least + random.below(5 - least);
        let spaces: Vec<_> = (0..count)
            .map(|_| {
                let world = forms.worlds.iter().nth(random.below(forms.worlds.len() as u32) as usize).unwrap();
                (random.below(3) > 0).then(|| Link::new(world.id))
            })
            .collect();
        let doors: Vec<_> = (0..count.saturating_sub(1) + u32::from(random.below(8) == 0))
            .map(|_| {
                (doors[random.below(doors.len() as u32) as usize], Vec3::from([0; 3].map(|_| coordinate(random, 9000))))
            })
            .collect();
        let is_only_for_world = random.below(6) == 0;
        let path = zeros(0x50);
        let their_spaces = spaces
            .iter()
            .map(|space| [usize::from(space.is_some()), space.map_or(0, |world| find_form(world.id.0)), 0]);
        write(path, 0, array(their_spaces.collect::<Vec<_>>()));
        let their_doors = doors.iter().map(|(door, exit)| {
            let entry: [u32; 6] = [
                door.object as u32,
                (door.object >> 32) as u32,
                exit.x.to_bits(),
                exit.y.to_bits(),
                exit.z.to_bits(),
                0,
            ];
            entry
        });
        write(path, 0x18, array(their_doors.collect::<Vec<_>>()));
        write(path, 0x48, is_only_for_world);
        let doors = doors.into_iter().map(|(door, exit)| WayDoor { door: door.key, exit }).collect();
        (Some(Way { spaces, doors, is_only_for_world }), path)
    }

    /// Changes the marker of the player and their power armor.
    pub fn change_goals(&mut self, random: &mut Random) {
        const OWN_MARKER: usize = 0xbc4;
        const POWER_ARMOR: usize = 0xd90;
        for place in [OWN_MARKER, POWER_ARMOR] {
            let (way, path) = self.any_way(random);
            let (way, path) = if path == 0 { (Some(Way::default()), zeros(0x50)) } else { (way, path) };
            let thing = (random.below(4) > 0).then(|| self.thing(random));
            write(self.player.object, place, thing.map_or(NO_HANDLE, |thing| thing.handle));
            write(self.player.object, if place == OWN_MARKER { 0xbc8 } else { 0xd98 }, path);
            let goal = thing.map(|thing| Goal { target: Some(thing.key), way });
            if place == OWN_MARKER {
                self.own_marker = goal;
            } else {
                self.power_armor = goal;
            }
        }
    }

    /// Changes what quests lead to.
    pub fn change_quests(&mut self, _: &Game, random: &mut Random) {
        const OBJECTIVES: usize = 0x7d8;
        const IS_SHOWN: u32 = 1;
        const TEXTS: [&str; 3] = ["Find Shaun", "Talk to Codsworth", ""];
        if self.quests.is_empty() {
            self.quests = (0..5)
                .map(|index| {
                    let quest = zeros(0x200);
                    write(quest, NUMBER, OURS + 0x9000 + index);
                    quest
                })
                .collect();
        }
        for quest in &self.quests {
            write(*quest, 0xf4, if random.below(4) > 0 { 1_u16 << 11 } else { 0 });
            write(*quest, 0x50, random.below(2));
            write(*quest, 0x180, random.below(6) > 0);
        }
        let mut theirs: Vec<[usize; 2]> = Vec::new();
        self.objectives.clear();
        for _ in 0..random.below(7) {
            let quest = self.quests[random.below(5) as usize];
            let text = TEXTS[random.below(3) as usize];
            let (instance, state) = (random.below(2), 1 + random.below(5) / 4);
            let mut targets = Vec::new();
            let mut their_targets = Vec::new();
            for _ in 0..random.below(3) {
                let mut things = Vec::new();
                for _ in 0..1 + random.below(2) {
                    let (way, path) = self.any_way(random);
                    let (way, path) = if path == 0 { (Some(Way::default()), zeros(0x50)) } else { (way, path) };
                    let data = zeros(0x60);
                    // SAFETY: a way has this size.
                    unsafe { std::ptr::copy_nonoverlapping(path as *const u8, data as *mut u8, 0x50) };
                    // What is deleted may still lead somewhere in the game, which looks for its container then.
                    let thing = (random.below(8) > 0)
                        .then(|| self.thing(random))
                        .filter(|thing| read::<u32>(thing.object, FLAGS) & 1 << 5 == 0);
                    write(data, 0x50, thing.map_or(NO_HANDLE, |thing| thing.handle));
                    things.push(data);
                    targets.push(Goal { target: thing.map(|thing| thing.key), way });
                }
                let target = zeros(0x40);
                write(target, 0x20, array(things));
                their_targets.push(target);
            }
            let objective = zeros(0x60);
            write(objective, 8, quest);
            write(objective, 0x10, Box::leak(their_targets.clone().into_boxed_slice()).as_ptr());
            write(objective, 0x18, their_targets.len() as u32);
            write(objective, 0x40, chars(text));
            theirs.push([objective, instance as usize | (state as usize) << 32]);
            let is_followed = read::<u16>(quest, 0xf4) != 0 && read::<bool>(quest, 0x180);
            if is_followed && state == IS_SHOWN && read::<u32>(quest, 0x50) == instance {
                let id = FormId(read(quest, NUMBER));
                self.objectives.push(Objective { quest: id, text: text.into(), targets });
            }
        }
        write(self.player.object, OBJECTIVES, array(theirs));
    }

    pub fn change_corners(&mut self, random: &mut Random) {
        let [north_west, north_east, south_west] = [0; 3].map(|_| Vec2::from([0; 2].map(|_| coordinate(random, 9000))));
        self.corners = Some(Corners { north_west, north_east, south_west });
        let corners = [north_west, north_east, south_west].map(|corner| corner.extend(1.0).to_array());
        NOW.with_borrow_mut(|now| now.corners = corners);
    }

    /// The numbers of the locations that share what they have.
    pub fn linked_locations(&self) -> Vec<[u32; 2]> {
        let links = self.links.pairs(Link::new(FormId(SHARE)));
        links.iter().map(|link| link.map(|location| location.id.0)).collect()
    }

    pub fn location_object(&self, location: Link<WorldLocation>) -> Object {
        self.location_objects[(location.id.0 - LOCATIONS) as usize]
    }

    /// Whether a line to a settlement that is not on the map would end at a marker that is there, but not shown.
    pub fn has_hidden_doors(&self, tree: &Tree) -> bool {
        let map = tree.group(Group::Map);
        let world = tree.member(map, Name::new("World"));
        let places = world.and_then(|world| tree.member(world, Name::new("Locations")));
        let places = places.map_or(&[][..], |places| tree.items(places));
        let value = |place, name| tree.member(place, Name::new(name)).and_then(|value| tree.value(value));
        let is_shown = |place| value(place, "Visible") == Some(&Value::Bool(true));
        let has = |place, name, id: FormId| value(place, name) == Some(&Value::Unsigned(id.0));

        let known = self.known();
        let marker_of = |location: Link<WorldLocation>| Some(known.forms.get(location)?.data.marker?.id);
        let is_on_map = |location: Link<WorldLocation>| {
            places.iter().any(|place| is_shown(*place) && has(*place, "LocationFormId", location.id))
        };
        let is_hidden = |door| {
            let marker = known.atlas.location_of(door, known.references, known.forms).and_then(marker_of);
            marker.is_some_and(|marker| {
                places.iter().any(|place| !is_shown(*place) && has(*place, "LocationMarkerFormId", marker))
            })
        };
        let ends_at_hidden = |from, to| {
            let key = |location| known.references.key(marker_of(location)?);
            let ends = key(from).zip(key(to));
            let way = ends.and_then(|ends| self.ways.get(&ends));
            way.is_some_and(|way| way.doors.iter().any(|door| is_hidden(door.door)))
        };
        let links = self.links.pairs(Link::new(FormId(SHARE)));
        links.iter().any(|&[one, other]| match (is_on_map(one), is_on_map(other)) {
            (true, false) => ends_at_hidden(one, other),
            (false, true) => ends_at_hidden(other, one),
            _ => false,
        })
    }

    /// The handle of something, by its key.
    pub fn object(&self, key: ReferenceKey) -> Thing {
        *self.things.iter().chain([&self.player]).find(|thing| thing.key == key).unwrap()
    }
}

/// The handle of nothing.
pub const NO_HANDLE: u32 = 0;
const PLAYER_HANDLE: usize = 0x1_45aa_4390;
const NOWHERE: usize = 0x1_4384_87e0;

fn settlement_numbers(random: &mut Random) -> [f32; 4] {
    const NUMBERS: [f32; 8] = [0.0, 1.0, -1.0, 0.00005, 0.0002, 12.7, 3e9, 80.0];
    [0; 4].map(|_| NUMBERS[random.below(8) as usize])
}

/// Makes a reference of the game, and gives its handle.
fn make_reference(game: &Game, object: Object, id: u32, flags: u32) -> u32 {
    const CREATE_HANDLE: usize = 0x1_4000_a8a0;
    thread_local! {
        static TABLES: [Object; 3] = [
            table(&[(0x260, location_of as *const c_void)]),
            table(&[(8, reference_has as *const c_void)]),
            table(&[(8, value_now as *const c_void), (0x18, base_value as *const c_void)]),
        ];
    }
    let [functions, keywords, values] = TABLES.with(|tables| *tables);
    write(object, 0, functions);
    write(object, 0x20, functions);
    // The test holds it once, so the game never lets it go.
    write(object, reference::COUNT, 1_u32);
    write(object, FLAGS, flags);
    write(object, NUMBER, id);
    write(object, TYPE, 0x40_u8);
    write(object, reference::KEYWORDS, keywords);
    write(object, reference::VALUES, values);
    write(object, reference::EXTRA, object);
    let mut handle = 0_u32;
    call!(game, CREATE_HANDLE, (*mut u32, Object) -> Address, &mut handle, object);
    assert_ne!(handle, 0);
    handle
}

fn base_object(id: u32) -> Object {
    thread_local!(static BASES: RefCell<HashMap<u32, Object>> = RefCell::default());
    const DESTINATIONS: usize = 0x148;
    const IS_DOOR: u8 = 0x20;
    BASES.with_borrow_mut(|bases| {
        *bases.entry(id).or_insert_with(|| {
            let base = zeros(0x200);
            write(base, NUMBER, id);
            write(base, TYPE, if id == THING { 0x24 } else { IS_DOOR });
            write(base, DESTINATIONS, u32::from(id == DOORS + 1));
            base
        })
    })
}

fn keyword(id: u32) -> Object {
    thread_local!(static KEYWORDS: RefCell<HashMap<u32, Object>> = RefCell::default());
    KEYWORDS.with_borrow_mut(|keywords| {
        *keywords.entry(id).or_insert_with(|| {
            let keyword = zeros(0x40);
            write(keyword, NUMBER, id);
            keyword
        })
    })
}

/// Lets the game find the default objects that it reads from its own variables.
fn set_forms(game: &Game) {
    const DEFAULTS: [(usize, u32); 6] = [
        (0x1_459d_d7f0, RAIDERS),
        (0x1_459d_d828, VASSALS),
        (0x1_459d_d860, EXCLUDED),
        (0x1_459d_d780, WORKBENCH),
        // Actor values, which only have a number of their own here.
        (0x1_459d_c670, 1),
        (0x1_459d_c6e0, 2),
    ];
    const PRISON_MARKER: usize = 0x1_459d_6f48;
    for (address, id) in DEFAULTS {
        set_global(game, address, keyword(id));
    }
    set_global(game, PRISON_MARKER, base_object(4));
}

fn shared_text(game: &Game, text: &str) -> usize {
    let text = CString::new(text).expect("no zero bytes");
    let mut made = 0;
    call!(game, 0x1_41b4_2740, (*mut usize, *const c_char) -> Address, &mut made, text.as_ptr());
    made
}

/// The text that the game has at an address.
pub fn text_at(address: *const u8) -> String {
    // SAFETY: the game gives a text that ends with 0.
    if address.is_null() { String::new() } else { unsafe { text(address) } }
}

impl Guide for Stage {
    fn known(&self) -> Known<'_> {
        Known {
            forms: &self.records.forms,
            references: &self.references,
            atlas: &self.records.atlas,
            locations: &self.locations,
            links: &self.links,
            seen: &self.seen,
        }
    }
    fn player(&self) -> Player {
        self.state
    }
    fn goes_on(&self) -> bool {
        !self.is_paused
    }
    fn changes(&self) -> &[Change] {
        &self.changes
    }
    fn map_world(&self) -> Option<Link<World>> {
        self.map_world
    }
    fn travel_markers(&self) -> &[ReferenceKey] {
        &self.markers
    }
    fn contents_around(&self) -> Vec<&[ReferenceKey]> {
        let forms = &self.records.forms;
        let here = self.references.get(self.player.key).unwrap().cell.unwrap();
        let is_room = |cell: FormId| forms.get(Link::<Cell>::new(cell)).unwrap().data.is_room();
        let cells = forms.cells.iter().zip(&self.around);
        let cells = cells.filter(|(cell, _)| if is_room(here.id) { cell.id == here.id } else { !cell.data.is_room() });
        cells.map(|(_, contents)| contents.as_slice()).collect()
    }
    fn record(&self, reference: ReferenceKey) -> Option<&PlacedObject> {
        self.placed.get(reference)
    }
    fn has_keyword(&self, reference: ReferenceKey, keyword: Link<Keyword>) -> bool {
        let labels: u32 = read(self.object(reference).object, reference::LABELS);
        LABELS.iter().any(|(id, bit)| *id == keyword.id.0 && labels & bit != 0)
    }
    fn settlement_value(&self, workbench: ReferenceKey, value: SettlementValue) -> f32 {
        let place = match value {
            SettlementValue::Owned => 0,
            SettlementValue::Population => 1,
            SettlementValue::Happiness => 2,
        };
        read(self.object(workbench).object, reference::NUMBERS + place * 4)
    }
    fn base_population(&self, workbench: ReferenceKey) -> f32 {
        read(self.object(workbench).object, reference::NUMBERS + 12)
    }
    fn objectives(&self) -> Vec<Objective> {
        self.objectives.clone()
    }
    fn own_marker(&self) -> Option<Goal> {
        self.own_marker.clone()
    }
    fn power_armor(&self) -> Option<Goal> {
        self.power_armor.clone()
    }
    fn way_out(&self, _: Link<World>) -> Option<Way> {
        self.way_out.clone()
    }
    fn way_between(&self, from: ReferenceKey, to: ReferenceKey) -> Option<Way> {
        self.ways.get(&(from, to)).cloned()
    }
    fn local_corners(&self) -> Option<Corners> {
        self.corners
    }
}
