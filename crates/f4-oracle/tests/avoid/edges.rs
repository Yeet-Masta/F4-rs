//! The edges of the game's own meshes, as outlines around somebody.

use std::{
    cell::RefCell,
    collections::HashMap,
    ffi::c_void,
    fs,
    sync::{Arc, LazyLock},
};

use f4_core::maths::Sphere;
use f4_formats::plugin::{self, Item, Items, Record};
use f4_forms::{
    Form, FormType, Link,
    form::FormId,
    load_order::{Plugin, Slot},
    navigation::Navigation,
    navmesh::NavMesh,
    record::Origin,
};
use f4_navigation::{
    MeshKey, Meshes,
    avoid::{doors::closest_closed, edges::around_place},
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use glam::Vec3;

use super::{
    doors,
    memory::{IS_INSIDE, OUTLINE, outline_bits, read_outline, small_list},
    original::{Address, Aligned, Choices, begin, bits, call, get, memory, put},
    people::StandIns,
};

/// The records of all meshes of the main plugin.
fn records() -> &'static [Record<'static>] {
    fn visit(items: Items<'static>, found: &mut Vec<Record<'static>>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == Navigation::TAG => found.push(record),
                Item::Record(_) => {}
                Item::Group(group) => visit(group.items, found),
            }
        }
    }
    static RECORDS: LazyLock<Vec<Record<'static>>> = LazyLock::new(|| {
        let contents: &'static [u8] = fs::read(data::folder().join("Fallout4.esm")).unwrap().leak();
        let mut found = Vec::new();
        visit(plugin::read(contents).unwrap().1, &mut found);
        found
    });
    &RECORDS
}

fn read(record: &Record<'_>) -> Option<NavMesh> {
    let plugin =
        Plugin { name: String::new(), header: plugin::Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let (form, _) = Form::<Navigation>::read(record, Origin { plugin: &plugin, texts: None }, None).unwrap();
    let is_deleted = form.is_deleted();
    form.data.mesh.filter(|mesh| !is_deleted && !mesh.triangles.is_empty()).map(|mesh| *mesh)
}

/// Where the game has a mesh in its form, and the description of a mesh in that.
const MESH: usize = 0x28;
const INFO: usize = 0x1e8;
/// Where a description has its mesh.
const MESH_OF_INFO: usize = 0x40;

thread_local! {
    /// The descriptions of the meshes that are loaded, by their numbers.
    static INFOS: RefCell<HashMap<u32, usize>> = RefCell::default();
    /// Where the meshes themselves are, in the order in which they are looked at.
    static NEAR: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "win64" fn no_map(_: Address) -> usize {
    0
}

unsafe extern "win64" fn find_info(_: Address, number: u32) -> usize {
    INFOS.with_borrow(|infos| infos.get(&number).copied().unwrap_or_default())
}

/// `BSPathing::ForEachOpenEdgeWithinRadius` for a place, which asks the cells for their meshes. That for one mesh is the
/// game's own.
unsafe extern "win64" fn each_open_edge(
    pathing: Address,
    place: *const Vec3,
    radius: f32,
    surfaces: u8,
    visitor: Address,
) {
    type InMesh = unsafe extern "win64" fn(Address, *const usize, *const Vec3, f32, u8, Address);
    const IN_MESH: usize = 0x1_4249_19e0;
    // SAFETY: the signature is that of the original, which the game has at this address.
    let in_mesh: InMesh = unsafe { std::mem::transmute(IN_MESH) };
    for mesh in NEAR.with_borrow(Clone::clone) {
        // SAFETY: the meshes are loaded, and the rest comes from the game.
        unsafe { in_mesh(pathing, &mesh, place, radius, surfaces, visitor) };
    }
}

/// Meshes that are loaded in both programs.
struct Loaded {
    meshes: Meshes,
    keys: Vec<MeshKey>,
}

impl Loaded {
    fn new(game: &Game, records: &[Record<'_>]) -> Self {
        /// Where a mesh counts those that use it, and a form has its number.
        const USERS: usize = 8;
        const NUMBER: usize = 0x14;
        doors::hide(game);
        let mut loaded = Self { meshes: Meshes::default(), keys: Vec::new() };
        INFOS.take();
        NEAR.take();
        for record in records {
            let Some(mesh) = read(record) else { continue };
            let GameForm { address } = game.load_form(Navigation::TAG, record.version, &record.data().unwrap());
            let (form, place) = (address as Address, address + MESH);
            let info = memory(0x60);
            put(info, 0, record.id);
            put(info, MESH_OF_INFO, place);
            put(form, NUMBER, record.id);
            put(form, MESH + USERS, 1_u32);
            put(form, MESH + INFO, info);
            INFOS.with_borrow_mut(|infos| infos.insert(record.id, info as usize));
            NEAR.with_borrow_mut(|near| near.push(place));
            loaded.keys.push(loaded.meshes.insert(Link::new(FormId(record.id)), Arc::new(mesh)).unwrap());
        }
        loaded
    }
}

/// The only `BSNavmeshInfoMap` of the game.
const MAP: usize = 0x1_45a0_5f90;

/// Lets the game find the descriptions of the meshes that a test loads, and gives back what was there before.
fn share_map(game: &Game) -> Address {
    let (map, functions) = (memory(8), memory(0x40));
    put(functions, 0x10, find_info as *const c_void);
    put(map, 0, functions);
    // SAFETY: the game has a pointer to its map there.
    unsafe { game.global::<Address>(MAP).replace(map) }
}

#[test]
#[ignore = "needs the game's files"]
fn the_same_edges_are_around_somebody() {
    let mut game = game();
    let _stand_ins = StandIns::new(
        &mut game,
        &[&[(0x1_400f_de70, no_map as *const c_void), (0x1_4249_19c0, each_open_edge as *const c_void)]],
    );
    // All meshes with `F4_ALL_EDGES`, and otherwise some of them.
    let step = if std::env::var_os("F4_ALL_EDGES").is_some() { 1 } else { 60 };
    let (mut edges, mut sharp, mut several) = (0, 0, 0);
    for (seed, records) in records().chunks(4).step_by(step).enumerate() {
        begin();
        let choices = &mut Choices::new(seed as u32);
        let old = share_map(&game);
        let loaded = Loaded::new(&game, records);
        for _ in 0..40 {
            if loaded.keys.is_empty() {
                break;
            }
            let mesh = loaded.meshes.get(choices.one_of(&loaded.keys)).unwrap();
            let triangle = &mesh.triangles[choices.0.below(mesh.triangles.len() as u32) as usize];
            let corners = triangle.vertices.map(|vertex| Vec3::from(mesh.vertices[usize::from(vertex)]));
            let center = corners[0]
                + (corners[1] - corners[0]) * choices.between(0.1, 0.4)
                + (corners[2] - corners[0]) * choices.between(0.1, 0.4);
            let (radius, room) = (choices.between(20.0, 500.0), choices.one_of(&[0.0, 12.0, 20.5, 48.0]));
            let ours = around_place(&loaded.meshes, loaded.keys.iter().copied(), &Sphere { center, radius }, room);

            /// A `BSTSmallArray<ObstaclePolygon, 4>`.
            const COUNT: usize = 0x2a8;
            let list = memory(0x2b0);
            put(list, 0, IS_INSIDE);
            let place = memory(0x30);
            put(place, 0, center);
            let any = call!(game, 0x1_4256_43a0, (Address, f32, f32, Address) -> bool, place, radius, room, list);
            let count = get::<u32>(list, COUNT);
            let theirs: Vec<_> = small_list(list, 0, count, OUTLINE).map(read_outline).collect();
            assert_eq!(ours.iter().map(outline_bits).collect::<Vec<_>>(), theirs, "{seed} {center} {radius} {room}");
            assert_eq!(any, !ours.is_empty());
            edges += ours.len();
            several += usize::from(ours.len() > 1);
            sharp += ours.iter().filter(|outline| outline.points.len() > 8).count();
        }
        // SAFETY: as in `share_map`.
        unsafe { game.global::<Address>(MAP).write(old) };
    }
    println!("{edges} outlines, {sharp} of them long, {several} times more than one");
    assert!(edges > 1000 && sharp > 300 && several > 300, "{edges} {sharp} {several}");
}

#[test]
#[ignore = "needs the game's files"]
fn the_same_door_is_the_closest() {
    /// Where a mesh has the list of closed doors, each with its triangle.
    const CLOSED_DOORS: usize = 0x70;
    let mut game = game();
    let _stand_ins = StandIns::new(&mut game, &[&[(0x1_400f_de70, no_map as *const c_void)]]);
    let mut found = 0;
    for (seed, records) in records().chunks(1).step_by(200).enumerate() {
        begin();
        doors::begin();
        let choices = &mut Choices::new(seed as u32);
        let old = share_map(&game);
        let mut loaded = Loaded::new(&game, records);
        if let Some(&key) = loaded.keys.first() {
            let place = NEAR.with_borrow(|near| near[0]) as Address;
            let triangles = loaded.meshes.get(key).unwrap().triangles.len() as u32;
            let mut list = Vec::new();
            for number in 1..choices.0.below(20) + 2 {
                let triangle = choices.0.below(triangles) as u16;
                let at = loaded.meshes.triangle_at(key, triangle).unwrap();
                loaded.meshes.close_door(doors::link(number), [at]);
                list.push([doors::object_of(number) as usize, usize::from(triangle)]);
            }
            put(place, CLOSED_DOORS, [list.as_ptr().expose_provenance(), list.len(), list.len()]);
            for _ in 0..100 {
                let triangle = loaded.meshes.triangle_at(key, choices.0.below(triangles) as u16).unwrap();
                let point = loaded.meshes.center(triangle) + choices.vector(80.0) * Vec3::new(1.0, 1.0, 2.0);
                let within = choices.between(20.0, 400.0);
                let (door, there) = (memory(8), memory(0x10));
                let is_there = call!(game, 0x1_424b_6dd0, (Address, *const Aligned, f32, Address, Address) -> bool,
                    place, &Aligned::from(point), within, door, there);
                let theirs = is_there.then(|| (doors::number_of(get(door, 0)), bits(get::<[f32; 3]>(there, 0))));
                let ours = closest_closed(&loaded.meshes, key, point, within);
                assert_eq!(ours.map(|(door, there)| (door.id.0, bits(there))), theirs, "{seed}");
                found += u32::from(is_there);
            }
            // The list is ours, and the game must not look at it again.
            put(place, CLOSED_DOORS, [0_usize; 3]);
        }
        // SAFETY: as in `share_map`.
        unsafe { game.global::<Address>(MAP).write(old) };
    }
    assert!(found > 500, "{found}");
}
