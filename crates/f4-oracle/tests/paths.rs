//! Lets the game find its way on the meshes of its own plugin, and compares that with the port.

#[path = "paths/builder.rs"]
mod builder;
#[path = "paths/hazards.rs"]
mod hazards;
#[path = "paths/map.rs"]
mod map;
#[path = "paths/remarks.rs"]
mod remarks;
#[path = "paths/world.rs"]
mod world;

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    ffi::c_void,
    fs,
    sync::{Arc, LazyLock, Mutex, MutexGuard, Once, PoisonError},
};

use f4_core::{maths::Sphere, random::Random};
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
    ClosedDoors, Closest, EdgeAt, Footing, Goal, Hazard, Line, Location, MeshKey, Meshes, Moves, PathPoint,
    PathSettings, Preference, Reach, Route, Search, Surface, Walker,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};
use glam::Vec3;

use self::world::{World, door, locks, set_up_pathing, show_things};

/// The main plugin of the game. Others could differ from one owner to the next.
const PLUGIN: &str = "Fallout4.esm";

/// The records of all meshes of cells, by their numbers.
fn records() -> &'static BTreeMap<u32, Record<'static>> {
    fn visit(items: Items<'static>, found: &mut BTreeMap<u32, Record<'static>>) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == Navigation::TAG => {
                    found.insert(record.id, record);
                }
                Item::Record(_) => {}
                Item::Group(group) => visit(group.items, found),
            }
        }
    }
    static RECORDS: LazyLock<BTreeMap<u32, Record<'static>>> = LazyLock::new(|| {
        let contents: &'static [u8] = fs::read(data::folder().join(PLUGIN)).unwrap().leak();
        let mut found = BTreeMap::new();
        visit(plugin::read(contents).unwrap().1, &mut found);
        found
    });
    &RECORDS
}

/// Reads a mesh, if it has not been deleted.
fn read(record: &Record<'_>) -> Option<Arc<NavMesh>> {
    let plugin =
        Plugin { name: String::new(), header: plugin::Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let origin = Origin { plugin: &plugin, texts: None };
    let (form, unread) = Form::<Navigation>::read(record, origin, None).unwrap();
    assert_eq!(unread, []);
    if form.is_deleted() { None } else { form.data.mesh.map(Arc::from) }
}

/// An array on the game's heap for short-lived things.
#[repr(C)]
#[derive(Debug, Default)]
struct List {
    heap: usize,
    items: usize,
    capacity: u32,
    _a: u32,
    count: u32,
    _b: u32,
}

impl List {
    fn of<T>(items: &[T]) -> Self {
        let count = items.len() as u32;
        Self { items: items.as_ptr().expose_provenance(), capacity: count, count, ..Self::default() }
    }

    fn read<T: Copy>(&self) -> Vec<T> {
        let place = std::ptr::with_exposed_provenance::<T>(self.items);
        // SAFETY: the game has filled the list with items of this type.
        (0..self.count as usize).map(|index| unsafe { place.add(index).read() }).collect()
    }
}

#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct GameTriangle {
    mesh: usize,
    triangle: u16,
    _a: [u16; 3],
}

/// `BSFastNavmeshTriLocation`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct GameLocation {
    at: GameTriangle,
    position: [f32; 3],
    _a: u32,
}

/// `BSFastNavmeshEdgeHandle`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct GameEdge {
    at: GameTriangle,
    edge: u32,
    _a: u32,
}

/// `BSPathingNode`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct GamePoint {
    position: [f32; 3],
    _a: u32,
    info: usize,
    _b: [usize; 2],
    triangle: u16,
    flags: [u8; 2],
    _c: u32,
    action: usize,
    tangent: [f32; 3],
    _d: u32,
}

const _: () = {
    assert!(size_of::<List>() == 0x20);
    assert!(size_of::<GameLocation>() == 0x20);
    assert!(size_of::<GameEdge>() == 0x18);
    assert!(size_of::<GamePoint>() == 0x48);
};

/// Where the game has a mesh in its form, and the description of a mesh in that.
const MESH: usize = 0x28;
const INFO: usize = 0x1e8;
/// Where a description has its mesh, if that is loaded.
const MESH_OF_INFO: usize = 0x40;

/// Where the game has its only map of all meshes.
const MAP: usize = 0x1_45a0_5f90;
/// Where the game has its only `BSPathing`.
const PATHING: usize = 0x1_458c_eb18;

/// The descriptions of the meshes that the game has loaded, by their numbers.
static INFOS: Mutex<BTreeMap<u32, usize>> = Mutex::new(BTreeMap::new());

/// Stands in for `BSNavmeshInfoMap`, of which only one function is needed here.
fn set_up_map(game: &mut Game) {
    /// `TESDataHandler::GetNavMeshInfoMap`, which loading a mesh asks for. Without it, each mesh stands for itself.
    const MAP_OF_FORMS: usize = 0x1_400f_de70;
    extern "win64" fn no_map(_: *mut c_void) -> usize {
        0
    }
    extern "win64" fn find(_: usize, number: u32) -> usize {
        let infos = INFOS.lock().unwrap_or_else(PoisonError::into_inner);
        infos.get(&number).copied().unwrap_or_default()
    }
    /// The stand-in, which is never freed.
    static STAND_IN: LazyLock<&'static usize> = LazyLock::new(|| {
        let functions: &[usize; 3] = Box::leak(Box::new([0, 0, find as *const () as usize]));
        Box::leak(Box::new(functions.as_ptr().expose_provenance()))
    });
    static IS_DONE: Once = Once::new();
    IS_DONE.call_once(|| {
        // SAFETY: the signature is that of the original.
        unsafe { game.replace(MAP_OF_FORMS, no_map as *const c_void) };
    });
    // SAFETY: the game has a pointer to the map there. Another test may have put the real one there.
    unsafe { *game.global::<usize>(MAP) = std::ptr::from_ref(*STAND_IN).expose_provenance() };
}

/// Marks some triangles as deleted, which is all that the editor does with them, in a mesh and in the record with it.
fn delete_triangles(mesh: &mut NavMesh, data: &mut [u8], percent: u32, random: &mut Random) {
    /// The size of a triangle in the file, and where that has its flags.
    const SIZE: usize = 21;
    const FLAGS: usize = 17;
    const DELETED: u8 = 1 << 5;
    let start = data.as_ptr().addr();
    let mesh_data =
        plugin::Fields::new(data).map(Result::unwrap).find(|field| field.tag == plugin::Tag(*b"NVNM")).unwrap().data;
    // Before the triangles are the version, the place, both counts, and the corners.
    let place = if mesh.place.is_some() { 12 } else { 4 };
    let triangles = mesh_data.as_ptr().addr() - start + 4 + place + 4 + 12 * mesh.vertices.len() + 4;
    for (number, triangle) in mesh.triangles.iter_mut().enumerate().skip(1) {
        if random.below(100) < percent {
            let flags = &mut data[triangles + number * SIZE + FLAGS];
            assert_eq!(*flags, triangle.flags as u8);
            *flags |= DELETED;
            triangle.flags |= u32::from(DELETED);
        }
    }
}

/// Meshes that are loaded here and in the game.
struct Both {
    game: MutexGuard<'static, Game>,
    /// The game's own descriptions of all meshes, if it has its map of them.
    infos: Option<&'static BTreeMap<u32, usize>>,
    meshes: Meshes,
    settings: PathSettings,
    /// The meshes, and where the game has each.
    places: Vec<(MeshKey, usize)>,
    by_place: HashMap<usize, MeshKey>,
    /// How many percent of the triangles are deleted before meshes are loaded. The files have none that are.
    deleted: u32,
}

impl Both {
    fn new(mut game: MutexGuard<'static, Game>) -> Self {
        set_up_map(&mut game);
        set_up_pathing(&game);
        Self::with(game, None)
    }

    /// With the game's map of all meshes, which has to be there already.
    fn with_infos(game: MutexGuard<'static, Game>, infos: &'static BTreeMap<u32, usize>) -> Self {
        Self::with(game, Some(infos))
    }

    fn with(game: MutexGuard<'static, Game>, infos: Option<&'static BTreeMap<u32, usize>>) -> Self {
        let settings = game.settings(0);
        INFOS.lock().unwrap_or_else(PoisonError::into_inner).clear();
        // Another test may have left some.
        show_things(HashMap::new());
        Self {
            game,
            infos,
            meshes: Meshes::default(),
            settings,
            places: Vec::new(),
            by_place: HashMap::new(),
            deleted: 0,
        }
    }

    /// Loads a mesh and some of those to which it leads.
    fn load_around(&mut self, number: u32, most: usize) {
        let mut waiting = vec![number];
        let mut seen = HashSet::from([number]);
        while let Some(number) = waiting.pop()
            && self.places.len() < most
        {
            let Some(record) = records().get(&number) else { continue };
            let Some(mesh) = read(record) else { continue };
            if self.infos.is_some_and(|infos| !infos.contains_key(&number)) {
                continue;
            }
            let links = mesh.links.iter().filter_map(|link| Some(link.mesh?.id.0));
            waiting.extend(links.filter(|&link| seen.insert(link)));
            self.load(record, number, mesh);
        }
    }

    /// Loads a mesh as one with this number, and closes a door on some of its triangles. The files have none that are
    /// closed.
    fn load(&mut self, record: &Record<'_>, number: u32, mut mesh: Arc<NavMesh>) {
        /// How many triangles there are for each with a door.
        const DOORS: usize = 25;
        /// Where a mesh has the address of its triangles, their size, and where each has its surface.
        const TRIANGLES: usize = 0x28;
        const TRIANGLE_SIZE: usize = 0x18;
        const SURFACE: usize = 0x14;
        /// Where it has the list of closed doors, each with its triangle.
        const CLOSED_DOORS: usize = 0x70;
        let triangles = &mut Arc::get_mut(&mut mesh).unwrap().triangles;
        let doors: Vec<_> = (0..triangles.len()).skip(DOORS / 2).step_by(DOORS).collect();
        // One in three has no door that one could ask for. Others can have two.
        let numbers = |triangle: usize| (0..triangle % 3).map(move |door| (triangle + door) as u32);
        for &door in &doors {
            triangles[door].traversal |= Surface::CLOSED_DOOR.bits();
        }
        let mut data = record.data().unwrap().into_owned();
        if self.deleted > 0 {
            let mesh = Arc::get_mut(&mut mesh).unwrap();
            delete_triangles(mesh, &mut data, self.deleted, &mut Random::new(number));
        }
        let key = self.meshes.insert(Link::new(FormId(number)), mesh).unwrap();
        let mut list = Vec::new();
        for &triangle in &doors {
            let at = self.meshes.triangle_at(key, triangle as u16).unwrap();
            for number in numbers(triangle) {
                self.meshes.close_door(Link::new(FormId(number)), [at]);
                list.push([door(number), triangle]);
            }
        }
        let GameForm { address } = self.game.load_form(Navigation::TAG, record.version, &data);
        let place = address + MESH;
        // If there is no map, a description with the number and the mesh is enough.
        let new_info = || {
            let info = vec![0_usize; 0x60 / 8].leak();
            info[0] = number as usize;
            info.as_ptr().expose_provenance()
        };
        let info = self.infos.map_or_else(new_info, |infos| infos[&number]);
        /// Where a mesh counts those that use it. Without any, the game frees it.
        const USERS: usize = 8;
        // SAFETY: a form has its number there, and a mesh its description.
        unsafe {
            *self.game.global::<u32>(place + USERS) = 1;
            *self.game.global::<u32>(address + 0x14) = number;
            *self.game.global::<usize>(place + INFO) = info;
            *self.game.global::<usize>(info + MESH_OF_INFO) = place;
            let count = list.len();
            *self.game.global::<[usize; 3]>(place + CLOSED_DOORS) =
                [list.leak().as_ptr().expose_provenance(), count, count];
            let triangles = *self.game.global::<usize>(place + TRIANGLES);
            for door in doors {
                *self.game.global::<u8>(triangles + door * TRIANGLE_SIZE + SURFACE) |= Surface::CLOSED_DOOR.bits();
            }
        }
        INFOS.lock().unwrap_or_else(PoisonError::into_inner).insert(number, info);
        self.places.push((key, place));
        self.by_place.insert(place, key);
    }

    fn place(&self, key: MeshKey) -> usize {
        self.places.iter().find(|(other, _)| *other == key).unwrap().1
    }

    fn info(&self, key: MeshKey) -> usize {
        // SAFETY: each mesh that is loaded has one.
        unsafe { *self.game.global::<usize>(self.place(key) + INFO) }
    }

    fn to_game(&self, location: Location) -> GameLocation {
        let (mesh, triangle) = (self.place(location.at.mesh()), location.at.triangle());
        let at = GameTriangle { mesh, triangle, ..GameTriangle::default() };
        GameLocation { at, position: location.position.into(), ..GameLocation::default() }
    }

    fn edge_to_game(&self, edge: EdgeAt) -> GameEdge {
        let at = edge.triangle();
        let at = GameTriangle { mesh: self.place(at.mesh()), triangle: at.triangle(), ..GameTriangle::default() };
        GameEdge { at, edge: edge.edge() as u32, ..GameEdge::default() }
    }

    /// Any place on a triangle of a mesh that is not deleted, or a little above or below.
    fn any_place(&self, key: MeshKey, random: &mut Random) -> Location {
        const DELETED: u32 = 0x20;
        let mesh = self.meshes.get(key).unwrap();
        let triangle = loop {
            let triangle = random.below(mesh.triangles.len() as u32) as u16;
            if mesh.triangles[usize::from(triangle)].flags & DELETED == 0 {
                break triangle;
            }
        };
        let [a, b, c] =
            mesh.triangles[usize::from(triangle)].vertices.map(|vertex| Vec3::from(mesh.vertices[usize::from(vertex)]));
        let (mut first, mut second) = (random.unit(), random.unit());
        if first + second > 1.0 {
            (first, second) = (1.0 - first, 1.0 - second);
        }
        let position = a + (b - a) * first + (c - a) * second + Vec3::Z * random.signed_unit() * 10.0;
        Location { at: self.meshes.triangle_at(key, triangle).unwrap(), position }
    }

    fn any_mesh(&self, random: &mut Random) -> MeshKey {
        self.places[random.below(self.places.len() as u32) as usize].0
    }
}

impl Drop for Both {
    /// Takes the meshes away again, as the descriptions stay.
    fn drop(&mut self) {
        for &(_, place) in &self.places {
            // SAFETY: a mesh has its description there, and that its mesh.
            unsafe {
                let info = *self.game.global::<usize>(place + INFO);
                *self.game.global::<usize>(info + MESH_OF_INFO) = 0;
            }
        }
    }
}

/// Room for an object of the game, aligned as it may need.
fn room(size: usize) -> Box<[u128]> {
    vec![0; size.div_ceil(16)].into_boxed_slice()
}

/// The numbers of some meshes to begin with: one of this many, so that all tests together end within a minute.
///
/// `F4_PATHS=3/40` takes the third of each 40 instead, and `1/1` all. So several programs can share the work.
fn some_places(usual: usize) -> Vec<u32> {
    let part = std::env::var("F4_PATHS").unwrap_or_else(|_| format!("1/{usual}"));
    let (number, of) = part.split_once('/').unwrap();
    let (number, of): (usize, usize) = (number.parse().unwrap(), of.parse().unwrap());
    records().keys().copied().skip(number - 1).step_by(of).collect()
}

/// A list that the game can make longer.
fn game_list(game: &Game, edges: &[GameEdge]) -> List {
    /// `BSTArray<BSFastNavmeshEdgeHandle, BSScrapArrayAllocator>::Add`.
    const ADD: usize = 0x1_4078_3b90;
    let mut list = List::default();
    for edge in edges {
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(*mut List, *const GameEdge) -> u32>(ADD)(&mut list, edge) };
    }
    list
}

/// What to search for, in both programs.
struct Wish {
    world: World,
    walker: Walker,
    preference: Preference,
    allowed: Option<HashSet<MeshKey>>,
    area: Option<Sphere>,
    starts: Vec<Location>,
    goal: Goal,
    hazards: Vec<Hazard>,
}

impl Wish {
    fn any(both: &Both, random: &mut Random) -> Self {
        let moves = match random.below(10) {
            0 => Moves::WALK,
            1 => Moves::SWIM,
            2 => Moves::WALK | Moves::SWIM | Moves::LARGE,
            3 => Moves::WALK | Moves::FLOAT,
            4 => Moves::FLY | Moves::WALK,
            _ => Moves::WALK | Moves::SWIM,
        };
        let radius = [5.0, 20.0, 35.0, 35.0, 35.0, 50.0, 79.0, 80.0, 160.0][random.below(9) as usize];
        let closed_doors = [ClosedDoors::Avoid, ClosedDoors::Open, ClosedDoors::IfAllowed][random.below(3) as usize];
        let walker = Walker { radius, height: random.between(50.0, 250.0), moves, closed_doors };
        let first = both.places[0].0;
        let start = both.any_place(first, random);
        let goal = if random.below(2) == 0 { first } else { both.any_mesh(random) };
        let place = both.any_place(goal, random);
        let others = if random.below(8) == 0 { 2 } else { 0 };
        let others = (0..others).map(|_| both.any_place(first, random));
        let starts = std::iter::once(start).chain(others).collect();
        let allowed = (random.below(8) == 0).then(|| (0..3).map(|_| both.any_mesh(random)).collect());
        let radius = start.position.distance(place.position);
        let area = (random.below(8) == 0).then_some(Sphere { center: start.position, radius });
        let preference = if random.below(4) == 0 { Preference::Avoid } else { Preference::Seek };
        Self {
            world: World::default(),
            walker,
            preference,
            allowed,
            area,
            starts,
            goal: Goal { place, height_difference: 180.0 },
            hazards: Vec::new(),
        }
    }

    fn search<'a>(&'a self, both: &'a Both, narrow: &'a [EdgeAt]) -> Search<'a> {
        Search {
            preference: self.preference,
            allowed: self.allowed.as_ref(),
            area: self.area,
            narrow,
            hazards: &self.hazards,
            surroundings: Some(&self.world),
            ..Search::new(&both.meshes, &both.settings, &self.walker)
        }
    }

    /// Makes a `BSPathingRequest` of it.
    fn request(&self, game: &Game) -> Box<[u128]> {
        const CREATE: usize = 0x1_424c_1f50;
        const IGNORES_LOCKS: u32 = 1 << 2;
        const CANNOT_OPEN_DOORS: u32 = 1 << 3;
        const AVOIDS_PREFERRED: u16 = 1 << 5;
        let mut request = room(0x140);
        let place = request.as_mut_ptr().cast::<u8>();
        let area = self.area.unwrap_or(Sphere { center: Vec3::ZERO, radius: f32::MAX });
        let doors = match self.walker.closed_doors {
            ClosedDoors::Avoid => CANNOT_OPEN_DOORS,
            ClosedDoors::Open => IGNORES_LOCKS,
            ClosedDoors::IfAllowed => IGNORES_LOCKS | CANNOT_OPEN_DOORS,
        };
        // SAFETY: the signature and the places are those of the original's class, which is this large.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut u8) -> *mut u8>(CREATE)(place);
            place.add(0x88).cast::<f32>().write(self.goal.height_difference);
            place.add(hazards::PLACE).cast::<usize>().write(hazards::list(&self.hazards));
            place.add(0xa0).cast::<[f32; 3]>().write(area.center.into());
            place.add(0xac).cast::<f32>().write(area.radius);
            if self.preference == Preference::Avoid {
                *place.add(0xba).cast::<u16>() |= AVOIDS_PREFERRED;
            }
            place.add(0xc0).cast::<[f32; 2]>().write([self.walker.radius, self.walker.height]);
            if self.walker.closed_doors == ClosedDoors::IfAllowed {
                place.add(0xd0).cast::<usize>().write(locks());
            }
            place.add(0xd8).cast::<u32>().write(doors);
            place.add(0xdc).write(self.walker.moves.bits());
        }
        request
    }
}

/// What the game's `BSNavmeshSearch::BuildNodePath` finds.
fn game_triangles(both: &Both, wish: &Wish, request: &[u128], narrow: &[GameEdge]) -> (bool, [List; 2]) {
    const CREATE: usize = 0x1_4251_a590;
    const DESTROY: usize = 0x1_4251_a5e0;
    const BUILD_PATH: usize = 0x1_4251_a600;
    const CREATE_FILTERS: usize = 0x1_4251_9dd0;
    type Build = unsafe extern "win64" fn(
        *mut u128,
        *const GameLocation,
        *const GameLocation,
        *mut List,
        *mut List,
        *mut u128,
        *const List,
    ) -> bool;
    let allowed = both.places.iter().filter(|(key, _)| wish.allowed.as_ref().is_none_or(|all| all.contains(key)));
    let infos: Vec<_> = allowed.map(|&(key, _)| both.info(key)).collect();
    let starts: Vec<_> = wish.starts.iter().map(|&start| both.to_game(start)).collect();
    let goal = both.to_game(wish.goal.place);
    // The filters keep pointers to these.
    let (infos, narrow) = (List::of(&infos), List::of(narrow));
    let (mut search, mut filters) = (room(0x1c0), room(0x1c0));
    let mut found = [List::default(), List::default()];
    let [triangles, edges] = &mut found;
    // SAFETY: the signatures and sizes are those of the original.
    let is_complete = unsafe {
        let function = |address| both.game.function::<unsafe extern "win64" fn(*mut u128)>(address);
        both.game
            .function::<unsafe extern "win64" fn(*mut u128, *const u128, *const List, *const List)>(CREATE_FILTERS)(
            filters.as_mut_ptr(),
            request.as_ptr(),
            &infos,
            &narrow,
        );
        function(CREATE)(search.as_mut_ptr());
        let is_complete = both.game.function::<Build>(BUILD_PATH)(
            search.as_mut_ptr(),
            &starts[0],
            &goal,
            triangles,
            edges,
            filters.as_mut_ptr(),
            &List::of(&starts[1..]),
        );
        function(DESTROY)(search.as_mut_ptr());
        is_complete
    };
    (is_complete, found)
}

/// What [`game_line`] gives.
struct GameLine {
    is_complete: bool,
    points: Vec<GamePoint>,
    /// Edges that are too narrow, after those that it knew before.
    narrow: Vec<GameEdge>,
}

/// What the game's `BSPathing::PiecewiseSmoothPath` makes of that.
fn game_line(
    both: &Both,
    wish: &Wish,
    request: &[u128],
    [triangles, edges]: &[List; 2],
    narrow: &[GameEdge],
) -> GameLine {
    const CREATE_SOLUTION: usize = 0x1_4249_c410;
    const SMOOTHING_OF_REQUEST: usize = 0x1_424c_29d0;
    const CREATE_RAY: usize = 0x1_4252_a100;
    const SMOOTH: usize = 0x1_4249_29c0;
    type Smooth = unsafe extern "win64" fn(
        usize,
        *const u128,
        *mut u128,
        *const u128,
        *const [f32; 3],
        *const [f32; 3],
        *mut List,
        *const List,
        *const List,
    ) -> bool;
    let (mut solution, mut ray, mut parameters) = (room(0x100), room(0x20), room(0x20));
    let pathing = set_up_pathing(&both.game);
    let mut all_narrow = game_list(&both.game, narrow);
    let start = triangles.read::<GameLocation>()[0].position;
    let goal = <[f32; 3]>::from(wish.goal.place.position);
    // SAFETY: the signatures and sizes are those of the original.
    let (is_complete, points) = unsafe {
        both.game.function::<unsafe extern "win64" fn(*mut u128)>(CREATE_SOLUTION)(solution.as_mut_ptr());
        let fill = both.game.function::<unsafe extern "win64" fn(*const u128, *mut u128)>(SMOOTHING_OF_REQUEST);
        fill(request.as_ptr(), parameters.as_mut_ptr());
        let create = both.game.function::<unsafe extern "win64" fn(*mut u128, *const u128)>(CREATE_RAY);
        create(ray.as_mut_ptr(), parameters.as_ptr());
        let is_complete = both.game.function::<Smooth>(SMOOTH)(
            pathing,
            request.as_ptr(),
            solution.as_mut_ptr(),
            ray.as_ptr(),
            &start,
            &goal,
            &mut all_narrow,
            triangles,
            edges,
        );
        let solution = GameForm { address: solution.as_ptr().expose_provenance() };
        (is_complete, solution.array::<GamePoint>(0x90))
    };
    GameLine { is_complete, points, narrow: all_narrow.read() }
}

fn bits(position: impl Into<[f32; 3]>) -> [u32; 3] {
    // 0 and -0 are the same place.
    position.into().map(|value| (value + 0.0).to_bits())
}

fn same_edges(both: &Both, ours: &[EdgeAt], theirs: &[GameEdge]) -> bool {
    let ours = ours.iter().map(|&edge| both.edge_to_game(edge));
    ours.map(|edge| (edge.at.mesh, edge.at.triangle, edge.edge))
        .eq(theirs.iter().map(|edge| (edge.at.mesh, edge.at.triangle, edge.edge)))
}

fn same_route(both: &Both, ours: &Route, is_complete: bool, [triangles, edges]: &[List; 2]) -> bool {
    let of = |place: &GameLocation| (place.at.mesh, place.at.triangle, bits(place.position));
    let ours_in_game = ours.triangles.iter().map(|&place| of(&both.to_game(place)));
    ours.is_complete == is_complete
        && ours_in_game.eq(triangles.read::<GameLocation>().iter().map(of))
        && same_edges(both, &ours.edges, &edges.read::<GameEdge>())
}

fn same_footing(both: &Both, ours: &PathPoint, theirs: &GamePoint) -> bool {
    match ours.footing {
        Footing::Triangle(at) => both.info(at.mesh()) == theirs.info && at.triangle() == theirs.triangle,
        Footing::Mesh(mesh) => both.infos.unwrap()[&mesh.id.0] == theirs.info && theirs.triangle == u16::MAX,
        Footing::Unknown => theirs.info == 0 && theirs.triangle == u16::MAX,
    }
}

/// Whether two lines are the same to the last bit.
fn same_line(both: &Both, ours: &Line, theirs: &GameLine, narrow_before: usize) -> bool {
    /// A flag of places in the original.
    const IN_WATER: u8 = 0x10;
    let is_same = |(ours, theirs): (&PathPoint, &GamePoint)| {
        same_footing(both, ours, theirs)
            && bits(ours.position) == bits(theirs.position)
            && bits(ours.tangent) == bits(theirs.tangent)
            && ours.is_in_water == (theirs.flags[1] & IN_WATER != 0)
            && ours.action.is_some() == (theirs.action != 0)
    };
    ours.is_complete == theirs.is_complete
        && ours.points.len() == theirs.points.len()
        && ours.points.iter().zip(&theirs.points).all(is_same)
        && same_edges(both, &ours.narrow, &theirs.narrow[narrow_before..])
}

/// What was compared.
#[derive(Debug, Default)]
struct Counts {
    /// Whether there are places to avoid.
    has_hazards: bool,
    meshes: usize,
    routes: usize,
    routes_without_way: usize,
    routes_to_other_meshes: usize,
    lines: usize,
    lines_without_way: usize,
    lines_in_water: usize,
    jumps: usize,
    second_tries: usize,
}

impl Counts {
    /// Searches for ways around a mesh, from it and to it or to one close to it. Lines take the original up to seconds if
    /// there are many edges, so most longer ones are left out.
    fn compare(&mut self, both: &Both, pairs: usize, random: &mut Random) {
        const MOST_EDGES: usize = 30;
        const MOST_EDGES_OF_SOME: usize = 60;
        self.meshes += 1;
        for _ in 0..pairs {
            let mut wish = Wish::any(both, random);
            if self.has_hazards {
                wish.add_hazards(both, random);
            }
            let most = if random.below(80) == 0 { MOST_EDGES_OF_SOME } else { MOST_EDGES };
            let request = wish.request(&both.game);
            let narrow = self.compare_one(both, &wish, &request, &[], most);
            // The original tries again and avoids the edges that were too narrow.
            if !narrow.is_empty() {
                self.second_tries += 1;
                self.compare_one(both, &wish, &request, &narrow, most);
            }
        }
    }

    /// Gives the edges that are too narrow.
    fn compare_one(
        &mut self,
        both: &Both,
        wish: &Wish,
        request: &[u128],
        narrow: &[EdgeAt],
        most_edges: usize,
    ) -> Vec<EdgeAt> {
        let search = wish.search(both, narrow);
        let narrow: Vec<_> = narrow.iter().map(|&edge| both.edge_to_game(edge)).collect();
        let route = search.triangles(&wish.starts, wish.goal.place);
        let (is_complete, theirs) = game_triangles(both, wish, request, &narrow);
        let about = || format!("{:?} from {:?} to {:?}", wish.walker, wish.starts, wish.goal);
        assert!(same_route(both, &route, is_complete, &theirs), "another route for {}", about());
        self.routes += 1;
        self.routes_without_way += usize::from(!is_complete);
        let mesh = |place: &Location| place.at.mesh();
        self.routes_to_other_meshes +=
            usize::from(route.triangles.first().map(mesh) != route.triangles.last().map(mesh));
        if route.edges.len() > most_edges {
            return Vec::new();
        }

        let line = search.line(&route, route.triangles[0].position, wish.goal);
        let theirs = game_line(both, wish, request, &theirs, &narrow);
        assert!(same_line(both, &line, &theirs, narrow.len()), "another line for {}", about());
        self.lines += 1;
        self.lines_without_way += usize::from(!line.is_complete);
        self.lines_in_water += usize::from(line.points.iter().any(|point| point.is_in_water));
        self.jumps += line.points.iter().filter(|point| point.action.is_some()).count();
        line.narrow
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn ways_are_the_same() {
    let (mut random, mut counts) = (Random::new(1), Counts::default());
    for seed in some_places(200) {
        let mut both = Both::new(game());
        both.load_around(seed, 6);
        if !both.places.is_empty() {
            counts.compare(&both, 42, &mut random);
        }
    }
    println!("{counts:?}");
    assert!(counts.meshes >= 30 && counts.lines >= 1000, "{counts:?}");
    let others = [counts.routes_without_way, counts.routes_to_other_meshes, counts.lines_without_way];
    assert!(others.iter().all(|&count| count > 50), "{counts:?}");
    assert!([counts.lines_in_water, counts.jumps, counts.second_tries].iter().all(|&count| count > 0), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn settings_change_ways_in_the_same_way() {
    let (mut random, mut counts) = (Random::new(2), Counts::default());
    for &seed in records().keys().step_by(150) {
        let mut both = Both::new(game());
        // Where the game has the value of each. Costs stay above 0, as they are for both searches.
        let settings = &mut both.settings;
        let places = [
            (&mut settings.large_radius, 0x1_438a_6a28),
            (&mut settings.preferred, 0x1_438a_6a40),
            (&mut settings.avoided, 0x1_438a_6a58),
            (&mut settings.avoided_crossing, 0x1_438a_6a70),
            (&mut settings.narrow, 0x1_438a_6a88),
            (&mut settings.longest_edge, 0x1_438a_6aa0),
            (&mut settings.water, 0x1_438a_6ab8),
            (&mut settings.water_crossing, 0x1_438a_6ad0),
            (&mut settings.patience, 0x1_438a_6b28),
            (&mut settings.obstacle_width, 0x1_438a_3330),
            (&mut settings.ground_distance, 0x1_438a_d198),
            (&mut settings.step_height, 0x1_438a_d1b0),
            (&mut settings.preferred_in_line, 0x1_438a_d448),
        ];
        for (value, place) in places {
            *value *= random.between(0.2, 3.0);
            // SAFETY: the values of the settings with the same names, which are numbers of this type.
            unsafe { *both.game.global::<f32>(place) = *value };
        }
        both.load_around(seed, 4);
        if !both.places.is_empty() {
            counts.compare(&both, 12, &mut random);
        }
    }
    println!("{counts:?}");
    // For the other tests of this program.
    let _: PathSettings = game().settings(0);
    assert!(counts.lines > 300, "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn meshes_with_the_same_last_digits_are_mixed_up_in_the_same_way() {
    let (mut random, mut counts) = (Random::new(4), Counts::default());
    for number in some_places(200) {
        let record = &records()[&number];
        let Some(mesh) = read(record) else { continue };
        let Some(neighbor) = mesh.links.iter().find_map(|link| Some(link.mesh?.id.0).filter(|&id| id != number)) else {
            continue;
        };
        let mut both = Both::new(game());
        both.load(record, neighbor ^ 0x70_0000, mesh);
        both.load_around(neighbor, 3);
        counts.compare(&both, 12, &mut random);
    }
    println!("{counts:?}");
    assert!(counts.routes_to_other_meshes > 100, "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn deleted_triangles_are_used_in_the_same_way() {
    let mut counts = Counts::default();
    for seed in some_places(600) {
        let mut random = Random::new(seed);
        let mut both = Both::new(game());
        both.deleted = 1 + random.below(20);
        both.load_around(seed, 4);
        if !both.places.is_empty() {
            counts.compare(&both, 30, &mut random);
        }
    }
    println!("{counts:?}");
    assert!(counts.lines > 100 && counts.lines_without_way > 10, "{counts:?}");
}

/// A triangle and how far its room is.
type Below = Option<(u16, f32)>;
/// A triangle, and whether the position is on it.
type Nearest = Option<(u16, bool)>;

/// What the game's `FindTriangleForLocation` and `FindClosestTriangleForLocation` find, with any of its two filters.
fn game_locations(game: &Game, mesh: usize, position: Vec3, reach: &Reach) -> (Below, Nearest) {
    const BELOW: usize = 0x1_424b_2700;
    const CLOSEST: usize = 0x1_424b_28d0;
    const TRAVERSABLE: usize = 0x1_4302_dec0;
    const IN_WATER: usize = 0x1_4302_ded8;
    const NO_TRIANGLE: u16 = 0xffff;
    /// `FindTriangleForLocationWaterFilter`, which begins like the filter without water.
    #[repr(C)]
    struct Filter {
        functions: usize,
        down: f32,
        up: f32,
        moves: u8,
        _a: u32,
        water: f32,
        floats: bool,
    }
    let moves = reach.moves.unwrap();
    let floats = moves.contains(Moves::FLOAT);
    let filter = Filter {
        functions: if reach.water.is_some() { IN_WATER } else { TRAVERSABLE },
        // The constructor of the original does the same.
        down: if floats { f32::MAX } else { reach.down },
        up: reach.up,
        moves: moves.bits(),
        _a: 0,
        water: reach.water.unwrap_or_default(),
        floats,
    };
    let position = <[f32; 3]>::from(position);
    let (mut distance, mut closest, mut is_on) = (0.0_f32, NO_TRIANGLE, false);
    type FindBelow = unsafe extern "win64" fn(usize, *const [f32; 3], *const Filter, *mut f32) -> u16;
    type FindNearest =
        unsafe extern "win64" fn(usize, *const [f32; 3], *const Filter, *mut u16, *mut bool, *mut f32) -> bool;
    // SAFETY: the signatures are those of the original.
    let (below, is_found) = unsafe {
        (
            game.function::<FindBelow>(BELOW)(mesh, &position, &filter, &mut distance),
            game.function::<FindNearest>(CLOSEST)(
                mesh,
                &position,
                &filter,
                &mut closest,
                &mut is_on,
                std::ptr::null_mut(),
            ),
        )
    };
    ((below != NO_TRIANGLE).then_some((below, distance)), is_found.then_some((closest, is_on)))
}

#[test]
#[ignore = "needs the game's executable and files"]
fn triangles_below_are_the_same() {
    let mut random = Random::new(3);
    let (mut below, mut beside, mut nothing) = (0, 0, 0);
    for &seed in records().keys().step_by(40) {
        let mut both = Both::new(game());
        both.deleted = if random.below(3) == 0 { 30 } else { 0 };
        both.load_around(seed, 1);
        let Some(&(key, place)) = both.places.first() else { continue };
        for _ in 0..60 {
            // Above, below and beside triangles, and some far away.
            let far = if random.below(5) == 0 { 3000.0 } else { 60.0 };
            let offset = Vec3::from_array(std::array::from_fn(|_| random.signed_unit())) * far;
            let position = both.any_place(key, &mut random).position + offset;
            let moves = Moves::from_bits_truncate(random.below(32) as u8);
            // Also exactly at the water, where the two sides of a comparison differ.
            let water = match random.below(4) {
                0 => Some(position.z),
                1 => Some(position.z + random.signed_unit() * 100.0),
                _ => None,
            };
            let (down, up) = (random.between(0.0, 300.0), random.between(0.0, 100.0));
            let reach = Reach { down, up, moves: Some(moves), water };

            let ours = both.meshes.triangle_below(key, position, &reach);
            let closest = both.meshes.closest_triangle(key, position, &reach);
            let theirs = game_locations(&both.game, place, position, &reach);

            let ours = ours.map(|(at, distance)| (at.triangle(), distance));
            assert_eq!(
                (ours, closest.map(|Closest { at, is_on }| (at.triangle(), is_on))),
                theirs,
                "{position} {reach:?}"
            );
            below += usize::from(ours.is_some());
            beside += usize::from(theirs.1.is_some_and(|(_, is_on)| !is_on));
            nothing += usize::from(theirs.1.is_none());
        }
    }
    println!("{below} on triangles, {beside} beside them, {nothing} at none");
    assert!([below, beside, nothing].iter().all(|&count| count > 500));
}

#[test]
#[ignore = "needs the game's files"]
fn all_meshes_can_be_used() {
    let mut meshes = Meshes::default();
    let mut surfaces = Surface::empty();
    for record in records().values() {
        let Some(mesh) = read(record) else { continue };
        surfaces |= mesh.triangles.iter().map(|triangle| Surface::from_bits(triangle.traversal).unwrap()).collect();
        meshes.insert(Link::new(FormId(record.id)), mesh).unwrap();
    }
    println!("{surfaces:?}");
}
