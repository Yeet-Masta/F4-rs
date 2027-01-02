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
    Forms, Link,
    cell::CellKind,
    form::Form,
    world::{FromParent, World as WorldRecord},
};
use f4_gameplay::Engine;
use f4_physics::{System, SystemKey, World};
use f4_platform::files::in_folder;
use f4_scene::{collision, model::Appearance};
use f4_world::cells::{Change, Place, PlacedThing};

use crate::game::Sources;

/// The bodies of the cells that one can touch. They come and go with these.
///
/// Another thread reads them from files, so those of a cell are there a moment after it. Nothing of them moves yet.
pub struct Solids {
    /// All of these bodies, for whoever asks what is where.
    pub world: World,
    /// What could not be read.
    pub problems: Vec<String>,
    jobs: Sender<Job>,
    done: Receiver<Done>,
    cells: BTreeMap<Place, CellBodies>,
}

/// Bodies with the place of the thing that has them.
type Placed = (Arc<System>, Transform);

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
    things: Vec<(Arc<PlacedThing>, Transform)>,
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
        Self { world, problems: Vec::new(), jobs, done, cells: BTreeMap::new() }
    }

    /// Follows what happened to cells.
    pub fn follow(&mut self, changes: &[Change], engine: &Engine) {
        for change in changes {
            match change {
                Change::Loaded { place, .. } => {
                    let cell = CellBodies::default();
                    let job =
                        Job { place: *place, is_wanted: Arc::downgrade(&cell.wanted), things: things(*place, engine) };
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
                        cell.leave(&mut self.world);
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
            cell.enter(&mut self.world);
        }
    }

    /// Waits for all bodies that one can touch, and puts them into the world.
    pub fn wait(&mut self) {
        while self.cells.values().any(|cell| cell.is_attached && cell.bodies.is_none())
            && let Ok(done) = self.done.recv()
        {
            self.keep(done);
        }
        self.cells.values_mut().filter(|cell| cell.is_ready()).for_each(|cell| cell.enter(&mut self.world));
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

    fn enter(&mut self, world: &mut World) {
        let bodies = self.bodies.iter().flatten();
        self.systems = bodies.map(|(system, place)| world.add(system, place)).collect();
    }

    fn leave(&mut self, world: &mut World) {
        self.systems.drain(..).for_each(|system| world.remove(system));
    }
}

/// The things in a cell that are there now, each with its place.
fn things(place: Place, engine: &Engine) -> Vec<(Arc<PlacedThing>, Transform)> {
    let Engine { cells, references, .. } = engine;
    let things = cells.contents(place).iter().filter_map(|&key| {
        let reference = references.get(key).filter(|reference| !reference.is_disabled())?;
        Some((Arc::clone(cells.record(key)?), reference.place()))
    });
    things.collect()
}

/// The world that a world takes something from.
pub fn source_world<'a>(forms: &'a Forms, world: &'a Form<WorldRecord>, what: FromParent) -> &'a Form<WorldRecord> {
    let parent = world.data.parent.filter(|_| world.data.uses_parent(what)).and_then(|parent| forms.get(parent));
    parent.map_or(world, |parent| source_world(forms, parent, what))
}

/// Reads bodies from files.
struct Reader {
    sources: Sources,
    /// What is in which mesh, by its path. Things of the same kind have the same.
    known: HashMap<String, Arc<System>>,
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
                Ok(ground) => bodies.extend(ground.map(|ground| (Arc::new(ground), Transform::IDENTITY))),
                Err(error) => problems.push(format!("the ground at {at:?}: {error}")),
            }
        }
        for (thing, place) in things {
            let PlacedThing::Object(form) = &*thing else { continue };
            let Some(path) = Appearance::of(&form.data, &self.sources.forms).map(|look| look.path.to_owned()) else {
                continue;
            };
            bodies.extend(self.mesh(&path, &mut problems).map(|system| (system, place)));
        }
        Done { place, is_wanted, bodies, problems }
    }

    /// The bodies of a mesh, if it has any.
    fn mesh(&mut self, path: &str, problems: &mut Vec<String>) -> Option<Arc<System>> {
        let path = in_folder(path, r"Meshes\").to_ascii_lowercase();
        if let Some(known) = self.known.get(&path) {
            return Some(Arc::clone(known)).filter(|system| !system.bodies.is_empty());
        }
        // Whoever draws the mesh says that it is missing.
        let mesh = self.sources.files.read(&path).and_then(|data| Nif::read(&data)).ok()?;
        let system = collision::of_mesh(&mesh).unwrap_or_else(|error| {
            problems.push(format!("the bodies of {path}: {error}"));
            System::default()
        });
        let system = Arc::new(system);
        self.known.insert(path, Arc::clone(&system));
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
        let from = source_world(forms, world, FromParent::Land);
        // The land can be that of the same place in another world.
        let source = if from.data.cells.contains_key(&at) { from } else { world };
        let Some(land) = records.land(Place::Square(Link::new(source.id), at))? else { return Ok(None) };
        let surface = |ground| collision::surface(ground, forms);
        collision::ground(own, &land.data, from.data.land_height, surface).map(Some)
    }
}
