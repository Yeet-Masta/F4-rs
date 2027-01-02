//! Ways over whole meshes, and which mesh somebody is on.

use f4_core::random::Random;
use f4_forms::{Link, form::FormId, navigation::Navigation};
use f4_navigation::{
    ClosedDoors, Location, MapRoute, MapSearch, MeshKey, Meshes, PathSettings, Presence, Reach, Stand,
};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use crate::{
    Both, List, MAP, bits, read, records, room, some_places,
    world::{GameSpot, Maps, World, cell_of, locks, set_up_pathing, spot},
};

/// What the game's `BSPathing::BuildNavmeshInfoPathUsingPrecomputedPaths` finds, with the numbers of meshes and doors.
fn game_route(
    game: &Game,
    maps: &Maps,
    pathing: usize,
    closed_doors: ClosedDoors,
    [start, goal]: [(Vec3, Link<Navigation>); 2],
) -> MapRoute {
    const CREATE: usize = 0x1_4248_c370;
    const FIND: usize = 0x1_4249_3f30;
    const IGNORES_LOCKS: u32 = 1;
    type Find =
        unsafe extern "win64" fn(usize, usize, *const [f32; 3], usize, *const [f32; 3], usize, *mut u128, u32) -> bool;
    let mut path = room(0x40);
    let info = |mesh: Link<Navigation>| maps.infos[&mesh.id.0];
    let (locks, disposition) = match closed_doors {
        ClosedDoors::Avoid => (0, 0),
        ClosedDoors::Open => (0, IGNORES_LOCKS),
        ClosedDoors::IfAllowed => (locks(), 0),
    };
    // SAFETY: the signatures and the size are those of the original. The path is two lists.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut u128) -> *mut u128>(CREATE)(path.as_mut_ptr());
        let is_complete = game.function::<Find>(FIND)(
            pathing,
            locks,
            &start.0.into(),
            info(start.1),
            &goal.0.into(),
            info(goal.1),
            path.as_mut_ptr(),
            disposition,
        );
        let [meshes, doors] = path.as_ptr().cast::<[List; 2]>().as_ref().unwrap();
        let number = |door: usize| std::ptr::with_exposed_provenance::<u32>(door + 0x10).read();
        let doors = doors.read::<usize>().into_iter();
        MapRoute {
            meshes: meshes.read::<usize>().into_iter().map(|info| Link::new(FormId(Maps::id(info)))).collect(),
            doors: doors.map(|door| (door != 0).then(|| Link::new(FormId(number(door))))).collect(),
            is_complete,
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn ways_over_whole_meshes_are_the_same() {
    let pairs = if std::env::var_os("F4_PATHS").is_some() { 5000 } else { 1000 };
    let mut game = game();
    let maps = Maps::new(&mut game);
    let pathing = set_up_pathing(&game);
    let settings: PathSettings = game.settings(0);
    let (world, meshes, mut random) = (World::default(), Meshes::default(), Random::new(5));
    let all: Vec<_> = maps.infos.keys().map(|&number| Link::<Navigation>::new(FormId(number))).collect();
    let with_doors: Vec<_> =
        all.iter().copied().filter(|&mesh| !maps.map.info(mesh).unwrap().doors.is_empty()).collect();
    let (mut complete, mut doors, mut most, mut without) = (0, 0, 0, 0);
    let mut times = [std::time::Duration::ZERO; 2];
    for _ in 0..pairs {
        let closed_doors = [ClosedDoors::Avoid, ClosedDoors::Open, ClosedDoors::IfAllowed, ClosedDoors::IfAllowed]
            [random.below(4) as usize];
        let ends = [(); 2].map(|()| {
            let some = if random.below(2) == 0 { &all } else { &with_doors };
            let mesh = some[random.below(some.len() as u32) as usize];
            let offset = Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * 500.0;
            (Vec3::from_array(maps.map.info(mesh).unwrap().position) + offset, mesh)
        });
        let search =
            MapSearch { map: &maps.map, meshes: &meshes, surroundings: &world, settings: &settings, closed_doors };
        let before = std::time::Instant::now();
        let ours = search.route(ends[0].0, ends[0].1, ends[1].0, ends[1].1);
        times[0] += before.elapsed();
        let before = std::time::Instant::now();
        let theirs = game_route(&game, &maps, pathing, closed_doors, ends);
        times[1] += before.elapsed();
        assert_eq!(ours, theirs, "{ends:?} {closed_doors:?}");
        complete += usize::from(ours.is_complete);
        without += usize::from(!ours.is_complete);
        doors += ours.doors.iter().flatten().count();
        most = most.max(ours.meshes.len());
    }
    println!("{complete} ways, {without} without one, {doors} doors, at most {most} meshes, {times:?}");
    assert!(complete > pairs / 4 && without > pairs / 20 && doors > pairs / 2);
}

/// Any position in or around a cell with this mesh, mostly close to it.
fn any_position(both: &Both, key: Option<MeshKey>, center: Vec3, random: &mut Random) -> Vec3 {
    let mut offset = |far: f32| Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * far;
    let (near, far) = (offset(40.0), offset(3000.0));
    match key {
        Some(key) if random.below(4) != 0 => both.any_place(key, random).position + near,
        _ => center + far,
    }
}

/// What both programs say about where somebody is: [`Map::stand`](f4_navigation::Map::stand),
/// [`Map::mesh_around`](f4_navigation::Map::mesh_around), and the number of a mesh, a triangle and a place on it.
type Stands = (Option<Stand>, Option<Link<Navigation>>, Option<(u32, u16, [u32; 3])>);

/// What the game's `ResolveNavMeshInfo`, `ResolveNavMeshInfoOnly` and `ResolveToClosestNavmeshAndTriangle` find.
fn game_stands(both: &Both, spot: GameSpot) -> Stands {
    const STAND: usize = 0x1_4248_9a90;
    const AROUND: usize = 0x1_4248_a5b0;
    const BEST: usize = 0x1_4248_9760;
    const CLOSEST: usize = 0x1_4248_9f90;
    type Find = unsafe extern "win64" fn(*mut GameSpot) -> bool;
    let link = |info: usize| Link::new(FormId(Maps::id(info)));
    let [mut stand, mut around, mut closest] = [spot; 3];
    // SAFETY: the signatures are those of the original.
    unsafe {
        let is_found = both.game.function::<Find>(STAND)(&mut stand);
        let triangle = Some(stand.triangle).filter(|&triangle| triangle != u16::MAX);
        let stand = is_found.then(|| Stand { mesh: link(stand.mesh), triangle });
        let is_found = both.game.function::<Find>(AROUND)(&mut around);
        let best = both.game.function::<unsafe extern "win64" fn(*mut GameSpot) -> usize>(BEST)(&mut around);
        let around = is_found.then(|| link(best));
        let is_found = both.game.function::<Find>(CLOSEST)(&mut closest);
        let closest = is_found.then(|| (Maps::id(closest.mesh), closest.triangle, bits(closest.position)));
        (stand, around, closest)
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn people_are_on_the_same_meshes() {
    let mut random = Random::new(6);
    let (mut counts, mut different) = ([0; 7], 0);
    for seed in some_places(13) {
        let mut game = game();
        let maps = Maps::new(&mut game);
        let mut both = Both::with_infos(game, maps.infos);
        both.deleted = if random.below(4) == 0 { 30 } else { 0 };
        let Some(info) = maps.map.info(Link::new(FormId(seed))) else { continue };
        let (place, center) = (info.place.unwrap(), Vec3::from_array(info.position));
        let presence = [Presence::Away, Presence::Loaded, Presence::Attached][random.below(3) as usize];
        let all = maps.map.meshes_in(place);
        different += usize::from(all.len() > 1);
        if presence != Presence::Away {
            for mesh in all {
                let record = &records()[&mesh.id.0];
                both.load(record, mesh.id.0, read(record).unwrap());
            }
        }
        maps.show([(cell_of(place), presence)].into());
        for _ in 0..40 {
            let key = both.places.get(random.below(both.places.len().max(1) as u32) as usize).map(|place| place.0);
            let position = any_position(&both, key, center, &mut random);
            let stand = maps.map.stand(&both.meshes, position, place, presence, &Reach::USUAL);
            let around = maps.map.mesh_around(position, place);
            let keys: Vec<_> = all.iter().filter_map(|&mesh| both.meshes.key(mesh)).collect();
            let closest = both.meshes.closest_place(&keys, position, &Reach::USUAL);
            let same = |Location { at, position }: Location| {
                let mesh = all.iter().find(|&&mesh| both.meshes.key(mesh) == Some(at.mesh())).unwrap();
                (mesh.id.0, at.triangle(), bits(position))
            };
            let theirs = game_stands(&both, spot(position, place));
            let ours = (stand, around, closest.map(same));
            assert_eq!(ours, theirs, "{position} {place:?} {presence:?} of {all:?}");
            let facts = [
                stand.is_some(),
                stand.is_none(),
                stand.is_some_and(|stand| stand.triangle.is_some()),
                stand.is_some_and(|stand| stand.triangle.is_none()),
                around.is_some(),
                around.is_none(),
                closest.is_some(),
            ];
            counts.iter_mut().zip(facts).for_each(|(count, fact)| *count += usize::from(fact));
        }
    }
    println!("{counts:?} in {different} cells with several meshes");
    assert!(counts.iter().all(|&count| count > 5) && different > 50);
}

#[test]
#[ignore = "needs the game's executable and files"]
fn roads_lead_to_the_same_meshes() {
    const ALONG_ROADS: usize = 0x1_4251_47a0;
    type Find = unsafe extern "win64" fn(usize, usize, *const [f32; 3], f32, *mut List);
    let mut game = game();
    let maps = Maps::new(&mut game);
    let mut random = Random::new(7);
    let mut found = 0;
    for (&number, &info) in maps.infos {
        let mesh = Link::new(FormId(number));
        let offset = Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * 1000.0;
        let center = Vec3::from_array(maps.map.info(mesh).unwrap().position) + offset;
        let distance = random.between(100.0, 12_000.0);
        let ours: Vec<_> = maps.map.along_roads(mesh, center, distance).iter().map(|mesh| mesh.id.0).collect();
        let mut theirs = List::default();
        // SAFETY: the signature is that of the original, and the map is the one that it uses.
        unsafe {
            let map = *game.global::<usize>(MAP);
            game.function::<Find>(ALONG_ROADS)(map, info, &center.into(), distance, &mut theirs);
        }
        let theirs: Vec<_> = theirs.read::<usize>().into_iter().map(Maps::id).collect();
        assert_eq!(ours, theirs, "{number:x} {center} {distance}");
        found += ours.len() - 1;
    }
    println!("{found} meshes from {}", maps.infos.len());
    assert!(found > 1000);
}
