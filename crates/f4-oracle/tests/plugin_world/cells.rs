//! Walks through cells, what a cell says about its things, and what belongs to a settlement.

use std::{
    f32::consts::TAU,
    ffi::c_void,
    sync::{
        Arc, Mutex, MutexGuard, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::random::Random;
use f4_formats::plugin::{Header, Tag};
use f4_forms::{
    FormId, FormType, Forms, Link,
    cell::Cell,
    item::MiscItem,
    load_order::{Plugin, Slot},
    placed::PlacedObject,
    world::World,
    world_location::WorldLocation,
};
use f4_oracle::game::Game;
use f4_world::{
    Reference, References,
    cells::{self, CellRecords, Cells, Clock, Place},
    places::{extra::Settlement, locations::Locations},
    world::extra::{turned_to_north, water_nearby},
};
use glam::{Vec2, Vec3};

use crate::{
    field, get, group, list, numbers, put, record,
    stage::{CELL, Stage, alone, id_of},
};

/// How many cells there are to each side of the middle.
const REACH: i32 = 4;
const WORLD: u32 = 0x900;
const ROOM: u32 = 0x901;
const FIRST_CELL: u32 = 0x1000;
const FIRST_THING: u32 = 0x2000;
const ITEM: u32 = 0x800;

/// Where the game has what is loaded, and the keyword of workshops.
const LOADED: usize = 0x1_45aa_4288;
const WORKSHOP: usize = 0x1_458d_fde8;

/// Where a cell has its state and its things, and the number for a cell that one can see.
mod cell {
    pub const STATE: usize = 0x44;
    pub const THINGS: usize = 0x70;
    pub const COUNT: usize = 0x80;
    pub const ATTACHED: u8 = 8;
}

/// Where a made-up thing says what it is: whether it is a workshop, and what draws it.
const IS_WORKSHOP: usize = 0x300;
const DRAWN: usize = 0x308;

fn zeros(size: usize) -> usize {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

fn lock<T>(shared: &Mutex<T>) -> MutexGuard<'_, T> {
    shared.lock().unwrap_or_else(PoisonError::into_inner)
}

/// What the game did something with, by number.
static SEEN: Mutex<Vec<u32>> = Mutex::new(Vec::new());

extern "win64" fn see_cell(_: usize, cell: usize) -> u32 {
    lock(&SEEN).push(id_of(cell));
    1
}

/// Where the game writes the workshops that it finds.
static FOUND: Mutex<Vec<usize>> = Mutex::new(Vec::new());

extern "win64" fn room_for_workshop(_: usize) -> usize {
    let place = zeros(8);
    lock(&FOUND).push(place);
    place
}

/// Stands in for what answers whether a thing has a keyword. It gets the part of the thing that has the keywords.
extern "win64" fn is_workshop(keywords: usize) -> bool {
    get::<u8>(keywords - KEYWORDS, IS_WORKSHOP) != 0
}

extern "win64" fn drawn(thing: usize) -> usize {
    get(thing, DRAWN)
}

const KEYWORDS: usize = 0x50;

/// A thing as far as the walks look at it.
fn thing(id: u32, is_workshop: bool, is_breakable: bool, is_drawn: bool) -> usize {
    /// Who counts references never gets to 0 here.
    const IN_USE: u32 = 0x100;
    let thing = zeros(0x400);
    let keywords = vec![self::is_workshop as *const () as usize; 2].leak().as_ptr();
    let functions = vec![drawn as *const () as usize; 0x100].leak().as_ptr();
    put(thing, 0, functions);
    put(thing, 0x13, u8::from(is_breakable));
    put(thing, 0x14, id);
    put(thing, 0x28, IN_USE);
    put(thing, KEYWORDS, keywords);
    put(thing, IS_WORKSHOP, u8::from(is_workshop));
    put(thing, DRAWN, usize::from(is_drawn));
    thing
}

/// What is in which cell: for each thing its number, and whether it is a workshop, can break and is drawn.
type Things = Vec<(u32, [bool; 3])>;

fn square_of(place: usize) -> [i32; 2] {
    const SIDE: usize = 2 * REACH as usize + 1;
    [place / SIDE, place % SIDE].map(|place| place as i32 - REACH)
}

/// A world with things in its cells, and a room.
fn made_up(things: &[Things]) -> (Forms, Arc<CellRecords>) {
    let inside = |cell: u32, things: &Things| {
        let fields = [field(b"NAME", &ITEM.to_le_bytes()), field(b"DATA", &[0; 24])].concat();
        let things: Vec<_> = things.iter().map(|&(id, _)| record(PlacedObject::TAG, id, &fields)).collect();
        group(6, cell, &[group(9, cell, &things)])
    };
    let mut squares = Vec::new();
    for (place, things) in things[1..].iter().enumerate() {
        let id = FIRST_CELL + place as u32;
        let at = square_of(place).map(i32::cast_unsigned);
        let fields = [field(b"DATA", &[0, 0]), field(b"XCLC", &numbers(&[at[0], at[1], 0]))].concat();
        squares.extend([record(Cell::TAG, id, &fields), inside(id, things)]);
    }
    let world =
        [record(World::TAG, WORLD, &field(b"DATA", &[0])), group(1, WORLD, &[group(4, 0, &[group(5, 0, &squares)])])];
    let room = [record(Cell::TAG, ROOM, &field(b"DATA", &[1, 0])), inside(ROOM, &things[0])];
    let label = |tag: Tag| u32::from_le_bytes(tag.0);
    let data = [
        record(Tag(*b"TES4"), 0, &[]),
        group(0, label(MiscItem::TAG), &[record(MiscItem::TAG, ITEM, &[])]),
        group(0, label(Cell::TAG), &[group(2, 0, &[group(3, 0, &room)])]),
        group(0, label(World::TAG), &world),
    ]
    .concat();
    // Of a plugin without a master's flag, everything would always be there.
    let header = Header { master: true, ..Header::default() };
    let plugin = Plugin { name: String::new(), header, slot: Slot::Normal(0), masters: Vec::new() };
    let (mut forms, mut records) = (Forms::default(), CellRecords::default());
    forms.load(&plugin, &data, None).unwrap();
    records.add(&plugin, &data, Box::new(data.clone()), &forms).unwrap();
    (forms, Arc::new(records))
}

/// The cells of the port as the game has them, with the same things in the same order.
fn cells_there(cells: &Cells, references: &References, things: &[Things]) -> usize {
    let there = |place: Place, id: u32| {
        let cell = zeros(0x200);
        let kind_of = |id: u32| things.iter().flatten().find(|&&(thing, _)| thing == id).unwrap().1;
        let things: Vec<_> = cells
            .contents(place)
            .iter()
            .map(|&key| references.get(key).unwrap().id().0)
            .map(|id| (id, kind_of(id)))
            .map(|(id, [is_workshop, is_breakable, is_drawn])| thing(id, is_workshop, is_breakable, is_drawn))
            .collect();
        put(cell, 0x14, id);
        put(cell, cell::STATE, if cells.nearby().is_attached(place) { cell::ATTACHED } else { 7 });
        put(cell, cell::COUNT, things.len() as u32);
        put(cell, cell::THINGS, things.leak().as_ptr());
        cell
    };
    let loaded = zeros(0x100);
    let grid = zeros(0x20);
    put(loaded, 0x18, grid);
    if let Some(room) = cells.nearby().room() {
        put(loaded, 0x58, there(Place::Room(room), ROOM));
    } else {
        let squares = cells.nearby().loaded().unwrap();
        let cells: Vec<_> = squares
            .iter()
            .map(|square| {
                let place = (0..things.len() - 1).find(|&place| square_of(place) == square);
                let id = place.map_or(0, |place| FIRST_CELL + place as u32);
                there(Place::Square(Link::new(FormId(WORLD)), square.map(|place| place as i16)), id)
            })
            .collect();
        put(grid, 0x10, squares.size as u32);
        put(grid, 0x18, cells.leak().as_ptr());
    }
    loaded
}

#[test]
#[ignore = "needs the game's executable"]
fn cells_are_walked_through_the_same() {
    let mut game = alone();
    // SAFETY: the signatures are those of the originals, and no other test of this program looks at a cell with them.
    unsafe {
        game.replace(0x1_401d_f940, see_cell as *const c_void);
        game.replace(0x1_4084_1d80, see_cell as *const c_void);
        game.replace(0x1_4024_b470, room_for_workshop as *const c_void);
    }
    let mut random = Random::new(1);
    let (mut walked, mut workshops, mut broken) = (0, 0, 0);
    for _ in 0..12 {
        let mut next = FIRST_THING;
        let side = 2 * REACH as usize + 1;
        let things: Vec<Things> = (0..=side * side)
            .map(|_| {
                let count = random.below(5);
                next += count;
                (next - count..next).map(|id| (id, [(); 3].map(|()| random.below(2) == 0))).collect()
            })
            .collect();
        let (forms, records) = made_up(&things);
        let (mut cells, mut references) = (Cells::default(), References::default());
        cells.start(records, &mut references, &forms);
        for _ in 0..8 {
            let clock = Clock { hours: 1, is_cleared: &|_| false, factors: None };
            let game_now = &mut cells::Game { references: &mut references, forms: &forms, clock };
            let position = Vec2::new(random.unit() - 0.5, random.unit() - 0.5) * 3.0 * Cell::SIZE;
            match random.below(4) {
                0 => drop(cells.enter_room(Link::new(FormId(ROOM)), game_now)),
                1 => drop(cells.enter_world(forms.worlds.get(FormId(WORLD)).unwrap(), position, game_now)),
                _ => drop(cells.update(position, game_now)),
            }
            if cells.nearby().room().is_none() && cells.nearby().loaded().is_none() {
                continue;
            }
            let loaded = cells_there(&cells, &references, &things);
            // SAFETY: the game has pointers there.
            unsafe {
                *game.global::<usize>(LOADED) = loaded;
                *game.global::<usize>(WORKSHOP) = 1;
            }
            let attached = cells.nearby().attached();
            let id = |place: &Place| match *place {
                Place::Room(room) => room.id.0,
                Place::Square(_, square) => {
                    let place = (0..things.len() - 1).find(|&place| square_of(place) == square.map(i32::from));
                    place.map_or(0, |place| FIRST_CELL + place as u32)
                }
            };
            let ours: Vec<_> = attached.iter().map(id).collect();
            call!(game, 0x1_401d_f1e0, fn(usize, usize, usize) -> u32, loaded, 1, 0);
            assert_eq!(ours, std::mem::take(&mut *lock(&SEEN)));
            call!(game, 0x1_4084_1bd0, fn(usize, usize, usize) -> u32, loaded, 1, 0);
            assert_eq!(ours, std::mem::take(&mut *lock(&SEEN)));
            walked += ours.len();

            let id = |key| references.get(key).unwrap().id().0;
            let kind = |key| things.iter().flatten().find(|(thing, _)| *thing == id(key)).unwrap().1;
            let ours: Vec<_> = cells.in_attached().filter(|&key| kind(key)[0]).map(id).collect();
            call!(game, 0x1_401f_56c0, fn(usize), 1);
            let theirs: Vec<_> = lock(&FOUND).drain(..).map(|place| id_of(get(place, 0))).collect();
            assert_eq!(ours, theirs);
            workshops += ours.len();

            if let Some(&place) = attached.first() {
                let ours: Vec<_> = cells.breakable(place, |key| kind(key)[1], |key| kind(key)[2]);
                let first = if cells.nearby().room().is_some() {
                    get(loaded, 0x58)
                } else {
                    let all = get::<usize>(get(loaded, 0x18), 0x18);
                    let place = cells.nearby().loaded().unwrap().iter().position(|square| {
                        place == Place::Square(Link::new(FormId(WORLD)), square.map(|place| place as i16))
                    });
                    get(all, place.unwrap() * 8)
                };
                let theirs = call!(game, 0x1_403b_8990, fn(usize) -> usize, first);
                let theirs: Vec<_> = list(theirs).into_iter().map(id_of).collect();
                assert_eq!(ours.iter().map(|&key| id(key)).collect::<Vec<_>>(), theirs);
                broken += theirs.len();
            }
        }
    }
    println!("{walked} cells, {workshops} workshops, {broken} that can break");
    assert!(walked > 500 && workshops > 300 && broken > 10);
    // SAFETY: as above.
    unsafe { *game.global::<usize>(LOADED) = 0 };
}

#[test]
#[ignore = "needs the game's executable"]
fn places_are_turned_the_same() {
    /// The kind of extra data that says where a room has its north.
    const NORTH: u8 = 0x42;
    let game = alone();
    let mut random = Random::new(1);
    for round in 0..2000 {
        let is_room = round % 2 == 0;
        let north = if random.below(8) == 0 { 0.0 } else { (random.unit() - 0.5) * 2.0 * TAU };
        let cell = zeros(0x200);
        if is_room {
            put(cell, 0x40, 1_u8);
            put(cell, LIST, call!(game, 0x1_4008_0750, fn(usize) -> usize, zeros(0x28)));
            put(add_extra(&game, cell, NORTH), 0x18, north);
        } else {
            let world = zeros(0x300);
            put(world, 0x2b8, north);
            put(cell, 0xc8, world);
        }
        let place = Vec3::new(random.unit() - 0.5, random.unit() - 0.5, random.unit() - 0.5) * 50_000.0;
        let is_clockwise = random.below(2) == 0;
        let (from, to) = (place.to_array(), [0.0_f32; 3]);
        call!(game, 0x1_403c_0ef0, fn(usize, &[f32; 3], *const f32, bool), cell, &from, to.as_ptr(), is_clockwise);
        // SAFETY: the game wrote there.
        let theirs = Vec3::from(unsafe { (&raw const to).read_volatile() });
        let ours = turned_to_north(place, north, is_clockwise);
        // The sines of the game are of another library, and differ in the last place.
        assert!(ours.abs_diff_eq(theirs, 0.02), "{ours} {theirs} {north}");
    }
}

/// Gives a cell extra data of a kind, without what it says.
fn add_extra(game: &Game, cell: usize, kind: u8) -> usize {
    let extra = zeros(0x80);
    put(extra, 0x12, kind);
    call!(game, 0x1_4004_2fa0, fn(usize, usize) -> usize, get(cell, LIST), extra);
    extra
}

/// Lets a cell know which things are parts of meshes. It does so itself only while it reads from a file.
fn combine(game: &Game, cell: usize, things: &[u32]) {
    const KIND: u8 = 0xc5;
    // Its size, the end of its chains, and its entries.
    let extra = add_extra(game, cell, KIND);
    // With a single place for all, every thing is in one chain.
    let entries = zeros(0x10 * things.len().max(1));
    put(extra, 0x24, 1_u32);
    put(extra, 0x30, END_OF_CHAIN);
    put(extra, 0x40, entries);
    for (place, &id) in things.iter().enumerate() {
        put(entries, place * 0x10, id);
        let next = if place + 1 == things.len() { END_OF_CHAIN } else { entries + (place + 1) * 0x10 };
        put(entries, place * 0x10 + 8, next);
    }
}

/// Where the last one of a chain says that the next one is.
const END_OF_CHAIN: usize = 1;
/// Where a cell has its extra data.
const LIST: usize = 0x48;

#[test]
#[ignore = "needs the game's executable"]
fn combined_things_are_the_same() {
    /// Whether the game draws such meshes: the value of `bUseCombinedObjects`.
    const IS_USED: usize = 0x1_436e_9c00;
    let game = alone();
    // SAFETY: the game has a setting there.
    unsafe { *game.global::<u8>(IS_USED) = 1 };
    let mut random = Random::new(1);
    let mut found = 0;
    for _ in 0..300 {
        const MESHES: u32 = 2;
        let inside: Vec<u32> = (0..4).filter(|_| random.below(2) == 0).map(|place| 0x9000 + place).collect();
        let all =
            [&[MESHES, 2 * inside.len() as u32, 7, 8][..], &inside.iter().flat_map(|&id| [id, 7]).collect::<Vec<_>>()];
        let cell = match random.below(4) {
            0 => Vec::new(),
            // The numbers of the things and of their meshes count one by one.
            _ => field(b"XCRI", &numbers(&all.concat())),
        };
        let has_field = !cell.is_empty();
        let mut stage = Stage::new(&game, &[(MiscItem::TAG, Vec::new()), (Cell::TAG, cell)]);
        if has_field {
            combine(&game, stage.bases[1], &inside);
        }
        let things = [(); 4].map(|()| stage.add(Some(0)));
        for thing in things {
            // Some are nowhere.
            if random.below(5) != 0 {
                put(stage.theirs[thing], CELL, stage.bases[1]);
                stage.ours.get_mut(stage.keys[thing]).unwrap().cell = Some(Link::new(FormId(0x801)));
            }
            let id = stage.link(thing).id;
            let theirs = call!(game, 0x1_403b_3590, fn(u32) -> usize, id.0);
            assert_eq!(stage.ours.combined(id, &stage.forms).map_or(0, |_| id.0), id_of(theirs));
            found += usize::from(theirs != 0);
        }
        let set = call!(game, 0x1_403b_6300, fn(usize) -> usize, stage.bases[1]);
        let ours = &stage.forms.cells.get(FormId(0x801)).unwrap().data.combined.references;
        assert_eq!(set != 0, has_field);
        assert_eq!(ours.len(), if has_field { inside.len() } else { 0 });
        assert_eq!(stage.ours.combined(FormId(0x800), &stage.forms), None);
        assert_eq!(call!(game, 0x1_403b_3590, fn(u32) -> usize, 0x800), 0);
    }
    println!("{found} that are part of a mesh");
    assert!(found > 200);
}

/// What the game was to link, and which roles it was to give.
static LINKED: Mutex<Vec<[usize; 2]>> = Mutex::new(Vec::new());
static ROLES: Mutex<Vec<[usize; 2]>> = Mutex::new(Vec::new());
static ROLE: AtomicUsize = AtomicUsize::new(0);

extern "win64" fn set_linked(_: usize, workshop: usize, keyword: usize) {
    lock(&LINKED).push([workshop, keyword]);
}

extern "win64" fn role_of_base(_: usize) -> usize {
    ROLE.load(Ordering::Relaxed)
}

extern "win64" fn location_of(workshop: usize) -> usize {
    workshop + 1
}

extern "win64" fn give_role(location: usize, _: usize, role: usize) {
    lock(&ROLES).push([location, role]);
}

#[test]
#[ignore = "needs the game's executable"]
fn settlements_get_the_same_things() {
    const KEYWORD: usize = 0x1_458d_ff40;
    /// What the game made.
    const THING: FormId = FormId(0xff00_0800);
    let mut game = alone();
    let mut random = Random::new(1);
    // SAFETY: the signatures are those of the originals, and only this test looks at these.
    unsafe {
        game.replace(0x1_4048_1020, set_linked as *const c_void);
        game.replace(0x1_4048_0c40, role_of_base as *const c_void);
        game.replace(0x1_4040_eff0, location_of as *const c_void);
        game.replace(0x1_4038_0450, give_role as *const c_void);
        *game.global::<usize>(KEYWORD) = 3;
    }
    for _ in 0..200 {
        let (mut references, mut locations) = (References::default(), Locations::default());
        let key = references.add(Reference::object(THING)).unwrap();
        let town = Link::new(FormId(0x804));
        let settlement =
            Settlement { workshop: Link::new(FormId(0x801)), location: Some(town), keyword: Link::new(FormId(0x802)) };
        let nothing = WorldLocation::default();
        let roles =
            |locations: &Locations| locations.get(town).map_or(0, |state| state.special_objects(&nothing).count());
        for _ in 0..4 {
            let role = (random.below(2) == 0).then(|| Link::new(FormId(0x803)));
            let comes = random.below(2) == 0;
            ROLE.store(if role.is_some() { 7 } else { 0 }, Ordering::Relaxed);
            let had = roles(&locations);
            call!(game, 0x1_401f_5770, fn(usize, bool, usize), 1, comes, 5);
            if comes {
                settlement.take_in(key, role, &mut locations, &mut references);
            } else {
                settlement.let_go(key, role, &mut locations, &mut references);
            }
            let now = references.linked(key, Some(settlement.keyword));
            assert_eq!(lock(&LINKED).drain(..).collect::<Vec<_>>(), [[if now.is_some() { 5 } else { 0 }, 3]]);
            let has = roles(&locations);
            let given = lock(&ROLES).drain(..).collect::<Vec<_>>();
            match given[..] {
                [] => assert!(role.is_none() && has == had),
                [[6, 7]] => assert!(comes && has == 1),
                [[6, 0]] => assert!(!comes && has == 0),
                _ => panic!("{given:?}"),
            }
        }
    }
}

/// Which squares around the middle have water, by their place in a grid, and the cells of the game for them.
static GRID: Mutex<Vec<usize>> = Mutex::new(Vec::new());
const SIDE: i32 = 5;

fn place_of([x, y]: [i32; 2]) -> Option<usize> {
    let inside = |place: i32| (0..SIDE).contains(&(place + SIDE / 2));
    (inside(x) && inside(y)).then(|| ((x + SIDE / 2) * SIDE + y + SIDE / 2) as usize)
}

/// Stands in for what gives the cell that is loaded in a square.
extern "win64" fn cell_at(_: usize, x: i32, y: i32) -> usize {
    place_of([x, y]).map_or(0, |place| lock(&GRID)[place])
}

fn is_wet(cell: usize) -> bool {
    cell != 0 && get::<u8>(cell, 0x40) & 2 != 0
}

/// Stands in for what gives the first loaded cell with water, as the address of a place that has it.
extern "win64" fn first_with_water(_: usize) -> usize {
    let found = lock(&GRID).iter().copied().find(|&cell| is_wet(cell));
    found.map_or(0, |cell| Box::leak(Box::new(cell)) as *mut usize as usize)
}

extern "win64" fn current_world(_: usize) -> usize {
    1
}

#[test]
#[ignore = "needs the game's executable"]
fn water_is_found_in_the_same_square() {
    let mut game = alone();
    // SAFETY: the signatures are those of the originals, and only this test wants them.
    unsafe {
        game.replace(0x1_400f_89c0, cell_at as *const c_void);
        game.replace(0x1_400f_8810, first_with_water as *const c_void);
        game.replace(0x1_400f_7a80, current_world as *const c_void);
    }
    let mut random = Random::new(1);
    let mut seen = [0; 2];
    for _ in 0..5000 {
        let chance = 1 + random.below(12);
        // Some squares are not loaded. The one in the middle, where somebody is, has no water.
        let cells: Vec<usize> = (0..SIDE * SIDE)
            .map(|place| {
                let cell = zeros(0x80);
                let has_water = random.below(chance) == 0 && place != SIDE * SIDE / 2;
                put(cell, 0x40, if has_water { 2_u8 } else { 0 });
                if random.below(10) == 0 { 0 } else { cell }
            })
            .collect();
        lock(&GRID).clone_from(&cells);
        let edges = [0.0, 0.5, 100.0, 2048.0, 4000.0, 4095.0];
        let mut side = || edges[random.below(6) as usize];
        let position = Vec2::new(side(), side());
        let radius = [0.0, 100.0, 2048.0, 2049.0, 9000.0][random.below(5) as usize];
        let person = zeros(0x200);
        put(person, 0xd0, position.to_array());
        let theirs = call!(game, 0x1_40e9_a720, fn(usize, f32) -> usize, person, radius);
        let has_water = |square| place_of(square).is_some_and(|place| is_wet(cells[place]));
        let all = (0..SIDE).flat_map(|x| (0..SIDE).map(move |y| [x - SIDE / 2, y - SIDE / 2]));
        let ours = water_nearby(position, radius, has_water, || all.clone().find(|&square| has_water(square)));
        assert_eq!(ours.map_or(0, |square| cells[place_of(square).unwrap()]), theirs, "{position} {radius}");
        seen[usize::from(theirs != 0)] += 1;
    }
    println!("{seen:?} without and with water");
    assert!(seen.iter().all(|&count| count > 500));
}
