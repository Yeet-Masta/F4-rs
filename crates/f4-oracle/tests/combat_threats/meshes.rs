//! Meshes of the game's own plugin, loaded here and in the game.

use std::{
    collections::{BTreeMap, HashSet},
    ffi::c_void,
    fs,
    sync::{Arc, LazyLock, Mutex, PoisonError},
};

use f4_ai::combat::questions::ground::Floor;
use f4_core::random::Random;
use f4_formats::plugin::{self, Item, Items, Record};
use f4_forms::{
    Form, FormType, Link,
    form::FormId,
    load_order::{Plugin, Slot},
    navigation::Navigation,
    navmesh::NavMesh,
    record::Origin,
};
use f4_navigation::{Location, MeshKey, Meshes, Moves, Reach, TriangleAt};
use f4_oracle::{data, game::Game, records::GameForm};
use glam::Vec3;

use super::world::at;

/// The records of all meshes of cells in the main plugin, by their numbers.
pub fn records() -> &'static BTreeMap<u32, Record<'static>> {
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
        let contents: &'static [u8] = fs::read(data::folder().join("Fallout4.esm")).unwrap().leak();
        let mut found = BTreeMap::new();
        visit(plugin::read(contents).unwrap().1, &mut found);
        found
    });
    &RECORDS
}

fn read(record: &Record<'_>) -> Option<Arc<NavMesh>> {
    let plugin =
        Plugin { name: String::new(), header: plugin::Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let (form, _) = Form::<Navigation>::read(record, Origin { plugin: &plugin, texts: None }, None).unwrap();
    if form.is_deleted() { None } else { form.data.mesh.map(Arc::from) }
}

/// Where the game has a mesh in its form, the description of a mesh in that, and the mesh in its description.
const MESH: usize = 0x28;
const INFO: usize = 0x1e8;
const MESH_OF_INFO: usize = 0x40;
const NO_TRIANGLE: u16 = 0xffff;

/// The meshes that stand-ins look at.
static LOADED: Mutex<Option<Ground>> = Mutex::new(None);

/// What both programs walk on.
#[derive(Clone, Default)]
pub struct Ground {
    /// The meshes here.
    pub meshes: Arc<Meshes>,
    /// Each of them, the number of its record, and its address in the game.
    places: Vec<(MeshKey, u32, usize)>,
}

/// How high the water is somewhere: near the ground there, sometimes above it and sometimes below.
fn water_height(place: Vec3) -> f32 {
    place.z + 30.0 * (place.x * 0.1).fract()
}

/// Whether somebody can cross an edge to a triangle: most of them.
pub fn can_cross(triangle: u16, edge: usize) -> bool {
    !(usize::from(triangle) * 3 + edge).is_multiple_of(11)
}

impl Ground {
    /// Loads a mesh and some of those to which it leads. Without any that are there, this is nothing.
    pub fn load(game: &mut Game, number: u32, most: usize) -> Option<Self> {
        let (mut meshes, mut places) = (Meshes::default(), Vec::new());
        let (mut waiting, mut seen) = (vec![number], HashSet::from([number]));
        while let Some(number) = waiting.pop()
            && places.len() < most
        {
            let Some(record) = records().get(&number) else { continue };
            let Some(mesh) = read(record) else { continue };
            let links = mesh.links.iter().filter_map(|link| Some(link.mesh?.id.0));
            waiting.extend(links.filter(|link| seen.insert(*link)));
            let key = meshes.insert(Link::new(FormId(number)), mesh).unwrap();
            places.push((key, number, record));
        }
        let places: Vec<_> =
            places.into_iter().map(|(key, number, record)| (key, number, load_in_game(game, number, record))).collect();
        if places.is_empty() {
            return None;
        }
        let ground = Self { meshes: Arc::new(meshes), places };
        *LOADED.lock().unwrap_or_else(PoisonError::into_inner) = Some(ground.clone());
        Some(ground)
    }

    fn address(&self, key: MeshKey) -> usize {
        self.places.iter().find(|(other, ..)| *other == key).unwrap().2
    }

    fn key(&self, address: usize) -> MeshKey {
        self.places.iter().find(|(.., other)| *other == address).unwrap().0
    }

    /// A place as the game has it.
    pub fn to_game(&self, place: Location) -> GameLocation {
        let mut location = GameLocation::unknown(place.position);
        location.settle(self, place.at);
        location
    }

    /// An edge as the game has it.
    pub fn edge_to_game(&self, edge: f4_navigation::EdgeAt) -> GameEdge {
        let at = edge.triangle();
        GameEdge {
            mesh: self.address(at.mesh()),
            triangle: at.triangle(),
            edge: edge.edge() as i32,
            ..GameEdge::default()
        }
    }

    /// Any place on a triangle, or a little above or below.
    pub fn any_place(&self, random: &mut Random) -> Location {
        let (key, ..) = self.places[random.below(self.places.len() as u32) as usize];
        let mesh = self.meshes.get(key).unwrap();
        let triangle = random.below(mesh.triangles.len() as u32) as u16;
        let [a, b, c] =
            mesh.triangles[usize::from(triangle)].vertices.map(|vertex| Vec3::from(mesh.vertices[usize::from(vertex)]));
        let (mut first, mut second) = (random.unit(), random.unit());
        if first + second > 1.0 {
            (first, second) = (1.0 - first, 1.0 - second);
        }
        let position = a + (b - a) * first + (c - a) * second + Vec3::Z * random.signed_unit() * 10.0;
        Location { at: self.meshes.triangle_at(key, triangle).unwrap(), position }
    }
}

impl Floor for Ground {
    fn meshes(&self) -> &Meshes {
        &self.meshes
    }

    fn triangle_at(&self, position: Vec3, reach: &Reach) -> Option<TriangleAt> {
        let found = self.places.iter().filter_map(|(key, ..)| self.meshes.triangle_below(*key, position, reach));
        found.min_by(|(_, first), (_, second)| first.total_cmp(second)).map(|(at, _)| at)
    }

    fn water_height(&self, place: Vec3) -> f32 {
        water_height(place)
    }
}

/// Loads a mesh in the game, and gives its address.
fn load_in_game(game: &mut Game, number: u32, record: &Record<'_>) -> usize {
    let data = record.data().unwrap();
    // Without a map of all meshes, each stands for itself.
    // SAFETY: the signature is that of `TESDataHandler::GetNavMeshInfoMap`.
    let GameForm { address } = unsafe {
        game.with_replaced(0x1_400f_de70, no_map as *const c_void, |game| {
            game.load_form(Navigation::TAG, record.version, &data)
        })
    };
    let place = address + MESH;
    let info = vec![0_usize; 0x60 / 8].leak();
    info[0] = number as usize;
    info[MESH_OF_INFO / 8] = place;
    /// Where a mesh counts those that use it. Without any, the game frees it.
    const USERS: usize = 8;
    // SAFETY: a form has its number there, and a mesh its description.
    unsafe {
        *game.global::<u32>(place + USERS) = 1;
        *game.global::<u32>(address + 0x14) = number;
        *game.global::<usize>(place + INFO) = info.as_ptr().expose_provenance();
    }
    place
}

extern "win64" fn no_map(_: *mut c_void) -> usize {
    0
}

/// `BSPathingLocation`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameLocation {
    pub position: [f32; 3],
    _a: u32,
    info: usize,
    infos: usize,
    cell: usize,
    triangle: u16,
    flags: [u8; 2],
    _b: u32,
}

/// `BSFastNavmeshEdgeHandle`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct GameEdge {
    mesh: usize,
    triangle: u16,
    _a: [u16; 3],
    edge: i32,
    _b: u32,
}

const _: () = {
    assert!(size_of::<GameLocation>() == 0x30);
    assert!(size_of::<GameEdge>() == 0x18);
};

impl GameLocation {
    /// A place of which nobody knows yet where on a mesh it is.
    pub fn unknown(position: Vec3) -> Self {
        let position = position.to_array();
        Self { position, _a: 0, info: 0, infos: 0, cell: 0, triangle: NO_TRIANGLE, flags: [0; 2], _b: 0 }
    }

    fn settle(&mut self, ground: &Ground, at: TriangleAt) {
        // SAFETY: a mesh has its description there.
        self.info = unsafe { super::world::at(ground.address(at.mesh()), INFO) };
        self.triangle = at.triangle();
    }

    /// The same place here.
    pub fn place(&self, ground: &Ground) -> Option<Location> {
        if self.info == 0 || self.triangle == NO_TRIANGLE {
            return None;
        }
        // SAFETY: a description has its mesh there.
        let key = ground.key(unsafe { at(self.info, MESH_OF_INFO) });
        let at = ground.meshes.triangle_at(key, self.triangle).unwrap();
        Some(Location { at, position: self.position.into() })
    }
}

/// `BSPathingLocation::ResolveNavMeshInfo`, with the meshes of the test only. The real one is compared elsewhere.
unsafe extern "win64" fn resolve(location: *mut GameLocation, filter: usize) -> bool {
    /// The class of filters that look at what somebody can do.
    const TRAVERSABLE: usize = 0x1_4302_dec0;
    // SAFETY: the game gives a place and a filter. The usual one is an offset in an object that is not there.
    let (location, reach) = unsafe {
        let reach = if filter > 0x1000 && at::<usize>(filter, 0) == TRAVERSABLE {
            let moves = Moves::from_bits(at(filter, 0x10));
            Reach { down: at(filter, 8), up: at(filter, 0xc), moves, water: None }
        } else {
            Reach::USUAL
        };
        (&mut *location, reach)
    };
    let ground = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let ground = ground.as_ref().unwrap();
    if location.info == 0
        && let Some(at) = ground.triangle_at(location.position.into(), &reach)
    {
        location.settle(ground, at);
    }
    location.info != 0
}

unsafe extern "win64" fn resolve_usual(location: *mut GameLocation) -> bool {
    // SAFETY: as above.
    unsafe { resolve(location, 0) }
}

/// `BSPathingLocation::SetupData` would look close to another place first. Here, all places are looked for.
extern "win64" fn leave_unknown() {}

unsafe extern "win64" fn place_of_actor(_: usize, location: *mut GameLocation, actor: usize) -> *mut GameLocation {
    // SAFETY: somebody of the test, and room for the result.
    unsafe { location.write(GameLocation::unknown(Vec3::from_array(at(actor, 0xd0)))) };
    location
}

unsafe extern "win64" fn place_near(
    _: usize,
    location: *mut GameLocation,
    place: *const [f32; 3],
) -> *mut GameLocation {
    // SAFETY: as above.
    unsafe { location.write(GameLocation::unknown(place.read().into())) };
    location
}

unsafe extern "win64" fn water(_: usize, place: *const [f32; 3]) -> f32 {
    // SAFETY: as above.
    water_height(unsafe { place.read() }.into())
}

unsafe extern "win64" fn crosses(_: usize, _: *const GameEdge, behind: *const GameEdge) -> bool {
    // SAFETY: as above.
    let GameEdge { triangle, edge, .. } = unsafe { behind.read() };
    can_cross(triangle, edge as usize)
}

/// `BSNavmeshInfoMap::GetNavmeshInfo`, which the game asks for meshes beside others.
extern "win64" fn find(_: usize, number: u32) -> usize {
    let ground = LOADED.lock().unwrap_or_else(PoisonError::into_inner);
    let found = ground.as_ref().unwrap().places.iter().find(|(_, other, _)| *other == number);
    // SAFETY: a mesh has its description there.
    found.map_or(0, |(.., mesh)| unsafe { at(*mesh, INFO) })
}

/// What stands in for the parts of the game that find meshes.
pub const STAND_INS: [(usize, *const c_void); 8] = [
    (0x1_400f_de70, no_map as *const c_void),
    (0x1_4248_9ab0, resolve as *const c_void),
    (0x1_4248_9a90, resolve_usual as *const c_void),
    (0x1_4248_b3f0, leave_unknown as *const c_void),
    (0x1_4076_8570, place_of_actor as *const c_void),
    (0x1_4076_8700, place_near as *const c_void),
    (0x1_400f_ae30, water as *const c_void),
    (0x1_411e_c800, crosses as *const c_void),
];

/// Runs `action` while the game has a map of meshes that knows those of the test.
pub fn with_map<R>(game: &Game, action: impl FnOnce() -> R) -> R {
    /// Where the game has its only map of all meshes.
    const MAP: usize = 0x1_45a0_5f90;
    let functions: [usize; 3] = [0, 0, find as *const () as usize];
    let object = functions.as_ptr().expose_provenance();
    let map = game.global::<usize>(MAP);
    // SAFETY: a pointer in the image, which is put back before the map is gone.
    unsafe {
        let before = map.replace((&raw const object).expose_provenance());
        let result = action();
        map.write(before);
        result
    }
}
