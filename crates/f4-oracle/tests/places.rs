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
    Any, Form, FormId, FormType, Forms, Link,
    cell::Cell,
    faction::Faction,
    global::Global,
    keyword::{Keyword, LocationRefType},
    list::FormList,
    load_order::{Found, LoadOrder, Plugin, Slot},
    music::MusicType,
    placed::{PlacedObject, PlacedPerson},
    record::Origin,
    region::Region,
    world::World,
    world_location::WorldLocation,
    zone::EncounterZone,
};
use f4_oracle::{
    data,
    game::{Game, game},
    numbers::{number, same},
    records::GameForm,
};
use f4_world::{
    Reference, ReferenceKey, References,
    cell::Cells,
    extra::{MapMarker, Role},
    places::{
        Atlas, Fates, Places, Spot,
        fates::Witness,
        linked::LocationLinks,
        locations::{self, LocationChanges, Locations, PlayerLocation, Roles},
        markers::{Arrival, Discovery},
        regions::{self, Surroundings},
        zones::{LevelSpread, Levels, NEVER, Respawn, SquareLevels, ZoneLevels, ZoneState, Zones},
    },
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

/// Stands in for functions that tell others of something, and for a list of events that is not there.
extern "win64" fn nothing() -> usize {
    0
}

/// The game, which has no saves, scripts, music and clock but those of this test, and no forms.
fn alone() -> MutexGuard<'static, Game> {
    /// Where the game keeps the player. Only their level is asked for.
    const PLAYER: usize = 0x1_45aa_4388;
    const NOT_NEEDED: [usize; 10] = [
        // Of a location that was cleared: to quests, scripts and those who count, and its music.
        0x1_407e_7240,
        0x1_4038_ad70,
        0x1_407e_d840,
        0x1_4043_66b0,
        0x1_4038_a6f0,
        0x1_4082_fd30,
        // Of two that were linked.
        0x1_4038_a9f0,
        // What has to stay loaded, and what does not any more.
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
        for address in NOT_NEEDED {
            game.replace(address, nothing as *const c_void);
        }
    }
    // The game holds on to references by places in a table, which it only prepares when it starts.
    static IS_PREPARED: OnceLock<()> = OnceLock::new();
    IS_PREPARED.get_or_init(|| {
        call!(game, 0x1_40d4_d320, fn());
        set_global(&game, PLAYER, zeros(0x1000));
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

/// Lets the game link a form to others, as it does once all plugins are read.
fn initialize(game: &Game, form: Object) {
    /// The place of `InitItemImpl` in the table of virtual functions.
    const INITIALIZE: usize = 0x16;
    let functions: Object = read(form, 0);
    let initialize: usize = read(functions, INITIALIZE * 8);
    call!(game, initialize, fn(Object), form);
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
const PLACES: [Tag; 9] = [
    Keyword::TAG,
    LocationRefType::TAG,
    Faction::TAG,
    MusicType::TAG,
    World::TAG,
    Region::TAG,
    EncounterZone::TAG,
    WorldLocation::TAG,
    Cell::TAG,
];

/// Everything that the owner's plugins say about places, read once.
///
/// From then on, the game finds these forms.
fn owned(game: &mut Game) -> &'static Owned {
    static OWNED: OnceLock<Owned> = OnceLock::new();
    let owned = OWNED.get_or_init(|| load_owned(game));
    *lock(&KNOWN) = Some(owned.theirs.clone());
    owned
}

fn load_owned(game: &mut Game) -> Owned {
    let mut contents = BTreeMap::new();
    let found = data::files("esm").into_iter().map(|path| {
        let data = fs::read(&path).unwrap();
        let name = path.file_name().unwrap().to_string_lossy().into_owned();
        let header = plugin::read(&data).unwrap().0;
        contents.insert(name.clone(), data);
        Found { name, written: path.metadata().unwrap().modified().unwrap(), header }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut forms = Forms::default();
    let mut atlas = Atlas::default();
    let mut last_plugins = HashMap::new();
    for plugin in order.plugins() {
        let data = &contents[&plugin.name];
        forms.load(plugin, data, None).unwrap();
        atlas.follow(plugin, data, &forms).unwrap();
        *lock(&MASTERS) = masters_of(plugin);
        load_places(game, plugin::read(data).unwrap().1, plugin, None, &mut last_plugins);
    }
    let theirs = lock(&KNOWN).clone().unwrap();

    // The game has no list of plugins, so it does not know which one a form is from.
    let link_all = |tag: Tag, ids: &mut dyn Iterator<Item = FormId>| {
        for id in ids {
            *lock(&MASTERS) = masters_of(&order.plugins()[last_plugins[&id.0]]);
            if tag == Cell::TAG { initialize_cell(game, theirs[&id.0]) } else { initialize(game, theirs[&id.0]) }
        }
    };
    // Regions only look whether the game ends.
    let is_running = with_regions(game, std::iter::empty());
    with_all_forms(game, is_running, || {
        link_all(World::TAG, &mut forms.worlds.iter().map(|form| form.id));
        link_all(Region::TAG, &mut forms.regions.iter().map(|form| form.id));
        link_all(EncounterZone::TAG, &mut forms.encounter_zones.iter().map(|form| form.id));
        link_all(WorldLocation::TAG, &mut forms.locations.iter().map(|form| form.id));
        link_all(Cell::TAG, &mut forms.cells.iter().map(|form| form.id));
    });
    lock(&MASTERS).clear();

    let all_forms = with_regions(game, forms.regions.iter().map(|region| theirs[&region.id.0]));
    Owned { forms, atlas, theirs, all_forms }
}

/// The numbers that forms of a plugin and its masters begin with, in the order of its header.
fn masters_of(plugin: &Plugin) -> Vec<u32> {
    (0..=plugin.masters.len() as u32).map(|place| plugin.form_id(place << 24 | 0xfff).0 & !0xfff).collect()
}

/// Lets the game read the records of places.
fn load_places(
    game: &Game,
    items: Items<'_>,
    plugin: &Plugin,
    world: Option<FormId>,
    last_plugins: &mut HashMap<u32, usize>,
) {
    for item in items {
        match item.unwrap() {
            PluginItem::Record(record) if PLACES.contains(&record.tag) && record.flags & Record::IGNORED == 0 => {
                load_place(game, &record, plugin, world);
                last_plugins.insert(plugin.form_id(record.id).0, plugin_number(plugin));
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
                load_places(game, group.items, plugin, world, last_plugins);
            }
        }
    }
}

/// The place of a plugin in the load order of the owner, which has no small ones.
fn plugin_number(plugin: &Plugin) -> usize {
    match plugin.slot {
        Slot::Normal(place) => place.into(),
        Slot::Small(_) => panic!("{} is small", plugin.name),
    }
}

fn load_place(game: &Game, record: &Record<'_>, plugin: &Plugin, world: Option<FormId>) {
    /// The flag of a record that only changes a part of a form, and the game's function for those of locations.
    const IS_PART: u32 = 0x4000;
    const LOAD_PART: usize = 0x1_4037_eb00;
    /// Where a cell has its world.
    const WORLD: usize = 0xc8;
    /// What else is in cells is large, and has nothing to do with places.
    const OF_CELLS: [&[u8; 4]; 7] = [b"FULL", b"DATA", b"XCLC", b"XLCN", b"XEZN", b"XCLR", b"XCMO"];

    let id = plugin.form_id(record.id);
    let form = match find_form(id.0) {
        0 => make(game, record.tag, id),
        form => form,
    };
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

/// Lets the game link a cell to others. There is nothing in it, and no saved game.
fn initialize_cell(game: &Game, cell: Object) {
    /// Where the game has the saved game, and the flags there. One says that it saves now, and then nothing is loaded.
    const SAVED_GAME: usize = 0x1_45a7_3360;
    const FLAGS: usize = 0x360;
    const IS_SAVING: u32 = 1 << 1;
    /// The value of `bUseCombinedObjects`.
    const USES_COMBINED: usize = 0x1_436e_9c00;
    static NO_SAVED_GAME: OnceLock<Object> = OnceLock::new();

    let saved = *NO_SAVED_GAME.get_or_init(|| zeros(0x1000));
    write(saved, FLAGS, IS_SAVING);
    set_global(game, SAVED_GAME, saved);
    set_global(game, USES_COMBINED, 0_u8);
    initialize(game, cell);
}

/// The object with all forms, which only has these regions, as if they were added one after another.
fn with_regions(game: &Game, regions: impl Iterator<Item = Object>) -> Object {
    const SIZE: usize = 0x1020;
    const REGIONS: usize = 0xf50;
    const MANAGER: usize = 0x1018;
    let all_forms = zeros(SIZE);
    write(all_forms, REGIONS, region_list(game, regions));
    let manager = zeros(0x10);
    call!(game, 0x1_4028_e030, fn(Object) -> Object, manager);
    write(all_forms, MANAGER, manager);
    all_forms
}

fn region_list(game: &Game, regions: impl Iterator<Item = Object>) -> Object {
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

    /// Locations, worlds or cells that are in the game.
    fn sample<'a, T>(&self, random: &mut Random, forms: &'a [&'a Form<T>]) -> &'a Form<T> {
        forms[random.below(forms.len() as u32) as usize]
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

#[test]
#[ignore = "needs the game's executable and files"]
fn places_of_plugins_are_the_same() {
    let mut game = alone();
    let owned = owned(&mut game);
    let (forms, atlas) = (&owned.forms, &owned.atlas);
    let keywords: Vec<_> = forms.keywords.iter().map(|keyword| Link::<Keyword>::new(keyword.id)).collect();
    let random = &mut Random::new(1);

    let mut counts = BTreeMap::<&str, usize>::new();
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
        assert_eq!(ours, place_in_game(&game, OF_CELL, owned.theirs[&cell.id.0]), "{}", cell.id);
        *counts.entry("locations of cells").or_default() += usize::from(ours[0].is_some());
        *counts.entry("areas of cells").or_default() += usize::from(ours[1].is_some());
    }
    for world in &forms.worlds {
        let (link, theirs) = (Link::new(world.id), owned.theirs[&world.id.0]);
        let ours = [id(atlas.location_of_world(link, forms)), id(atlas.zone_of_world(link, forms))];
        assert_eq!(ours, place_in_game(&game, OF_WORLD, theirs), "{}", world.id);
        // Every square that has a cell, and some that are nowhere near.
        let middles = world.data.cells.keys().map(|square| square.map(|number| f32::from(number) + 0.5));
        let wild = (0..200).map(|_| [0; 2].map(|_: u8| f32::from_bits(random.number())));
        for point in middles.map(|square| Vec2::from(square) * Cell::SIZE).chain(wild.map(Vec2::from)) {
            let ours = id(atlas.location_at(link, point, forms));
            assert_eq!(ours, location_in_game(&game, theirs, point), "{point} in {}", world.id);
            *counts.entry("points with a location").or_default() += usize::from(ours.is_some());
        }
    }
    println!(
        "{} locations, {} areas, {} regions, {} cells, {} worlds: {counts:?}",
        forms.locations.len(),
        forms.encounter_zones.len(),
        forms.regions.len(),
        forms.cells.len(),
        forms.worlds.len()
    );
    assert!(counts.values().all(|&count| count > 100), "{counts:?}");
    assert!(locations::bosses(forms).is_some_and(|bosses| !bosses.forms.is_empty()));
}
