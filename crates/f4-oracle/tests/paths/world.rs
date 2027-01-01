//! What surrounds the meshes, for both programs: the map of all meshes, doors, locks, and which cells are there.

use std::{
    collections::{BTreeMap, HashMap},
    ffi::c_void,
    fs,
    sync::{LazyLock, Mutex, MutexGuard, Once, PoisonError},
};

use f4_formats::plugin::{self, Fields, GroupKind, Item, Items, Tag};
use f4_forms::{
    Any, Form, FormType, Link,
    form::FormId,
    load_order::{Plugin, Slot},
    navigation::NavigationMap,
    navmesh::Place,
    record::Origin,
};
use f4_navigation::{Gateway, Map, Passage, Presence, Surroundings};
use f4_oracle::{data, game::Game, records::GameForm};
use glam::Vec3;

use crate::{MAP, PATHING, PLUGIN, room};

/// A cell as the game's `PathingCell` has it: a world and the place in it, or 0 and a cell inside.
pub type Cell = [u32; 2];

pub fn cell_of(place: Place) -> Cell {
    match place {
        Place::World { world, x, y } => [world.id.0, (x as u32) << 16 | u32::from(y as u16)],
        Place::Cell(cell) => [0, cell.map_or(0, |cell| cell.id.0)],
    }
}

/// A door that leads to another place, as its record has it.
#[derive(Clone, Copy, Debug)]
struct Teleport {
    other: u32,
    /// Where one comes out at the other door.
    there: Vec3,
    /// The cell inside that this door is in, or the world.
    space: Place,
}

/// Everything in the plugin that is not in a mesh.
pub struct Contents {
    pub map: NavigationMap,
    map_data: Vec<u8>,
    version: u16,
    doors: BTreeMap<u32, Teleport>,
}

/// Reads a part of a plugin. Cells inside have numbers, and those outside are only known by their world.
fn visit(items: Items<'_>, space: Option<Place>, found: &mut Contents) {
    for item in items {
        match item.unwrap() {
            Item::Record(record) if record.tag == NavigationMap::TAG => {
                found.map_data = record.data().unwrap().into_owned();
                found.version = record.version;
                let plugin = Plugin {
                    name: String::new(),
                    header: plugin::Header::default(),
                    slot: Slot::Normal(0),
                    masters: Vec::new(),
                };
                let origin = Origin { plugin: &plugin, texts: None };
                found.map = Form::<NavigationMap>::read(&record, origin, None).unwrap().0.data;
            }
            Item::Record(record) if record.tag == Tag(*b"REFR") => {
                let data = record.data().unwrap();
                let teleport = Fields::new(&data).map(Result::unwrap).find(|field| field.tag == Tag(*b"XTEL"));
                if let (Some(teleport), Some(space)) = (teleport, space) {
                    let number = |place: usize| teleport.data[place * 4..][..4].try_into().unwrap();
                    let there = Vec3::from_array([1, 2, 3].map(|place| f32::from_le_bytes(number(place))));
                    let other = u32::from_le_bytes(number(0));
                    found.doors.insert(record.id, Teleport { other, there, space });
                }
            }
            Item::Record(_) => {}
            Item::Group(group) => {
                let link = |number| Link::new(FormId(number));
                match group.kind {
                    GroupKind::Type(tag) if ![*b"CELL", *b"WRLD", *b"NAVI"].contains(&tag.0) => {}
                    GroupKind::World(world) => {
                        visit(group.items, Some(Place::World { world: link(world), x: 0, y: 0 }), found);
                    }
                    GroupKind::Cell(cell) if !matches!(space, Some(Place::World { .. })) => {
                        visit(group.items, Some(Place::Cell(Some(link(cell)))), found);
                    }
                    // Doors that lead elsewhere are always there, and never in a group of what comes and goes.
                    GroupKind::CellTemporary(_) => {}
                    _ => visit(group.items, space, found),
                }
            }
        }
    }
}

pub fn contents() -> &'static Contents {
    static CONTENTS: LazyLock<Contents> = LazyLock::new(|| {
        let data = fs::read(data::folder().join(PLUGIN)).unwrap();
        let mut found =
            Contents { map: NavigationMap::default(), map_data: Vec::new(), version: 0, doors: BTreeMap::new() };
        visit(plugin::read(&data).unwrap().1, None, &mut found);
        found
    });
    &CONTENTS
}

/// A number from 0 to 99 that looks like chance, but is always the same for the same form.
fn chance(number: u32, what: u32) -> u32 {
    (number.wrapping_add(what).wrapping_mul(0x9e37_79b1) >> 16) % 100
}

/// What surrounds the meshes of the plugin. Locks and so on are made up.
#[derive(Debug, Default)]
pub struct World {
    /// The cells that are there.
    pub presence: HashMap<Cell, Presence>,
}

/// The cell around a position in the same space.
pub fn place_at(space: Place, position: Vec3) -> Place {
    const SIDE: f32 = 4096.0;
    match space {
        Place::World { world, .. } => {
            let [x, y] = [position.x, position.y].map(|side| (side / SIDE).floor() as i16);
            Place::World { world, x, y }
        }
        Place::Cell(_) => space,
    }
}

impl Surroundings for World {
    fn presence(&self, place: Place) -> Presence {
        self.presence.get(&cell_of(place)).copied().unwrap_or(Presence::Away)
    }

    fn gateway(&self, door: Link<Any>) -> Option<Gateway> {
        let doors = &contents().doors;
        let this = doors.get(&door.id.0)?;
        let other = doors.get(&this.other)?;
        Some(Gateway {
            here: other.there,
            there: this.there,
            place: place_at(other.space, this.there),
            other_door: Link::new(FormId(this.other)),
            is_expensive: chance(door.id.0, 1) < 10,
        })
    }

    fn passage(&self, door: Link<Any>) -> Passage {
        match chance(door.id.0, 2) {
            0..10 => Passage::Locked,
            10..20 => Passage::LastResort,
            _ => Passage::Open,
        }
    }

    fn water_height(&self, _: Vec3, _: Place) -> f32 {
        -1e30
    }
}

/// `BSPathingLocation`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameSpot {
    pub position: [f32; 3],
    _a: u32,
    pub mesh: usize,
    pub meshes: usize,
    pub cell: usize,
    pub triangle: u16,
    pub flags: u8,
    pub client_flags: u8,
    _b: u32,
}

const _: () = assert!(size_of::<GameSpot>() == 0x30);

/// What the game's functions that are replaced need to know.
#[derive(Debug, Default)]
struct Shared {
    world: World,
    /// A `PathingCell` for each cell with a mesh.
    cells: HashMap<Cell, usize>,
    /// A `BSTArray` with the descriptions of the meshes in each cell.
    lists: HashMap<Cell, usize>,
    /// A `PathingDoor` for each door that a function gave.
    doors: HashMap<u32, usize>,
}

static SHARED: LazyLock<Mutex<Shared>> = LazyLock::new(Mutex::default);

fn shared() -> MutexGuard<'static, Shared> {
    SHARED.lock().unwrap_or_else(PoisonError::into_inner)
}

/// So many users that the game never frees it.
const MANY_USERS: u32 = 1 << 30;

impl Shared {
    /// The `PathingDoor` with this number.
    fn door(&mut self, number: u32) -> usize {
        const FUNCTIONS: usize = 0x1_42cf_fa28;
        *self.doors.entry(number).or_insert_with(|| {
            let door = vec![0_usize; 0x100 / 8].leak();
            (door[0], door[1], door[2]) = (FUNCTIONS, MANY_USERS as usize, number as usize);
            door.as_ptr().expose_provenance()
        })
    }

    fn spot(&self, position: Vec3, place: Place) -> GameSpot {
        const IS_CERTAIN: u8 = 1;
        let cell = cell_of(place);
        let meshes = self.lists.get(&cell).copied().unwrap_or_default();
        // SAFETY: the list has addresses.
        let only = (meshes != 0).then(|| unsafe { GameForm { address: meshes }.array::<usize>(0) });
        let only = only.filter(|all| all.len() == 1).map(|all| all[0]);
        GameSpot {
            position: position.into(),
            _a: 0,
            mesh: only.unwrap_or_default(),
            meshes: if only.is_some() { 0 } else { meshes },
            cell: self.cells.get(&cell).copied().unwrap_or_default(),
            triangle: u16::MAX,
            flags: if only.is_some() { IS_CERTAIN } else { 0 },
            client_flags: 0,
            _b: 0,
        }
    }
}

/// The `PathingDoor` with this number.
pub fn door(number: u32) -> usize {
    shared().door(number)
}

pub fn spot(position: Vec3, place: Place) -> GameSpot {
    shared().spot(position, place)
}

/// The number of the door, which a `PathingDoor` has at this place.
unsafe fn door_at(door: usize) -> Link<Any> {
    // SAFETY: the caller has such an object.
    Link::new(FormId(unsafe { GameForm { address: door }.get(0x10) }))
}

/// Stands in for `PathingDoor::GetThisSideDoorLoc`.
unsafe extern "win64" fn this_side(door: usize, spot: *mut GameSpot) -> bool {
    let shared = shared();
    // SAFETY: the game gives a door and room for a place.
    unsafe {
        let Some(gateway) = shared.world.gateway(door_at(door)) else { return false };
        // Nobody asks for the cell on this side.
        let place = gateway.place;
        spot.write(GameSpot { cell: 0, mesh: 0, meshes: 0, ..shared.spot(gateway.here, place) });
    }
    true
}

/// Stands in for `PathingDoor::GetOtherSideDoorLoc`.
unsafe extern "win64" fn other_side(door: usize, spot: *mut GameSpot) -> bool {
    let shared = shared();
    // SAFETY: the game gives a door and room for a place.
    unsafe {
        let Some(gateway) = shared.world.gateway(door_at(door)) else { return false };
        spot.write(shared.spot(gateway.there, gateway.place));
    }
    true
}

/// Stands in for `PathingDoor::GetAdditionalPathingCost`.
unsafe extern "win64" fn door_cost(door: usize) -> f32 {
    // SAFETY: the game gives a door.
    let gateway = shared().world.gateway(unsafe { door_at(door) });
    if gateway.is_some_and(|gateway| gateway.is_expensive) { 30_000.0 } else { 0.0 }
}

/// Stands in for `PathingDoor::GetOtherSideDoor`. It gives a smart pointer, which has the address of a door or none.
unsafe extern "win64" fn other_door(door: usize, result: *mut usize) -> bool {
    let mut shared = shared();
    // SAFETY: the game gives a door and a place for another one. Doors begin with their functions and count their users
    // at 8.
    unsafe {
        let Some(gateway) = shared.world.gateway(door_at(door)) else { return false };
        let other = shared.door(gateway.other_door.id.0);
        let before = result.replace(other);
        if before != 0 {
            *std::ptr::with_exposed_provenance_mut::<u32>(before + 8) -= 1;
        }
    }
    true
}

/// Stands in for `PathingLockData::CanTraverse`.
unsafe extern "win64" fn can_open_for(_: usize, door: *const usize, cost: *mut f32) -> bool {
    // SAFETY: the game gives a smart pointer to a door, and room for the cost.
    unsafe {
        let passage = shared().world.passage(door_at(*door));
        if passage != Passage::Locked {
            *cost = if passage == Passage::Open { 1.0 } else { 409_600.0 };
        }
        passage != Passage::Locked
    }
}

unsafe extern "win64" fn can_open(locks: usize, door: *const usize) -> bool {
    // SAFETY: as for the other one.
    unsafe { can_open_for(locks, door, &mut 0.0) }
}

/// An object in the place of `PathingLockData`. Its functions only know this module.
pub fn locks() -> usize {
    static LOCKS: LazyLock<usize> = LazyLock::new(|| {
        let functions = vec![0, 0, 0, can_open_for as *const () as usize, can_open as *const () as usize].leak();
        let users = MANY_USERS as usize;
        vec![functions.as_ptr().expose_provenance(), users].leak().as_ptr().expose_provenance()
    });
    *LOCKS
}

/// Where a cell has what it is.
unsafe fn cell_at(cell: usize) -> Cell {
    // SAFETY: the caller has a `PathingCell`.
    unsafe { GameForm { address: cell }.get(0x10) }
}

unsafe extern "win64" fn is_attached(cell: usize) -> bool {
    // SAFETY: the game gives a cell.
    shared().world.presence.get(&unsafe { cell_at(cell) }) == Some(&Presence::Attached)
}

unsafe extern "win64" fn is_loaded(cell: usize) -> bool {
    // SAFETY: the game gives a cell.
    shared().world.presence.get(&unsafe { cell_at(cell) }).is_some_and(|&presence| presence != Presence::Away)
}

/// Tells the game how to make cells and doors, as it does when it starts, and replaces what would look for the forms.
fn prepare(game: &mut Game) {
    extern "win64" fn at_exit(_: *const c_void) -> i32 {
        0
    }
    /// Without an answer, a mesh that is loaded does not look for its description.
    extern "win64" fn no_map(_: *mut c_void) -> usize {
        0
    }
    static IS_DONE: Once = Once::new();
    IS_DONE.call_once(|| {
        let replaced = [
            (0x1_400f_de70, no_map as *const c_void),
            (0x1_4293_6bcc, at_exit as *const c_void),
            (0x1_4077_7eb0, this_side as *const c_void),
            (0x1_4077_8020, other_side as *const c_void),
            (0x1_4077_8540, door_cost as *const c_void),
            (0x1_4077_8630, other_door as *const c_void),
            (0x1_4077_6730, is_attached as *const c_void),
            (0x1_4077_6760, is_loaded as *const c_void),
        ];
        // SAFETY: the signatures are those of the original. It runs the last two once when it starts.
        unsafe {
            for (address, function) in replaced {
                game.replace(address, function);
            }
            for address in [0x1_42a6_54c0, 0x1_42a6_56f0] {
                game.function::<unsafe extern "win64" fn()>(address)();
            }
        }
    });
}

/// The map of all meshes in both programs, and what surrounds them.
pub struct Maps {
    pub map: Map,
    /// The game's `NavMeshInfo` of each mesh.
    pub infos: &'static BTreeMap<u32, usize>,
}

/// Where the game has the map of roads.
const ROADS: usize = 0x1_4659_3d78;

impl Maps {
    pub fn new(game: &mut Game) -> Self {
        /// Where the game has its map, and the descriptions in it.
        type Loaded = (usize, &'static BTreeMap<u32, usize>);
        static FORM: Mutex<Option<Loaded>> = Mutex::new(None);
        let contents = contents();
        let map = Map::new(contents.map.clone());
        prepare(game);
        let mut form = FORM.lock().unwrap_or_else(PoisonError::into_inner);
        let (form, infos) = *form.get_or_insert_with(|| {
            let GameForm { address } = game.load_form(NavigationMap::TAG, contents.version, &contents.map_data);
            let infos: &BTreeMap<_, _> = Box::leak(Box::new(game_infos(address, &map)));
            share_cells(&map, infos);
            (address, infos)
        });
        // SAFETY: the game has pointers to its only objects of these kinds there.
        unsafe {
            *game.global::<usize>(MAP) = form + 0x20;
            *game.global::<usize>(ROADS) = form + 0x30;
        }
        shared().world = World::default();
        set_up_pathing(game);
        Self { map, infos }
    }

    /// Lets these cells be there in both programs.
    pub fn show(&self, presence: HashMap<Cell, Presence>) -> World {
        shared().world = World { presence: presence.clone() };
        World { presence }
    }

    pub fn id(info: usize) -> u32 {
        // SAFETY: a description begins with the number of the mesh.
        unsafe { GameForm { address: info }.get(0) }
    }
}

/// Gives the game a `BSPathing`, which has the filter for triangles that it uses if nobody gives another one.
pub fn set_up_pathing(game: &Game) -> usize {
    static PLACE: LazyLock<usize> = LazyLock::new(|| Box::leak(room(0x100)).as_mut_ptr().expose_provenance());
    const CREATE: usize = 0x1_4248_c7a0;
    // SAFETY: the signature and the size are those of the original. It puts itself into the variable.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize) -> usize>(CREATE)(*PLACE);
        *game.global::<usize>(PATHING) = *PLACE;
    }
    *PLACE
}

/// The game's descriptions by the numbers of the meshes. Those that the port leaves out are taken out of its table, as
/// the game does when all forms are loaded.
fn game_infos(form: usize, map: &Map) -> BTreeMap<u32, usize> {
    const TABLE: usize = 0x98;
    /// The size of an entry: the number, the description, and the next entry, without which it is free.
    const ENTRY: usize = 0x18;
    let table = GameForm { address: form + TABLE };
    let mut infos = BTreeMap::new();
    // SAFETY: the places and types are those of `BSTHashMap`.
    unsafe {
        let entries: usize = table.get(0x28);
        for place in 0..table.get::<u32>(0xc) as usize {
            let entry = GameForm { address: entries + place * ENTRY };
            if entry.get::<usize>(0x10) == 0 {
                continue;
            }
            let number = entry.get(0);
            if map.info(Link::new(FormId(number))).is_some() {
                infos.insert(number, entry.get(8));
            } else {
                *std::ptr::with_exposed_provenance_mut::<usize>(entry.address + 8) = 0;
            }
        }
    }
    infos
}

/// Makes the lists of meshes in each cell, in the order that the port has.
fn share_cells(map: &Map, infos: &BTreeMap<u32, usize>) {
    /// Where a description has its `PathingCell`.
    const CELL: usize = 0x50;
    let mut shared = shared();
    for (&mesh, info) in &contents().map.meshes {
        let Some(place) = info.place else { continue };
        let Some(&description) = infos.get(&mesh.id.0) else { continue };
        // SAFETY: the description has a cell, which counts its users at 8.
        unsafe {
            let cell = GameForm { address: description }.get::<usize>(CELL);
            *std::ptr::with_exposed_provenance_mut::<u32>(cell + 8) = MANY_USERS;
            shared.cells.insert(cell_of(place), cell);
        }
        shared.lists.entry(cell_of(place)).or_insert_with(|| {
            let all: Vec<usize> = map.meshes_in(place).iter().map(|mesh| infos[&mesh.id.0]).collect();
            let count = all.len();
            let list = vec![all.leak().as_ptr().expose_provenance(), count, count].leak();
            list.as_ptr().expose_provenance()
        });
    }
}
