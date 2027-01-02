//! Meshes of the game's own plugin, loaded here and in the game.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    fs,
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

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
use f4_navigation::{Location, MeshKey, Meshes, PathSettings, Presence, Surface};
use f4_oracle::{data, game::Game, records::GameForm};
use glam::Vec3;

use crate::{
    INFO, MESH, MESH_OF_INFO, PLUGIN,
    world::{Maps, World, cell_of, door, show_meshes},
};

/// The records of all meshes of cells, by their numbers.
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
        let contents: &'static [u8] = fs::read(data::folder().join(PLUGIN)).unwrap().leak();
        let mut found = BTreeMap::new();
        visit(plugin::read(contents).unwrap().1, &mut found);
        found
    });
    &RECORDS
}

/// Where the game has all meshes that are loaded, in the order of the port.
pub static LOADED: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Reads a mesh, if it has not been deleted.
fn read(record: &Record<'_>) -> Option<Arc<NavMesh>> {
    let plugin =
        Plugin { name: String::new(), header: plugin::Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let (form, _) = Form::<Navigation>::read(record, Origin { plugin: &plugin, texts: None }, None).unwrap();
    if form.is_deleted() { None } else { form.data.mesh.map(Arc::from) }
}

/// Meshes that are loaded here and in the game, and the map of all.
pub struct Ground {
    pub game: MutexGuard<'static, Game>,
    pub maps: Maps,
    pub world: World,
    pub meshes: Meshes,
    pub settings: PathSettings,
    /// The meshes, and where the game has each.
    places: Vec<(MeshKey, usize)>,
    by_place: HashMap<usize, MeshKey>,
}

impl Ground {
    /// Loads a mesh and some of those to which it leads. Gives nothing if it is not there.
    pub fn load(mut game: MutexGuard<'static, Game>, number: u32, most: usize, random: &mut Random) -> Option<Self> {
        let maps = Maps::new(&mut game);
        let settings = game.settings(0);
        let (meshes, world) = (Meshes::default(), World::default());
        let mut ground = Self { game, maps, world, meshes, settings, places: Vec::new(), by_place: HashMap::new() };
        let (mut waiting, mut seen) = (vec![number], HashSet::from([number]));
        while let Some(number) = waiting.pop()
            && ground.places.len() < most
        {
            let Some(record) = records().get(&number) else { continue };
            let Some(mesh) = read(record).filter(|_| ground.maps.infos.contains_key(&number)) else { continue };
            let links = mesh.links.iter().filter_map(|link| Some(link.mesh?.id.0));
            waiting.extend(links.filter(|&link| seen.insert(link)));
            ground.add(record, number, mesh);
        }
        if ground.places.is_empty() {
            return None;
        }
        let all: Vec<_> = ground.places.iter().map(|&(_, place)| place).collect();
        LOADED.lock().unwrap_or_else(PoisonError::into_inner).clone_from(&all);
        show_meshes(all);
        let presence: HashMap<_, _> = (ground.places.iter())
            .filter_map(|&(key, _)| {
                let place = ground.maps.map.info(Link::new(FormId(ground.number(key))))?.place?;
                let presence = if random.below(8) == 0 { Presence::Loaded } else { Presence::Attached };
                Some((cell_of(place), presence))
            })
            .collect();
        ground.world = ground.maps.show(presence);
        Some(ground)
    }

    /// Loads a mesh in both programs, and closes a door on some of its triangles. The files have none that are closed.
    fn add(&mut self, record: &Record<'_>, number: u32, mut mesh: Arc<NavMesh>) {
        /// How many triangles there are for each with a door.
        const DOORS: usize = 40;
        /// How many there are for each in which one can dig, and how that is marked. In the files no one is.
        const SOFT: usize = 17;
        const IS_SOFT: u32 = 1 << 6;
        /// Where a mesh has the address of its triangles, their size, and where each has its flags and its surface.
        const TRIANGLES: usize = 0x28;
        const TRIANGLE_SIZE: usize = 0x18;
        const FLAGS: usize = 0x10;
        const SURFACE: usize = 0x14;
        /// Where it has the list of closed doors, each with its triangle, and where it counts its users.
        const CLOSED_DOORS: usize = 0x70;
        const USERS: usize = 8;
        let triangles = &mut Arc::get_mut(&mut mesh).unwrap().triangles;
        let doors: Vec<_> = (0..triangles.len()).skip(DOORS / 2).step_by(DOORS).collect();
        for &door in &doors {
            triangles[door].traversal |= Surface::CLOSED_DOOR.bits();
        }
        let soft: Vec<_> = (0..triangles.len()).skip(number as usize % SOFT).step_by(SOFT).collect();
        for &triangle in &soft {
            triangles[triangle].flags |= IS_SOFT;
        }
        let key = self.meshes.insert(Link::new(FormId(number)), mesh).unwrap();
        let mut list = Vec::new();
        for &triangle in &doors {
            let at = self.meshes.triangle_at(key, triangle as u16).unwrap();
            // One in three has no door that one could ask for.
            if !triangle.is_multiple_of(3) {
                self.meshes.close_door(Link::new(FormId(triangle as u32)), [at]);
                list.push([door(triangle as u32), triangle]);
            }
        }
        let data = record.data().unwrap();
        let GameForm { address } = self.game.load_form(Navigation::TAG, record.version, &data);
        let (place, info) = (address + MESH, self.maps.infos[&number]);
        // SAFETY: a form has its number there, and a mesh its description and its lists.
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
            for triangle in soft {
                *self.game.global::<u32>(triangles + triangle * TRIANGLE_SIZE + FLAGS) |= IS_SOFT;
            }
        }
        self.places.push((key, place));
        self.by_place.insert(place, key);
    }

    /// The number of a mesh.
    pub fn number(&self, key: MeshKey) -> u32 {
        let (_, place) = self.places.iter().find(|(other, _)| *other == key).unwrap();
        // SAFETY: each mesh that is loaded has a description.
        Maps::id(unsafe { *self.game.global::<usize>(place + INFO) })
    }

    /// The mesh that the game has at an address.
    pub fn key(&self, address: usize) -> Option<MeshKey> {
        self.by_place.get(&address).copied()
    }

    /// Where the game has a mesh.
    #[expect(clippy::allow_attributes, reason = "only some of the programs that share this file ask for it")]
    #[allow(dead_code, reason = "as above")]
    pub fn address(&self, key: MeshKey) -> usize {
        self.places.iter().find(|(other, _)| *other == key).unwrap().1
    }

    /// Any place on a triangle, or a little above or below.
    pub fn any_place(&self, random: &mut Random) -> Location {
        let (key, _) = self.places[random.below(self.places.len() as u32) as usize];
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

impl Drop for Ground {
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
