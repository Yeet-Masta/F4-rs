//! The same bodies in a world of the game and in one of ours.

use std::{array, collections::BTreeSet, sync::Arc};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    archive::Archive,
    nif::{Block, Nif},
};
use f4_oracle::{data, game::Game};
use f4_physics::{
    BodyKey, Change, Engine, Event, Layers, METER, Motion, Physics, Pose, Shape, SystemKey, Velocity,
    engine::{
        Space, Start,
        contact::{Found, PointMemory},
    },
    shape::Part,
};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3};
use slotmap::Key;

use crate::{
    files::{self, Known},
    original::{Collision, Number, System, World},
    theirs,
};

/// The only body of a mesh, for both worlds.
pub struct Sample {
    pub ours: f4_physics::System,
    theirs: Collision,
    /// What the file says besides that.
    pub known: Known,
}

/// What kinds of bodies a test takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Solid ones that can be moved.
    Solid,
    /// Meshes of triangles.
    Mesh,
    /// Those of several parts that can be moved.
    Compound,
}

impl Kind {
    fn has(self, body: &f4_physics::Body) -> bool {
        let moves = body.motion == Motion::Dynamic;
        !body.is_trigger
            && match *body.shape {
                Shape::Mesh(_) => self == Self::Mesh,
                Shape::Compound(_) => self == Self::Compound && moves,
                _ => self == Self::Solid && moves,
            }
    }
}

/// A shape whose capsules are as thick as they were when the file was made.
///
/// There, Havok had taken the thickness of the block away that it puts inside of each, and `collision::system` takes what is
/// left for all of it.
fn with_whole_capsules(shape: &Arc<Shape>) -> Arc<Shape> {
    const LEFT: f32 = 0.99;
    match &**shape {
        &Shape::Capsule { ends, radius } => Arc::new(Shape::Capsule { ends, radius: radius / LEFT }),
        Shape::Compound(parts) => {
            let part = |part: &Part| Part { shape: with_whole_capsules(&part.shape), ..part.clone() };
            Arc::new(Shape::Compound(parts.iter().map(part).collect()))
        }
        Shape::Sphere { .. } | Shape::Convex { .. } | Shape::Mesh(_) | Shape::Heights(_) => Arc::clone(shape),
    }
}

/// The meshes of the game whose names fit, as far as they have a single body that fits too.
fn samples_of(
    game: &Game,
    every: usize,
    fits_name: impl Fn(&str) -> bool,
    fits: impl Fn(&f4_physics::Body) -> bool,
) -> Vec<Sample> {
    let archive = Archive::open(data::folder().join("Fallout4 - Meshes.ba2")).unwrap();
    let entries = archive.entries().iter().filter(|entry| fits_name(&data::path_of(entry).to_ascii_lowercase()));
    let mut samples = Vec::new();
    for entry in entries.step_by(every) {
        // Some are of newer versions, which the game does not read either.
        let Ok(mesh) = Nif::read(&archive.read(entry).unwrap()) else { continue };
        for block in &mesh.blocks {
            let Block::BhkPhysicsSystem(system) = block else { continue };
            let mut ours = collision::system(&system.data).unwrap();
            // The world of the game here has none either. `joints` compares them.
            ours.joints.clear();
            ours.bodies.iter_mut().for_each(|body| body.shape = with_whole_capsules(&body.shape));
            if let [body] = &ours.bodies[..]
                && fits(body)
            {
                let theirs = Collision::load(game, &system.data);
                samples.push(Sample { ours, theirs, known: Known::read(&system.data) });
            }
        }
    }
    samples
}

/// Every so many meshes of the base game, as far as they have a body of some kind.
pub fn samples(game: &Game, every: usize, kind: Kind) -> Vec<Sample> {
    samples_of(game, every, |name| name.ends_with(".nif"), |body| kind.has(body))
}

/// The triggers of some meshes.
pub fn triggers(game: &Game, names: &[&str]) -> Vec<Sample> {
    let wanted: Vec<_> = names.iter().map(|name| name.to_ascii_lowercase()).collect();
    let samples = samples_of(game, 1, |name| wanted.iter().any(|wanted| wanted == name), |body| body.is_trigger);
    assert_eq!(samples.len(), names.len());
    samples
}

/// Both worlds, with the same bodies.
pub struct Both<'a> {
    pub ours: Engine,
    pub theirs: World<'a>,
    /// What was added, in the order of the bodies, as each has one.
    samples: Vec<&'a Sample>,
    systems: Vec<(SystemKey, System)>,
    /// What is hidden, by its place in `systems`.
    hidden: Vec<bool>,
    /// The pairs before the last step.
    last_pairs: BTreeSet<[Number; 2]>,
}

/// A contact of our engine, with what was remembered of its points.
#[derive(Clone, Debug)]
pub struct Own {
    pub found: Found,
    pub memory: Vec<PointMemory>,
}

pub fn number(key: BodyKey) -> Number {
    key.data().as_ffi() as u32
}

pub fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(array::from_fn(|_| random.signed_unit()))
}

pub fn any_turn(random: &mut Random) -> Quat {
    Quat::from_scaled_axis(any_vector(random) * 3.0)
}

impl<'a> Both<'a> {
    pub fn new(game: &'a Game) -> Self {
        let space = Space { size: 2000.0 * METER, ..Space::EXTERIOR };
        // Bodies without a group collide with everything.
        let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
        Self {
            ours: Engine::new(layers, space),
            theirs: theirs::world(game),
            samples: Vec::new(),
            systems: Vec::new(),
            hidden: Vec::new(),
            last_pairs: BTreeSet::new(),
        }
    }

    pub fn add(&mut self, sample: &'a Sample, pose: Pose) {
        let place = Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 };
        for (&place, corners) in sample.known.corners() {
            self.ours.contacts_mut().know_corners(files::shape(&sample.ours, place), corners.clone());
        }
        for (&place, seams) in sample.known.seams() {
            self.ours.contacts_mut().know_seams(files::shape(&sample.ours, place), seams.clone());
        }
        let ours = self.ours.add(&sample.ours, &place);
        let first = self.ours.bodies(ours).first().and_then(|&body| self.ours.world().filter(body));
        let group = first.map_or(0, |filter| filter.group);
        self.systems.push((ours, self.theirs.add(sample.theirs, pose, group, false)));
        self.samples.push(sample);
        self.hidden.push(false);
    }

    /// The numbers that the game has for the pieces of a contact.
    pub fn pieces(&self, found: &Found) -> [u32; 2] {
        // The first body is the world itself.
        array::from_fn(|at| self.samples[number(found.bodies[at]) as usize - 1].known.number(0, found.pieces[at]))
    }

    /// Whether two bodies were near each other before the last step.
    pub fn had_pair(&self, bodies: [Number; 2]) -> bool {
        self.last_pairs.contains(&bodies)
    }

    pub fn body(&self, index: usize) -> BodyKey {
        self.ours.bodies(self.systems[index].0)[0]
    }

    pub fn is_hidden(&self, index: usize) -> bool {
        self.hidden[index]
    }

    pub fn set_speed(&mut self, index: usize, velocity: Vec3, spin: Vec3) {
        let body = self.body(index);
        self.ours.change(body, Change::Velocity(Velocity { linear: velocity * METER, angular: spin }));
        self.theirs.set_speed(number(body), velocity, spin);
    }

    /// Takes something out of both worlds, or puts it back.
    pub fn hide_or_show(&mut self, index: usize) {
        let (ours, theirs) = &self.systems[index];
        if self.hidden[index] {
            self.ours.show(*ours, Start::Awake);
            self.theirs.show(theirs, false);
        } else {
            self.ours.hide(*ours);
            self.theirs.hide(theirs);
        }
        self.hidden[index] ^= true;
    }

    /// Lets time pass in both, and returns what was found, and what our triggers said.
    pub fn step(&mut self) -> (Vec<Own>, Vec<theirs::Contact>, Vec<Event>) {
        let mut events = Vec::new();
        self.last_pairs = self.ours.contacts().pairs().map(|pair| pair.map(number)).collect();
        self.ours.begin_step(theirs::SECONDS, &mut events);
        let contacts = self.ours.contacts_mut();
        let own = |found: &Found| Own { found: *found, memory: contacts.memory(found).to_vec() };
        let all: Vec<_> = contacts.found().iter().map(own).collect();
        for Own { found, .. } in all.iter().filter(|own| !own.found.is_kept) {
            let memories = found.contact.points().iter().map(|point| {
                let [impulse, offset, last] = theirs::memory_at(point.position);
                PointMemory { impulse, offset, last }
            });
            contacts.remember(found, &memories.collect::<Vec<_>>(), false);
        }
        self.ours.go(|motion| motion.go(theirs::SECONDS));
        self.ours.finish();
        (all, theirs::step(&mut self.theirs), events)
    }
}
