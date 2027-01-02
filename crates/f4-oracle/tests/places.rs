//! Which place something is in: the game answers the same for the same plugins, points and references.
//!
//! The game reads the records of places itself and links them with its own `InitItemImpl`, so the tests know no more of
//! its objects than where they have what they are asked for.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    ffi::c_void,
    fs,
    sync::{
        Mutex, MutexGuard, OnceLock, PoisonError,
        atomic::{AtomicU16, AtomicU32, AtomicUsize, Ordering},
    },
};

use f4_core::random::Random;
use f4_formats::plugin::{self, Fields, GroupKind, Header, Item as PluginItem, Items, Record, Tag};
use f4_forms::{
    Form, FormId, FormType, Forms, Link,
    cell::Cell,
    faction::Faction,
    global::Global,
    keyword::{Keyword, LocationRefType},
    levels::{LevelSettings, LevelVariation},
    list::FormList,
    load_order::{Found, LoadOrder, Plugin, Slot},
    music::MusicType,
    placed::{PlacedObject, PlacedPerson},
    region::Region,
    sound::Sound,
    territory::NO_ZONE,
    world::World,
    world_location::WorldLocation,
    zone::EncounterZone,
    zone_state::{RespawnFactors, RespawnSettings, ZoneState},
};
use f4_oracle::{
    data,
    game::{Game, game},
    numbers::same,
    records::GameForm,
};
use f4_save::ReferenceChanges;
use f4_world::{
    ActorKey, Reference, ReferenceKey, References,
    cell::CellStates,
    extra::{MapMarker, Role},
    ownership::Who,
    places::{
        Atlas, Places, Spot, Zones,
        fates::Witness,
        locations::{self, LocationState, Roles},
        markers::{Arrival, Discovery},
        regions::{self, Surroundings},
        square_at,
    },
    world::extra::{USUAL_MARGIN, visitable_squares},
};
use glam::{Vec2, Vec3};
use proptest::prelude::*;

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

/// Where forms have their flags and their number.
const FLAGS: usize = 0x10;
const NUMBER: usize = 0x14;
/// Where a reference has what it is one of, and the loaded cell that it is in.
const BASE: usize = 0xe0;
const CELL: usize = 0xb8;
/// Where the game keeps the player.
const PLAYER: usize = 0x1_45aa_4388;

/// The forms that the game finds by number.
static KNOWN: Mutex<Option<HashMap<u32, Object>>> = Mutex::new(None);
/// What the game notes that has to be saved: the number of a form, and the bits for it.
static NOTED: Mutex<Vec<(u32, u32)>> = Mutex::new(Vec::new());
/// How the numbers of the plugin that is read become those of the load order, by their highest byte.
static MASTERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());
/// The hours since the beginning of the game.
static NOW: AtomicU32 = AtomicU32::new(0);
/// The level of the player.
static PLAYER_LEVEL: AtomicU16 = AtomicU16::new(1);
/// The dead who would come back now, and what quests reserved.
static COMING_BACK: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
static RESERVED: Mutex<BTreeSet<u32>> = Mutex::new(BTreeSet::new());
/// The cell that the game finds at a point.
static CELL_AT_POINT: AtomicUsize = AtomicUsize::new(0);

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

extern "win64" fn add_change(form: Object, changes: u32) -> bool {
    lock(&NOTED).push((read(form, NUMBER), changes));
    true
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

extern "win64" fn hours_passed(_: Object) -> u32 {
    NOW.load(Ordering::Relaxed)
}

extern "win64" fn player_level(_: Object) -> u16 {
    PLAYER_LEVEL.load(Ordering::Relaxed)
}

extern "win64" fn is_coming_back(actor: Object, _: u32, _: bool) -> bool {
    lock(&COMING_BACK).contains(&read(actor, NUMBER))
}

extern "win64" fn respawns(_: Object) -> bool {
    true
}

extern "win64" fn is_reserved(number: u32) -> bool {
    lock(&RESERVED).contains(&number)
}

extern "win64" fn cell_at_point(_: Object, _: f32, _: f32, _: Object, _: bool) -> Object {
    CELL_AT_POINT.load(Ordering::Relaxed)
}

/// How often scripts were told whether a location is cleared.
static TOLD: AtomicU32 = AtomicU32::new(0);

extern "win64" fn tell_scripts(_: Object) {
    TOLD.fetch_add(1, Ordering::Relaxed);
}

/// The locations of which something is loaded now and was not before.
static LOADED: Mutex<Vec<FormId>> = Mutex::new(Vec::new());

/// Stands in for what loads the objects of a location that are always there, and wakes up its quests.
extern "win64" fn location_is_loaded(location: Object) {
    lock(&LOADED).push(FormId(read(location, NUMBER)));
}

/// Stands in for functions that tell others of something, and for a list of events that is not there.
extern "win64" fn nothing() -> usize {
    0
}

/// The game, which has no saves, scripts, music and clock but those of this test, and no forms.
fn alone() -> MutexGuard<'static, Game> {
    /// The program itself, which says that it is not loading.
    const PROGRAM: usize = 0x1_45aa_4278;
    const NOT_NEEDED: [usize; 9] = [
        // Of a location that was cleared: to quests, scripts and those who count, and its music.
        0x1_407e_7240,
        0x1_4038_ad70,
        0x1_407e_d840,
        0x1_4038_a6f0,
        0x1_4082_fd30,
        // Of two that were linked.
        0x1_4038_a9f0,
        // What has to stay loaded with a location, and what does not any more.
        0x1_4018_bf80,
        0x1_4018_c160,
        // The land of a world as it is seen from far away.
        0x1_407c_0ec0,
    ];

    let mut game = game();
    *lock(&KNOWN) = Some(HashMap::new());
    lock(&NOTED).clear();
    lock(&COMING_BACK).clear();
    lock(&RESERVED).clear();
    // SAFETY: the signatures are those of the originals, and all tests of this program want the same.
    unsafe {
        game.replace(0x1_4015_2c90, find_form as *const c_void);
        game.replace(0x1_4015_2950, add_change as *const c_void);
        game.replace(0x1_4015_49f0, adjust_number as *const c_void);
        game.replace(0x1_40d1_db40, hours_passed as *const c_void);
        game.replace(0x1_40d7_9e90, player_level as *const c_void);
        game.replace(0x1_40da_8700, is_coming_back as *const c_void);
        game.replace(0x1_4040_ec60, respawns as *const c_void);
        game.replace(0x1_405d_bd90, is_reserved as *const c_void);
        game.replace(0x1_4011_3420, cell_at_point as *const c_void);
        game.replace(0x1_4043_66b0, tell_scripts as *const c_void);
        game.replace(0x1_4037_f800, location_is_loaded as *const c_void);
        for address in NOT_NEEDED {
            game.replace(address, nothing as *const c_void);
        }
    }
    // The game holds on to references by places in a table, which it only prepares when it starts.
    static IS_PREPARED: OnceLock<()> = OnceLock::new();
    IS_PREPARED.get_or_init(|| {
        call!(game, 0x1_40d4_d320, fn());
        set_global(&game, PLAYER, zeros(0x1000));
        set_global(&game, PROGRAM, zeros(0x100));
    });
    game
}

/// So many bytes of 0, which are never freed.
fn zeros(size: usize) -> Object {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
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
    /// Where the game has the saved game, and the flags there. One says that it saves now, and then nothing is loaded.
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

/// A field of a record.
fn field(tag: &[u8; 4], numbers: &[u32]) -> Vec<u8> {
    let data: Vec<u8> = numbers.iter().flat_map(|number| number.to_le_bytes()).collect();
    [&tag[..], &(data.len() as u16).to_le_bytes(), &data].concat()
}

/// The places of the owner's plugins, in the game and here.
struct Owned {
    forms: Forms,
    atlas: Atlas,
    theirs: HashMap<u32, Object>,
    /// The game's object with all forms, of which there are only regions.
    all_forms: Object,
}

/// The types of records that places are made of.
const PLACES: [Tag; 10] = [
    Keyword::TAG,
    LocationRefType::TAG,
    Faction::TAG,
    MusicType::TAG,
    Sound::TAG,
    World::TAG,
    Region::TAG,
    EncounterZone::TAG,
    WorldLocation::TAG,
    Cell::TAG,
];

/// Everything that the owner's plugins say about places, read once.
///
/// From then on, the game finds these forms.
fn owned(game: &Game) -> &'static Owned {
    static OWNED: OnceLock<Owned> = OnceLock::new();
    let owned = OWNED.get_or_init(|| load_owned(game));
    *lock(&KNOWN) = Some(owned.theirs.clone());
    use_no_zone(game, owned.theirs[&NO_ZONE.0]);
    owned
}

/// Gives the game the area for what is in none.
fn use_no_zone(game: &Game, zone: Object) {
    const NO_ZONE_OBJECT: usize = 0x1_459d_6470;
    set_global(game, NO_ZONE_OBJECT, zone);
}

fn load_owned(game: &Game) -> Owned {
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
    load_all(game, &plugins.collect::<Vec<_>>())
}

/// Lets the game and the port read these plugins.
fn load_all(game: &Game, plugins: &[(Plugin, Vec<u8>)]) -> Owned {
    let mut forms = Forms::default();
    let mut atlas = Atlas::default();
    let mut last_plugins = HashMap::new();
    for (place, (plugin, data)) in plugins.iter().enumerate() {
        forms.load(plugin, data, None).unwrap();
        atlas.follow(plugin, data, &forms).unwrap();
        *lock(&MASTERS) = masters_of(plugin);
        let mut note = |id: FormId| _ = last_plugins.insert(id, place);
        load_places(game, plugin::read(data).unwrap().1, plugin, None, &mut note);
    }

    // The game has no list of plugins, so it does not know which one a form is from.
    let link_all = |ids: &mut dyn Iterator<Item = FormId>| {
        for id in ids {
            *lock(&MASTERS) = masters_of(&plugins[last_plugins[&id]].0);
            initialize(game, find_form(id.0));
        }
    };
    // Regions only look whether the game ends.
    let is_running = all_forms_with(game, &Forms::default());
    with_all_forms(game, is_running, || {
        link_all(&mut forms.worlds.iter().map(|form| form.id));
        link_all(&mut forms.regions.iter().map(|form| form.id));
        link_all(&mut forms.encounter_zones.iter().map(|form| form.id));
        link_all(&mut forms.locations.iter().map(|form| form.id));
        link_all(&mut forms.cells.iter().map(|form| form.id));
    });
    lock(&MASTERS).clear();
    let all_forms = all_forms_with(game, &forms);
    use_no_zone(game, make(game, EncounterZone::TAG, NO_ZONE));
    Owned { forms, atlas, theirs: lock(&KNOWN).clone().unwrap(), all_forms }
}

/// The numbers that forms of a plugin and its masters begin with, in the order of its header.
fn masters_of(plugin: &Plugin) -> Vec<u32> {
    (0..=plugin.masters.len() as u32).map(|place| plugin.form_id(place << 24 | 0xfff).0 & !0xfff).collect()
}

/// Lets the game read the records of places, and tells `note` of each.
fn load_places(game: &Game, items: Items<'_>, plugin: &Plugin, world: Option<FormId>, note: &mut impl FnMut(FormId)) {
    for item in items {
        match item.unwrap() {
            PluginItem::Record(record) if PLACES.contains(&record.tag) && record.flags & Record::IGNORED == 0 => {
                load_place(game, &record, plugin, world);
                note(plugin.form_id(record.id));
            }
            PluginItem::Record(_) => {}
            PluginItem::Group(group) => {
                let world = match group.kind {
                    GroupKind::World(id) => Some(plugin.form_id(id)),
                    GroupKind::ExteriorBlock { .. } | GroupKind::ExteriorSubBlock { .. } => world,
                    GroupKind::Type(tag) if PLACES.contains(&tag) => None,
                    GroupKind::InteriorBlock(_) | GroupKind::InteriorSubBlock(_) => None,
                    _ => continue,
                };
                load_places(game, group.items, plugin, world, note);
            }
        }
    }
}

fn load_place(game: &Game, record: &Record<'_>, plugin: &Plugin, world: Option<FormId>) {
    /// The flag of a record that only changes a part of a form, and the game's function for those of locations.
    const IS_PART: u32 = 0x4000;
    const LOAD_PART: usize = 0x1_4037_eb00;
    /// Where a cell has its world.
    const WORLD: usize = 0xc8;
    /// What else is in cells is large, and has nothing to do with places.
    const OF_CELLS: [&[u8; 4]; 8] = [b"FULL", b"DATA", b"XCLC", b"XLCN", b"XEZN", b"XCMO", b"XOWN", b"XRNK"];

    let id = plugin.form_id(record.id);
    let form = match find_form(id.0) {
        0 => make(game, record.tag, id),
        form => form,
    };
    if record.tag == Sound::TAG {
        // Regions only have to find it.
        return;
    }
    let data = record.data().unwrap();
    if record.flags & IS_PART != 0 {
        assert_eq!(record.tag, WorldLocation::TAG);
        game.with_record(&Record::new(record.tag, id.0, record.version, &data), |file| {
            assert!(call!(game, LOAD_PART, fn(Object, *mut c_void) -> bool, form, file));
        });
        return;
    }
    let data = if record.tag == Cell::TAG {
        let fields = Fields::new(&data).map(Result::unwrap).filter(|field| OF_CELLS.contains(&&field.tag.0));
        let bytes =
            fields.map(|field| [&field.tag.0[..], &(field.data.len() as u16).to_le_bytes(), field.data].concat());
        bytes.collect::<Vec<_>>().concat()
    } else {
        data.into_owned()
    };
    game.load_form_again(&GameForm { address: form }, record.tag, record.version, &data);
    // Loading it again makes it one that nobody linked yet.
    write(form, FLAGS, record.flags & !IS_INITIALIZED);
    if let Some(world) = world {
        write(form, WORLD, find_form(world.0));
    }
}

/// The object with all forms. It has the places of `forms`, in the lists that the game goes through.
fn all_forms_with(game: &Game, forms: &Forms) -> Object {
    const SIZE: usize = 0x1020;
    const ZONES: usize = 0xa58;
    const LOCATIONS: usize = 0xa70;
    const REGIONS: usize = 0xf50;
    /// The rooms, in an array of another kind with a 16-bit number.
    const ROOMS: usize = 0xf60;
    const ROOM_COUNT: usize = 0xf6a;
    const MANAGER: usize = 0x1018;

    let objects = |ids: &mut dyn Iterator<Item = FormId>| ids.map(|id| find_form(id.0)).collect::<Vec<_>>();
    let all_forms = zeros(SIZE);
    for (offset, objects) in [
        (ZONES, objects(&mut forms.encounter_zones.iter().map(|form| form.id))),
        (LOCATIONS, objects(&mut forms.locations.iter().map(|form| form.id))),
    ] {
        write(all_forms, offset + 0x10, objects.len() as u32);
        write(all_forms, offset, objects.leak().as_ptr().expose_provenance());
    }
    let rooms = objects(&mut forms.cells.iter().filter(|cell| cell.data.is_room()).map(|form| form.id));
    write(all_forms, ROOM_COUNT, u16::try_from(rooms.len()).unwrap());
    write(all_forms, ROOMS, rooms.leak().as_ptr().expose_provenance());
    write(all_forms, REGIONS, region_list(game, objects(&mut forms.regions.iter().map(|form| form.id))));
    let manager = zeros(0x10);
    call!(game, 0x1_4028_e030, fn(Object) -> Object, manager);
    write(all_forms, MANAGER, manager);
    all_forms
}

/// A list of regions, as if they were added one after another.
fn region_list(game: &Game, regions: Vec<Object>) -> Object {
    let list = zeros(0x20);
    call!(game, 0x1_4029_2180, fn(Object, bool) -> Object, list, false);
    for region in regions {
        assert!(call!(game, 0x1_4029_22d0, fn(Object, Object) -> bool, list, region));
    }
    list
}

/// Runs `action` while the game has an object with all forms.
fn with_all_forms<R>(game: &Game, all_forms: Object, action: impl FnOnce() -> R) -> R {
    const ALL_FORMS: usize = 0x1_458c_f080;
    set_global(game, ALL_FORMS, all_forms);
    let result = action();
    set_global(game, ALL_FORMS, 0_usize);
    result
}

impl Owned {
    fn object<T>(&self, link: Option<Link<T>>) -> Object {
        link.map_or(0, |link| self.theirs.get(&link.id.0).copied().unwrap_or(0))
    }
}

/// The location and the area with enemies of a cell or a world in the game, by the addresses of its functions.
fn place_in_game(game: &Game, functions: [usize; 2], object: Object) -> [Option<FormId>; 2] {
    functions.map(|function| id_of(call!(game, function, fn(Object) -> Object, object)))
}

const OF_CELL: [usize; 2] = [0x1_403a_f4d0, 0x1_403b_3400];
const OF_WORLD: [usize; 2] = [0x1_4049_3890, 0x1_4049_3450];

/// The location at a point of a world in the game.
fn location_in_game(game: &Game, world: Object, point: Vec2) -> Option<FormId> {
    let point = point.extend(0.0).to_array();
    id_of(call!(game, 0x1_4049_6360, fn(Object, &[f32; 3]) -> Object, world, &point))
}

/// How often something was compared that is there, by what it is.
type Counts = BTreeMap<&'static str, usize>;

/// Compares all locations, areas, cells and worlds, and many points.
fn same_places(game: &Game, owned: &Owned, random: &mut Random) -> Counts {
    let (forms, atlas) = (&owned.forms, &owned.atlas);
    let keywords: Vec<_> = forms.keywords.iter().map(|keyword| Link::<Keyword>::new(keyword.id)).collect();
    let mut counts = Counts::new();
    for location in &forms.locations {
        let link = Link::<WorldLocation>::new(location.id);
        let theirs = owned.theirs[&location.id.0];
        let parent = locations::outwards(link, forms).nth(1).map(|parent| parent.id);
        assert_eq!(parent, id_of(read(theirs, 0x50)), "{}", location.id);
        let zone = call!(game, 0x1_4037_f080, fn(Object, bool) -> Object, theirs, true);
        assert_eq!(id(atlas.zone_of_location(link, forms)), id_of(zone), "{}", location.id);
        let music = call!(game, 0x1_4037_f3b0, fn(Object) -> Object, theirs);
        assert_eq!(id(locations::music(link, forms)), id_of(music));
        for &keyword in &keywords {
            let found = call!(game, 0x1_4037_f0b0, fn(Object, Object) -> Object, theirs, owned.object(Some(keyword)));
            let ours = locations::nearest_with(link, Some(keyword), forms);
            assert_eq!(id(ours), id_of(found), "{} {}", location.id, keyword.id);
            assert_eq!(locations::has_keyword(link, keyword, forms), id(ours) == Some(location.id));
            *counts.entry("keywords found").or_default() += usize::from(ours.is_some());
        }
        let found = call!(game, 0x1_4037_f0b0, fn(Object, Object) -> Object, theirs, 0);
        assert_eq!(id(locations::nearest_with(link, None, forms)), id_of(found));
        for _ in 0..10 {
            let other = forms.locations.iter().nth(random.below(forms.locations.len() as u32) as usize).unwrap();
            let keyword = (random.below(3) > 0).then(|| keywords[random.below(keywords.len() as u32) as usize]);
            let has_parent = call!(
                game,
                0x1_413a_a9c0,
                fn(usize, u32, Object, Object, Object) -> bool,
                0,
                0,
                theirs,
                owned.theirs[&other.id.0],
                owned.object(keyword)
            );
            let ours = locations::have_common_parent([link, Link::new(other.id)], keyword, forms);
            assert_eq!(ours, has_parent, "{} {} {keyword:?}", location.id, other.id);
            *counts.entry("common parents").or_default() += usize::from(ours);
        }
        *counts.entry("parents").or_default() += usize::from(parent.is_some());
        *counts.entry("areas of locations").or_default() += usize::from(zone != 0);
    }
    for zone in &forms.encounter_zones {
        let location = f4_world::places::location_of_zone(Link::new(zone.id), forms);
        assert_eq!(id(location), id_of(read(owned.theirs[&zone.id.0], 0x28)));
    }
    for cell in &forms.cells {
        let link = Link::new(cell.id);
        let ours = [id(atlas.location_of_cell(link, forms)), id(atlas.zone_of_cell(link, forms))];
        assert_eq!(ours, place_in_game(game, OF_CELL, owned.theirs[&cell.id.0]), "{}", cell.id);
        *counts.entry("locations of cells").or_default() += usize::from(ours[0].is_some());
        *counts.entry("areas of cells").or_default() += usize::from(ours[1].is_some());
    }
    for world in &forms.worlds {
        let (link, theirs) = (Link::new(world.id), owned.theirs[&world.id.0]);
        let ours = [id(atlas.location_of_world(link, forms)), id(atlas.zone_of_world(link, forms))];
        assert_eq!(ours, place_in_game(game, OF_WORLD, theirs), "{}", world.id);
        // Every square that has a cell, and some that are nowhere near.
        let middles = world.data.cells.keys().map(|square| square.map(|number| f32::from(number) + 0.5));
        let wild = (0..200).map(|_| [0; 2].map(|_: u8| f32::from_bits(random.number())));
        for point in middles.map(|square| Vec2::from(square) * Cell::SIZE).chain(wild.map(Vec2::from)) {
            let ours = id(atlas.location_at(link, point, forms));
            assert_eq!(ours, location_in_game(game, theirs, point), "{point} in {}", world.id);
            *counts.entry("points with a location").or_default() += usize::from(ours.is_some());
        }
    }
    counts
}

#[test]
#[ignore = "needs the game's executable and files"]
fn places_of_plugins_are_the_same() {
    let game = alone();
    let owned = owned(&game);
    let forms = &owned.forms;
    let counts = same_places(&game, owned, &mut Random::new(1));
    println!(
        "{} locations, {} areas, {} regions, {} cells, {} worlds: {counts:?}",
        forms.locations.len(),
        forms.encounter_zones.len(),
        forms.regions.len(),
        forms.cells.len(),
        forms.worlds.len()
    );
    assert!(counts.len() == 7 && counts.values().all(|&count| count > 20));
    assert!(locations::bosses(forms).is_some_and(|bosses| !bosses.forms.is_empty()));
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

/// A plugin with these records, each in a group of its own. It builds on those before it.
fn plugin_with(place: u8, records: &[MadeUp]) -> (Plugin, Vec<u8>) {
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
    let plugin = Plugin {
        name: format!("made up {place}.esm"),
        header: Header::default(),
        slot: Slot::Normal(place),
        masters: (0..place).map(Slot::Normal).collect(),
    };
    (plugin, data)
}

/// The numbers of made-up forms: the first one of each kind, and how many there are. One more is asked for now and then,
/// for what does not exist.
const KEYWORDS: (u32, u32) = (0x800, 4);
const ROLES: (u32, u32) = (0x810, 3);
const MUSIC: (u32, u32) = (0x820, 3);
const FACTIONS: (u32, u32) = (0x830, 3);
const SOUNDS: (u32, u32) = (0x838, 3);
const LOCATIONS: (u32, u32) = (0x840, 6);
const ZONES: (u32, u32) = (0x850, 4);
const WORLDS: (u32, u32) = (0x860, 2);
const REGIONS: (u32, u32) = (0x870, 6);
const ROOMS: (u32, u32) = (0x880, 4);
const SQUARES: (u32, u32) = (0x890, 6);
const PERSISTENT: (u32, u32) = (0x8a0, 2);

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

fn bytes_field(tag: &[u8; 4], data: &[u8]) -> Vec<u8> {
    [&tag[..], &(data.len() as u16).to_le_bytes(), data].concat()
}

/// Whether squares near the middle of a world belong to a location.
fn squares_field(tag: &[u8; 4], random: &mut Random) -> Vec<u8> {
    let (first, count) = WORLDS;
    let mut data = (first + random.below(count)).to_le_bytes().to_vec();
    for _ in 0..random.below(5) {
        data.extend((0..2).flat_map(|_| (random.below(4) as i16 - 2).to_le_bytes()));
    }
    bytes_field(tag, &data)
}

fn location(place: u32, random: &mut Random) -> MadeUp {
    let (first, _) = LOCATIONS;
    let keywords: Vec<u32> = (0..KEYWORDS.1).filter(|_| random.below(3) == 0).map(|it| KEYWORDS.0 + it).collect();
    // One that is in itself would keep the game busy forever.
    let parent = if place == 0 { Vec::new() } else { link_field(b"PNAM", (first, place - 1), random) };
    let fields = [
        bytes_field(b"KSIZ", &(keywords.len() as u32).to_le_bytes()),
        field(b"KWDA", &keywords),
        parent,
        link_field(b"NAM1", MUSIC, random),
        link_field(b"FNAM", FACTIONS, random),
        squares_field(b"LCEC", random),
    ];
    MadeUp::new(WorldLocation::TAG, first + place, &fields)
}

fn region(place: u32, random: &mut Random) -> MadeUp {
    const IS_BORDER: u32 = 0x40;
    let real = |random: &mut Random, highest: u32| (random.below(highest) as f32).to_bits();
    let mut fields = vec![field(b"WNAM", &[WORLDS.0 + random.below(WORLDS.1)])];
    if random.below(2) == 0 {
        // Around everything, so that many regions are often in the same place.
        let corners = [-9000.0_f32, -9000.0, 9000.0, -9000.0, 9000.0, 9000.0, -9000.0, 9000.0].map(f32::to_bits);
        fields.extend([field(b"RPLI", &[0]), field(b"RPLD", &corners)]);
    }
    for _ in 0..random.below(3) {
        // Few numbers, so that corners are often exactly beside or above a point.
        let corners = (0..2 * (3 + random.below(3))).map(|_| (random.below(17) as f32 * 1024.0 - 8192.0).to_bits());
        let corners: Vec<u32> = corners.collect();
        fields.extend([field(b"RPLI", &[0]), field(b"RPLD", &corners)]);
    }
    for kind in [3, 4, 7] {
        if random.below(4) == 0 {
            continue;
        }
        let is_override = random.below(8) == 0;
        let priority = [0, 50, 100, random.below(101)][random.below(4) as usize];
        // The game crashes if nothing but regions with the priority 0 count instead of others.
        let priority = if is_override { priority.max(1) } else { priority };
        fields.push(field(b"RDAT", &[kind, u32::from(is_override) | priority << 8]));
        match kind {
            3 => fields.push(field(b"RDWT", &[])),
            4 => fields.push(bytes_field(b"RDMP", format!("Region {place}\0").as_bytes())),
            _ => {
                fields.push(link_field(b"RDMO", MUSIC, random));
                let sounds: Vec<u32> =
                    (0..random.below(5)).flat_map(|it| [maybe(SOUNDS, random), place * 8 + it, 0x3f00_0000]).collect();
                fields.push(field(b"RDSA", &sounds));
            }
        }
    }
    fields.push(field(b"RLDM", &[real(random, 3)]));
    fields.push(field(b"ANAM", &[real(random, 2000)]));
    let flags = if random.below(3) == 0 { IS_BORDER } else { 0 };
    MadeUp { flags, ..MadeUp::new(Region::TAG, REGIONS.0 + place, &fields) }
}

fn world(place: u32, random: &mut Random) -> MadeUp {
    let mut fields = vec![link_field(b"XLCN", LOCATIONS, random), link_field(b"XEZN", ZONES, random)];
    if random.below(2) == 0 {
        fields.push(bytes_field(b"FULL", format!("World {place}\0").as_bytes()));
    }
    if random.below(3) > 0 {
        let size = [1 + random.below(5) as u8, 1 + random.below(5) as u8];
        let first = [random.below(5) as u8, random.below(5) as u8].map(|it| it.wrapping_sub(3));
        let levels: Vec<u8> = (0..size[0] * size[1]).map(|_| random.below(12) as u8).collect();
        fields.extend([bytes_field(b"WLEV", &[first, size].concat()), bytes_field(b"WLEV", &levels)]);
    }
    MadeUp::new(World::TAG, WORLDS.0 + place, &fields)
}

fn cell(id: u32, world: Option<(u32, [i32; 2])>, random: &mut Random) -> MadeUp {
    const IS_PERSISTENT: u32 = 0x400;
    let mut fields = vec![
        bytes_field(b"DATA", &if world.is_some() { [2, 0] } else { [1, 0] }),
        bytes_field(b"FULL", format!("Cell {id}\0").as_bytes()),
    ];
    if let Some((_, [x, y])) = world {
        fields.push(field(b"XCLC", &[x as u32, y as u32, 0]));
        let regions: Vec<u32> = (0..REGIONS.1).filter(|_| random.below(4) > 0).map(|it| REGIONS.0 + it).collect();
        fields.push(field(b"XCLR", &regions));
    }
    fields.extend([link_field(b"XLCN", LOCATIONS, random), link_field(b"XEZN", ZONES, random)]);
    if random.below(2) == 0 {
        fields.push(field(b"XOWN", &[FACTIONS.0 + random.below(FACTIONS.1), 0, 0]));
        fields.push(field(b"XRNK", &[random.below(5)]));
    }
    let flags = if id >= PERSISTENT.0 { IS_PERSISTENT } else { 0 };
    MadeUp { flags, world: world.map(|(world, _)| world), ..MadeUp::new(Cell::TAG, id, &fields) }
}

/// Two worlds and some rooms with all that belongs to them, and a second plugin that changes them.
fn made_up_places(game: &Game, random: &mut Random) -> Owned {
    const IS_PART: u32 = 0x4000;
    let ids = |(first, count): (u32, u32)| first..first + count;
    let zone = |id: u32, random: &mut Random| {
        let mut data: Vec<u8> = [maybe(FACTIONS, random), maybe(LOCATIONS, random)].map(u32::to_le_bytes).concat();
        // The rank of the owner, the least level, flags and the highest level.
        let levels = [0_u8, 1, 10, 60, 200, 255];
        let mut level = || levels[random.below(6) as usize];
        let (least, highest) = (level(), level());
        data.extend([random.below(5) as u8, least, random.below(4) as u8, highest]);
        MadeUp::new(EncounterZone::TAG, id, &[bytes_field(b"DATA", &data)])
    };

    let mut records = Vec::new();
    records.extend(ids(KEYWORDS).map(|id| MadeUp::new(Keyword::TAG, id, &[])));
    records.extend(ids(ROLES).map(|id| MadeUp::new(LocationRefType::TAG, id, &[])));
    records.extend(ids(SOUNDS).map(|id| MadeUp::new(Sound::TAG, id, &[])));
    records.extend(ids(FACTIONS).map(|id| MadeUp::new(Faction::TAG, id, &[])));
    // Each with a priority of its own or the same one.
    let priority = |random: &mut Random| field(b"PNAM", &[random.below(3)]);
    records.extend(ids(MUSIC).map(|id| MadeUp::new(MusicType::TAG, id, &[priority(random)])));
    records.extend((0..WORLDS.1).map(|place| world(place, random)));
    let of_world = |place: u32| WORLDS.0 + place % WORLDS.1;
    for place in 0..SQUARES.1 {
        // Four squares around the middle of the first world, and two in the other one.
        let square = [place as i32 / 2 % 2 - 1, place as i32 / 4 - 1];
        records.push(cell(SQUARES.0 + place, Some((of_world(place), square)), random));
    }
    for place in 0..PERSISTENT.1 {
        records.push(cell(PERSISTENT.0 + place, Some((of_world(place), [0, 0])), random));
    }
    records.extend(ids(ROOMS).map(|id| cell(id, None, random)));
    records.extend((0..REGIONS.1).map(|place| region(place, random)));
    records.extend(ids(ZONES).map(|id| zone(id, random)));
    records.extend((0..LOCATIONS.1).map(|place| location(place, random)));

    let mut changes = Vec::new();
    // In another order than they were in.
    for place in (0..LOCATIONS.1).rev().filter(|_| random.below(2) == 0).collect::<Vec<_>>() {
        if random.below(2) == 0 {
            changes.push(location(place, random));
        } else {
            let fields = [squares_field(b"RCEC", random), squares_field(b"ACEC", random)];
            let change = MadeUp::new(WorldLocation::TAG, LOCATIONS.0 + place, &fields);
            changes.push(MadeUp { flags: IS_PART, ..change });
        }
    }
    for id in ids(ZONES) {
        if random.below(3) == 0 {
            changes.push(zone(id, random));
        }
    }
    load_all(game, &[plugin_with(0, &records), plugin_with(1, &changes)])
}

/// Settings of a test whose cases make forms, which the game never frees.
fn few_cases() -> ProptestConfig {
    ProptestConfig { cases: 200, failure_persistence: None, ..ProptestConfig::default() }
}

/// Gives the game another player, and says their level.
fn another_player(random: &mut Random) -> u16 {
    let level = [1, 5, 17, 60, 300][random.below(5) as usize] + random.below(4) as u16;
    PLAYER_LEVEL.store(level, Ordering::Relaxed);
    level
}

/// References in random places, in the game and here.
struct Placing<'g> {
    game: &'g Game,
    owned: &'g Owned,
    cells: Vec<&'g Form<Cell>>,
    worlds: Vec<&'g Form<World>>,
    /// What all of them are.
    base: Object,
    references: References,
    /// The cells that something is in.
    states: CellStates,
}

impl<'g> Placing<'g> {
    fn new(game: &'g Game, owned: &'g Owned) -> Self {
        let cells = owned.forms.cells.iter().filter(|cell| cell.flags & Cell::IS_PERSISTENT == 0).collect();
        let worlds = owned.forms.worlds.iter().filter(|world| world.data.persistent_cell.is_some()).collect();
        let base = game.create_form(Tag(*b"MISC")).unwrap().address;
        Self { game, owned, cells, worlds, base, references: References::default(), states: CellStates::default() }
    }

    /// Makes another one, and says where it was at first.
    fn place(&mut self, number: u32, random: &mut Random) -> (ReferenceKey, Object, Vec2) {
        /// What a reference has there.
        const POSITION: usize = 0xd0;
        const EXTRA: usize = 0x100;
        const IS_PERSISTENT: u32 = 0x400;

        let Self { game, owned, cells, worlds, base, references, states } = self;
        let forms = &owned.forms;
        let mut pick = |count: usize| random.below(count as u32) as usize;
        let new = FormId(0x0090_0000 + number);
        let theirs = game.create_form(PlacedObject::TAG).unwrap().address;
        write(theirs, NUMBER, new.0);
        write(theirs, BASE, *base);
        let extra: Object = read(theirs, EXTRA);
        let mut ours = Reference::object(new);
        let place = |pick: &mut dyn FnMut(usize) -> usize| pick(40_000) as f32 * 0.5 - 10_000.0;
        ours.position = Vec3::new(place(&mut pick), place(&mut pick), 7.0);
        write(theirs, POSITION, ours.position.to_array());
        match pick(8) {
            0 => {}
            1 | 2 => {
                let world = worlds[pick(worlds.len())];
                ours.cell = world.data.persistent_cell;
                write(theirs, FLAGS, read::<u32>(theirs, FLAGS) | IS_PERSISTENT);
                call!(game, 0x1_4008_83d0, fn(Object, Object), extra, owned.object(ours.cell));
            }
            _ => {
                let cell = cells[pick(cells.len())];
                ours.cell = Some(Link::new(cell.id));
                write(theirs, CELL, owned.object(ours.cell));
                states.get_or_add(cell);
            }
        }
        let has_cell = ours.cell.is_some();
        let mut start = ours.position;
        let key = references.add(ours).unwrap();

        let mut role = Role::default();
        if pick(4) == 0 {
            let zone = pick(forms.encounter_zones.len() + 1);
            let zone = forms.encounter_zones.iter().nth(zone).map_or(NO_ZONE, |zone| zone.id);
            role.encounter_zone = zone.link();
            call!(game, 0x1_4009_01f0, fn(Object, Object), extra, find_form(zone.0));
        }
        if pick(3) == 0 {
            role.location = forms.locations.iter().nth(pick(forms.locations.len())).map(|it| Link::new(it.id));
            call!(game, 0x1_4009_0390, fn(Object, Object), extra, owned.object(role.location));
        }
        references.extra.roles.insert(key, role);
        if has_cell && pick(3) == 0 {
            start = Vec3::new(place(&mut pick), place(&mut pick), 8.0);
            call!(game, 0x1_403f_87c0, fn(Object, &[f32; 3]), theirs, &start.to_array());
            // The game notes the location there too, which it only looks for if there is no cell.
            let location = references.extra.roles[key].location;
            call!(game, 0x1_4009_0390, fn(Object, Object), extra, owned.object(location));
        }
        (key, theirs, start.truncate())
    }
}

/// Compares where random references are, whose they are, and how strong they are.
fn same_references(game: &Game, owned: &Owned, seed: u32, count: u32, random: &mut Random) -> Counts {
    /// How far the level of the last thing was from that of its place.
    const SPREAD: usize = 0x1_459d_9630;
    /// Where an area has its level.
    const LEVEL: usize = 0x44;

    let (forms, atlas) = (&owned.forms, &owned.atlas);
    let (settings, player): (LevelSettings, u16) = (game.settings(seed), another_player(random));
    // The levels of some areas are decided already.
    let mut zones = Zones::default();
    for zone in &forms.encounter_zones {
        let level = [0, 0, 7, 70][random.below(4) as usize];
        zones.get_or_add(Link::new(zone.id)).level = level;
        write(find_form(zone.id.0), LEVEL, level);
    }
    set_global(game, SPREAD, 0_u16);
    let mut variation = LevelVariation::default();
    let mut placing = Placing::new(game, owned);
    let mut counts = Counts::new();
    for number in 0..count {
        let (key, theirs, start) = placing.place(number, random);
        let Placing { references, states, .. } = &placing;
        let zone = atlas.zone_of(key, references, forms);
        assert_eq!(id_of(call!(game, 0x1_4047_f420, fn(Object) -> Object, theirs)), id(zone), "{number}");
        let location = atlas.location_of(key, references, forms);
        assert_eq!(id_of(call!(game, 0x1_4040_eff0, fn(Object) -> Object, theirs)), id(location), "{number}");
        let first = atlas.first_location_of(key, start, references, forms);
        assert_eq!(id_of(call!(game, 0x1_4040_f080, fn(Object) -> Object, theirs)), id(first), "{number}");

        // Another location, and whether the reference is in it now or was at first.
        let other =
            Link::new(forms.locations.iter().nth(random.below(forms.locations.len() as u32) as usize).unwrap().id);
        for (is_first, location) in [(false, location), (true, first)] {
            let is_within = location.is_some_and(|location| locations::is_within(location, other, forms));
            let found = call!(
                game,
                0x1_4037_fd10,
                fn(Object, Object, bool) -> bool,
                owned.object(Some(other)),
                theirs,
                is_first
            );
            assert_eq!(found, is_within, "{number}");
        }
        let faction = location.and_then(|location| locations::crime_faction(location, forms));
        assert_eq!(id_of(call!(game, 0x1_4038_0ee0, fn(Object) -> Object, theirs)), id(faction), "{number}");

        let around = atlas.around(key, references, states, forms);
        let owner = references.owner(key, around, forms).map(|owner| match owner {
            Who::Base(link) => link.id,
            Who::Actor(actor) => actor,
        });
        // The game only has those owners that are factions.
        if owner.is_none_or(|owner| owned.theirs.contains_key(&owner.0)) {
            assert_eq!(id_of(call!(game, 0x1_4047_eda0, fn(Object) -> Object, theirs)), owner, "{number}");
        }
        let rank = call!(game, 0x1_4047_efb0, fn(Object) -> i32, theirs);
        assert_eq!(rank, references.owner_rank(key, around), "{number}");

        // To the west and the north of the first level of a world, the game reads what is before its list.
        let world = Spot::of(references.get(key).unwrap(), forms).and_then(|spot| spot.world(forms));
        let squares = world.and_then(|world| forms.get(world)?.data.levels.as_ref());
        let is_known = squares.is_none_or(|levels| {
            let [x, y] = square_at(references.get(key).unwrap().position.truncate());
            x >= levels.first[0].into() && y <= levels.first[1].into()
        });
        if is_known {
            let place = atlas.level_place(key, &zones, references, forms);
            let level = call!(game, 0x1_4047_f570, fn(Object, bool) -> u16, theirs, false);
            assert_eq!(place.level(player, &settings), level, "{number}");
            let level = call!(game, 0x1_4047_f570, fn(Object, bool) -> u16, theirs, true);
            assert_eq!(variation.next_level(place, player, &settings), level, "{number}");
            *counts.entry("levels of squares").or_default() += usize::from(zone.is_none() && squares.is_some());
        }
        *counts.entry("areas").or_default() += usize::from(zone.is_some());
        *counts.entry("locations").or_default() += usize::from(location.is_some());
        *counts.entry("other first locations").or_default() += usize::from(location != first);
        *counts.entry("owners").or_default() += usize::from(owner.is_some());
    }
    counts
}

#[test]
#[ignore = "needs the game's executable and files"]
fn references_are_in_the_same_places() {
    let game = alone();
    let owned = owned(&game);
    let mut counts = Counts::new();
    for seed in 0..5 {
        for (what, count) in same_references(&game, owned, seed, 1000, &mut Random::new(seed)) {
            *counts.entry(what).or_default() += count;
        }
    }
    println!("{counts:?}");
    assert!(["areas", "locations", "other first locations"].iter().all(|what| counts[what] > 100));
}

/// Adds what was found in one case, and checks at the end that there was enough of everything.
fn add(counts: &Mutex<Counts>, found: Counts) {
    let mut counts = lock(counts);
    for (what, count) in found {
        *counts.entry(what).or_default() += count;
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_places_are_the_same() {
    let counts = Mutex::new(Counts::new());
    proptest!(few_cases(), |(seed: u32)| {
        let game = alone();
        let random = &mut Random::new(seed);
        let made_up = made_up_places(&game, random);
        add(&counts, same_places(&game, &made_up, random));
        add(&counts, same_references(&game, &made_up, seed, 20, random));
    });
    let counts = lock(&counts);
    println!("{counts:?}");
    assert!(counts.len() == 12 && counts.values().all(|&count| count > 20));
}

/// Compares what regions say about random points, many of them near their borders.
fn same_regions(game: &Game, owned: &Owned, count: usize, random: &mut Random) -> Counts {
    /// Where the game has how precisely it looks for what is hidden.
    const OCCLUSION_ACCURACY: usize = 0x1_438c_41e8;
    /// The places in what the game notes about regions.
    const BORDERS: usize = 0x18;
    const WEATHER: usize = 0x30;
    const MUSIC: usize = 0x38;
    const ACCURACY: usize = 0x40;
    const DISTANCE: usize = 0x44;
    const IS_SQUARE_WITHIN: usize = 0x48;
    const IS_WITHIN: usize = 0x49;

    let forms = &owned.forms;
    let has_regions = |cell: &&Form<Cell>| cell.data.is_room() || !cell.data.regions.is_empty();
    let cells: Vec<_> =
        forms.cells.iter().filter(has_regions).filter(|cell| cell.flags & Cell::IS_PERSISTENT == 0).collect();
    let mut with_list = HashSet::new();
    let mut before = Surroundings::default();
    let mut counts = Counts::new();
    // SAFETY: a number that the game has there.
    let occlusion_accuracy = unsafe { *game.global::<f32>(OCCLUSION_ACCURACY) };
    for _ in 0..count {
        let cell = cells[random.below(cells.len() as u32) as usize];
        let theirs = owned.theirs[&cell.id.0];
        if !cell.data.is_room() && with_list.insert(cell.id) {
            // `cells_mean_the_same` compares this list with that of the game's own `Load`.
            let regions = cell.data.regions.iter().rev().map(|&region| owned.object(Some(region)));
            let regions = region_list(game, regions.filter(|&region| region != 0).collect());
            call!(game, 0x1_403b_4c90, fn(Object, Object), theirs, regions);
        }
        let point = point_in(&cell.data, forms, random);

        let noted = zeros(0x60);
        write(noted, WEATHER, owned.object(before.weather));
        let place = point.extend(0.0).to_array();
        call!(game, 0x1_40f0_1e40, fn(Object, &[f32; 3], Object), theirs, &place, noted);
        let ours = Surroundings::at(&cell.data, point, occlusion_accuracy, &before, forms);
        assert_eq!(id_of(read(noted, WEATHER)), id(ours.weather), "{point} in {}", cell.id);
        assert_eq!(id_of(read(noted, MUSIC)), id(ours.music), "{point} in {}", cell.id);
        assert!(
            same(ours.occlusion_accuracy, read(noted, ACCURACY)) && same(ours.distance_change, read(noted, DISTANCE))
        );
        let within = [IS_WITHIN, IS_SQUARE_WITHIN].map(|offset| read::<u8>(noted, offset) != 0);
        assert_eq!(within, [ours.is_within_borders, ours.is_square_within_borders], "{point} in {}", cell.id);
        // SAFETY: lists of regions and of sounds.
        let (borders, sounds) = unsafe {
            (GameForm { address: noted }.array::<Object>(BORDERS), GameForm { address: noted }.array::<Object>(0))
        };
        let borders: Vec<_> = borders.into_iter().filter_map(id_of).collect();
        assert_eq!(borders, ours.borders.iter().map(|region| region.id).collect::<Vec<_>>());
        let sounds: Vec<(u32, f32)> = sounds.into_iter().map(|sound| (read(sound, 8), read(sound, 0xc))).collect();
        assert_eq!(sounds, ours.sounds.iter().map(|sound| (sound.flags, sound.chance)).collect::<Vec<_>>());
        *counts.entry("weathers").or_default() += usize::from(ours.weather.is_some());
        *counts.entry("music").or_default() += usize::from(ours.music.is_some());
        *counts.entry("sounds").or_default() += sounds.len();
        before = ours;

        let Some(world) = cell.data.world else { continue };
        let theirs_world = owned.object(Some(world));
        let is_within = regions::is_within_borders(world, point, forms);
        with_all_forms(game, owned.all_forms, || {
            assert_eq!(call!(game, 0x1_4049_7fe0, fn(Object, &[f32; 3]) -> bool, theirs_world, &place), is_within);
        });
        *counts.entry("points beyond the borders").or_default() += usize::from(!is_within);

        for is_known in [true, false] {
            CELL_AT_POINT.store(if is_known { theirs } else { 0 }, Ordering::Relaxed);
            // The game remembers the last place, so this has to be another one.
            let (place, point) = if is_known { (place, point) } else { ([place[0], place[1], 1.0], point) };
            let name = with_all_forms(game, owned.all_forms, || {
                call!(game, 0x1_4049_39f0, fn(Object, &[f32; 3]) -> Object, theirs_world, &place)
            });
            // SAFETY: the function gives a text of the game.
            let name = unsafe { game.text(name) };
            let ours = regions::map_name(world, is_known.then(|| Link::new(cell.id)), point, forms);
            let ours = if ours.is_empty() { "Wilderness" } else { ours };
            assert_eq!(ours, name, "{point} in {}", cell.id);
            *counts.entry("names of regions").or_default() += usize::from(name.starts_with("Region"));
        }
    }
    counts
}

/// Compares how far one can go in each world.
fn same_sizes(game: &Game, owned: &Owned, random: &mut Random) -> usize {
    /// Where a world has its smallest and its greatest place.
    const BOUNDS: [usize; 2] = [0x1d8, 0x1e0];
    let mut smaller = 0;
    for world in &owned.forms.worlds {
        let theirs = owned.theirs[&world.id.0];
        let mut world = world.clone();
        // Worlds without a size have none here either.
        let size = |random: &mut Random| (random.unit() - 0.5) * 400_000.0;
        world.data.bounds = [(); 2].map(|()| [size(random), size(random)]);
        for (offset, corner) in BOUNDS.into_iter().zip(world.data.bounds) {
            write(theirs, offset, corner);
        }
        for margin in [None, Some(0), Some(3), Some(USUAL_MARGIN)] {
            let corners = [[0_i16; 2]; 2];
            let [x, y, last_x, last_y] = [0, 1, 2, 3].map(|place| corners.as_flattened().as_ptr().wrapping_add(place));
            // The greatest number stands for the usual one.
            let beyond = margin.map_or(0, |margin| if margin == USUAL_MARGIN { i32::MAX } else { margin });
            with_all_forms(game, owned.all_forms, || {
                call!(
                    game,
                    0x1_4049_6df0,
                    fn(Object, *const i16, *const i16, *const i16, *const i16, bool, i32),
                    theirs,
                    x,
                    y,
                    last_x,
                    last_y,
                    margin.is_some(),
                    beyond
                );
            });
            // SAFETY: the game wrote there.
            let corners = unsafe { (&raw const corners).read_volatile() };
            assert_eq!(visitable_squares(&world, margin, &owned.forms), corners, "{} {margin:?}", world.id);
            smaller += usize::from(corners != visitable_squares(&world, None, &owned.forms));
        }
    }
    smaller
}

/// A point in a cell, or exactly or nearly at a corner of one of its regions.
fn point_in(cell: &Cell, forms: &Forms, random: &mut Random) -> Vec2 {
    let corner = Vec2::from(cell.position().unwrap_or_default().map(|place| place as f32)) * Cell::SIZE;
    let inside = Vec2::new(random.unit(), random.unit()) * Cell::SIZE;
    let areas = cell.regions.iter().filter_map(|&region| forms.get(region)).flat_map(|region| &region.data.areas);
    let corners: Vec<_> = areas.flat_map(|area| &area.corners).collect();
    if corners.is_empty() || random.below(2) == 0 {
        return corner + inside;
    }
    let near = [0.0, 0.0, 1.0, -1.0, 700.0];
    let mut off = || near[random.below(5) as usize];
    let off = Vec2::new(off(), off());
    Vec2::from(*corners[random.below(corners.len() as u32) as usize]) + off
}

#[test]
#[ignore = "needs the game's executable and files"]
fn regions_of_plugins_say_the_same() {
    let game = alone();
    let counts = same_regions(&game, owned(&game), 10_000, &mut Random::new(1));
    let smaller = same_sizes(&game, owned(&game), &mut Random::new(2));
    println!("{counts:?}, {smaller} sizes within borders");
    assert!(smaller >= 3);
    assert!(["weathers", "music", "sounds"].iter().all(|what| counts[what] > 100));
}

#[test]
#[ignore = "needs the game's executable"]
fn made_up_regions_say_the_same() {
    let counts = Mutex::new(Counts::new());
    proptest!(few_cases(), |(seed: u32)| {
        let game = alone();
        let random = &mut Random::new(seed);
        let made_up = made_up_places(&game, random);
        add(&counts, same_regions(&game, &made_up, 40, random));
        same_sizes(&game, &made_up, random);
    });
    let counts = lock(&counts);
    println!("{counts:?}");
    assert!(counts.len() == 5 && counts.values().all(|&count| count > 20));
}

/// What the game notes about forms with these numbers since the last time.
fn noted_about(ids: impl Fn(u32) -> bool) -> BTreeMap<u32, u32> {
    let mut noted = BTreeMap::new();
    for (id, changes) in lock(&NOTED).drain(..).filter(|&(id, _)| ids(id)) {
        *noted.entry(id).or_default() |= changes;
    }
    noted
}

/// Where the game has the globals that change when everything comes back.
const FACTORS: [usize; 2] = [0x1_459d_6ca8, 0x1_459d_6ce0];

/// Locations with special objects, as the game and the port have them, and what happened to them.
struct Playing<'g> {
    game: &'g Game,
    owned: Owned,
    places: Places,
    cells: CellStates,
    references: References,
    respawn: RespawnSettings,
    factors: Option<RespawnFactors>,
    levels: LevelSettings,
    bosses: FormList,
    /// The special objects of plugins, of which some are in the world.
    objects: Vec<FormId>,
    /// What the game made, in the world.
    made: Vec<ReferenceKey>,
    /// The locations of cells that are loaded.
    loaded: Vec<Link<WorldLocation>>,
    now: u32,
}

/// Where a location has how many of its cells are loaded.
const CELLS_LOADED: usize = 0x108;

impl<'g> Playing<'g> {
    /// How many numbers of forms one of these takes.
    const NUMBERS: u32 = 0x20;

    fn new(game: &'g Game, seed: u32, random: &mut Random) -> Self {
        /// The game keeps what became of objects by their numbers, so each case has others.
        static NEXT: AtomicU32 = AtomicU32::new(0x1000);
        /// Where the game has its list of bosses.
        const BOSSES: usize = 0x1_459d_6520;

        let first = NEXT.fetch_add(Self::NUMBERS, Ordering::Relaxed);
        let objects: Vec<_> = (0..6).map(|place| FormId(first + place)).collect();
        // What some of them are only there with. The game has to find these while it reads the locations.
        let parents: Vec<_> = (0..2).map(|place| FormId(first + 0x10 + place)).collect();
        let mut references = References::default();
        for &parent in &parents {
            make(game, PlacedObject::TAG, parent);
            references.add(Reference::object(parent)).unwrap();
        }
        let owned = Self::load(game, &objects, &parents, random);

        for &object in &objects {
            match random.below(4) {
                0 => {
                    make(game, PlacedObject::TAG, object);
                    references.add(Reference::object(object)).unwrap();
                }
                1 => {
                    make(game, PlacedPerson::TAG, object);
                    references.add(Reference::actor(object)).unwrap();
                }
                _ => {}
            }
        }
        let base = game.create_form(Tag(*b"MISC")).unwrap().address;
        let made = (0..3).map(|place| {
            let id = FormId(0xff00_0000 + first + place);
            write(make(game, PlacedObject::TAG, id), BASE, base);
            references.add(Reference::object(id)).unwrap()
        });
        let made = made.collect();

        let bosses: Vec<u32> = (0..ROLES.1).filter(|_| random.below(2) == 0).map(|it| ROLES.0 + it).collect();
        let list = make(game, FormList::TAG, FormId(0x8f0));
        let fields: Vec<u8> = bosses.iter().flat_map(|&role| field(b"LNAM", &[role])).collect();
        game.load_form_again(&GameForm { address: list }, FormList::TAG, VERSION as u16, &fields);
        initialize(game, list);
        set_global(game, BOSSES, list);
        let bosses = FormList { title: None, forms: bosses.into_iter().map(|id| FormId(id).link()).collect() };

        let mut factor = || random.below(8) as f32 * 0.25;
        let factors = RespawnFactors { usual: factor(), if_cleared: factor() };
        let factors = (random.below(3) > 0).then_some(factors);
        let values = factors.map_or([None; 2], |factors| [Some(factors.usual), Some(factors.if_cleared)]);
        for (place, factor) in FACTORS.into_iter().zip(values) {
            let global = factor.map_or(0, |factor: f32| {
                game.load_form(Global::TAG, VERSION as u16, &field(b"FLTV", &[factor.to_bits()])).address
            });
            set_global(game, place, global);
        }
        let respawn = game.settings(seed);
        let levels = game.settings(seed);
        PLAYER_LEVEL.store(1 + random.below(80) as u16, Ordering::Relaxed);
        // The game keeps links by the numbers of the locations.
        for (one, other, keyword) in (0..18).map(|it| (it % 3, it / 3 % 3, it / 9)) {
            let [one, other] = [one, other].map(|place| find_form(Self::location(place).id.0));
            let keyword = find_form(Self::keyword(keyword).id.0);
            call!(game, 0x1_4038_1330, fn(Object, Object, Object), one, other, keyword);
        }
        lock(&NOTED).clear();
        let (places, cells) = (Places::default(), CellStates::default());
        Self {
            game,
            owned,
            places,
            cells,
            references,
            respawn,
            factors,
            levels,
            bosses,
            objects,
            made,
            loaded: Vec::new(),
            now: 100,
        }
    }

    /// Three locations, areas and rooms of theirs.
    fn load(game: &Game, objects: &[FormId], parents: &[FormId], random: &mut Random) -> Owned {
        let (first_location, _) = LOCATIONS;
        let mut records = Vec::new();
        records.extend((0..KEYWORDS.1).map(|it| MadeUp::new(Keyword::TAG, KEYWORDS.0 + it, &[])));
        records.extend((0..ROLES.1).map(|it| MadeUp::new(LocationRefType::TAG, ROLES.0 + it, &[])));
        let location = |random: &mut Random| first_location + random.below(3);
        for id in ZONES.0..ZONES.0 + ZONES.1 {
            let data = [0_u32.to_le_bytes(), location(random).to_le_bytes(), [0, 5, random.below(4) as u8, 30]];
            records.push(MadeUp::new(EncounterZone::TAG, id, &[bytes_field(b"DATA", &data.concat())]));
        }
        for id in ROOMS.0..ROOMS.0 + ROOMS.1 {
            let fields = [bytes_field(b"DATA", &[1, 0]), field(b"XLCN", &[location(random)])];
            records.push(MadeUp::new(Cell::TAG, id, &fields));
        }
        for place in 0..3 {
            let mut fields =
                vec![link_field(b"PNAM", if place == 0 { (0xfff, 0) } else { (first_location, place - 1) }, random)];
            let mut some = |chance: u32| objects.iter().filter(|_| random.below(chance) == 0).collect::<Vec<_>>();
            let (special, disabled, dependent) = (some(2), some(5), some(5));
            let special = special.into_iter().flat_map(|object| [ROLES.0 + random.below(ROLES.1), object.0, 0, 0]);
            fields.push(field(b"LCSR", &special.collect::<Vec<_>>()));
            fields.push(field(b"LCID", &disabled.iter().map(|object| object.0).collect::<Vec<_>>()));
            let dependent = dependent
                .into_iter()
                .flat_map(|object| [object.0, parents[random.below(2) as usize].0, random.below(2)]);
            fields.push(field(b"LCEP", &dependent.collect::<Vec<_>>()));
            records.push(MadeUp::new(WorldLocation::TAG, first_location + place, &fields));
        }
        load_all(game, &[plugin_with(0, &records)])
    }

    fn location(place: u32) -> Link<WorldLocation> {
        Link::new(FormId(LOCATIONS.0 + place))
    }

    fn zone(place: u32) -> Link<EncounterZone> {
        Link::new(FormId(ZONES.0 + place))
    }

    fn keyword(place: u32) -> Link<Keyword> {
        Link::new(FormId(KEYWORDS.0 + place))
    }

    fn role(place: u32) -> Link<LocationRefType> {
        Link::new(FormId(ROLES.0 + place))
    }

    /// Lets one thing happen in both, and sometimes more.
    fn step(&mut self, random: &mut Random) {
        match random.below(10) {
            0 | 1 => self.change_fate(random),
            2 | 3 => self.change_made(random),
            4 | 5 => self.change_zone(random),
            6 => {
                self.now += random.below(200);
                NOW.store(self.now, Ordering::Relaxed);
            }
            _ => self.change_location(random),
        }
        if random.below(6) == 0 {
            let (key, theirs) = self.any_parent(random);
            let is_disabled = random.below(2) == 0;
            let flags = read::<u32>(theirs, FLAGS) & !Reference::DISABLED;
            write(theirs, FLAGS, flags | if is_disabled { Reference::DISABLED } else { 0 });
            self.references.get_mut(key).unwrap().set_disabled(is_disabled);
        }
        for set in [&COMING_BACK, &RESERVED] {
            if random.below(6) == 0 {
                *lock(set) = self.objects.iter().filter(|_| random.below(3) == 0).map(|object| object.0).collect();
            }
        }
    }

    /// Lets something happen to a special object.
    fn change_fate(&mut self, random: &mut Random) {
        let game = self.game;
        let made = self.made.iter().map(|&made| self.references.get(made).unwrap().id());
        let objects: Vec<_> = self.objects.iter().copied().chain(made).collect();
        let object = objects[random.below(objects.len() as u32) as usize];
        let yes = random.below(2) == 0;
        let (atlas, fates) = (&self.owned.atlas, &mut self.places.fates);
        let set_fate = |kind: u32| call!(game, 0x1_4038_0cd0, fn(u32, u32, bool), object.0, kind, yes);
        match random.below(6) {
            0..3 => {
                set_fate(0);
                fates.set_dead(object, yes, atlas, &self.references);
            }
            3 => {
                set_fate(1);
                fates.set_disabled(object, yes);
            }
            4 => {
                set_fate(2);
                fates.set_destroyed(object, yes, atlas, &self.references);
            }
            _ => {
                let hour = [0, self.now, ZoneState::WAS_RESET][random.below(3) as usize];
                call!(game, 0x1_4038_0de0, fn(u32, u32), object.0, hour);
                fates.set_last_seen(object, hour, atlas, &self.references);
            }
        }
    }

    /// Gives something that the game made to a location, or takes it away.
    fn change_made(&mut self, random: &mut Random) {
        let game = self.game;
        let location = Self::location(random.below(3));
        let place = find_form(location.id.0);
        let role = Self::role(random.below(ROLES.1));
        let made = self.made[random.below(self.made.len() as u32) as usize];
        let their_made = find_form(self.references.get(made).unwrap().id().0);
        let locations = &mut self.places.locations;
        match random.below(6) {
            0 | 1 => {
                let their_role = find_form(role.id.0);
                call!(game, 0x1_4038_0450, fn(Object, Object, Object), place, their_made, their_role);
                locations.give_role(made, role, location, &mut self.references);
            }
            2 => {
                call!(game, 0x1_4038_0450, fn(Object, Object, Object), place, their_made, 0);
                locations.take_role(made, &self.references);
            }
            3 => {
                call!(game, 0x1_4038_0320, fn(Object, Object), place, their_made);
                locations.keep_loaded(made, location, &mut self.references);
            }
            4 => {
                call!(game, 0x1_4038_0a10, fn(Object), their_made);
                self.places.forget_made(made, &self.references);
            }
            _ => {
                with_all_forms(game, self.owned.all_forms, || call!(game, 0x1_4038_0570, fn(Object), their_made));
                locations.forget_elsewhere(made, &self.references);
            }
        }
    }

    /// Lets something happen to an area with enemies, or to a room.
    fn change_zone(&mut self, random: &mut Random) {
        let game = self.game;
        let zone = Self::zone(random.below(ZONES.1));
        let their_zone = find_form(zone.id.0);
        let forms = &self.owned.forms;
        let zones = &mut self.places.zones;
        match random.below(4) {
            0 => {
                // The player goes from a room to another area. The game looks where they are now.
                let room = ROOMS.0 + random.below(ROOMS.1);
                // SAFETY: the game has a pointer there.
                let player = unsafe { *game.global::<Object>(PLAYER) };
                write(player, CELL, find_form(room));
                call!(game, 0x1_40ec_4e50, fn(Object), their_zone);
                let from = self.owned.atlas.zone_of_cell(Link::new(FormId(room)), forms);
                self.places.change_zone(from, Some(zone), self.now, (&self.respawn, self.factors), forms);
            }
            1 => {
                let player = PLAYER_LEVEL.load(Ordering::Relaxed);
                call!(game, 0x1_4037_2df0, fn(Object), their_zone);
                let record = &forms.get(zone).unwrap().data;
                zones.get_or_add(zone).choose_level(record, player, &self.levels);
                PLAYER_LEVEL.store(1 + random.below(80) as u16, Ordering::Relaxed);
            }
            2 => {
                call!(game, 0x1_413a_66a0, fn(usize, u32, Object), 0, 0, their_zone);
                zones.get_or_add(zone).reset();
            }
            _ => {
                let room = &forms.cells.iter().nth(random.below(ROOMS.1) as usize).unwrap();
                let list: Object = read(find_form(room.id.0), 0x48);
                call!(game, 0x1_4008_f9c0, fn(Object, u32), list, self.now);
                self.cells.get_or_add(room).left_at = self.now;
            }
        }
    }

    /// Lets something happen to a location.
    fn change_location(&mut self, random: &mut Random) {
        let game = self.game;
        let (location, other) = (Self::location(random.below(3)), Self::location(random.below(3)));
        let (place, other_place) = (find_form(location.id.0), find_form(other.id.0));
        let keyword = Self::keyword(random.below(2));
        let yes = random.below(2) == 0;
        let (atlas, forms) = (&self.owned.atlas, &self.owned.forms);
        let Places { locations, fates, links, .. } = &mut self.places;
        match random.below(9) {
            0 => {
                call!(game, 0x1_4037_f130, fn(Object, bool), place, yes);
                locations.get_or_add(location).set_cleared(yes);
            }
            1..4 => {
                let was_cleared = locations.is_cleared(Some(location));
                TOLD.store(0, Ordering::Relaxed);
                let theirs = call!(game, 0x1_4037_ffc0, fn(Object, u32, bool) -> bool, place, self.now, yes);
                let comes_back = comes_back(&self.references);
                let witness = Witness {
                    fates,
                    atlas,
                    references: &self.references,
                    respawn: &self.respawn,
                    factors: self.factors,
                    now: self.now,
                    comes_back,
                };
                let record = &forms.get(location).unwrap().data;
                let check = locations.get_or_add(location).check(record, &self.bosses, yes, &witness);
                assert_eq!((check.is_cleared, u32::from(check.was_decided)), (theirs, TOLD.load(Ordering::Relaxed)));
                assert_eq!(check.is_news, theirs && !was_cleared);
            }
            4 => {
                let value = random.below(3) as f32 * 1.5;
                call!(game, 0x1_4037_fe10, fn(Object, Object, f32), place, find_form(keyword.id.0), value);
                locations.get_or_add(location).set_value(keyword, value);
            }
            5 if yes => {
                call!(game, 0x1_4038_10b0, fn(Object, Object, Object), place, other_place, find_form(keyword.id.0));
                links.add(location, other, keyword);
            }
            5 => {
                call!(game, 0x1_4038_1330, fn(Object, Object, Object), place, other_place, find_form(keyword.id.0));
                links.remove(location, other, keyword);
            }
            6 | 7 if yes || self.loaded.is_empty() => {
                lock(&LOADED).clear();
                call!(game, 0x1_4037_f750, fn(Object), place);
                let new = locations.load_cell(location, forms);
                assert_eq!(new.iter().map(|location| location.id).collect::<Vec<_>>(), *lock(&LOADED));
                self.loaded.push(location);
            }
            6 | 7 => {
                let location = self.loaded.swap_remove(random.below(self.loaded.len() as u32) as usize);
                let is_loaded = |place| read::<u32>(find_form(Self::location(place).id.0), CELLS_LOADED) > 0;
                let before: Vec<_> = (0..3).filter(|&place| is_loaded(place)).collect();
                with_all_forms(game, self.owned.all_forms, || {
                    call!(game, 0x1_4037_f900, fn(Object), find_form(location.id.0));
                });
                let gone = before.into_iter().filter(|&place| !is_loaded(place)).map(Self::location);
                let ours: BTreeSet<_> = locations.unload_cell(location, forms).into_iter().collect();
                assert_eq!(ours, gone.collect());
            }
            _ => {
                with_all_forms(game, self.owned.all_forms, || call!(game, 0x1_4037_f1b0, fn(Object), place));
                self.places.reset_location(location, atlas, &mut self.cells, forms);
            }
        }
    }

    fn any_parent(&self, random: &mut Random) -> (ReferenceKey, Object) {
        let id = FormId(self.objects[0].0 + 0x10 + random.below(2));
        (self.references.key(id).unwrap(), find_form(id.0))
    }

    /// Asks both the same about everything.
    fn same(&self) -> Counts {
        let game = self.game;
        let (atlas, forms) = (&self.owned.atlas, &self.owned.forms);
        let Places { zones, locations, fates, links } = &self.places;
        let comes_back = comes_back(&self.references);
        let witness = Witness {
            fates,
            atlas,
            references: &self.references,
            respawn: &self.respawn,
            factors: self.factors,
            now: self.now,
            comes_back,
        };
        let mut counts = Counts::new();
        let mut note = |what: &'static str, count: usize| *counts.entry(what).or_default() += count;

        for place in 0..ZONES.1 {
            let (zone, theirs) = (Self::zone(place), find_form(Self::zone(place).id.0));
            let ours = zones.get(zone);
            let numbers = [ours.left_at, ours.entered_at, ours.reset_at, ours.level.into()];
            assert_eq!(numbers, read::<[u32; 4]>(theirs, 0x38));
            let record = &forms.get(zone).unwrap().data;
            let is_cleared = locations.is_cleared(f4_world::places::location_of_zone(zone, forms));
            let should_reset = ours.is_over(record, self.now, is_cleared, &self.respawn, self.factors);
            assert_eq!(call!(game, 0x1_4037_2e30, fn(Object) -> bool, theirs), should_reset);
            note("areas that come back", usize::from(should_reset));
            note("decided levels", usize::from(ours.level != 0));
            for room in &forms.cells {
                let cell = find_form(room.id.0);
                let left_at = self.cells.get(Link::new(room.id)).map_or(0, |cell| cell.left_at);
                let list: Object = read(cell, 0x48);
                assert_eq!(call!(game, 0x1_4008_f990, fn(Object) -> u32, list), left_at);
                let was_reset = ours.is_newer_than(left_at);
                assert_eq!(call!(game, 0x1_4037_2d10, fn(Object, Object) -> bool, theirs, cell), was_reset);
                note("rooms that come back", usize::from(was_reset));
            }
        }
        let made = self.made.iter().map(|&made| self.references.get(made).unwrap().id());
        for object in self.objects.iter().copied().chain(made) {
            let is_disabled = call!(game, 0x1_4038_0600, fn(u32) -> bool, object.0);
            assert_eq!(witness.is_disabled(object), is_disabled, "{object}");
            let is_dead = call!(game, 0x1_4038_0820, fn(u32) -> bool, object.0);
            assert_eq!(witness.is_dead(object), is_dead, "{object}");
            let is_destroyed = call!(game, 0x1_4038_0900, fn(u32) -> bool, object.0);
            assert_eq!(fates.get(object).is_some_and(|fate| fate.is_destroyed), is_destroyed, "{object}");
            note("disabled", usize::from(is_disabled));
            note("dead", usize::from(is_dead));
            note("dead who came back", usize::from(fates.get(object).is_some_and(|fate| fate.is_dead) && !is_dead));
        }
        for &made in &self.made {
            let theirs = find_form(self.references.get(made).unwrap().id().0);
            let kinds = self.references.extra.roles.get(made).map(|role| role.kinds.clone()).unwrap_or_default();
            let is_boss = locations::is_boss(kinds, &self.bosses);
            assert_eq!(call!(game, 0x1_4037_f2a0, fn(Object) -> bool, theirs), is_boss);
            note("bosses", usize::from(is_boss));
        }
        for place in 0..3 {
            self.same_location(Self::location(place), &witness, &mut note);
        }
        for keyword in [0, 1].map(Self::keyword) {
            let pairs = zeros(0x18);
            call!(game, 0x1_4038_18a0, fn(Object, Object), find_form(keyword.id.0), pairs);
            // SAFETY: a list of two numbers each.
            let pairs = unsafe { GameForm { address: pairs }.array::<[u32; 2]>(0) };
            let ours: Vec<_> = links.pairs(keyword).iter().map(|pair| pair.map(|location| location.id.0)).collect();
            assert_eq!(ours, pairs);
            note("links", pairs.len());
        }
        counts
    }

    fn same_location<F: Fn(ActorKey) -> bool>(
        &self,
        location: Link<WorldLocation>,
        witness: &Witness<'_, F>,
        note: &mut impl FnMut(&'static str, usize),
    ) {
        const ALL_CLEARED: usize = 0x134;
        const PERSISTENT: usize = 0xb8;
        const SPECIAL: usize = 0xd0;
        const VALUES: usize = 0x110;
        let (game, forms) = (self.game, &self.owned.forms);
        let theirs = find_form(location.id.0);
        let record = &forms.get(location).unwrap().data;
        let none = LocationState::default();
        let ours = self.places.locations.get(location).unwrap_or(&none);
        let is_cleared = [ours.is_cleared(), ours.was_ever_cleared()].map(u8::from);
        assert_eq!(read::<[u8; 2]>(theirs, ALL_CLEARED), is_cleared);
        note("cleared", is_cleared[0].into());
        assert_eq!(read::<u32>(theirs, CELLS_LOADED) > 0, ours.is_loaded());
        note("loaded", usize::from(ours.is_loaded()));
        for keyword in [0, 1, 2].map(Self::keyword) {
            let value = call!(game, 0x1_4037_fd70, fn(Object, Object) -> f32, theirs, find_form(keyword.id.0));
            assert!(same(ours.value(keyword), value));
        }
        // SAFETY: a list of keywords with their numbers.
        let values = unsafe { GameForm { address: theirs }.array::<(Object, f32)>(VALUES) };
        let values: Vec<_> =
            values.into_iter().map(|(keyword, value)| (Link::new(id_of(keyword).unwrap()), value)).collect();
        assert_eq!(ours.values(), values);
        // SAFETY: the types are those of the lists.
        let (persistent, special) = unsafe {
            let form = GameForm { address: theirs };
            (form.array::<u32>(PERSISTENT), form.array::<[usize; 2]>(SPECIAL))
        };
        assert_eq!(ours.persistent_objects().iter().map(|object| object.0).collect::<Vec<_>>(), persistent);
        let special = special.into_iter().map(|[role, object]| (id_of(role).unwrap(), FormId(object as u32)));
        let of_plugins = record.special_references.len();
        let ours_special = ours.special_objects(record).skip(of_plugins).map(|(role, object)| (role.id, object));
        assert_eq!(ours_special.collect::<Vec<_>>(), special.collect::<Vec<_>>());

        for role in (0..ROLES.1).map(Self::role) {
            let their_role = find_form(role.id.0);
            let is_reserved = |object: FormId| lock(&RESERVED).contains(&object.0);
            let available = ours.available(record, role, is_reserved, witness).count();
            let mut count = 0_u32;
            let has =
                call!(game, 0x1_4037_fcb0, fn(Object, Object, *mut u32) -> bool, theirs, their_role, &raw mut count);
            // What the game counts here is not only what is available.
            let with_role = ours.special_objects(record).filter(|&(other, _)| other == role).count();
            assert_eq!((available > 0, with_role), (has, count as usize));
            let has = call!(
                game,
                0x1_4037_fcb0,
                fn(Object, Object, *mut u32) -> bool,
                theirs,
                their_role,
                std::ptr::null_mut()
            );
            assert_eq!(has, available > 0);
            note("available", available);
            for ignore_disabled in [true, false] {
                let ours = ours.count_dead(record, Roles::One(role), ignore_disabled, witness);
                let count = |are_dead: bool| {
                    let mut all = 0_u32;
                    let found = call!(
                        game,
                        0x1_4037_ff60,
                        fn(Object, Object, u32, bool, *mut u32, bool) -> u32,
                        theirs,
                        their_role,
                        0,
                        are_dead,
                        &raw mut all,
                        ignore_disabled
                    );
                    (found, all)
                };
                assert_eq!(count(true), (ours.dead, ours.all));
                assert_eq!(count(false), (ours.all - ours.dead, ours.all));
            }
        }
        for keyword in [0, 1].map(Self::keyword) {
            let links = &self.places.links;
            let key = find_form(keyword.id.0);
            for other in (0..3).map(Self::location) {
                let other_location = find_form(other.id.0);
                let are_linked =
                    call!(game, 0x1_4038_1530, fn(Object, Object, Object) -> bool, theirs, other_location, key);
                assert_eq!(links.are_linked(location, other, keyword), are_linked);
            }
            let found = zeros(0x20);
            call!(game, 0x1_4038_1630, fn(Object, Object, Object), theirs, key, found);
            // SAFETY: a list of locations, with its heap in front.
            let found = unsafe { GameForm { address: found }.array::<Object>(8) };
            let found: BTreeSet<_> = found.into_iter().filter_map(id_of).collect();
            assert_eq!(links.reachable(location, keyword).into_iter().map(|it| it.id).collect::<BTreeSet<_>>(), found);
        }
    }
}

/// Which dead actors the game's stand-in lets come back.
fn comes_back(references: &References) -> impl Fn(ActorKey) -> bool {
    move |actor| lock(&COMING_BACK).contains(&references.get(actor.into()).unwrap().id().0)
}

#[test]
#[ignore = "needs the game's executable"]
fn places_change_the_same() {
    let counts = Mutex::new(Counts::new());
    proptest!(few_cases(), |(seed: u32)| {
        let game = alone();
        NOW.store(100, Ordering::Relaxed);
        let random = &mut Random::new(seed);
        let mut playing = Playing::new(&game, seed % 4, random);
        for _ in 0..25 {
            playing.step(random);
            add(&counts, playing.same());
        }
        // Two hundred cases of this have most of what can have to be saved.
        let is_location = |id: u32| (LOCATIONS.0..LOCATIONS.0 + 3).contains(&id);
        let noted = noted_about(is_location);
        for location in (0..3).map(Playing::location) {
            let ours = playing.places.locations.get(location).map_or(0, |state| state.changes.bits());
            assert_eq!(ours, noted.get(&location.id.0).copied().unwrap_or(0), "{}", location.id);
        }
    });
    let counts = lock(&counts);
    println!("{counts:?}");
    assert!(counts.len() == 11 && counts.values().all(|&count| count > 20));
}

/// What the game told the player, with the name of the place if they knew it already.
static SEEN: Mutex<Vec<Arrival>> = Mutex::new(Vec::new());

extern "win64" fn show_name(_: *const u8) {
    lock(&SEEN).push(Arrival::Known);
}

extern "win64" fn show_discovery(_: Object, _: Object) {
    lock(&SEEN).push(Arrival::Discovered);
}

/// Everything that belongs to each other when somebody walks past places on the map.
#[test]
#[ignore = "needs the game's executable"]
fn places_are_found_the_same() {
    /// Where the game has the base of all places on the map.
    const MARKER: usize = 0x1_459d_6f30;
    /// Where references have their position and their list.
    const POSITION: usize = 0xd0;
    const EXTRA: usize = 0x100;
    /// The places near the player, and which one is next.
    const NEAR: usize = 0x738;
    const NEXT: usize = 0xa54;
    const IS_PERSISTENT: u16 = 1 << 6;
    /// The clock, perks, experience, and who else wants to know of it.
    const NOT_NEEDED: [usize; 5] = [0x1_41b1_58f0, 0x1_4056_0d00, 0x1_40db_90f0, 0x1_40ec_3aa0, 0x1_40ee_b8f0];

    let mut game = alone();
    // SAFETY: the signatures are those of the originals, and nothing else in this program calls them.
    unsafe {
        NOT_NEEDED.into_iter().for_each(|address| game.replace(address, nothing as *const c_void));
        game.replace(0x1_40ae_2ac0, show_name as *const c_void);
        game.replace(0x1_40ae_24f0, show_discovery as *const c_void);
    }
    let random = &mut Random::new(1);
    let places = made_up_places(&game, random);
    let square = Link::new(FormId(SQUARES.0));
    let base = game.create_form(Tag(*b"STAT")).unwrap().address;
    set_global(&game, MARKER, base);
    // SAFETY: the game has a pointer there.
    let player = unsafe { *game.global::<Object>(PLAYER) };
    write(player, CELL, places.object::<Cell>(Some(square)));

    let mut counts = [0; 3];
    for seed in 0..2000 {
        let settings: Discovery = game.settings(seed % 3);
        let mut references = References::default();
        let id = FormId(0x0080_0000 + seed);
        let theirs = make(&game, PlacedObject::TAG, id);
        write(theirs, 0x18, read::<u16>(theirs, 0x18) | IS_PERSISTENT);
        write(theirs, BASE, base);
        write(theirs, CELL, places.object::<Cell>(Some(square)));
        let mut ours = Reference::object(id);
        ours.cell = Some(square);
        ours.position = Vec3::new(random.between(-900.0, 900.0), random.between(-900.0, 900.0), 3.0);
        write(theirs, POSITION, ours.position.to_array());
        let is_disabled = random.below(6) == 0;
        ours.set_disabled(is_disabled);
        write(theirs, FLAGS, if is_disabled { Reference::DISABLED } else { 0 });
        let key = references.add(ours).unwrap();

        let extra: Object = read(theirs, EXTRA);
        let flags = random.below(8) as u8;
        let marker = zeros(0x18);
        call!(game, 0x1_400d_e7f0, fn(Object, Object) -> Object, marker, 0);
        write(marker, 0x10, flags);
        call!(game, 0x1_4008_6500, fn(Object, Object) -> Object, extra, marker);
        references.extra.map_markers.insert(key, MapMarker { flags });
        if random.below(3) > 0 {
            let radius = [0.0, 0.0005, 0.002, 400.0, 1200.0, -700.0][random.below(6) as usize];
            call!(game, 0x1_4009_2110, fn(Object, f32), extra, radius);
            references.extra.radii.insert(key, radius);
        }
        let mut handle = 0_u32;
        call!(game, 0x1_4041_1410, fn(Object, &mut u32) -> Object, theirs, &mut handle);
        write(player, NEAR, (&raw const handle).expose_provenance());
        write(player, NEAR + 0x10, 1_u32);
        references.get_mut(key).unwrap().changes = ReferenceChanges::empty();
        for _ in 0..2 {
            let place = Vec3::new(random.between(-900.0, 900.0), random.between(-900.0, 900.0), 0.0);
            write(player, POSITION, place.to_array());
            write(player, NEXT, 0_u32);
            lock(&SEEN).clear();
            lock(&NOTED).clear();
            call!(game, 0x1_40eb_df00, fn(Object), player);
            let arrival = references.arrive_at(key, place, &settings);
            assert_eq!(lock(&SEEN).as_slice(), arrival.as_slice(), "{place}");
            assert_eq!(references.extra.map_markers[key].flags, read::<u8>(marker, 0x10));
            let noted = noted_about(|other| other == id.0).get(&id.0).copied().unwrap_or(0);
            assert_eq!(references.get(key).unwrap().changes.bits(), noted);
            references.get_mut(key).unwrap().changes = ReferenceChanges::empty();
            counts[match arrival {
                None => 0,
                Some(Arrival::Known) => 1,
                Some(Arrival::Discovered) => 2,
            }] += 1;
        }
    }
    println!("{counts:?}");
    assert!(counts.iter().all(|&count| count > 20));
}
