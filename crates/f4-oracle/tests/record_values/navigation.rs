//! Where people can walk: meshes in statics and cells, and the map of them.

use std::{collections::BTreeMap, ffi::c_void, sync::Once};

use f4_formats::plugin::{Fields, Tag};
use f4_forms::{
    Form, FormType, Link,
    cell::Cell,
    furnishing::Static,
    navigation::{MeshInfo, Navigation, NavigationMap},
    navmesh::{self, EdgeKind, Grid, NavMesh, Triangle},
    world::World,
};
use f4_oracle::{game::game, records::GameForm};

use crate::{
    Special, actor_values::same_properties, compare, compare_one, each_record, field, map_entries,
    models::same_swapped_model, parts::same_object, raw, read, with_origin,
};

pub const SPECIAL: Special = Special { size_in_version, ..Special::NONE };

fn size_in_version(record: Tag, field: Tag, version: u16, _: usize) -> Option<usize> {
    let has = |since, size| if version >= since { size } else { 0 };
    match (&record.0, &field.0) {
        (b"STAT", b"DNAM") => Some(8 + has(107, 8)),
        _ => None,
    }
}

/// Compares the place of a mesh with a `BSPathingCell`.
fn same_mesh_place(ours: Option<navmesh::Place>, address: usize) {
    // The game puts the plugin's number in front at once, and here that is the first plugin.
    let number = |link| raw::<f4_forms::Any>(link) as u32 & 0xff_ffff;
    let ours = ours.map(|place| match place {
        navmesh::Place::World { world, x, y } => [number(Some(world)), (x as u32) << 16 | u32::from(y as u16)],
        navmesh::Place::Cell(cell) => [0, number(cell)],
    });
    // SAFETY: the place and type are those of the original's class.
    let theirs = (address != 0).then(|| unsafe { GameForm { address }.get::<[u32; 2]>(0x10) });
    assert_eq!(ours, theirs);
}

/// Compares a mesh with the one that is at an address of the game.
pub fn same_mesh(ours: &Option<Box<NavMesh>>, address: usize) {
    let Some(ours) = ours else { return assert_eq!(address, 0) };
    let theirs = GameForm { address };
    // The game puts the plugin's number in front at once, and here that is the first plugin.
    let number = |link| raw::<f4_forms::Any>(link) as u32 & 0xff_ffff;
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        same_mesh_place(ours.place, theirs.get(0x208));
        let bits = |numbers: &[f32]| numbers.iter().map(|number| number.to_bits()).collect::<Vec<_>>();
        assert_eq!(bits(ours.vertices.as_flattened()), theirs.array::<[u32; 3]>(0x38).as_flattened());

        /// A triangle as the original keeps it, with the last bytes that it does not use.
        type GameTriangle = ([[u16; 3]; 2], u32, u32, [u8; 4]);
        let triangles = ours.triangles.iter().map(|triangle| {
            let Triangle { vertices, neighbors, height, flags, traversal } = *triangle;
            ([vertices, neighbors], height.to_bits(), flags, traversal)
        });
        let game_triangles = theirs.array::<GameTriangle>(0x50).into_iter();
        assert!(triangles.eq(game_triangles.map(|(places, height, flags, rest)| (places, height, flags, rest[0]))));

        let links = ours.links.iter().map(|link| {
            let kind = match link.kind {
                EdgeKind::Portal => 0,
                EdgeKind::LedgeUp => 1,
                EdgeKind::LedgeDown => 2,
                EdgeKind::SwitchedPortal => 3,
                EdgeKind::Other(other) => other,
            };
            (kind, number(link.mesh), link.triangle, link.edge.unwrap_or(3))
        });
        let game_links = theirs.array::<(u32, u32, u16, [u8; 2])>(0x68).into_iter();
        assert!(links.eq(game_links.map(|(kind, mesh, triangle, rest)| (kind, mesh, triangle, rest[0]))));

        let doors = ours.doors.iter().map(|door| (door.triangle, number(door.door)));
        let game_doors = theirs.array::<(usize, u16, [u8; 6])>(0x80).into_iter().map(|(door, triangle, _)| {
            (triangle, if door == 0 { 0 } else { GameForm { address: door }.get::<u32>(0x10) })
        });
        assert!(doors.eq(game_doors));

        let covers = ours.covers.iter().map(|cover| (cover.vertices, cover.data));
        assert!(covers.eq(theirs.array::<([u16; 2], u32)>(0xb0)));
        let (entries, room) = (GameForm { address: theirs.get(0xc8 + 0x28) }, theirs.get::<u32>(0xc8 + 0xc) as usize);
        let places = (0..if entries.address == 0 { 0 } else { room }).filter_map(|place| {
            let is_used = entries.get::<usize>(place * 0x10 + 8) != 0;
            is_used.then(|| entries.get::<(u16, u16)>(place * 0x10))
        });
        assert_eq!(ours.cover_places, places.collect());

        let waypoints = ours.waypoints.iter().map(|point| (bits(&point.position), point.triangle, point.flags));
        let game_waypoints = theirs.array::<([u32; 3], u16, u16, u32)>(0x218).into_iter();
        assert!(waypoints.eq(game_waypoints.map(|(position, triangle, _, flags)| (
            position.to_vec(),
            triangle,
            flags
        ))));

        let Grid { size, square, min, max, triangles } = &ours.grid;
        assert_eq!(*size, theirs.get::<u32>(0xf8));
        assert_eq!(bits(&[&square[..], min, max].concat()), theirs.get::<[u32; 8]>(0xfc));
        let squares = GameForm { address: theirs.get(0x120) };
        assert_eq!(triangles.len(), (size * size) as usize);
        for (place, triangles) in triangles.iter().enumerate() {
            assert_eq!(*triangles, squares.array::<u16>(place * 0x18));
        }
    }
}

/// Writes a mesh as versions of the editor did. `version` is that of meshes, `record` that of the format.
fn write_mesh(mesh: &NavMesh, version: u32, record: u16) -> Vec<u8> {
    /// Adds how many there are, and all of them.
    fn list<T>(data: &mut Vec<u8>, items: &[T], mut write: impl FnMut(&mut Vec<u8>, &T)) {
        data.extend((items.len() as u32).to_le_bytes());
        items.iter().for_each(|item| write(data, item));
    }
    let mut data = Vec::new();
    let to = &mut data;
    to.extend(version.to_le_bytes());
    match mesh.place {
        None => to.extend(0u32.to_le_bytes()),
        Some(place) => {
            to.extend(0xa5e9_a03cu32.to_le_bytes());
            match place {
                navmesh::Place::World { world, x, y } => {
                    to.extend((raw(Some(world)) as u32).to_le_bytes());
                    to.extend((y as u16).to_le_bytes());
                    to.extend((x as u16).to_le_bytes());
                }
                navmesh::Place::Cell(cell) => {
                    to.extend(0u32.to_le_bytes());
                    to.extend((raw(cell) as u32).to_le_bytes());
                }
            }
        }
    }
    list(to, &mesh.vertices, |to, vertex| {
        vertex.iter().for_each(|side| to.extend(side.to_bits().to_le_bytes()));
    });
    list(to, &mesh.triangles, |to, triangle| {
        triangle.vertices.iter().chain(&triangle.neighbors).for_each(|&place| to.extend(place.to_le_bytes()));
        if record >= 0x3a {
            to.extend(triangle.height.to_bits().to_le_bytes());
            to.push(triangle.traversal);
        }
        to.extend(triangle.flags.to_le_bytes());
    });
    list(to, &mesh.links, |to, link| {
        to.extend(2u32.to_le_bytes());
        to.extend((raw(link.mesh) as u32).to_le_bytes());
        to.extend(link.triangle.to_le_bytes());
        if record >= 0x80 {
            to.push(link.edge.unwrap_or(3));
        }
    });
    list(to, &mesh.doors, |to, door| {
        to.extend(door.triangle.to_le_bytes());
        to.extend((0xe48b_73f3u32 * u32::from(door.door.is_some())).to_le_bytes());
        if let Some(door) = door.door {
            to.extend((raw(Some(door)) as u32).to_le_bytes());
        }
    });
    if version >= 13 {
        list(to, &mesh.covers, |to, cover| {
            cover.vertices.iter().for_each(|&place| to.extend(place.to_le_bytes()));
            to.extend(cover.data.to_le_bytes());
        });
        list(to, &mesh.cover_places.iter().collect::<Vec<_>>(), |to, (key, value)| {
            to.extend(key.to_le_bytes());
            to.extend(value.to_le_bytes());
        });
    } else {
        list(to, &[1u16, 2, 3], |to, &place| to.extend(place.to_le_bytes()));
    }
    if version >= 14 {
        list(to, &mesh.waypoints, |to, point| {
            point.position.iter().for_each(|side| to.extend(side.to_bits().to_le_bytes()));
            to.extend(point.triangle.to_le_bytes());
            to.extend(point.flags.to_le_bytes());
        });
    }
    to.extend(mesh.grid.size.to_le_bytes());
    for side in [&mesh.grid.square[..], &mesh.grid.min, &mesh.grid.max].concat() {
        to.extend(side.to_bits().to_le_bytes());
    }
    for square in &mesh.grid.triangles {
        list(to, square, |to, &place| to.extend(place.to_le_bytes()));
    }
    data
}

/// Tells the game how to make the cells and doors of meshes, as it does when it starts.
pub fn register_cells_and_doors() {
    static IS_DONE: Once = Once::new();
    IS_DONE.call_once(|| {
        /// Stands in for `atexit`: the game never ends here.
        extern "win64" fn at_exit(_: *const c_void) -> i32 {
            0
        }
        /// Stands in for `TESDataHandler::GetNextID`, which asks the current game for a number that is free.
        extern "win64" fn next_id(_: *const c_void) -> u32 {
            0xff00_0000
        }
        let mut game = game();
        // SAFETY: the signatures are those of the original.
        unsafe {
            game.replace(0x1_4293_6bcc, at_exit as *const c_void);
            game.replace(0x1_4011_5740, next_id as *const c_void);
        }
        for address in [0x1_42a6_54c0, 0x1_42a6_56f0] {
            // SAFETY: the signature is that of the original, which runs them once.
            unsafe { game.function::<unsafe extern "win64" fn()>(address)() };
        }
    });
}

#[test]
#[ignore = "needs the game's executable and files"]
fn statics_and_meshes_mean_the_same() {
    register_cells_and_doors();
    let same_static = |ours: &Form<Static>, theirs: &GameForm| {
        same_object(ours, theirs);
        let data = &ours.data;
        same_swapped_model(&data.model, theirs, 0x68);
        same_properties(&data.properties, theirs, 0xb0);
        // SAFETY: the places and types are those of the original's classes.
        unsafe {
            assert_eq!(raw(data.location_type), theirs.get::<u64>(0xc0));
            same_mesh(&data.navmesh, theirs.get(0xc8));
            assert_eq!(raw(data.cover_material), theirs.get::<u64>(0xd0));
            let numbers = [data.cover_angle, data.leaf_amplitude, data.leaf_frequency].map(f32::to_bits);
            assert_eq!(numbers, theirs.get::<[u32; 3]>(0xd8));
        }
    };
    let texts = [b"FULL", b"MODL", b"MODT", b"NVNM"];
    compare(&texts, &[b"MODC", b"FTYP", b"STCP"], false, same_static);
    for (version, size) in [(131, 0), (106, 8), (107, 16)] {
        let data = field(Tag(*b"DNAM"), &[1; 16][..size]);
        let data = if size == 0 { &[] } else { &data[..] };
        let theirs = game().load_form(Static::TAG, version, data);
        same_static(&read(version, data, None), &theirs);
    }

    // Meshes of cells have more in them than those of objects.
    let mut place = 0;
    let mut meshes = Vec::new();
    each_record(
        |tag| [Tag(*b"CELL"), Tag(*b"WRLD")].contains(&tag),
        |record| {
            place += u32::from(record.tag == Tag(*b"NAVM"));
            if record.tag == Tag(*b"NAVM") && place.is_multiple_of(20) {
                let data = record.data().unwrap();
                let mut fields = Fields::new(&data).map(Result::unwrap);
                let mesh = fields.find(|part| part.tag == Tag(*b"NVNM"));
                // Longer ones would need another field that says so.
                meshes.extend(mesh.filter(|mesh| mesh.data.len() < 0x1_0000).map(|mesh| mesh.data.to_vec()));
            }
        },
    );
    let check = |version, mesh: &[u8]| {
        let data = field(Tag(*b"NVNM"), mesh);
        let ours = read(version, &data, None);
        let theirs = game().load_form(Static::TAG, version, &data);
        same_static(&ours, &theirs);
        ours.data.navmesh
    };
    let mut parts = [0; 6];
    for (place, data) in meshes.iter().enumerate() {
        let mut mesh = check(131, data).unwrap();
        let counts = [&mesh.links.len(), &mesh.doors.len(), &mesh.covers.len(), &mesh.cover_places.len()];
        for (all, count) in parts.iter_mut().zip(counts.into_iter().chain([&mesh.waypoints.len(), &1])) {
            *all += count;
        }
        if mesh.triangles.len() < 200 {
            // Other flags, some of which have another place in old versions.
            for (number, triangle) in mesh.triangles.iter_mut().enumerate() {
                triangle.flags ^= (number as u32) << 4 | (number as u32) << 12;
            }
            let (version, record) = (12 + place as u32 % 4, [0x30, 0x39, 0x3a, 0x7f, 0x80][place % 5]);
            assert!(check(record, &write_mesh(&mesh, version, record)).is_some());
        }
    }
    println!("{} meshes with {parts:?}", meshes.len());
    assert!(parts.iter().all(|&count| count > 0));
    let nowhere = NavMesh { place: None, ..NavMesh::default() };
    assert!(check(131, &write_mesh(&nowhere, 15, 131)).is_some());
}

fn same_navigation(ours: &Form<Navigation>, theirs: &GameForm) {
    const CUTS: usize = 0x28 + 0x138;
    // Without a field for the mesh, the game leaves parts of it unset.
    if ours.data.mesh.is_some() {
        same_mesh(&ours.data.mesh, theirs.address);
    }
    let ours = ours.data.cuts.iter().map(|(object, triangles)| (object.id.0 & 0xff_ffff, triangles.clone()));
    // SAFETY: the places and types are those of the original's classes.
    let theirs = unsafe {
        let entries = map_entries(theirs.address + CUTS, 0x10);
        let cuts = entries.iter().map(|cut| (cut.get(0), GameForm { address: cut.get(8) }.array::<u16>(0)));
        cuts.collect::<BTreeMap<u32, _>>()
    };
    assert_eq!(ours.collect::<BTreeMap<_, _>>(), theirs);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn navigation_means_the_same() {
    extern "win64" fn no_map(_: *mut c_void) -> usize {
        0
    }
    // SAFETY: the signature is that of the original. Without the map of all meshes, each stands for itself.
    unsafe { game().replace(0x1_400f_de70, no_map as *const c_void) };
    let cuts = |cuts: &[(u32, &[u16])]| {
        let cuts = cuts.iter().map(|(object, triangles)| {
            let triangles: Vec<_> = triangles.iter().flat_map(|triangle| triangle.to_le_bytes()).collect();
            [&object.to_le_bytes()[..], &(triangles.len() as u16 / 2).to_le_bytes(), &triangles].concat()
        });
        field(Tag(*b"MNAM"), &cuts.collect::<Vec<_>>().concat())
    };
    // An object without triangles, one that comes twice, and a second list.
    let twice = cuts(&[(5, &[1, 2, 3]), (6, &[]), (5, &[4]), (7, &[9; 300])]);
    for data in [twice.clone(), [twice.clone(), cuts(&[(8, &[1])])].concat(), [twice, cuts(&[])].concat()] {
        compare_one(131, &data, same_navigation);
    }
    let mut count = 0;
    each_record(
        |tag| [Cell::TAG, World::TAG].contains(&tag),
        |record| {
            if record.tag == Navigation::TAG {
                let (ours, unread) = with_origin(|origin| Form::<Navigation>::read(record, origin, None).unwrap());
                assert_eq!(unread, []);
                count += 1;
                // The game leaves out deleted ones. Another test has meshes such as these in many versions.
                if !ours.is_deleted() {
                    compare_one(record.version, &record.data().unwrap(), same_navigation);
                }
            }
        },
    );
    println!("{count} meshes");
    assert_ne!(count, 0);
}

fn same_navigation_map(ours: &Form<NavigationMap>, theirs: &GameForm) {
    let data = &ours.data;
    let number = |link: Option<Link<Navigation>>| link.map_or(0, |link| link.id.0 & 0xff_ffff);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!(data.is_old, theirs.get::<u8>(0x78) != 0);
        let entries = map_entries(theirs.address + 0x98, 0x10);
        assert_eq!(data.meshes.len(), entries.len());
        let theirs_by_number: BTreeMap<u32, usize> = entries.iter().map(|entry| (entry.get(0), entry.get(8))).collect();
        for (&mesh, ours) in &data.meshes {
            let theirs = GameForm { address: theirs_by_number[&number(Some(mesh))] };
            assert_eq!(theirs.get::<u32>(0), number(Some(mesh)));
            same_mesh_info(ours, &theirs);
        }
        // The original's lists have the infos and not the numbers, and no list for ways that cannot be used.
        let id = |info: usize| GameForm { address: info }.get::<u32>(0);
        let paths = data.paths.iter().map(|path| path.iter().map(|&mesh| number(Some(mesh))).collect::<Vec<_>>());
        let game_paths = theirs.array::<usize>(0x30).into_iter().map(|path| {
            let path = if path == 0 { Vec::new() } else { GameForm { address: path }.array(0) };
            path.into_iter().map(id).collect::<Vec<_>>()
        });
        assert!(paths.eq(game_paths));
        let places: BTreeMap<u32, u32> =
            data.path_places.iter().map(|(&mesh, &place)| (number(Some(mesh)), place)).collect();
        let game_places = map_entries(theirs.address + 0x48, 0x10);
        // The original also has a number for no mesh.
        let game_places = game_places.iter().filter(|entry| entry.get::<usize>(0) != 0);
        assert_eq!(places, game_places.map(|entry| (id(entry.get(0)), entry.get(8))).collect());
    }
}

/// Compares with a `NavMeshInfo`.
fn same_mesh_info(ours: &MeshInfo, theirs: &GameForm) {
    let real = |numbers: [f32; 3]| numbers.map(f32::to_bits);
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        assert_eq!((real(ours.position), ours.preferred.to_bits()), (theirs.get(4), theirs.get(0x3c)));
        assert_eq!(ours.flags, theirs.get::<u8>(0x5a));
        let (doors, beside) = (GameForm { address: theirs.get(0x10) }, GameForm { address: theirs.get(0x18) });
        let [door_count, beside_count] = theirs.get::<[u16; 2]>(0x38).map(usize::from);
        let numbers = ours.neighbors.iter().chain(&ours.preferred_neighbors);
        let numbers = numbers.map(|link| link.map_or(0, |link| link.id.0 & 0xff_ffff));
        assert!(numbers.eq((0..beside_count).map(|place| beside.get::<u32>(place * 4))));
        assert_eq!(ours.neighbors.len(), usize::from(theirs.get::<u16>(0x58)));
        let numbers = ours.doors.iter().map(|link| link.map_or(0, |link| link.id.0 & 0xff_ffff));
        assert!(numbers.eq((0..door_count).map(|place| {
            let door = doors.get::<usize>(place * 8);
            if door == 0 { 0 } else { GameForm { address: door }.get::<u32>(0x10) }
        })));
        same_mesh_place(ours.place, theirs.get(0x50));
        let border = GameForm { address: theirs.get(0x48) };
        assert_eq!(ours.border.is_some(), border.address != 0);
        if let Some(ours) = &ours.border {
            assert_eq!(ours.corners.map(real), border.get::<[[u32; 3]; 2]>(0));
            let [triangles, vertices] = border.get::<[u8; 2]>(0x28).map(usize::from);
            let list = |address, count| {
                let list = GameForm { address };
                (0..count).map(|place| list.get::<[u8; 3]>(place * 3)).collect::<Vec<_>>()
            };
            assert_eq!(ours.triangles, list(border.get(0x18), triangles));
            assert_eq!(ours.vertices, list(border.get(0x20), vertices));
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn navigation_maps_mean_the_same() {
    let part = |tag: &[u8; 4], numbers: &[u32]| {
        field(Tag(*tag), &numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>())
    };
    // One mesh with no cell, neighbors 7 and 8, and 9 as a preferred one, with and without a border.
    let info = |mesh: u32, border: &[u8]| {
        let numbers = [mesh, 0x123, 0, 0, 0, 0, 2, 7, 8, 1, 9, 0].map(u32::to_le_bytes);
        field(Tag(*b"NVMI"), &[numbers.as_flattened(), border, &[0; 4]].concat())
    };
    let border = |size: f32, count: u32| {
        let corners = [-size, 0.0, 1.0, size, 0.5, 1.0].map(f32::to_le_bytes);
        let triangles: Vec<_> = (0..count as u16 * 3).flat_map(|place| place.wrapping_mul(90).to_le_bytes()).collect();
        let vertices = (0..count * 3).flat_map(|place| (place as f32 / 7.0 - 2.0).to_le_bytes());
        let count = count.to_le_bytes();
        [&[1], corners.as_flattened(), &count, &triangles, &count, &vertices.collect::<Vec<_>>()].concat()
    };
    let nothing = [0];
    let two = [info(5, &nothing), info(6, &border(100.0, 9))].concat();
    let cases = [
        [part(b"NVER", &[4]), part(b"NVER", &[15]), two.clone()].concat(),
        [part(b"NVER", &[5]), info(5, &border(0.3, 300)), info(5, &nothing)].concat(),
        [info(5, &nothing), info(5, &border(3.0, 255))].concat(),
        info(5, &border(3.0, 300)),
        // Ways with a mesh that nobody knows, and other ways that replace them.
        [two.clone(), part(b"NVPP", &[2, 3, 5, 77, 6, 0, 2, 6, 1, 77, 2])].concat(),
        [two, part(b"NVPP", &[1, 1, 5, 1, 5, 0]), part(b"NVPP", &[1, 2, 6, 6, 1, 6, 3])].concat(),
    ];
    for data in cases {
        compare_one(131, &data, same_navigation_map);
    }
    let mut counts = [0; 3];
    each_record(
        |tag| tag == NavigationMap::TAG,
        |record| {
            let data = record.data().unwrap();
            compare_one(record.version, &data, same_navigation_map);
            let ours = read::<NavigationMap>(record.version, &data, None).data;
            let borders = ours.meshes.values().filter(|info| info.border.is_some()).count();
            counts
                .iter_mut()
                .zip([ours.meshes.len(), borders, ours.paths.len()])
                .for_each(|(all, count)| *all += count);
        },
    );
    println!("{counts:?} meshes, borders and ways");
    assert!(counts.iter().all(|&count| count > 0));
}
