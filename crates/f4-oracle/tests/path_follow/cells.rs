//! Paths on the meshes of the game's own cells.

use std::{
    collections::{BTreeMap, HashSet},
    fs,
    sync::{Arc, LazyLock},
};

use f4_core::{maths::Sphere, random::Random};
use f4_formats::plugin::{self, Item, Items, Record};
use f4_forms::{
    Any, Form, FormType, Link,
    form::FormId,
    load_order::{Plugin, Slot},
    navigation::{Navigation, NavigationMap},
    navmesh::{NavMesh, Place},
    record::Origin,
};
use f4_navigation::{
    Allowance, Destination, Gateway, Map, MeshKey, Meshes, Outcome, Passage, Path, PathBuilder, PathSettings, Presence,
    Request, Start, Surroundings, Walker,
};
use f4_oracle::data;
use glam::Vec3;

/// The main plugin of the game. Others could differ from one owner to the next.
const PLUGIN: &str = "Fallout4.esm";

fn read<T: FormType>(record: &Record<'_>) -> Option<T> {
    let plugin =
        Plugin { name: String::new(), header: plugin::Header::default(), slot: Slot::Normal(0), masters: Vec::new() };
    let (form, _) = Form::<T>::read(record, Origin { plugin: &plugin, texts: None }, None).unwrap();
    (!form.is_deleted()).then_some(form.data)
}

/// The map of all meshes in the plugin, and the records of the meshes.
struct Contents {
    map: Map,
    meshes: BTreeMap<u32, Record<'static>>,
}

static CONTENTS: LazyLock<Contents> = LazyLock::new(|| {
    fn visit(items: Items<'static>, found: &mut Contents) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == Navigation::TAG => {
                    found.meshes.insert(record.id, record);
                }
                Item::Record(record) if record.tag == NavigationMap::TAG => {
                    found.map = Map::new(read(&record).unwrap());
                }
                Item::Record(_) => {}
                Item::Group(group) => visit(group.items, found),
            }
        }
    }
    let contents: &'static [u8] = fs::read(data::folder().join(PLUGIN)).unwrap().leak();
    let mut found = Contents { map: Map::default(), meshes: BTreeMap::new() };
    visit(plugin::read(contents).unwrap().1, &mut found);
    found
});

/// The cells with the meshes that are loaded. No door leads out of them, and all others are open.
#[derive(Debug)]
struct Cells(Vec<Place>);

impl Surroundings for Cells {
    fn presence(&self, place: Place) -> Presence {
        if self.0.contains(&place) { Presence::Attached } else { Presence::Away }
    }

    fn gateway(&self, _: Link<Any>) -> Option<Gateway> {
        None
    }

    fn passage(&self, _: Link<Any>) -> Passage {
        Passage::Open
    }

    fn obstacles(&self, _: Link<Navigation>) -> Vec<Sphere> {
        Vec::new()
    }

    fn water_height(&self, _: Vec3, _: Place) -> f32 {
        f32::MIN
    }
}

/// Loads a mesh and some of those to which it leads.
fn load_around(number: u32, most: usize) -> Vec<(u32, Arc<NavMesh>)> {
    let (mut waiting, mut seen, mut found) = (vec![number], HashSet::from([number]), Vec::new());
    while let Some(number) = waiting.pop()
        && found.len() < most
    {
        let Some(mesh) = CONTENTS.meshes.get(&number).and_then(read::<Navigation>).and_then(|form| form.mesh) else {
            continue;
        };
        let links = mesh.links.iter().filter_map(|link| Some(link.mesh?.id.0));
        waiting.extend(links.filter(|&link| seen.insert(link)));
        found.push((number, Arc::from(mesh)));
    }
    found
}

/// Paths between places around some meshes, which are evenly spread over the plugin.
pub fn paths(meshes: usize, paths_around_each: usize) -> Vec<Path> {
    /// How many meshes are loaded at once.
    const LOADED: usize = 6;
    let numbers: Vec<u32> = CONTENTS.meshes.keys().copied().collect();
    let settings = PathSettings::default();
    let mut found = Vec::new();
    for &number in numbers.iter().step_by(numbers.len().div_ceil(meshes)) {
        let mut random = Random::new(number);
        let mut loaded = Meshes::default();
        let mut places: Vec<(MeshKey, Place)> = Vec::new();
        for (number, mesh) in load_around(number, LOADED) {
            let Some(place) = CONTENTS.map.info(Link::new(FormId(number))).and_then(|info| info.place) else {
                continue;
            };
            places.extend(loaded.insert(Link::new(FormId(number)), mesh).ok().map(|key| (key, place)));
        }
        if places.is_empty() {
            continue;
        }
        let surroundings = Cells(places.iter().map(|(_, place)| *place).collect());
        let any_place = |random: &mut Random| {
            let (key, place) = places[random.below(places.len() as u32) as usize];
            let triangle = random.below(loaded.get(key).unwrap().triangles.len() as u32) as u16;
            (loaded.center(loaded.triangle_at(key, triangle).unwrap()), place)
        };
        for _ in 0..paths_around_each {
            let [(start, near), (goal, there)] = [any_place(&mut random), any_place(&mut random)];
            let start = Start { position: start, place: near, heading: None };
            let request = Request {
                allowance: Allowance::INCOMPLETE | Allowance::GAPS,
                ..Request::new(start, Destination::new(goal, there))
            };
            let walker = Walker { radius: [20.0, 35.0, 60.0][random.below(3) as usize], ..Walker::default() };
            let builder = PathBuilder {
                map: &CONTENTS.map,
                meshes: &loaded,
                surroundings: &surroundings,
                settings: &settings,
                walker: &walker,
            };
            let path = builder.build(&request);
            if path.outcome != Outcome::Nowhere && path.points.len() > 1 {
                found.push(path);
            }
        }
    }
    found
}
