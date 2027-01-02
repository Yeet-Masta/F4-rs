//! Our side: the same things in our engine.

use std::{
    collections::HashMap,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::Relaxed},
    },
};

use f4_core::maths::{AngleOrder, Transform, rotation::from_angles};
use f4_formats::{
    archive::Archive,
    nif::{Block as MeshBlock, Nif},
};
use f4_gameplay::settlement::{
    placement::{ClearLimits, KeepsClear},
    placing::{self, Block, Kind, Member, Neighbor, Soil, Surroundings, Traits, View},
    snapping::Point,
};
use f4_oracle::data;
use f4_physics::{
    BodyKey, Bounds, Engine, Filter, Layers, METER, Physics,
    engine::{Space, Start},
};
use f4_scene::collision;
use f4_world::body::{Blueprint, Bodies, Leader};
use glam::Vec3;

use crate::stage::{Area, is_seen};

/// A type of form on which nothing stands: a thing that can be carried.
pub const MISSING: u8 = 0x23;

/// Something of the owner.
#[derive(Clone, Debug)]
pub struct Description {
    pub name: String,
    pub file: Vec<u8>,
    pub kind: Kind,
    pub traits: Traits,
    pub bounds: Bounds,
    /// A ball around all of it: its middle and its radius.
    pub ball: (Vec3, f32),
    blueprint: Blueprint,
    points: Vec<Named>,
    renamed: Option<(usize, String)>,
    /// Whether it has the keyword of things that keep room around them.
    pub is_clear: bool,
    /// What it is made of, as it stands at the origin.
    pub blocks: Vec<Block>,
}

/// A point of a mesh.
#[derive(Clone, Debug)]
struct Named {
    node: String,
    name: String,
    place: Vec3,
    rotation: glam::Quat,
}

/// Reads meshes of the base game.
pub fn load(paths: &[&str]) -> Vec<Description> {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let is = |entry: &f4_formats::archive::Entry, path: &str| {
        let own = data::path_of(entry).replace('/', "\\");
        own.len() == path.len() + 7 && own[7..].eq_ignore_ascii_case(path)
    };
    let find = |path: &&str| {
        let entry = archive.entries().iter().find(|entry| is(entry, path)).unwrap_or_else(|| panic!("no {path}"));
        Description::new(path, archive.read(entry).unwrap())
    };
    paths.iter().map(find).collect()
}

impl Description {
    pub fn new(name: &str, file: Vec<u8>) -> Self {
        let mesh = Nif::read(&file).unwrap();
        let blueprint = collision::blueprint(&mesh).unwrap();
        let points = mesh.blocks.iter().filter_map(|block| match block {
            MeshBlock::BSConnectPointParents(points) => Some(&points.points),
            _ => None,
        });
        let named = |point: &f4_formats::nif::object::ConnectPoint| Named {
            node: point.parent.0.to_string(),
            name: point.name.0.to_string(),
            place: point.translation,
            rotation: point.rotation,
        };
        let points = points.flatten().map(named).collect();
        let blocks = blocks(&blueprint);
        let bounds = blocks.iter().map(bounds_of).fold(Bounds::EMPTY, Bounds::with);
        let ball = (bounds.center(), bounds.half_size().length());
        let traits = Traits::default();
        let kind = Kind::Solid { is_stackable: true };
        Self {
            name: name.to_owned(),
            file,
            kind,
            traits,
            bounds,
            ball,
            blueprint,
            points,
            renamed: None,
            is_clear: false,
            blocks,
        }
    }

    /// Lets it keep room around it, or not.
    pub fn set_clear(&mut self, is_clear: bool) {
        self.is_clear = is_clear;
        let size = self.bounds.min.distance(self.bounds.max);
        self.traits.clear = match (is_clear, self.kind) {
            (true, _) => ClearLimits::default().radius(KeepsClear::Marked, size),
            (false, Kind::Plant) => ClearLimits::default().radius(KeepsClear::Plant, size),
            (false, _) => 0.0,
        };
    }

    /// Makes a thing for walls of it, by calling one of its points so, or takes that back.
    pub fn set_facing(&mut self, choice: Option<u32>) {
        if let Some((index, name)) = self.renamed.take() {
            self.points[index].name = name;
        }
        if let Some(choice) = choice.filter(|_| !self.points.is_empty()) {
            let index = choice as usize % self.points.len();
            let name = std::mem::replace(&mut self.points[index].name, "P-WS-AutoPlace".to_owned());
            self.renamed = Some((index, name));
        }
    }

    /// Makes a thing of it that is no part of a building: its mesh has no points.
    pub fn remove_points(&mut self) {
        self.renamed = None;
        self.points.clear();
    }

    pub fn has_points(&self) -> bool {
        !self.points.is_empty()
    }

    /// The point that got another name than in the file.
    pub fn facing(&self) -> Option<usize> {
        self.renamed.as_ref().map(|(index, _)| *index)
    }

    pub fn points(&self) -> Vec<Point<'_>> {
        self.points
            .iter()
            .map(|Named { node, name, place, rotation }| Point { node, name, place: *place, rotation: *rotation })
            .collect()
    }

    /// What is asked about it when it is picked up.
    pub fn when_taken<'a>(&'a self, points: &'a [Point<'a>], place: Transform) -> placing::Description<'a> {
        placing::Description { traits: self.traits, place, bounds: self.bounds, points, blocks: &self.blocks }
    }
}

/// The box around a block as it is on the thing.
fn bounds_of(block: &Block) -> Bounds {
    let mut engine = empty();
    let body = f4_physics::Body { shape: Arc::clone(&block.shape), ..plain() };
    let system = engine.add(&f4_physics::System { bodies: vec![body], joints: Vec::new() }, &block.place);
    let body = Physics::bodies(&engine, system)[0];
    Physics::body(&engine, body).unwrap().bounds
}

fn plain() -> f4_physics::Body {
    f4_physics::Body {
        shape: Arc::new(f4_physics::Shape::block(Vec3::ONE)),
        materials: Vec::new(),
        pose: f4_physics::Pose::default(),
        motion: f4_physics::Motion::Fixed,
        mass: f4_physics::body::Mass::default(),
        shape_mass: None,
        damping: f4_physics::body::Damping::default(),
        top_speed: f4_physics::body::TopSpeed::default(),
        filter: Filter::default(),
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    }
}

fn empty() -> Engine {
    let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
    Engine::new(layers, Space { size: 2000.0 * METER, ..Space::EXTERIOR })
}

/// The shapes of a mesh in the order of its objects, where they are if the mesh is at the origin.
fn blocks(blueprint: &Blueprint) -> Vec<Block> {
    let mut engine = empty();
    let mut bodies = Bodies::new(blueprint, 1.0);
    bodies.enter(&mut engine, Start::Resting, Leader::Place, 20);
    let block = |part: usize| {
        let body = bodies.described(part)?;
        let pose = Physics::body(&engine, bodies.body(&engine, part)?)?.pose;
        let place =
            Transform { rotation: glam::Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 };
        Some(Block { shape: Arc::clone(&body.shape), place, filter: body.filter, is_own: true })
    };
    (0..bodies.parts().len()).filter_map(block).collect()
}

/// Which surfaces are dirt now. Few things have another one than the most frequent, so it is dirt in some scenes.
static DIRT: AtomicU32 = AtomicU32::new(0);

pub fn set_dirt(is_most: bool) {
    DIRT.store(if is_most { 5 } else { 6 }, Relaxed);
}

pub fn soil(surface: u32) -> Soil {
    // A few of the surfaces that the samples have, so that each case is there.
    Soil { is_dirt: surface % 7 == DIRT.load(Relaxed), is_soft: surface % 5 == 3 }
}

/// Something that stands in our world.
#[derive(Debug)]
pub struct Thing {
    pub kind: Kind,
    pub place: Transform,
    pub bounds: Bounds,
    points: Vec<Point<'static>>,
    traits: Traits,
    bodies: Bodies,
    /// Whether it can be built.
    pub is_buildable: bool,
    /// What it stands on, and goes along with.
    pub on: Option<usize>,
}

/// Our world.
pub struct Ours {
    pub engine: Engine,
    pub things: Vec<Thing>,
    owners: HashMap<BodyKey, usize>,
    pub view: View,
    pub area: Area,
}

impl Thing {
    pub fn points(&self) -> &[Point<'static>] {
        &self.points
    }

    pub fn shares_power(&self) -> bool {
        self.traits.shares_power
    }
}

impl Ours {
    pub fn new() -> Self {
        let view = View { place: Vec3::ZERO, direction: Vec3::Y, heading: 0.0, player: Vec3::ZERO, eyes: 0.0 };
        Self { engine: empty(), things: Vec::new(), owners: HashMap::new(), view, area: Area::default() }
    }

    /// Where all bodies of a thing are, in the order of its objects.
    pub fn places(&self, bodies: &Bodies) -> Vec<Transform> {
        let pose = |body: BodyKey| Physics::body(&self.engine, body).unwrap().pose;
        let place = |pose: f4_physics::Pose| Transform {
            rotation: glam::Mat3::from_quat(pose.rotation),
            translation: pose.position,
            scale: 1.0,
        };
        bodies.bodies_below(&self.engine, 0).into_iter().map(|body| place(pose(body))).collect()
    }

    /// Adds something with the group that the game gave it. Without an owner it is a joined mesh.
    pub fn add(
        &mut self,
        what: &Description,
        place: Vec3,
        angles: Vec3,
        group: u16,
        is_joined: bool,
    ) -> Vec<Transform> {
        let place = Transform { rotation: from_angles(AngleOrder::Zxy, angles), translation: place, scale: 1.0 };
        let mut bodies = Bodies::new(&what.blueprint, 1.0);
        bodies.set_place(0, place);
        bodies.enter(&mut self.engine, Start::Resting, Leader::Place, group);
        let number = self.things.len();
        for body in bodies.bodies_below(&self.engine, 0) {
            if is_joined {
                let filter = Physics::body(&self.engine, body).unwrap().filter;
                self.engine.change(body, f4_physics::Change::Filter(Filter { group: 7, ..filter }));
            } else {
                self.owners.insert(body, number);
            }
        }
        // The names of points stay for as long as the test.
        let points = what.points().into_iter().map(|point| Point {
            node: String::leak(point.node.to_owned()),
            name: String::leak(point.name.to_owned()),
            ..point
        });
        let places = self.places(&bodies);
        self.things.push(Thing {
            kind: what.kind,
            place,
            bounds: what.bounds,
            points: points.collect(),
            traits: what.traits,
            bodies,
            is_buildable: false,
            on: None,
        });
        places
    }

    /// Takes the bodies of something out of the world.
    pub fn lift(&mut self, thing: usize) {
        self.things[thing].bodies.leave(&mut self.engine);
    }

    /// What is asked about a thing that could be moved with others.
    pub fn member(&self, number: usize) -> Option<Member<usize>> {
        let thing = self.things.get(number)?;
        let bodies = thing.bodies.bodies_below(&self.engine, 0);
        Some(Member {
            place: thing.place,
            bounds: thing.bounds,
            boxes: bodies.into_iter().filter_map(|body| Some(Physics::body(&self.engine, body)?.bounds)).collect(),
            carries: (0..self.things.len()).filter(|&other| self.things[other].on == Some(number)).collect(),
            comes_along: thing.is_buildable,
            can_come: thing.is_buildable && thing.on.is_none(),
        })
    }
}

impl Surroundings for Ours {
    type Thing = usize;

    fn physics(&self) -> &dyn Physics {
        &self.engine
    }

    fn owner(&self, body: BodyKey) -> Option<usize> {
        self.owners.get(&body).copied()
    }

    fn neighbor(&self, thing: usize) -> Option<Neighbor<'_>> {
        let Thing { kind, place, bounds, points, traits, is_buildable, .. } = self.things.get(thing)?;
        Some(Neighbor {
            kind: *kind,
            place: *place,
            bounds: *bounds,
            points,
            shares_power: traits.shares_power,
            ignores_others: false,
            is_member: true,
            is_carried: false,
            takes_along: *is_buildable && *kind != Kind::Other,
            clear: traits.clear,
        })
    }

    fn is_in_view(&self, place: Vec3) -> bool {
        is_seen(self.view.place, self.view.direction, place)
    }

    fn is_inside(&self, place: Vec3) -> bool {
        self.area.is_inside(place)
    }

    fn soil(&self, surface: u32) -> Soil {
        soil(surface)
    }

    fn water(&self, _: Vec3) -> Option<f32> {
        self.area.water
    }

    fn is_under_water(&self, place: Vec3) -> bool {
        self.area.is_under_water(place)
    }

    fn looked_at(&self) -> Option<usize> {
        None
    }
}

/// Parts of buildings, and other things that can be built, of all kinds.
pub const PARTS: [&str; 24] = [
    r"Architecture\Shacks\ShackMidFloor01Foundation.nif",
    r"Architecture\Shacks\ShackMidFloor01.nif",
    r"Architecture\Shacks\ShackBalconyFloor05.nif",
    r"Architecture\Shacks\ShackMidRoof03.nif",
    r"Architecture\Shacks\ShackMidSupports01.nif",
    r"Architecture\Shacks\ShackStairs02.nif",
    r"Architecture\Shacks\ShackBridge02.nif",
    r"Architecture\Shacks\ShackWallOuterCrnOut01b.nif",
    r"Architecture\Shacks\ShackWallOuterDbl01a.nif",
    r"Architecture\Shacks\Metal\ShackMetalWallOuterCrnIn01.nif",
    r"Architecture\Shacks\Metal\ShackMetalWallOuterCrnOut04a.nif",
    r"Architecture\Shacks\Dmg\ShackDmgWallOuterCrnOut01c.nif",
    r"SetDressing\JunkWalls\JunkWallDoor01a.nif",
    r"SetDressing\JunkWalls\JunkWallDoor01.nif",
    r"SetDressing\FencesGrates\DeerFence_Post01.nif",
    r"SetDressing\FencesGrates\DeerFence_Long01.nif",
    r"SetDressing\FencesGrates\DeerFence_Corner01.nif",
    r"SetDressing\FencesGrates\PicketFence\PicketFenceB_Long01.nif",
    r"SetDressing\FencesGrates\PicketFence\PicketFenceB_Gate01.nif",
    r"SetDressing\Power\WorkshopPowerCounter01.nif",
    r"SetDressing\Workshop\WorkshopLightbox01.nif",
    r"SetDressing\Doors\Workshop_BldWoodPDoor02.nif",
    r"SetDressing\Doors\Workshop_SteamTMetalDoor01.nif",
    r"SetDressing\Diner\DinerIntBooth01.nif",
];
