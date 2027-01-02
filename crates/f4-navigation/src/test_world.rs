//! A small world around the meshes of tests.

use std::collections::HashMap;

use f4_core::maths::Sphere;
use f4_forms::{
    Any, Link,
    form::FormId,
    navigation::{MeshInfo, Navigation, NavigationMap},
    navmesh::Place,
};
use glam::Vec3;

use crate::{Gateway, Map, Passage, Presence, Surroundings};

/// The cell outside where everything is, if it is not said otherwise.
pub(crate) fn outside() -> Place {
    Place::World { world: Link::new(FormId(0x3c)), x: 0, y: 0 }
}

/// A cell inside.
pub(crate) fn inside() -> Place {
    Place::Cell(Some(Link::new(FormId(0x900))))
}

pub(crate) fn mesh(number: u32) -> Link<Navigation> {
    Link::new(FormId(number))
}

pub(crate) fn door(number: u32) -> Link<Any> {
    Link::new(FormId(number))
}

/// Doors, locks and things. Outside is attached, and all else is away.
#[derive(Debug, Default)]
pub(crate) struct TestWorld {
    pub(crate) gateways: HashMap<u32, Gateway>,
    pub(crate) locks: HashMap<u32, Passage>,
    pub(crate) things: HashMap<u32, Vec<Sphere>>,
}

impl TestWorld {
    /// Puts a door outside at one position, and the other side of it inside at another one.
    pub(crate) fn with_door(mut self, [outer, inner]: [u32; 2], entrance: Vec3, exit: Vec3) -> Self {
        let gateway =
            |here, there, place, other| Gateway { here, there, place, other_door: door(other), is_expensive: false };
        self.gateways.insert(outer, gateway(entrance, exit, inside(), inner));
        self.gateways.insert(inner, gateway(exit, entrance, outside(), outer));
        self
    }
}

impl Surroundings for TestWorld {
    fn presence(&self, place: Place) -> Presence {
        if place == outside() { Presence::Attached } else { Presence::Away }
    }

    fn gateway(&self, door: Link<Any>) -> Option<Gateway> {
        self.gateways.get(&door.id.0).copied()
    }

    fn passage(&self, door: Link<Any>) -> Passage {
        self.locks.get(&door.id.0).copied().unwrap_or(Passage::Open)
    }

    fn obstacles(&self, mesh: Link<Navigation>) -> Vec<Sphere> {
        self.things.get(&mesh.id.0).cloned().unwrap_or_default()
    }

    fn water_height(&self, _: Vec3, _: Place) -> f32 {
        f32::MIN
    }
}

/// What is known of a mesh: its number, where it is, and the numbers of its neighbors.
pub(crate) fn info(number: u32, place: Place, x: f32, neighbors: &[u32]) -> (Link<Navigation>, MeshInfo) {
    let info = MeshInfo {
        flags: 0,
        position: [x, 50.0, 0.0],
        preferred: 0.0,
        neighbors: neighbors.iter().map(|&number| Some(mesh(number))).collect(),
        preferred_neighbors: Vec::new(),
        doors: Vec::new(),
        border: None,
        place: Some(place),
    };
    (mesh(number), info)
}

pub(crate) fn map(infos: impl IntoIterator<Item = (Link<Navigation>, MeshInfo)>) -> Map {
    Map::new(NavigationMap { meshes: infos.into_iter().collect(), ..NavigationMap::default() })
}
