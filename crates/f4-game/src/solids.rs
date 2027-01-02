//! What stops people and carries them: the bodies of all that is in the cells around the player.

use std::{
    collections::{BTreeMap, HashMap},
    sync::{
        Arc, Weak,
        mpsc::{self, Receiver, Sender},
    },
    thread,
};

use f4_core::maths::Transform;
use f4_formats::{Result, nif::Nif};
use f4_forms::{
    Link,
    cell::CellKind,
    world::{FromParent, World as WorldRecord},
};
use f4_gameplay::{Engine, camera::solid::Owner, furnishings::opening::is_open};
use f4_physics::{BodyKey, System, SystemKey, World};
use f4_platform::files::in_folder;
use f4_scene::{collision, model::Appearance};
use f4_world::{
    ReferenceKey,
    cells::{Change, Place, PlacedThing},
    world::Worldspace,
};
use slotmap::SecondaryMap;

use crate::{
    game::Sources,
    things::{Thing, standing, things_in},
};

/// The bodies of the cells that one can touch. They come and go with these.
///
/// Another thread reads them from files, so those of a cell are there a moment after it. Nothing of them moves yet.
pub struct Solids {
    /// All of these bodies, for whoever asks what is where.
    pub world: World,
    /// What could not be read.
    pub problems: Vec<String>,
    /// Whose bodies they are. That of ground has no owner.
    owners: SecondaryMap<BodyKey, Owner>,
    jobs: Sender<Job>,
    done: Receiver<Done>,
    cells: BTreeMap<Place, CellBodies>,
}

/// Bodies with the place of the thing that has them, which ground is not.
struct Placed {
    system: Arc<System>,
    place: Transform,
    reference: Option<ReferenceKey>,
}

/// The bodies of a cell.
#[derive(Default)]
struct CellBodies {
    /// Whoever reads them looks whether this is still there.
    wanted: Arc<()>,
    /// Whether one can touch what is in the cell.
    is_attached: bool,
    /// What was read, once it is there. It is kept for when one comes back.
    bodies: Option<Vec<Placed>>,
    /// Those of them that are in the world.
    systems: Vec<SystemKey>,
}

/// A cell whose bodies are wanted.
struct Job {
    place: Place,
    /// Nobody needs them any more once this is gone.
    is_wanted: Weak<()>,
    things: Vec<Solid>,
}

/// Something whose bodies are wanted.
struct Solid {
    key: ReferenceKey,
    record: Arc<PlacedThing>,
    place: Transform,
    /// Whether it is open, such as a door.
    is_open: bool,
}

/// The bodies of a cell, and what of them could not be read.
struct Done {
    place: Place,
    is_wanted: Weak<()>,
    bodies: Vec<Placed>,
    problems: Vec<String>,
}

impl Solids {
    /// No bodies yet. Those that will come are read by another thread, which ends with this.
    pub fn new(sources: Sources) -> Self {
        let world = World::new(collision::layers(&sources.forms));
        let (jobs, to_do) = mpsc::channel();
        let (results, done) = mpsc::channel();
        let reader = Reader { sources, known: HashMap::new() };
        thread::spawn(move || reader.work(&to_do, &results));
        Self { world, problems: Vec::new(), owners: SecondaryMap::new(), jobs, done, cells: BTreeMap::new() }
    }

    /// Follows what happened to cells.
    pub fn follow(&mut self, changes: &[Change], engine: &Engine) {
        for change in changes {
            match change {
                Change::Loaded { place, .. } => {
                    let cell = CellBodies::default();
                    let things = things_in(*place, engine).map(|Thing { key, reference, record, .. }| Solid {
                        key,
                        record,
                        place: reference.place(),
                        is_open: is_open(reference, &engine.forms),
                    });
                    let job = Job { place: *place, is_wanted: Arc::downgrade(&cell.wanted), things: things.collect() };
                    self.cells.insert(*place, cell);
                    // Without anybody left to read them, there just are no bodies.
                    _ = self.jobs.send(job);
                }
                Change::Attached(place) => {
                    if let Some(cell) = self.cells.get_mut(place) {
                        cell.is_attached = true;
                    }
                }
                Change::Detached(place) => {
                    if let Some(cell) = self.cells.get_mut(place) {
                        cell.is_attached = false;
                        cell.leave(&mut self.world, &mut self.owners);
                    }
                }
                // It was detached before, so none of its bodies are in the world any more.
                Change::Unloaded { place, .. } => _ = self.cells.remove(place),
            }
        }
    }

    /// Goes on by a frame: puts the bodies of one cell into the world, if there are any that came.
    pub fn go_on(&mut self) {
        while let Ok(done) = self.done.try_recv() {
            self.keep(done);
        }
        if let Some(cell) = self.cells.values_mut().find(|cell| cell.is_ready()) {
            cell.enter(&mut self.world, &mut self.owners);
        }
    }

    /// Waits for all bodies that one can touch, and puts them into the world.
    pub fn wait(&mut self) {
        while self.cells.values().any(|cell| cell.is_attached && cell.bodies.is_none())
            && let Ok(done) = self.done.recv()
        {
            self.keep(done);
        }
        for cell in self.cells.values_mut().filter(|cell| cell.is_ready()) {
            cell.enter(&mut self.world, &mut self.owners);
        }
    }

    /// Whose a body is, unless it is ground.
    pub fn owner(&self, body: BodyKey) -> Option<Owner> {
        self.owners.get(body).copied()
    }

    /// Keeps what was read, if it is still wanted.
    fn keep(&mut self, Done { place, is_wanted, bodies, problems }: Done) {
        self.problems.extend(problems);
        // If the cell was loaded again meanwhile, this is not for the one that is there now.
        if is_wanted.strong_count() > 0
            && let Some(cell) = self.cells.get_mut(&place)
        {
            cell.bodies = Some(bodies);
        }
    }
}

impl CellBodies {
    /// Whether there are bodies that should be in the world and are not.
    fn is_ready(&self) -> bool {
        self.is_attached && self.systems.is_empty() && self.bodies.as_ref().is_some_and(|bodies| !bodies.is_empty())
    }

    fn enter(&mut self, world: &mut World, owners: &mut SecondaryMap<BodyKey, Owner>) {
        for Placed { system, place, reference } in self.bodies.iter().flatten() {
            let system = world.add(system, place);
            if let Some(reference) = *reference {
                let position = place.translation;
                let owner = Owner { reference: Some(reference), position, ball: (position, 0.0), ..Owner::default() };
                owners.extend(world.bodies(system).iter().map(|&body| (body, owner)));
            }
            self.systems.push(system);
        }
    }

    fn leave(&mut self, world: &mut World, owners: &mut SecondaryMap<BodyKey, Owner>) {
        for system in self.systems.drain(..) {
            world.bodies(system).iter().for_each(|&body| _ = owners.remove(body));
            world.remove(system);
        }
    }
}

/// Reads bodies from files.
struct Reader {
    sources: Sources,
    /// What is in which mesh, by its path and whether it is open. Things of the same kind have the same.
    known: HashMap<(String, bool), Arc<System>>,
}

impl Reader {
    /// Does what there is to do until nobody can ask for more.
    fn work(mut self, jobs: &Receiver<Job>, results: &Sender<Done>) {
        while let Ok(job) = jobs.recv() {
            if job.is_wanted.strong_count() > 0 && results.send(self.read(job)).is_err() {
                break;
            }
        }
    }

    fn read(&mut self, Job { place, is_wanted, things }: Job) -> Done {
        // Only this has those that belonged to cells that are gone.
        self.known.retain(|_, system| Arc::strong_count(system) > 1);
        let (mut bodies, mut problems) = (Vec::new(), Vec::new());
        if let Place::Square(world, at) = place {
            match self.ground(world, at) {
                Ok(ground) => bodies.extend(ground.map(|ground| Placed {
                    system: Arc::new(ground),
                    place: Transform::IDENTITY,
                    reference: None,
                })),
                Err(error) => problems.push(format!("the ground at {at:?}: {error}")),
            }
        }
        for Solid { key, record, place, is_open } in things {
            let PlacedThing::Object(form) = &*record else { continue };
            let Some(path) = Appearance::of(&form.data, &self.sources.forms).map(|look| look.path.to_owned()) else {
                continue;
            };
            let system = self.mesh(&path, is_open, &mut problems);
            bodies.extend(system.map(|system| Placed { system, place, reference: Some(key) }));
        }
        Done { place, is_wanted, bodies, problems }
    }

    /// The bodies of a mesh, if it has any.
    fn mesh(&mut self, path: &str, is_open: bool, problems: &mut Vec<String>) -> Option<Arc<System>> {
        let key = (in_folder(path, r"Meshes\").to_ascii_lowercase(), is_open);
        if let Some(known) = self.known.get(&key) {
            return Some(Arc::clone(known)).filter(|system| !system.bodies.is_empty());
        }
        // Whoever draws the mesh says that it is missing.
        let (path, files) = (&key.0, &self.sources.files);
        let mesh = files.read(path).and_then(|data| Nif::read(&data)).map(|mesh| standing(mesh, is_open)).ok()?;
        let system = collision::of_mesh(&mesh).unwrap_or_else(|error| {
            problems.push(format!("the bodies of {path}: {error}"));
            System::default()
        });
        let system = Arc::new(system);
        self.known.insert(key, Arc::clone(&system));
        Some(system).filter(|system| !system.bodies.is_empty())
    }

    /// The ground of a square of a world, if a plugin has any for it.
    fn ground(&self, world: Link<WorldRecord>, at: [i16; 2]) -> Result<Option<System>> {
        let Sources { forms, records, .. } = &self.sources;
        let Some(world) = forms.get(world).filter(|world| world.data.flags & WorldRecord::HAS_NO_LAND == 0) else {
            return Ok(None);
        };
        let cell = world.data.cells.get(&at).and_then(|&cell| forms.get(cell));
        let Some(CellKind::Land(own)) = cell.and_then(|cell| cell.data.kind.as_ref()) else { return Ok(None) };
        let from = Worldspace::of(world, forms).source_form(FromParent::Land);
        // The land can be that of the same place in another world.
        let source = if from.data.cells.contains_key(&at) { from } else { world };
        let Some(land) = records.land(Place::Square(Link::new(source.id), at))? else { return Ok(None) };
        let surface = |ground| collision::surface(ground, forms);
        collision::ground(own, &land.data, from.data.land_height, surface).map(Some)
    }
}
