//! Worlds, cells and land: the game answers the same for the same plugins.
//!
//! The game reads the records itself and links them with its own `InitItemImpl`, as in `places.rs`, so the tests know no
//! more of its objects than where they have what they are asked for.

use std::{
    array,
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::c_void,
    fs,
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, GroupKind, Header, Item, Items, Record, Tag};
use f4_forms::{
    Any, Form, FormId, FormType, Forms, Link,
    cell::{Cell, CellKind},
    faction::Faction,
    furnishing::Static,
    image::ImageSpace,
    land::Land,
    landscape::GroundTexture,
    light::{GodRays, LightingTemplate, RoomLight},
    load_order::{Found, LoadOrder, Plugin, Slot},
    music::MusicType,
    person::Person,
    placed::PlacedObject,
    record::Origin,
    region::Region,
    sky::Climate,
    territory::NO_ZONE,
    water::Water,
    world::World,
    world_location::WorldLocation,
    zone::EncounterZone,
};
use f4_oracle::{
    data,
    game::{Game, game, text},
    numbers::same,
    records::GameForm,
};
use f4_save::cell::{Seen, SeenGrid};
use f4_scene::{land::surface, light};
use f4_world::{
    cell::CellState,
    cells::Place,
    places::{Atlas, square_at},
    seen::{SeenCells, Sight},
    world::{
        FlightWish, Worldspace,
        cell::{CellNow, LandShown, Visitor},
        large::{LargeReferences, Largeness, Overlap, Size},
    },
};
use glam::{Vec2, Vec3};

/// An object of the game.
type Object = usize;

/// Calls a function of the game at an address, as one with these types.
macro_rules! call {
    ($game:expr, $address:expr, fn($($type:ty),*) $(-> $result:ty)? $(, $argument:expr)* $(,)?) => {
        // SAFETY: the signature was compared with what the original's callers pass, and the objects are the game's own.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}

/// The flag in memory of a form that is ready for use.
const IS_INITIALIZED: u32 = 1 << 3;
/// Where forms have their flags, their number and the number of their type.
const FLAGS: usize = 0x10;
const NUMBER: usize = 0x14;
/// Where a cell has its own flags, those of the running game, its extra data, and its world.
const CELL_FLAGS: usize = 0x40;
const GAME_FLAGS: usize = 0x42;
const EXTRA: usize = 0x48;
const WORLD: usize = 0xc8;
/// Where the game keeps what is around the player.
const SURROUNDINGS: usize = 0x1_45aa_4288;
/// Where the game keeps the player.
const PLAYER: usize = 0x1_45aa_4388;

/// The forms that the game finds by number.
static KNOWN: Mutex<Option<HashMap<u32, Object>>> = Mutex::new(None);
/// How the numbers of the plugin that is read become those of the load order, by their highest byte.
static MASTERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The world that the player is in.
static WORLD_AROUND: AtomicUsize = AtomicUsize::new(0);

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read<T: Copy>(object: Object, offset: usize) -> T {
    // SAFETY: the tests only read fields of this type, of objects of the game.
    unsafe { GameForm { address: object }.get(offset) }
}

/// Writes into an object of the game.
fn write<T>(object: Object, offset: usize, value: T) {
    // SAFETY: as for `read`.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

fn set_global<T>(game: &Game, address: usize, value: T) {
    // SAFETY: the tests only write variables of this type.
    unsafe { game.global::<T>(address).write(value) };
}

fn id_of(form: Object) -> Option<FormId> {
    (form != 0).then(|| FormId(read(form, NUMBER)))
}

fn id<T>(link: Option<Link<T>>) -> Option<FormId> {
    link.map(|link| link.id)
}

extern "win64" fn find_form(number: u32) -> Object {
    lock(&KNOWN).as_ref().and_then(|known| known.get(&number).copied()).unwrap_or(0)
}

/// Stands in for `TESForm::AddCompileIndex`, as the game has no list of plugins here.
extern "win64" fn adjust_number(number: &mut u32, _: Object) {
    const FIRST_OF_PLUGINS: u32 = 0x800;
    let masters = lock(&MASTERS);
    if *number >= FIRST_OF_PLUGINS
        && let Some(&last) = masters.last()
    {
        let plugin = masters.get((*number >> 24) as usize).copied().unwrap_or(last);
        let mask = if plugin >> 24 == 0xfe { 0xfff } else { 0xff_ffff };
        *number = plugin | *number & mask;
    }
}

extern "win64" fn world_around(_: Object) -> Object {
    WORLD_AROUND.load(Ordering::Relaxed)
}

/// Stands in for functions that the tests do not need.
extern "win64" fn nothing() -> usize {
    0
}

extern "win64" fn yes() -> bool {
    true
}

/// So many bytes of 0, which are never freed.
fn zeros(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// The game without saves, drawing and physics, and with no forms.
fn alone() -> MutexGuard<'static, Game> {
    const NOT_NEEDED: [usize; 7] = [
        // Noting that something has to be saved, or not any more.
        0x1_4015_2950,
        0x1_4015_29b0,
        // The land of a world as it is seen from far away.
        0x1_407c_0ec0,
        // Shapes, the textures of the default ground, and what the game does with ground that does not exist.
        0x1_4005_cb90,
        0x1_403a_b460,
        0x1_4039_ddc0,
        // The cells that are loaded around the player.
        0x1_400f_72b0,
    ];
    let mut game = game();
    *lock(&KNOWN) = Some(HashMap::new());
    // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
    unsafe {
        game.replace(0x1_4015_2c90, find_form as *const c_void);
        game.replace(0x1_4015_49f0, adjust_number as *const c_void);
        game.replace(0x1_400f_7a80, world_around as *const c_void);
        // It says that a cell is about to be shown, so that its land is read.
        game.replace(0x1_403b_e920, yes as *const c_void);
        game.replace(0x1_400f_73a0, is_loaded as *const c_void);
        game.replace(0x1_403b_34c0, is_joined as *const c_void);
        game.replace(0x1_4014_9a80, rank_of as *const c_void);
        game.replace(0x1_4058_8ca0, liking_of as *const c_void);
        game.replace(0x1_40eb_7540, liking_of as *const c_void);
        game.replace(0x1_40d7_02a0, player_base as *const c_void);
        game.replace(0x1_40da_4320, player_base as *const c_void);
        game.replace(0x1_4047_ed20, owner_of_visitor as *const c_void);
        for address in NOT_NEEDED {
            game.replace(address, nothing as *const c_void);
        }
    }
    static IS_PREPARED: OnceLock<()> = OnceLock::new();
    IS_PREPARED.get_or_init(|| {
        // The places that references are known by, which the game only prepares when it starts.
        call!(game, 0x1_40d4_d320, fn());
        set_global(&game, PLAYER, zeros(0x1000));
        set_global(&game, SURROUNDINGS, zeros(0x1000));
    });
    game
}

/// Makes a form with this number, which the game finds.
fn make(game: &Game, tag: Tag, id: FormId) -> Object {
    let form = game.create_form(tag).unwrap().address;
    write(form, NUMBER, id.0);
    lock(&KNOWN).as_mut().unwrap().insert(id.0, form);
    form
}

/// Lets the game link a form to others, as it does once all plugins are read. There is no saved game.
fn initialize(game: &Game, form: Object) {
    /// The place of `InitItemImpl` in the table of virtual functions.
    const INITIALIZE: usize = 0x16;
    const SAVED_GAME: usize = 0x1_45a7_3360;
    const SAVED_GAME_FLAGS: usize = 0x360;
    const IS_SAVING: u32 = 1 << 1;
    /// The value of `bUseCombinedObjects`. They are not in the game here.
    const USES_COMBINED: usize = 0x1_436e_9c00;
    static NO_SAVED_GAME: OnceLock<Object> = OnceLock::new();

    let saved = *NO_SAVED_GAME.get_or_init(|| zeros(0x1000));
    write(saved, SAVED_GAME_FLAGS, IS_SAVING);
    set_global(game, SAVED_GAME, saved);
    set_global(game, USES_COMBINED, 0_u8);
    let functions: Object = read(form, 0);
    call!(game, read::<usize>(functions, INITIALIZE * 8), fn(Object), form);
    write(saved, SAVED_GAME_FLAGS, 0_u32);
}

/// The worlds and cells of plugins, in the game and here.
struct Loaded {
    forms: Forms,
    atlas: Atlas,
    theirs: HashMap<u32, Object>,
}

/// The types of records that the game reads for these tests.
const READ: [Tag; 5] = [World::TAG, Cell::TAG, EncounterZone::TAG, WorldLocation::TAG, LightingTemplate::TAG];
/// Those that only have to be there, as others link to them.
const LINKED: [Tag; 9] = [
    Water::TAG,
    MusicType::TAG,
    ImageSpace::TAG,
    Climate::TAG,
    GodRays::TAG,
    Region::TAG,
    Person::TAG,
    Faction::TAG,
    GroundTexture::TAG,
];
/// The fields of cells that the tests ask for. The others are large.
const OF_CELLS: [&[u8; 4]; 19] = [
    b"EDID", b"FULL", b"DATA", b"XCLC", b"MHDT", b"XCLL", b"LNAM", b"LTMP", b"XCLW", b"XCWT", b"XCIM", b"XGDR",
    b"XCMO", b"XLCN", b"XEZN", b"XCCM", b"XOWN", b"XRNK", b"XCLR",
];

/// Everything that the owner's plugins say about worlds and cells, read once. From then on, the game finds these forms.
fn owned(game: &Game) -> &'static Loaded {
    static OWNED: OnceLock<Loaded> = OnceLock::new();
    let owned = OWNED.get_or_init(|| load_all(game, &owned_plugins()));
    use_forms(game, owned);
    owned
}

/// Lets the game find the forms of these plugins, and no others.
fn use_forms(game: &Game, loaded: &Loaded) {
    const NO_ZONE_OBJECT: usize = 0x1_459d_6470;
    const USUAL_WATER: usize = 0x1_459d_9690;
    *lock(&KNOWN) = Some(loaded.theirs.clone());
    set_global(game, NO_ZONE_OBJECT, loaded.theirs[&NO_ZONE.0]);
    set_global(game, USUAL_WATER, loaded.theirs[&0x18]);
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
        // The game takes the number of a translated text for a text here, so the port has to do the same.
        let header = Header { localized: false, ..plugin.header.clone() };
        (Plugin { header, ..plugin.clone() }, contents.remove(&plugin.name).unwrap())
    });
    plugins.collect()
}

/// Lets the game and the port read these plugins.
fn load_all(game: &Game, plugins: &[(Plugin, Vec<u8>)]) -> Loaded {
    *lock(&KNOWN) = Some(HashMap::new());
    let mut forms = Forms::default();
    let mut atlas = Atlas::default();
    let mut last_plugins = BTreeMap::new();
    for (place, (plugin, data)) in plugins.iter().enumerate() {
        forms.load(plugin, data, None).unwrap();
        atlas.follow(plugin, data, &forms).unwrap();
        *lock(&MASTERS) = masters_of(plugin);
        let mut note = |id: FormId| _ = last_plugins.insert(id, place);
        load_records(game, plugin::read(data).unwrap().1, plugin, None, &mut note);
    }
    // What the game makes itself if no plugin has it.
    for (tag, id) in [(Water::TAG, FormId(0x18)), (ImageSpace::TAG, FormId(0x167)), (EncounterZone::TAG, NO_ZONE)] {
        if find_form(id.0) == 0 {
            make(game, tag, id);
        }
    }
    let link_all = |ids: &mut dyn Iterator<Item = FormId>| {
        for id in ids {
            // The game has no list of plugins, so it does not know which one a form is from.
            *lock(&MASTERS) = masters_of(&plugins[last_plugins[&id]].0);
            initialize(game, find_form(id.0));
        }
    };
    link_all(&mut forms.encounter_zones.iter().map(|form| form.id).filter(|id| *id != NO_ZONE));
    link_all(&mut forms.locations.iter().map(|form| form.id));
    link_all(&mut forms.lighting_templates.iter().map(|form| form.id));
    link_all(&mut forms.worlds.iter().map(|form| form.id));
    link_all(&mut forms.cells.iter().map(|form| form.id));
    lock(&MASTERS).clear();
    for world in &forms.worlds {
        for cell in world.data.cells.values() {
            let [world, cell] = [world.id, cell.id].map(|id| find_form(id.0));
            assert!(call!(game, 0x1_4049_3f20, fn(Object, Object) -> bool, world, cell));
        }
    }
    let loaded = Loaded { forms, atlas, theirs: lock(&KNOWN).clone().unwrap() };
    use_forms(game, &loaded);
    loaded
}

/// The numbers that forms of a plugin and its masters begin with, in the order of its header.
fn masters_of(plugin: &Plugin) -> Vec<u32> {
    (0..=plugin.masters.len() as u32).map(|place| plugin.form_id(place << 24 | 0xfff).0 & !0xfff).collect()
}

/// Lets the game read the records, and tells `note` of each.
fn load_records(game: &Game, items: Items<'_>, plugin: &Plugin, world: Option<FormId>, note: &mut impl FnMut(FormId)) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) if record.flags & Record::IGNORED == 0 => {
                if load_record(game, &record, plugin, world) {
                    note(plugin.form_id(record.id));
                }
            }
            Item::Record(_) => {}
            Item::Group(group) => {
                let world = match group.kind {
                    GroupKind::World(id) => Some(plugin.form_id(id)),
                    GroupKind::ExteriorBlock { .. } | GroupKind::ExteriorSubBlock { .. } => world,
                    GroupKind::Type(tag) if READ.contains(&tag) || LINKED.contains(&tag) => None,
                    GroupKind::InteriorBlock(_) | GroupKind::InteriorSubBlock(_) => None,
                    _ => continue,
                };
                load_records(game, group.items, plugin, world, note);
            }
        }
    }
}

fn load_record(game: &Game, record: &Record<'_>, plugin: &Plugin, world: Option<FormId>) -> bool {
    /// The flag of a record that only changes a part of a form, and the game's function for those of locations.
    const IS_PART: u32 = 0x4000;
    const LOAD_PART: usize = 0x1_4037_eb00;
    let is_read = READ.contains(&record.tag);
    if !is_read && !LINKED.contains(&record.tag) {
        return false;
    }
    let id = plugin.form_id(record.id);
    let form = match find_form(id.0) {
        0 => make(game, record.tag, id),
        form => form,
    };
    if !is_read {
        return true;
    }
    let data = record.data().unwrap();
    if record.flags & IS_PART != 0 && record.tag == WorldLocation::TAG {
        game.with_record(&Record::new(record.tag, id.0, record.version, &data), |file| {
            assert!(call!(game, LOAD_PART, fn(Object, *mut c_void) -> bool, form, file));
        });
        return true;
    }
    let data = if record.tag == Cell::TAG {
        let fields = Fields::new(&data).map(Result::unwrap).filter(|field| OF_CELLS.contains(&&field.tag.0));
        fields.flat_map(|field| bytes_field(&field.tag.0, field.data)).collect()
    } else {
        data.into_owned()
    };
    game.load_form_again(&GameForm { address: form }, record.tag, record.version, &data);
    // Loading it again makes it one that nobody linked yet.
    write(form, FLAGS, record.flags & !IS_INITIALIZED);
    if let Some(world) = world {
        write(form, WORLD, find_form(world.0));
    }
    true
}

fn bytes_field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}

/// A field of a record.
fn field(tag: &[u8; 4], numbers: &[u32]) -> Vec<u8> {
    bytes_field(tag, &numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>())
}

/// A record of a made-up plugin.
struct MadeUp {
    tag: Tag,
    id: u32,
    flags: u32,
    data: Vec<u8>,
    /// The world that a square of land is in.
    world: Option<u32>,
}

impl MadeUp {
    fn new(tag: Tag, id: u32, fields: &[Vec<u8>]) -> Self {
        Self { tag, id, flags: 0, data: fields.concat(), world: None }
    }

    fn bytes(&self) -> Vec<u8> {
        [head(&self.tag.0, self.data.len(), [self.flags, self.id, 0, VERSION]), self.data.clone()].concat()
    }
}

/// The version of made-up records.
const VERSION: u32 = 131;

/// The start of a record or a group.
fn head(tag: &[u8; 4], size: usize, numbers: [u32; 4]) -> Vec<u8> {
    let numbers = numbers.into_iter().flat_map(u32::to_le_bytes);
    tag.iter().copied().chain((size as u32).to_le_bytes()).chain(numbers).collect()
}

/// A plugin with these records, each in a group of its own.
fn plugin_with(records: &[MadeUp]) -> (Plugin, Vec<u8>) {
    const GROUP_HEAD: usize = 24;
    const OF_WORLD: u32 = 1;
    let group = |label: u32, kind: u32, contents: Vec<u8>| {
        [head(b"GRUP", GROUP_HEAD + contents.len(), [label, kind, 0, 0]), contents].concat()
    };
    let mut data = head(b"TES4", 0, [1, 0, 0, VERSION]);
    for record in records.iter().filter(|record| record.world.is_none()) {
        let cells = records.iter().filter(|cell| record.tag == World::TAG && cell.world == Some(record.id));
        let cells = cells.flat_map(MadeUp::bytes).collect();
        let contents = match record.tag {
            World::TAG => [record.bytes(), group(record.id, OF_WORLD, cells)].concat(),
            _ => record.bytes(),
        };
        data.extend(group(u32::from_le_bytes(record.tag.0), 0, contents));
    }
    let plugin =
        Plugin { name: "made up.esm".into(), header: Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    (plugin, data)
}

/// The numbers of made-up forms: the first one of each kind, and how many there are. One more is asked for now and then,
/// for what does not exist.
const WATERS: (u32, u32) = (0x800, 3);
const MUSIC: (u32, u32) = (0x810, 3);
const IMAGES: (u32, u32) = (0x820, 2);
const CLIMATES: (u32, u32) = (0x830, 3);
const LIGHTS: (u32, u32) = (0x840, 2);
const RAYS: (u32, u32) = (0x850, 2);
const LOCATIONS: (u32, u32) = (0x860, 3);
const ZONES: (u32, u32) = (0x870, 3);
const WORLDS: (u32, u32) = (0x880, 5);
const REGIONS: (u32, u32) = (0x890, 2);
const ROOMS: (u32, u32) = (0x8a0, 8);
const PEOPLE: (u32, u32) = (0x8b0, 3);
const FACTIONS: (u32, u32) = (0x8b8, 3);
const SQUARES: u32 = 0x900;

/// The number of one of these, or 0.
fn maybe((first, count): (u32, u32), random: &mut Random) -> u32 {
    if random.below(5) < 2 { 0 } else { first + random.below(count + 1) }
}

/// A field with a link, which is left out if there is none.
fn link_field(tag: &[u8; 4], kind: (u32, u32), random: &mut Random) -> Vec<u8> {
    match maybe(kind, random) {
        0 => Vec::new(),
        number => field(tag, &[number]),
    }
}

/// A whole number of units near 0, or a fraction.
fn coordinate(random: &mut Random, most: u32) -> f32 {
    let whole = random.below(2 * most) as f32 - most as f32;
    match random.below(4) {
        0 => (whole / 128.0).round() * 128.0,
        1 => whole + random.below(1000) as f32 / 1000.0,
        _ => whole,
    }
}

fn made_up_world(place: u32, random: &mut Random) -> MadeUp {
    let mut fields = vec![
        bytes_field(b"EDID", format!("World{place}\0").as_bytes()),
        link_field(b"XLCN", LOCATIONS, random),
        link_field(b"XEZN", ZONES, random),
        link_field(b"CNAM", CLIMATES, random),
        link_field(b"LTMP", LIGHTS, random),
        link_field(b"NAM2", WATERS, random),
        link_field(b"NAM3", WATERS, random),
        link_field(b"ZNAM", MUSIC, random),
        field(b"DNAM", &[0; 2].map(|_: u32| coordinate(random, 5000).to_bits())),
        bytes_field(b"DATA", &[random.below(256) as u8]),
        bytes_field(b"ICON", format!("map{place}.dds\0").as_bytes()),
        field(b"NAM0", &[0; 2].map(|_: u32| (coordinate(random, 20_000) - 20_000.0).to_bits())),
        field(b"NAM9", &[0; 2].map(|_: u32| (coordinate(random, 20_000) + 20_000.0).to_bits())),
    ];
    // Worlds that are parents of each other would keep the game busy forever.
    if place > 0 && random.below(4) > 0 {
        fields.push(field(b"WNAM", &[WORLDS.0 + random.below(place)]));
        if random.below(8) > 0 {
            fields.push(bytes_field(b"PNAM", &(random.below(256) as u16).to_le_bytes()));
        }
    }
    let scale = [1.0, 0.0, -1.0, 0.5, 2.3][random.below(5) as usize];
    let offset = if random.below(2) == 0 { [0.0; 3] } else { [0; 3].map(|_| coordinate(random, 9000)) };
    fields.push(field(b"ONAM", &[scale, offset[0], offset[1], offset[2]].map(f32::to_bits)));
    if random.below(2) == 0 {
        // Heights for more squares than there are.
        let heights: Vec<u8> = (0..36 * 4).map(|_| random.below(256) as u8).collect();
        let bounds = [-3_i16, -3, 2, 2].map(i16::to_le_bytes).concat();
        fields.push(bytes_field(b"MHDT", &[bounds, heights].concat()));
    }
    let flags = if random.below(2) == 0 { 1 << 19 } else { 0 };
    MadeUp { flags, ..MadeUp::new(World::TAG, WORLDS.0 + place, &fields) }
}

fn made_up_cell(id: u32, world: Option<(u32, [i32; 2])>, random: &mut Random) -> MadeUp {
    const IS_ROOM: u16 = 1;
    let kind = if world.is_some() { 0 } else { IS_ROOM };
    let mut fields = vec![
        bytes_field(b"DATA", &(random.below(0x1_0000) as u16 & !IS_ROOM | kind).to_le_bytes()),
        link_field(b"XCWT", WATERS, random),
        link_field(b"XCIM", IMAGES, random),
        link_field(b"XGDR", RAYS, random),
        link_field(b"XCMO", MUSIC, random),
        link_field(b"XLCN", LOCATIONS, random),
        link_field(b"XEZN", ZONES, random),
        link_field(b"XCCM", REGIONS, random),
        link_field(b"LTMP", LIGHTS, random),
    ];
    if random.below(2) == 0 {
        fields.insert(0, bytes_field(b"EDID", format!("Cell{id}\0").as_bytes()));
    }
    if random.below(3) > 0 {
        let height = [coordinate(random, 3000), f32::MAX, 2_147_483_648.0][random.below(3) as usize];
        fields.push(field(b"XCLW", &[height.to_bits()]));
    }
    if random.below(3) > 0 {
        fields.push(field(b"XOWN", &[FACTIONS.0 + random.below(FACTIONS.1), 0, 0]));
        fields.push(field(b"XRNK", &[random.below(5).wrapping_sub(1)]));
    }
    match world {
        Some((_, [x, y])) => {
            fields.push(field(b"XCLC", &[x as u32, y as u32, random.below(256)]));
            if random.below(3) > 0 {
                let lowest = coordinate(random, 3000).to_le_bytes();
                let steps: Vec<u8> = (0..32 * 32).map(|_| random.below(256) as u8 >> random.below(8)).collect();
                fields.push(bytes_field(b"MHDT", &[&lowest[..], &steps].concat()));
            }
        }
        None => {
            let light: Vec<u32> = (0..34).map(|_| ((random.below(2000) as f32) / 7.0).to_bits()).collect();
            fields.push(field(b"XCLL", &light));
            fields.push(field(b"LNAM", &[random.below(0x1000)]));
        }
    }
    let flags = [0, 0, 1 << 19, 0x400][random.below(4) as usize];
    // The first world has all of its squares. One that is for what is always there would be none.
    let flags = if world.is_none_or(|(world, _)| world == WORLDS.0) { flags & !0x400 } else { flags };
    MadeUp { flags, world: world.map(|(world, _)| world), ..MadeUp::new(Cell::TAG, id, &fields) }
}

/// Five worlds with squares around their middle, and rooms, with what belongs to them.
fn made_up(game: &Game, random: &mut Random) -> Loaded {
    let mut records: Vec<MadeUp> = Vec::new();
    for (tag, (first, count)) in [
        (Water::TAG, WATERS),
        (MusicType::TAG, MUSIC),
        (ImageSpace::TAG, IMAGES),
        (Climate::TAG, CLIMATES),
        (GodRays::TAG, RAYS),
        (Region::TAG, REGIONS),
        (Person::TAG, PEOPLE),
        (Faction::TAG, FACTIONS),
    ] {
        records.extend((first..first + count).map(|id| MadeUp::new(tag, id, &[])));
    }
    records.extend([(Water::TAG, 0x18), (ImageSpace::TAG, 0x167)].map(|(tag, id)| MadeUp::new(tag, id, &[])));
    for place in 0..LIGHTS.1 {
        let light: Vec<u32> = (0..34).map(|_| ((random.below(2000) as f32) / 7.0).to_bits()).collect();
        let fields = [field(b"DATA", &light), link_field(b"WGDR", RAYS, random)];
        records.push(MadeUp::new(LightingTemplate::TAG, LIGHTS.0 + place, &fields));
    }
    for place in 0..LOCATIONS.1 {
        let parent = if place == 0 { Vec::new() } else { link_field(b"PNAM", (LOCATIONS.0, place - 1), random) };
        let fields = [parent, link_field(b"NAM1", MUSIC, random)];
        records.push(MadeUp::new(WorldLocation::TAG, LOCATIONS.0 + place, &fields));
    }
    for place in 0..ZONES.1 {
        let fields = [field(b"DATA", &[0, maybe(LOCATIONS, random), 0])];
        records.push(MadeUp::new(EncounterZone::TAG, ZONES.0 + place, &fields));
    }
    for place in 0..WORLDS.1 {
        records.push(made_up_world(place, random));
        for square in 0..25 {
            // One is missing now and then, but not in the first world.
            if place == 0 || random.below(8) > 0 {
                let at = [square % 5 - 2, square / 5 - 2];
                let id = SQUARES + place * 32 + square as u32;
                records.push(made_up_cell(id, Some((WORLDS.0 + place, at)), random));
            }
        }
    }
    records.extend((ROOMS.0..ROOMS.0 + ROOMS.1).map(|id| made_up_cell(id, None, random)));
    load_all(game, &[plugin_with(&records)])
}

/// How often something was compared that is there, by what it is.
type Counts = BTreeMap<&'static str, usize>;

/// Compares one thing, and counts it if it is there.
#[track_caller]
fn same_form<T>(counts: &mut Counts, what: &'static str, ours: Option<Link<T>>, theirs: Object, whose: FormId) {
    assert_eq!(id(ours), id_of(theirs), "{what} of {whose}");
    *counts.entry(what).or_default() += usize::from(theirs != 0);
}

#[track_caller]
fn same_bool(counts: &mut Counts, what: &'static str, ours: bool, theirs: bool, whose: FormId) {
    assert_eq!(ours, theirs, "{what} of {whose}");
    *counts.entry(what).or_default() += usize::from(ours);
}

/// Compares what worlds are like, and what they have from their parents.
fn same_worlds(game: &Game, loaded: &Loaded, random: &mut Random, counts: &mut Counts) {
    const TEXT: usize = 0x1_4049_3690;
    let forms = &loaded.forms;
    for world in &forms.worlds {
        let (id, theirs) = (world.id, loaded.theirs[&world.id.0]);
        let ours = Worldspace::new(Link::new(id), forms).unwrap();
        let form = |address| call!(game, address, fn(Object) -> Object, theirs);
        let yes = |address| call!(game, address, fn(Object) -> bool, theirs);
        let height = |address| call!(game, address, fn(Object) -> f32, theirs);
        same_form(counts, "climates", ours.climate(), form(0x1_4049_3020), id);
        same_form(counts, "waters", Some(ours.water()), form(0x1_4049_3910), id);
        same_form(counts, "waters far away", Some(ours.far_water()), form(0x1_4049_3970), id);
        same_bool(counts, "no travel", !ours.allows_travel(), yes(0x1_4049_3160), id);
        same_bool(counts, "no waiting", !ours.allows_waiting(), yes(0x1_4049_31a0), id);
        same_bool(counts, "no water far away", !ours.has_far_water(), yes(0x1_4049_32b0), id);
        same_bool(counts, "no sky", !ours.has_sky(), yes(0x1_4049_3330), id);
        same_bool(counts, "no grass", !ours.has_grass(), yes(0x1_4049_3370), id);
        same_bool(counts, "not on the map", !ours.is_on_map(), yes(0x1_4049_3650), id);
        assert!(same(ours.land_height(), height(0x1_4049_33b0)), "land of {id}");
        assert!(same(ours.water_height(), height(0x1_4049_3400)), "height of the water of {id}");

        // The size, the corners, the scale and the offset.
        let map = form(0x1_4049_3610);
        assert_eq!(
            (ours.map().size, ours.map().north_west, ours.map().south_east),
            (read(map, 0), read(map, 8), read(map, 12))
        );
        let image = call!(game, TEXT, fn(Object) -> *const u8, theirs);
        // SAFETY: the game gives a text that ends with 0.
        let image = if image.is_null() { String::new() } else { unsafe { text(image) } };
        assert_eq!(ours.map_image().unwrap_or_default(), image, "map of {id}");
        for (place, address) in [0x1_4049_2e90, 0x1_4049_2f00].into_iter().enumerate() {
            let mut corner = [0_i32; 2];
            let [x, y] = &mut corner;
            call!(game, address, fn(Object, &mut i32, &mut i32), theirs, x, y);
            // The original shifts a number that does not fit as it is.
            assert_eq!(ours.corners()[place], corner, "corner of {id}");
        }
        for _ in 0..20 {
            let place = [0; 3].map(|_| coordinate(random, 30_000));
            for (ours, is_inverse) in [(ours.to_map(place.into()), false), (ours.from_map(place.into()), true)] {
                let mut theirs_place = place;
                call!(game, 0x1_4049_36d0, fn(Object, &mut [f32; 3], bool), theirs, &mut theirs_place, is_inverse);
                let is_same = ours.to_array().into_iter().zip(theirs_place).all(|(ours, theirs)| same(ours, theirs));
                assert!(is_same, "{place:?} on the map of {id}: {ours}, {theirs_place:?}");
            }
        }
        for _ in 0..200 {
            let place = [0; 2].map(|_| match random.below(20) {
                0 => f32::from_bits(random.number()),
                _ => coordinate(random, 100_000),
            });
            let point = [place[0], place[1], 0.0];
            let cell = call!(game, 0x1_4049_3df0, fn(Object, &[f32; 3]) -> Object, theirs, &point);
            same_form(counts, "cells at points", ours.cell_at(place.into()), cell, id);
            if let Some(cell) = ours.cell_at(place.into()) {
                let now = CellNow::new(forms.get(cell).unwrap(), None, forms);
                assert!(now.contains(place.into()));
            }
            let [x, y] = square_at(place.into());
            let key = call!(game, 0x1_4049_3d80, fn(&[f32; 3]) -> u32, &point);
            assert_eq!((x as u32) << 16 | y as u32 & 0xffff, key, "{place:?}");
        }
    }
}

/// Where the game's answer about the look of a picture begins behind the record, and what it gives if there is none.
const LOOK: usize = 0x20;
const LOOK_OF_WEATHER: usize = 0x1_459d_96b0;

/// Compares what cells are like.
fn same_cells<'a>(
    game: &Game,
    loaded: &Loaded,
    cells: impl Iterator<Item = &'a Form<Cell>>,
    random: &mut Random,
    counts: &mut Counts,
) {
    /// Where the game has the regions that the player is in, and their music there.
    const REGIONS_OF_PLAYER: usize = 0x1_458d_3300;
    const MUSIC_THERE: usize = 0x50;
    let forms = &loaded.forms;
    let regions = zeros(0x100);
    set_global(game, REGIONS_OF_PLAYER, regions);
    let pieces: Vec<_> = forms.music_types.iter().map(|music| Link::<MusicType>::new(music.id)).collect();
    for cell in cells {
        let (id, theirs) = (cell.id, loaded.theirs[&cell.id.0]);
        let mut state = CellState::new(&cell.data);
        // The bits that scripts change, and not only those that plugins have.
        for (address, change) in [
            (0x1_403b_5560, CellState::set_public as fn(&mut CellState, bool)),
            (0x1_403b_5590, CellState::set_public_for_now),
            (0x1_403b_55f0, CellState::set_warning),
            (0x1_403b_5740, |state, is_forbidden| state.set_travel(!is_forbidden)),
        ] {
            if random.below(3) == 0 {
                let is_set = random.below(2) == 0;
                call!(game, address, fn(Object, bool), theirs, is_set);
                change(&mut state, is_set);
                assert_eq!(state.flags, read::<u16>(theirs, CELL_FLAGS), "flags of {id}");
            }
        }
        let ours = CellNow::new(cell, Some(&state), forms);
        let form = |address| call!(game, address, fn(Object) -> Object, theirs);
        let yes = |address| call!(game, address, fn(Object) -> bool, theirs);
        let height = call!(game, 0x1_403b_4d40, fn(Object) -> f32, theirs);
        assert!(same(ours.water_height().unwrap_or(f32::MIN), height), "{:?}, {height} in {id}", ours.water_height());
        *counts.entry("heights of water").or_default() += usize::from(height != f32::MIN);
        same_form(counts, "waters of cells", Some(ours.water()), form(0x1_403b_53d0), id);
        let region = (random.below(2) == 0).then(|| pieces[random.below(pieces.len() as u32) as usize]);
        write(regions, MUSIC_THERE, region.map_or(0, |music| loaded.theirs[&music.id.0]));
        same_form(counts, "music", ours.music(&loaded.atlas, region), form(0x1_403b_50f0), id);
        same_form(counts, "regions for the sky", ours.sky_region(), form(0x1_403b_5240), id);
        same_form(counts, "beams of light", ours.god_rays(), form(0x1_403b_5390), id);
        let look = form(0x1_403b_5280);
        let look = if look == LOOK_OF_WEATHER { 0 } else { look - LOOK };
        same_form(counts, "looks", ours.image_space(), look, id);
        same_bool(counts, "public", ours.is_public(), yes(0x1_403b_55c0), id);
        same_bool(counts, "cells without waiting", !ours.allows_waiting(), yes(0x1_403b_5690), id);
        same_bool(counts, "cells without travel", !ours.allows_travel(), yes(0x1_403b_56f0), id);

        let mut name = [0_u8; 512];
        call!(game, 0x1_403a_fa20, fn(Object, *mut u8, u32), theirs, name.as_mut_ptr(), name.len() as u32);
        // SAFETY: the game ends the text with 0.
        assert_eq!(ours.description(), unsafe { text(name.as_ptr()) });
        let name = call!(game, 0x1_403a_f3f0, fn(Object) -> *const u8, theirs);
        // SAFETY: as above.
        assert_eq!(ours.name(), unsafe { text(name) });

        for quarter in 0..4 {
            let shown = call!(game, 0x1_403b_5840, fn(Object, u32) -> i32, theirs, quarter);
            assert_eq!(ours.land_shown(quarter as usize) as i32, shown, "{quarter} of {id}");
            *counts.entry("hidden land").or_default() += usize::from(shown != 0);
        }
        let position = [0x1_403b_1040, 0x1_403b_1060].map(|address| call!(game, address, fn(Object) -> i32, theirs));
        assert_eq!(cell.data.position().unwrap_or_default(), position);
        let mut both = [0_i32; 2];
        let [x, y] = &mut both;
        call!(game, 0x1_403b_1080, fn(Object, &mut i32, &mut i32), theirs, x, y);
        assert_eq!(position, both);
        let corner = [0x1_403b_10b0, 0x1_403b_10d0].map(|address| call!(game, address, fn(Object) -> f32, theirs));
        assert_eq!(position.map(|place| place as f32 * Cell::SIZE), corner);
        let mut both = [0.0_f32; 2];
        let [x, y] = &mut both;
        call!(game, 0x1_403b_10f0, fn(Object, &mut f32, &mut f32), theirs, x, y);
        assert_eq!(corner, both);
        for _ in 0..8 {
            let place = corner.map(|corner| corner + 2048.0 + coordinate(random, 4000));
            let point = [place[0], place[1], 0.0, 0.0];
            let shown = call!(game, 0x1_403b_58e0, fn(Object, &[f32; 4]) -> i32, theirs, &point);
            assert_eq!(ours.land_shown_at(place.into()) as i32, shown, "{place:?} in {id}");
            let distance = call!(game, 0x1_403b_c8e0, fn(Object, &[f32; 4]) -> f32, theirs, &point);
            // The original has the distance from the western end, as a negative number, for what is only to the east.
            let is_east = place[0] > corner[0] + Cell::SIZE && (0.0..=Cell::SIZE).contains(&(place[1] - corner[1]));
            if is_east {
                assert_eq!(distance, corner[0] - place[0]);
                assert_eq!(ours.distance(place.into()), place[0] - (corner[0] + Cell::SIZE));
            } else {
                assert!(same(ours.distance(place.into()), distance), "{place:?} from {id}: {distance}");
            }
            // For the cell of what is always there, the game may say something else: it has no place.
            let is_in = call!(game, 0x1_403b_ce30, fn(Object, &[f32; 4]) -> bool, theirs, &point);
            same_bool(counts, "points in cells", ours.contains(place.into()), is_in, id);
        }
    }
}

/// Compares the light and the fog of rooms with what the game's own functions say.
fn same_light(game: &Game, loaded: &Loaded, counts: &mut Counts) {
    let forms = &loaded.forms;
    for cell in forms.cells.iter().filter(|cell| cell.data.is_room()) {
        let (id, theirs) = (cell.id, loaded.theirs[&cell.id.0]);
        let (sun, ambient) = light::room(&cell.data, forms).unwrap();
        let fog = light::fog(&cell.data, forms).unwrap();
        let number = |address| call!(game, address, fn(Object) -> f32, theirs);
        for (ours, address) in [
            (fog.power, 0x1_403b_0da0),
            (fog.limit, 0x1_403b_0e10),
            (fog.high_density, 0x1_403b_0e80),
            (fog.near_height.x, 0x1_403b_0be0),
            (fog.near_height.y, 0x1_403b_0c50),
            (fog.far_height.x, 0x1_403b_0cc0),
            (fog.far_height.y, 0x1_403b_0d30),
        ] {
            assert!(same(ours, number(address)), "{ours} and {} at {address:#x} in {id}", number(address));
        }
        // The port puts right what is no distance.
        let [near, far] = [0x1_403b_0b00, 0x1_403b_0b70].map(number);
        if near > 0.0 && near <= far && far <= 163_840.0 {
            assert_eq!(fog.range.to_array(), [near, far], "fog in {id}");
            *counts.entry("fog with an end").or_default() += 1;
        }
        let mut color = [0.0_f32; 3];
        call!(game, 0x1_403b_01c0, fn(Object, &mut [f32; 3]), theirs, &mut color);
        let is_same = sun.color.to_array().into_iter().zip(color).all(|(ours, theirs)| (ours - theirs).abs() < 1e-6);
        // The game multiplies by 1/255, and the port divides.
        assert!(is_same, "{} {color:?} in {id}", sun.color);
        let [direction, height] =
            [0x1_403b_0270, 0x1_403b_02e0].map(|address| call!(game, address, fn(Object) -> i32, theirs));
        let angles = RoomLight { direction, height, ..RoomLight::default() };
        assert_eq!(sun.direction, light::direction(&angles), "light in {id}");

        for side in 0..6_i32 {
            let color = call!(game, 0x1_403b_1160, fn(Object, i32) -> u32, theirs, side).to_le_bytes();
            let ours = ambient.sides[side as usize / 2][side as usize % 2];
            let theirs = Vec3::new(color[0].into(), color[1].into(), color[2].into()) / 255.0;
            assert_eq!(ours, theirs, "side {side} in {id}");
            *counts.entry("sides with light").or_default() += usize::from(theirs != Vec3::ZERO);
        }
        *counts.entry("rooms").or_default() += 1;
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn worlds_of_plugins_are_the_same() {
    let game = alone();
    let owned = owned(&game);
    let (mut random, mut counts) = (Random::new(1), Counts::new());
    same_worlds(&game, owned, &mut random, &mut counts);
    println!("{} worlds: {counts:?}", owned.forms.worlds.len());
    assert!(counts["climates"] > 3 && counts["cells at points"] > 300);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn cells_of_plugins_are_the_same() {
    let game = alone();
    let owned = owned(&game);
    let (mut random, mut counts) = (Random::new(2), Counts::new());
    same_cells(&game, owned, owned.forms.cells.iter(), &mut random, &mut counts);
    same_light(&game, owned, &mut counts);
    println!("{} cells: {counts:?}", owned.forms.cells.len());
    assert!(counts.values().filter(|&&count| count > 20).count() > 10);
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_worlds_are_the_same() {
    let game = alone();
    let (mut random, mut counts) = (Random::new(3), Counts::new());
    for _ in 0..60 {
        let made_up = made_up(&game, &mut random);
        same_worlds(&game, &made_up, &mut random, &mut counts);
        same_cells(&game, &made_up, made_up.forms.cells.iter(), &mut random, &mut counts);
        same_light(&game, &made_up, &mut counts);
    }
    println!("{counts:?}");
    assert!(counts.len() == 24 && counts.values().all(|&count| count > 20), "{}", counts.len());
}

// ---------------------------------------------------------------------------------------------------------------------
// Whose a cell is.

/// Somebody in a cell, for the game and for the port.
#[derive(Clone, Debug)]
struct Somebody {
    person: Option<Link<Person>>,
    owner: Option<Link<Any>>,
    ranks: BTreeMap<(FormId, FormId), i8>,
    friends: BTreeSet<FormId>,
    player: FormId,
}

static SOMEBODY: Mutex<Option<Somebody>> = Mutex::new(None);

impl Visitor for Somebody {
    fn person(&self) -> Option<Link<Person>> {
        self.person
    }

    fn owner(&self) -> Option<Link<Any>> {
        self.owner
    }

    fn rank(&self, person: Link<Person>, faction: Link<Faction>) -> Option<i32> {
        self.ranks.get(&(person.id, faction.id)).copied().map(i32::from)
    }

    fn is_welcome(&self, person: Link<Person>, owner: Link<Any>) -> bool {
        person.id == self.player && self.friends.contains(&owner.id)
    }
}

/// Stands in for the rank of a person, whose factions begin at 0x68.
extern "win64" fn rank_of(factions: Object, faction: Object, _: bool) -> i8 {
    let key = (FormId(read(factions - 0x68, NUMBER)), FormId(read(faction, NUMBER)));
    lock(&SOMEBODY).as_ref().and_then(|somebody| somebody.ranks.get(&key).copied()).unwrap_or(-1)
}

/// Stands in for how much the player is liked by a person or a faction.
extern "win64" fn liking_of(_: Object, owner: Object) -> i32 {
    let id = FormId(read(owner, NUMBER));
    lock(&SOMEBODY).as_ref().is_some_and(|somebody| somebody.friends.contains(&id)).into()
}

extern "win64" fn player_base(_: Object) -> Object {
    lock(&SOMEBODY).as_ref().map_or(0, |somebody| find_form(somebody.player.0))
}

extern "win64" fn owner_of_visitor(_: Object) -> Object {
    lock(&SOMEBODY).as_ref().and_then(|somebody| somebody.owner).map_or(0, |owner| find_form(owner.id.0))
}

#[test]
#[ignore = "needs the game's executable"]
fn cells_belong_to_the_same_people() {
    const SET_OWNER: usize = 0x1_403b_33d0;
    let game = alone();
    let mut random = Random::new(4);
    let (mut theirs_count, mut trespasses) = (0, 0);
    for _ in 0..5 {
        let loaded = made_up(&game, &mut random);
        let forms = &loaded.forms;
        let pick = |(first, count): (u32, u32), random: &mut Random| FormId(first + random.below(count));
        for _ in 0..400 {
            let cell = forms.cells.iter().nth(random.below(forms.cells.len() as u32) as usize).unwrap();
            let theirs = loaded.theirs[&cell.id.0];
            let anybody = |random: &mut Random| match random.below(5) {
                0 => None,
                1 | 2 => Some(pick(PEOPLE, random)),
                _ => Some(pick(FACTIONS, random)),
            };
            let owner = anybody(&mut random);
            let person = pick(PEOPLE, &mut random);
            let pairs = (0..PEOPLE.1).flat_map(|person| (0..FACTIONS.1).map(move |faction| (person, faction)));
            let ranks = pairs
                .filter(|_| random.below(2) == 0)
                .map(|(person, faction)| ((FormId(PEOPLE.0 + person), FormId(FACTIONS.0 + faction)), 0))
                .collect::<BTreeMap<_, _>>();
            let ranks = ranks.into_keys().map(|key| (key, random.below(5) as i8 - 1)).collect();
            let somebody = Somebody {
                person: Some(Link::new(person)),
                owner: anybody(&mut random).map(Link::new),
                ranks,
                friends: (0..2).map(|_| anybody(&mut random)).collect::<Vec<_>>().into_iter().flatten().collect(),
                player: pick(PEOPLE, &mut random),
            };
            *lock(&SOMEBODY) = Some(somebody.clone());
            call!(game, SET_OWNER, fn(Object, Object), theirs, owner.map_or(0, |owner| loaded.theirs[&owner.0]));
            let state = CellState::new(&cell.data);
            write(theirs, CELL_FLAGS, state.flags);
            let ours = CellNow::new(cell, Some(&state), forms);
            let actor = zeros(0x200);
            write(actor, BASE, loaded.theirs[&person.0]);

            let belongs = owner.is_some_and(|owner| ours.belongs_to(&somebody, Link::new(owner)));
            let expected = call!(game, 0x1_403a_f7b0, fn(Object, Object) -> bool, theirs, actor);
            assert_eq!(belongs, expected, "{somebody:?} in {} of {owner:?}", cell.id);
            let trespass = ours.is_trespass(&somebody, owner.map(Link::new));
            let expected = call!(game, 0x1_403a_f860, fn(Object, Object) -> bool, theirs, actor);
            assert_eq!(trespass, expected, "{somebody:?} in {} of {owner:?}", cell.id);
            theirs_count += usize::from(belongs);
            trespasses += usize::from(trespass);
        }
    }
    assert!(theirs_count > 400 && trespasses > 100, "{theirs_count} {trespasses}");
}

// ---------------------------------------------------------------------------------------------------------------------
// How high things are.

#[test]
#[ignore = "needs the game's executable"]
fn people_fly_as_high() {
    const HIGH_ENOUGH: usize = 0x1_4049_74f0;
    const PLACES: usize = 0x1_4049_76f0;
    let game = alone();
    let mut random = Random::new(5);
    let (mut exact, mut found) = (0, 0);
    for _ in 0..12 {
        let loaded = made_up(&game, &mut random);
        let forms = &loaded.forms;
        for world in &forms.worlds {
            let theirs = loaded.theirs[&world.id.0];
            let ours = Worldspace::new(Link::new(world.id), forms).unwrap();
            for _ in 0..100 {
                let place = Vec3::new(coordinate(&mut random, 11_000), coordinate(&mut random, 11_000), 100.0);
                let square = square_at(place.truncate()).map(|number| number as i16);
                let cell = world.data.cells.get(&square).map_or(0, |cell| loaded.theirs[&cell.id.0]);
                let mut height = 0.0_f32;
                let is_known = cell != 0
                    && call!(
                        game,
                        0x1_403b_6930,
                        fn(Object, &[f32; 3], &mut f32) -> bool,
                        cell,
                        &place.to_array(),
                        &mut height
                    );
                if is_known || world.data.max_heights.is_none() {
                    let ours = ours.highest_at(place.truncate());
                    assert_eq!(ours, is_known.then_some(height), "{place} in {}", world.id);
                    exact += usize::from(is_known);
                }
                if world.data.max_heights.is_some() {
                    continue;
                }
                let radius = random.below(600) as f32 + 0.5;
                let mut height = f32::MIN;
                let is_known = call!(
                    game,
                    HIGH_ENOUGH,
                    fn(Object, &[f32; 3], f32, &mut f32) -> bool,
                    theirs,
                    &place.to_array(),
                    radius,
                    &mut height
                );
                let flight = ours.flight_height(place, radius, |_| None);
                assert_eq!((flight.height, flight.is_known), (height, is_known), "{place} {radius} in {}", world.id);
            }
            if world.data.max_heights.is_some() {
                continue;
            }
            let around = Vec3::new(coordinate(&mut random, 9000), coordinate(&mut random, 9000), 0.0);
            let wish = FlightWish {
                radius: random.below(300) as f32,
                distance: [random.below(1000) as f32, 1000.0 + random.below(3000) as f32],
                ceiling: random.below(9000) as f32,
            };
            // Half of the time exactly as high as what is highest somewhere.
            let somewhere = ours.highest_at(around.truncate()).filter(|_| random.below(2) == 0);
            let wish = FlightWish { ceiling: somewhere.map_or(wish.ceiling, |height| height + wish.radius), ..wish };
            let places = scrap_array(&game);
            call!(
                game,
                PLACES,
                fn(Object, &[f32; 3], f32, f32, f32, f32, Object),
                theirs,
                &around.to_array(),
                wish.radius,
                wish.distance[0],
                wish.distance[1],
                wish.ceiling,
                places
            );
            let count: u32 = read(places, 0x18);
            let items: usize = read(places, 8);
            let theirs: Vec<Vec3> =
                (0..count as usize).map(|place| read::<[f32; 3]>(items, place * 12).into()).collect();
            assert_eq!(ours.flight_places(around, &wish, |_| None), theirs, "{wish:?} in {}", world.id);
            found += theirs.len();
        }
    }
    assert!(exact > 1000 && found > 500, "{exact} {found}");
}

/// An empty `BSScrapArray`.
fn scrap_array(_: &Game) -> Object {
    zeros(0x20)
}

// ---------------------------------------------------------------------------------------------------------------------
// What was seen.

/// What the game has of a cell, with its sections in their order.
fn seen_in_game(game: &Game, cell: Object, is_room: bool) -> Option<Seen> {
    const GET: usize = 0x1_4009_4600;
    let grid = |seen: Object| read::<SeenGrid>(seen, 8);
    let first = call!(game, GET, fn(Object) -> Object, read::<Object>(cell, EXTRA));
    if first == 0 {
        return None;
    }
    if !is_room {
        return Some(Seen::Outdoors(grid(first)));
    }
    let next = |seen: &Object| Some(read::<Object>(*seen, 0x30)).filter(|next| *next != 0);
    let sections = std::iter::successors(Some(first), next);
    let sections = sections.map(|seen| f4_save::cell::SeenSection { place: read(seen, 0x28), seen: grid(seen) });
    Some(Seen::Indoors(sections.collect()))
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_places_were_seen() {
    const LOOK: usize = 0x1_403c_10f0;
    const BRIGHTNESS: usize = 0x1_403c_1b20;
    const TURN: usize = 0x1_4009_4520;
    /// The last point that the player was at, and where the surroundings have the room.
    const LAST: usize = 0x1_459d_6dd8;
    const ROOM: usize = 0x58;
    let game = alone();
    let mut random = Random::new(6);
    let (mut bright, mut all, mut sections) = ([0; 5], 0, 0);
    for round in 0..40 {
        let sight = game.settings::<Sight>(0);
        let sight = if round % 2 == 0 {
            sight
        } else {
            Sight { radius: 200.0 + random.below(2500) as f32, enough: 1 + random.below(255).cast_signed() }
        };
        set_sight(&game, &sight);
        let loaded = made_up(&game, &mut random);
        let forms = &loaded.forms;
        // SAFETY: the game has a point there, which is far away at first.
        unsafe { game.global::<[f32; 3]>(LAST).write([f32::MAX; 3]) };
        // SAFETY: `alone` has put an object there.
        let surroundings: Object = unsafe { game.global::<Object>(SURROUNDINGS).read() };
        let world = Link::<World>::new(FormId(WORLDS.0));
        let (room, turned) = (FormId(ROOMS.0), FormId(ROOMS.0 + 1));
        let turn = read::<Object>(loaded.theirs[&turned.0], EXTRA);
        call!(game, TURN, fn(Object, f32), turn, 0.5);
        let mut ours = SeenCells::default();
        let mut position = Vec3::ZERO;
        for step in 0..180 {
            if step % 60 == 0 {
                position = [0; 3].map(|_| coordinate(&mut random, 6000)).into();
            }
            position += Vec3::from([0; 3].map(|_| coordinate(&mut random, 500)));
            // All squares that somebody sees from here are there, as they are around the player in the game.
            position = position.clamp(Vec3::splat(-5400.0), Vec3::splat(9400.0));
            if step / 60 == 1 {
                // The original does not see beyond the eastern and the northern end of a section of a room.
                position = position.clamp(Vec3::splat(2048.0), Vec3::splat(6143.0 - sight.radius));
            }
            let square = square_at(position.truncate()).map(|number| number as i16);
            let outside = Place::Square(world, square);
            let (place, cell) = match step / 60 {
                0 => (outside, forms.get(world).unwrap().data.cells.get(&square).map(|cell| cell.id)),
                1 => (Place::Room(Link::new(room)), Some(room)),
                _ => (Place::Room(Link::new(turned)), Some(turned)),
            };
            // Squares without a record are cells too, but the game has none of them here.
            let Some(cell) = cell else { continue };
            let theirs = loaded.theirs[&cell.0];
            call!(game, LOOK, fn(&[f32; 3], Object), &position.to_array(), theirs);
            ours.look(place, position.truncate(), cell == turned, &sight);

            let is_room = matches!(place, Place::Room(_));
            write(surroundings, ROOM, if is_room { theirs } else { 0 });
            WORLD_AROUND.store(loaded.theirs[&world.id.0], Ordering::Relaxed);
            for _ in 0..10 {
                let mut point = position + Vec3::from([0; 3].map(|_| coordinate(&mut random, 2500)));
                if random.below(4) == 0 {
                    // Right beside a line between two sections.
                    point = (point / 2048.0).round() * 2048.0 - 0.5;
                }
                let corners = [0.0, 256.0].map(|more| square_at(point.truncate() + more).map(|number| number as i16));
                let has_cells = corners[0][0]..=corners[1][0];
                let has_cells = has_cells.flat_map(|x| (corners[0][1]..=corners[1][1]).map(move |y| [x, y]));
                let cells = &forms.get(world).unwrap().data.cells;
                if !is_room && !has_cells.clone().all(|square| cells.contains_key(&square)) {
                    continue;
                }
                let expected = call!(game, BRIGHTNESS, fn(&[f32; 3]) -> u32, &point.to_array());
                let found = ours.brightness(place, point.truncate());
                // For the original, a square is dark again once all of it counts as seen.
                let is_all_seen =
                    |square: [i16; 2]| ours.square(Place::Square(world, square)).is_some_and(|seen| seen.is_all_seen);
                if !is_room && has_cells.clone().any(is_all_seen) {
                    assert!(found >= expected);
                    continue;
                }
                assert_eq!(found, expected, "{point} in {place:?}, step {step}");
                bright[expected as usize] += 1;
            }
        }
        write(surroundings, ROOM, 0_usize);
        for (&square, cell) in &forms.get(world).unwrap().data.cells {
            let (place, theirs) = (Place::Square(world, square), loaded.theirs[&cell.id.0]);
            let is_all = read::<u16>(theirs, GAME_FLAGS) & SeenCells::IS_ALL_SEEN != 0;
            assert_eq!(ours.square(place).is_some_and(|seen| seen.is_all_seen), is_all);
            all += usize::from(is_all);
            assert_eq!(ours.saved(place), seen_in_game(&game, theirs, false), "{square:?}");
        }
        for id in [room, turned] {
            let (place, theirs) = (Place::Room(Link::new(id)), loaded.theirs[&id.0]);
            let saved = ours.saved(place);
            assert_eq!(saved, seen_in_game(&game, theirs, true), "{id}");
            let mut again = SeenCells::default();
            again.load(place, saved, 0);
            assert_eq!(again.saved(place), ours.saved(place));
            sections += if let Some(Seen::Indoors(found)) = ours.saved(place) { found.len() } else { 0 };
        }
    }
    println!("{bright:?}, {all} squares seen, {sections} sections");
    assert!(bright.iter().all(|&count| count > 100) && all > 20 && sections > 200);
}

/// Lets the game use these settings.
fn set_sight(game: &Game, sight: &Sight) {
    /// The values of `fSeenDataUpdateRadius` and `iNumBitsForFullySeen`.
    const VALUES: [usize; 2] = [0x1_436e_9b28, 0x1_4379_0568];
    set_global(game, VALUES[0], sight.radius);
    set_global(game, VALUES[1], sight.enough);
}

// ---------------------------------------------------------------------------------------------------------------------
// Large things.

/// The cells that are loaded, and those that have the thing in a mesh with others.
static LOADED_CELLS: Mutex<BTreeSet<Object>> = Mutex::new(BTreeSet::new());
static JOINED_IN: Mutex<BTreeSet<Object>> = Mutex::new(BTreeSet::new());

extern "win64" fn is_loaded(_: Object, cell: Object, _: bool) -> bool {
    lock(&LOADED_CELLS).contains(&cell)
}

extern "win64" fn is_joined(cell: Object, _: Object) -> bool {
    lock(&JOINED_IN).contains(&cell)
}

/// What the game has about large things of a world, by square.
fn overlaps_in_game(table: Object) -> BTreeMap<u32, Vec<[u32; 2]>> {
    const SIZE: usize = 0xc;
    const ENTRIES: usize = 0x28;
    /// Each entry has a key, a list, and the next entry, which is nothing if the entry is free.
    const ENTRY: usize = 0x18;
    let entries: Object = read(table, ENTRIES);
    let count = if entries == 0 { 0 } else { read::<u32>(table, SIZE) as usize };
    let taken = (0..count).map(|place| entries + place * ENTRY).filter(|entry| read::<usize>(*entry, 0x10) != 0);
    taken
        // SAFETY: the list is one of pairs of numbers.
        .map(|entry| (read(entry, 0), unsafe { GameForm { address: read(entry, 8) }.array(0) }))
        .filter(|(_, list)| !list.is_empty())
        .collect()
}

/// Where a reference has its cell, its place, its base, its extra data and its scale in percent.
const IN_CELL: usize = 0xb8;
const PLACE: usize = 0xd0;
const BASE: usize = 0xe0;
const REF_EXTRA: usize = 0x100;
const SCALE: usize = 0x108;

/// Puts buildings of random sizes into a world of the game, and the large ones into both lists.
fn add_things(
    game: &Game,
    loaded: &Loaded,
    world: Link<World>,
    (ours, table): (&mut LargeReferences, Object),
    random: &mut Random,
) -> Vec<(FormId, Object)> {
    const IS_LARGE: usize = 0x1_4037_4f70;
    const ADD: usize = 0x1_4037_4de0;
    /// Does it for all things of a cell, and of a world.
    const ADD_CELL: usize = 0x1_4049_96a0;
    const ADD_WORLD: usize = 0x1_4049_8fe0;
    /// Where a cell has its things and how many there are, and a world the cell with what is always there.
    const IN_THIS_CELL: [usize; 2] = [0x70, 0x80];
    const ALWAYS_THERE: usize = 0x70;
    /// Where a base has the box around its model.
    const BOUNDS: usize = 0x20;
    let forms = &loaded.forms;
    let cells = &forms.get(world).unwrap().data.cells;
    let largeness = game.settings::<Largeness>(0);
    let (mut things, mut all, mut extents) = (Vec::new(), Vec::new(), Vec::new());
    for number in 0..12 {
        let id = FormId(0x1000 + number);
        // One is no building.
        let tag = if number == 0 { Water::TAG } else { Static::TAG };
        let thing = make(game, PlacedObject::TAG, id);
        let base = make(game, tag, FormId(0x2000 + number));
        let bounds: [i16; 6] = array::from_fn(|_| (random.below(3000) as i16) - 1500);
        write(base, BOUNDS, bounds);
        let scale = 50 + random.below(150) as u16;
        write(thing, SCALE, scale);
        write(thing, BASE, base);
        let place = Vec2::from([0; 2].map(|_| coordinate(random, 9000)));
        write(thing, PLACE, [place.x, place.y, 0.0]);
        let Some(home) = cells.get(&square_at(place).map(|number| number as i16)) else { continue };
        write(thing, IN_CELL, loaded.theirs[&home.id.0]);

        let [x, y, z] = array::from_fn(|axis| f32::from(bounds[axis].wrapping_sub(bounds[axis + 3])));
        let (radius, scale) = (Vec3::new(x, y, z).length() * 0.5, f32::from(scale) * 0.01);
        let is_large = largeness.is_large(tag, Size::Model { radius, scale });
        assert_eq!(is_large, call!(game, IS_LARGE, fn(Object) -> bool, thing), "{radius} {scale}");
        all.push(thing);
        if is_large {
            extents.push((id, place, radius * scale));
            things.push((id, thing));
        }
    }
    let (cell, whole_world) = (zeros(0x200), zeros(0x200));
    write(cell, IN_THIS_CELL[0], all.as_ptr());
    write(cell, IN_THIS_CELL[1], all.len() as u32);
    write(whole_world, ALWAYS_THERE, cell);
    let change = [table];
    match random.below(3) {
        0 => all.iter().for_each(|&thing| call!(game, ADD, fn(Object, Object), table, thing)),
        1 => _ = call!(game, ADD_CELL, fn(Object, *const Object) -> i32, cell, change.as_ptr()),
        _ => {
            let change = [change.as_ptr()];
            call!(game, ADD_WORLD, fn(Object, *const *const Object, Object) -> i32, whole_world, change.as_ptr(), 0);
        }
    }
    ours.add_all(world, extents, forms);
    things
}

/// Compares which things reach into which squares, and gives how many squares there are with some.
fn same_overlaps(ours: &LargeReferences, table: Object, world: Link<World>) -> usize {
    let key = |[x, y]: [i16; 2]| (x as u16 as u32) << 16 | y as u16 as u32;
    // Also where no cell is.
    let squares = (-9..9).flat_map(|x| (-9..9).map(move |y| [x, y]));
    let found = squares.map(|square| {
        let reaching = ours.reaching((world, square)).iter();
        (key(square), reaching.map(|&Overlap { reference, home }| [reference.0, key(home)]).collect::<Vec<_>>())
    });
    let found: BTreeMap<_, _> = found.filter(|(_, list)| !list.is_empty()).collect();
    // If the game takes one out of a list, the last one gets its place.
    let sorted = |mut all: BTreeMap<u32, Vec<[u32; 2]>>| {
        all.values_mut().for_each(|list| list.sort_unstable());
        all
    };
    let count = found.len();
    assert_eq!(sorted(found), sorted(overlaps_in_game(table)));
    count
}

/// Lets squares come and go, and compares after each which things are shown. Gives how often one is.
fn same_shown(
    game: &Game,
    loaded: &Loaded,
    world: Link<World>,
    (ours, things): (&mut LargeReferences, &[(FormId, Object)]),
    random: &mut Random,
) -> usize {
    const SHOULD_ATTACH: usize = 0x1_4037_5030;
    const HOLD: usize = 0x1_4008_97f0;
    const LET_GO: usize = 0x1_4008_9910;
    /// The flag of the cell for what is seen from everywhere.
    const IS_SKY: u32 = 0x2000;
    /// The flag of a world whose size is fixed, which has all large things anyway.
    const HAS_FIXED_SIZE: u8 = 1 << 6;
    let forms = &loaded.forms;
    let form = &forms.get(world).unwrap().data;
    let sky = make(game, Cell::TAG, FormId(0xfff));
    write(sky, FLAGS, IS_SKY | IS_INITIALIZED);
    things.iter().for_each(|(_, thing)| write(*thing, IN_CELL, sky));
    let squares: Vec<_> = form.cells.iter().map(|(&square, cell)| (square, loaded.theirs[&cell.id.0])).collect();
    let (mut held, mut shown) = (BTreeSet::new(), 0);
    for _ in 0..40 {
        let (square, cell) = squares[random.below(squares.len() as u32) as usize];
        let reaching: Vec<_> = ours.reaching((world, square)).iter().map(|overlap| overlap.reference).collect();
        let change = if held.remove(&square) {
            ours.let_go((world, square));
            LET_GO
        } else {
            held.insert(square);
            ours.hold((world, square), forms);
            HOLD
        };
        if form.flags & HAS_FIXED_SIZE == 0 {
            for (_, thing) in things.iter().filter(|(id, _)| reaching.contains(id)) {
                call!(game, change, fn(Object, Object), read(*thing, REF_EXTRA), cell);
            }
        }
        let mut some = |share: u32| -> BTreeSet<[i16; 2]> {
            squares.iter().filter(|_| random.below(share) == 0).map(|(square, _)| *square).collect()
        };
        let (near, joined) = (some(2), some(6));
        let objects = |some: &BTreeSet<[i16; 2]>| {
            squares.iter().filter(|(square, _)| some.contains(square)).map(|(_, cell)| *cell).collect()
        };
        *lock(&LOADED_CELLS) = objects(&near);
        *lock(&JOINED_IN) = objects(&joined);
        for &(id, thing) in things {
            let is_shown =
                ours.is_shown(id, |(_, square)| near.contains(&square), |(_, square)| joined.contains(&square));
            assert_eq!(is_shown, call!(game, SHOULD_ATTACH, fn(Object) -> bool, thing), "{id}");
            shown += usize::from(is_shown);
        }
    }
    shown
}

#[test]
#[ignore = "needs the game's executable"]
fn large_things_reach_as_far() {
    const MAKE: usize = 0x1_4037_4600;
    const REMOVE: usize = 0x1_4037_4be0;
    let game = alone();
    let mut random = Random::new(7);
    let (mut large, mut shown, mut reached) = (0, 0, 0);
    for _ in 0..30 {
        let loaded = made_up(&game, &mut random);
        let world = Link::<World>::new(FormId(WORLDS.0 + random.below(WORLDS.1)));
        let table = zeros(0x60);
        call!(game, MAKE, fn(Object) -> Object, table);
        let mut ours = LargeReferences::new(&loaded.forms);
        let mut things = add_things(&game, &loaded, world, (&mut ours, table), &mut random);
        large += things.len();
        reached += same_overlaps(&ours, table, world);
        if let Some((gone, _)) = things.pop() {
            call!(game, REMOVE, fn(Object, u32), table, gone.0);
            ours.remove(gone, world);
            same_overlaps(&ours, table, world);
        }
        shown += same_shown(&game, &loaded, world, (&mut ours, &things), &mut random);
    }
    println!("{large} large things in {reached} squares, {shown} times shown");
    assert!(large > 50 && reached > 100 && shown > 200);
}

// ---------------------------------------------------------------------------------------------------------------------
// The ground.

/// Lets the game read land, and compares it at random places.
fn same_ground(
    game: &Game,
    record: &Record<'_>,
    plugin: &Plugin,
    cell: [i32; 2],
    random: &mut Random,
    counts: &mut Counts,
) {
    const CLEAR: usize = 0x1_4039_cfc0;
    const DETAILS: usize = 0x40;
    const POSITION: usize = 0x6560;
    /// How high land is in the game if it says nothing and is in no world.
    const HEIGHT: f32 = -2048.0;
    let origin = Origin { plugin, texts: None };
    let land = Form::<Land>::read(record, origin, None).unwrap().0.data;
    let theirs = game.load_form(Land::TAG, record.version, &record.data().unwrap()).address;
    write(read(theirs, DETAILS), POSITION, cell);
    let ours = surface::Surface { cell, land: &land, height: HEIGHT };
    for quarter in 0..4 {
        let mut extent = [0.0_f32; 2];
        call!(game, 0x1_403a_3ab0, fn(Object, &mut [f32; 2], i32) -> usize, theirs, &mut extent, quarter);
        assert_eq!(ours.extent(quarter as usize), extent, "{quarter} of {cell:?}");
    }
    let mut extent = [0.0_f32; 2];
    call!(game, 0x1_403a_3b70, fn(Object, &mut [f32; 2]) -> usize, theirs, &mut extent);
    // For its highest point, the game can overlook some, see `record_values`.
    assert_eq!(f4_scene::land::lowest(&land, HEIGHT), extent[0], "{cell:?}");
    for _ in 0..12 {
        let place = cell.map(|place| place as f32 * Cell::SIZE + 2048.0 + coordinate(random, 2100));
        let point = [place[0], place[1], 0.0];
        let mut height = 0.0_f32;
        let is_inside =
            call!(game, 0x1_403a_3930, fn(Object, &[f32; 3], &mut f32) -> bool, theirs, &point, &mut height);
        let (place, at) = (Vec2::from(place), ours.height_at(Vec2::from(place)));
        assert_eq!(at, is_inside.then_some(height), "height at {place}");
        assert_eq!(ours.at(place).map(|spot| spot.height), at);

        let [mut normal, mut face] = [[0.0_f32; 3]; 2];
        let is_found = call!(
            game,
            0x1_403a_5350,
            fn(Object, &[f32; 3], &mut [f32; 3], &mut [f32; 3]) -> bool,
            theirs,
            &point,
            &mut normal,
            &mut face
        );
        assert_eq!(ours.normal_near(place).map(|normal| normal.to_array()), is_found.then_some(normal), "{place}");
        let mut color = [0.0_f32; 4];
        let is_found =
            call!(game, 0x1_403a_3d00, fn(Object, &[f32; 3], &mut [f32; 4]) -> bool, theirs, &point, &mut color);
        let expected = is_found.then(|| Vec3::new(color[0], color[1], color[2]));
        assert_eq!(ours.color_at(place), expected, "color at {place}");
        let texture = call!(game, 0x1_4039_d760, fn(Object, &[f32; 3]) -> Object, theirs, &point);
        match ours.kind_at(place) {
            None => assert_eq!(texture, 0, "{place}"),
            // The default ground of the game has no number, and nothing is the same here.
            Some(surface::Kind::Usual) => assert!(texture == 0 || read::<u32>(texture, NUMBER) == 0, "{place}"),
            Some(surface::Kind::Is(link)) => {
                let is_there = find_form(link.id.0) != 0;
                assert_eq!(is_there.then_some(link.id), id_of(texture), "{place}");
                *counts.entry("kinds").or_default() += 1;
            }
        }
        *counts.entry("places inside").or_default() += usize::from(is_inside);
        let is_uneven = expected.is_some_and(|color| color != Vec3::ONE);
        *counts.entry("colors").or_default() += usize::from(is_uneven);
    }
    call!(game, CLEAR, fn(Object), theirs);
}

/// Land with steep hills, and with layers of which there is often as much as of what is below.
fn made_up_land(random: &mut Random) -> Vec<u8> {
    const AMOUNTS: [f32; 7] = [0.0, 0.2, 0.4, 0.5, 1.0, 55.0 / 255.0, 100.0 / 255.0];
    let mut bytes = |count: usize, mask: u32| -> Vec<u8> {
        (0..count).map(|_| ((random.below(256) & mask) as u8).wrapping_sub(mask as u8 / 2)).collect()
    };
    let heights = [&(-20.5_f32).to_le_bytes()[..], &bytes(Land::POINTS, 31), &[0; 3]].concat();
    let normals: Vec<u8> = bytes(Land::POINTS * 3, 127);
    let colors = bytes(Land::POINTS * 3, 255);
    let flags = random.below(8);
    let mut fields = vec![
        field(b"DATA", &[flags]),
        bytes_field(b"VHGT", &heights),
        bytes_field(b"VNML", &normals),
        bytes_field(b"VCLR", &colors),
    ];
    for quarter in 0..4_u32 {
        if random.below(2) == 0 {
            fields.push(field(b"BTXT", &[GROUNDS.0 + random.below(GROUNDS.1), quarter]));
        }
        for layer in 0..random.below(4) {
            fields.push(field(b"ATXT", &[GROUNDS.0 + random.below(GROUNDS.1), quarter | layer << 16]));
            let amounts = (0..289_u32).flat_map(|point| [point, AMOUNTS[random.below(7) as usize].to_bits()]);
            fields.push(field(b"VTXT", &amounts.collect::<Vec<_>>()));
        }
    }
    fields.concat()
}

const GROUNDS: (u32, u32) = (0x800, 4);

/// Stands in for where a cell is. The land of these tests is in no cell.
extern "win64" fn no_place(_: Object, x: &mut i32, y: &mut i32) {
    [*x, *y] = [0; 2];
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_ground_is_as_high() {
    let mut game = alone();
    let (mut random, mut counts) = (Random::new(9), Counts::new());
    (GROUNDS.0..GROUNDS.0 + GROUNDS.1).for_each(|id| _ = make(&game, GroundTexture::TAG, FormId(id)));
    let (plugin, _) = plugin_with(&[]);
    // SAFETY: the signature is that of the original.
    unsafe {
        game.with_replaced(0x1_403b_1080, no_place as *const c_void, |game| {
            for _ in 0..300 {
                let data = made_up_land(&mut random);
                let cell = [0; 2].map(|_| random.below(40).cast_signed() - 20);
                let record = Record::new(Land::TAG, 0x900, VERSION as u16, &data);
                same_ground(game, &record, &plugin, cell, &mut random, &mut counts);
            }
        });
    }
    println!("{counts:?}");
    assert!(counts.len() == 3 && counts.values().all(|&count| count > 300));
}

/// Goes over all land of a plugin. A cell stands before its land.
fn each_land(items: Items<'_>, cell: &mut [i32; 2], action: &mut impl FnMut(&Record<'_>, [i32; 2])) {
    for item in items {
        match item.unwrap() {
            Item::Group(group) => each_land(group.items, cell, action),
            Item::Record(record) if record.tag == Cell::TAG => {
                let data = record.data().unwrap();
                let place = Fields::new(&data).map(Result::unwrap).find(|field| &field.tag.0 == b"XCLC");
                if let Some(place) = place {
                    let number = |at: usize| i32::from_le_bytes(place.data[at..at + 4].try_into().unwrap());
                    *cell = [number(0), number(4)];
                }
            }
            Item::Record(record) if record.tag == Land::TAG => action(&record, *cell),
            Item::Record(_) => {}
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn the_ground_is_as_high() {
    /// Land is large, so that only one in so many is compared, if `F4_ALL_LAND` is not set.
    const SHARE: u32 = 8;
    let mut game = alone();
    let plugins = owned_plugins();
    for (plugin, data) in &plugins {
        for item in plugin::read(data).unwrap().1 {
            let Item::Group(group) = item.unwrap() else { continue };
            if group.kind == GroupKind::Type(GroundTexture::TAG) {
                load_records(&game, group.items, plugin, None, &mut |_| ());
            }
        }
    }
    let share = if std::env::var_os("F4_ALL_LAND").is_some() { 1 } else { SHARE };
    let (mut random, mut counts) = (Random::new(8), Counts::new());
    // SAFETY: the signature is that of the original. The land is in no cell, so nobody can ask that for its place.
    unsafe {
        game.with_replaced(0x1_403b_1080, no_place as *const c_void, |game| {
            for (plugin, data) in &plugins {
                *lock(&MASTERS) = masters_of(plugin);
                each_land(plugin::read(data).unwrap().1, &mut [0; 2], &mut |record, cell| {
                    if random.below(share) == 0 {
                        same_ground(game, record, plugin, cell, &mut random, &mut counts);
                        *counts.entry("lands").or_default() += 1;
                    }
                });
            }
        });
    }
    lock(&MASTERS).clear();
    println!("{counts:?}");
    assert!(counts["lands"] > 1000 && counts.values().all(|&count| count > 1000));
}

/// Without this, a change of the order of [`LandShown`] would only be seen with the game.
#[test]
fn hidden_land_has_the_numbers_of_the_game() {
    assert_eq!([LandShown::Yes, LandShown::Hidden, LandShown::Missing].map(|shown| shown as i32), [0, 1, 2]);
    assert!(matches!(CellKind::Land(f4_forms::cell::LandCell::default()), CellKind::Land(_)));
}
