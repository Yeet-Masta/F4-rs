//! What one sees of the cells around the player. It comes and goes with them.
//!
//! Others read the files of a cell and make it ready, while the picture goes on. So a cell appears a moment after it is
//! there, as a whole.

use std::{
    collections::{BTreeMap, HashMap, HashSet},
    sync::{
        Arc, Mutex, PoisonError, Weak,
        mpsc::{self, Receiver, Sender},
    },
    thread::{self, Scope},
};

use anyhow::Result;
use f4_core::{maths::Transform, random::Random};
use f4_forms::{Form, FormId, Forms, Link, inheritance::People, placed::PlacedObject, world::World};
use f4_game::things::{Thing, things_in};
use f4_gameplay::{Engine, furnishings::opening::is_open};
use f4_render::{
    View,
    light::{Ambient, Lamp, Lights, Sun},
    shadow_pass::Caster,
};
use f4_scene::{combined::shapes::SharedFiles, light, mesh, model::Appearance, water};
use f4_world::{
    ReferenceKey,
    cells::{Change, Place, PlacedThing},
    world::Worldspace,
};
use glam::Vec3;
use wgpu::TextureView;

use super::{
    canvas::{Preparer, Solid},
    clouds::Clouds,
    draw::{Painter, Things},
    joined,
    lamps::PlacedLamp,
    library::Library,
    load::Game,
    people::Heads,
    scene::{self, Moment},
};

/// Everything that one sees in a cell.
pub struct Scenery<'a> {
    pub things: Things<'a>,
    /// Of these, what is solid and does not turn to the camera.
    pub solid: Vec<Solid>,
    pub casters: Vec<Caster>,
    pub clouds: Clouds,
    lamps: Vec<PlacedLamp<'a>>,
    /// The pictures in front of the lamps.
    masks: Vec<TextureView>,
    /// How many things and how many heads of people it has.
    counts: [usize; 2],
}

impl Scenery<'_> {
    /// How much there is to draw of each kind.
    #[cfg(test)]
    pub fn census(&self) -> [usize; 9] {
        let Self { things, casters, clouds, lamps, masks, .. } = self;
        // Nobody in a cell has lost a limb yet.
        let Things { solid, clear, effects, lands, waters, ends: _ } = things;
        let solid = [solid.len(), clear.len(), effects.len(), lands.len(), waters.len()];
        let [surfaces, panes, effects, lands, waters] = solid;
        [surfaces, panes, effects, lands, waters, casters.len(), clouds.count(), lamps.len(), masks.len()]
    }
}

/// Something in a cell as it is now.
pub struct Placed {
    pub thing: Arc<PlacedThing>,
    pub place: Transform,
    pub flags: u32,
    /// Whether it is open, such as a door.
    pub is_open: bool,
}

/// A cell that somebody makes ready.
struct Job {
    place: Place,
    visit: u64,
    /// Nobody needs it any more once this is gone.
    is_wanted: Weak<()>,
    things: Vec<Placed>,
    /// Things of any cell that lamps do not shine out of.
    boxes: Vec<Arc<PlacedThing>>,
    /// Where the player is meanwhile, and the light there.
    view: View,
    sun: Sun,
    ambient: Ambient,
    /// How far the wind blows in a second.
    wind: Vec3,
}

/// What others do while the picture goes on.
enum Task<'a> {
    Build(Box<Job>),
    /// Takes a cell from the graphics card that is gone, and then forgets what no visit since this one needs.
    PutAway(Option<Box<Scenery<'a>>>, u64),
}

/// A cell that was made ready.
struct Done<'a> {
    place: Place,
    visit: u64,
    scenery: Box<Scenery<'a>>,
}

/// A cell that is there.
struct Visited<'a> {
    visit: u64,
    /// Whoever makes it ready looks whether this is still there.
    wanted: Arc<()>,
    /// Whether the player can see it.
    is_attached: bool,
    /// What one sees there, once it is ready.
    scenery: Option<Box<Scenery<'a>>>,
}

/// What one sees of all cells that are there.
pub struct Around<'a> {
    tasks: Sender<Task<'a>>,
    done: Receiver<Done<'a>>,
    cells: BTreeMap<Place, Visited<'a>>,
    last_visit: u64,
    /// As they are at this moment.
    lamps: Vec<Lamp>,
    masks: Vec<TextureView>,
    /// For lamps that flicker.
    random: Random,
    sky_models: HashSet<FormId>,
}

/// The models that belong to the sky although they stand in the world, such as banks of clouds. Weathers list them.
///
/// The game fades them out between 20,000 and 19,000 from the player. No cell that is there is as far away as that, so
/// nothing of them is ever drawn here. Those far away are not drawn yet.
fn sky_models(forms: &Forms) -> HashSet<FormId> {
    forms.weathers.iter().flat_map(|weather| weather.data.sky_objects.iter().flatten()).map(|model| model.id).collect()
}

impl<'a> Around<'a> {
    /// Lets others begin to wait for cells. They go away with this.
    pub fn new<'scope>(
        scope: &'scope Scope<'scope, '_>,
        game: &'a Game,
        people: &'a People<'a>,
        library: &Library<'a>,
        preparer: Preparer<'a>,
    ) -> Self
    where
        'a: 'scope,
    {
        /// More do not help, as they wait for each other at the graphics card.
        const MOST: usize = 8;
        let workers = thread::available_parallelism().map_or(1, usize::from).div_ceil(4).min(MOST);
        let (tasks, to_do) = mpsc::channel();
        let (results, done) = mpsc::channel();
        let shared = library.noted("joined meshes", SharedFiles::open(game.installed.data()).map_err(Into::into));
        let (shared, preparer) = (shared.unwrap_or_default(), Mutex::new(preparer));
        let workshop = Arc::new(Workshop { game, people, library: library.clone(), shared, preparer });
        let to_do = Arc::new(Mutex::new(to_do));
        for _ in 0..workers {
            let (to_do, results, workshop) = (Arc::clone(&to_do), results.clone(), Arc::clone(&workshop));
            scope.spawn(move || workshop.work(&to_do, &results));
        }
        Self {
            tasks,
            done,
            cells: BTreeMap::new(),
            last_visit: 0,
            lamps: Vec::new(),
            masks: Vec::new(),
            random: Random::new(1),
            sky_models: sky_models(&game.forms),
        }
    }

    /// Follows what happened to cells. What came is there as soon as somebody has made it ready.
    pub fn follow(&mut self, changes: &[Change], engine: &Engine, view: &View, moment: &Moment<'_>) {
        for change in changes {
            match change {
                Change::Loaded { place, .. } => {
                    self.last_visit += 1;
                    let visit = self.last_visit;
                    let cell = Visited { visit, wanted: Arc::default(), is_attached: false, scenery: None };
                    let mut job = Box::new(Job::new(*place, visit, engine, &self.sky_models, (view, moment)));
                    job.is_wanted = Arc::downgrade(&cell.wanted);
                    self.cells.insert(*place, cell);
                    // Without anybody left to do it, it just never comes.
                    _ = self.tasks.send(Task::Build(job));
                }
                Change::Attached(place) => self.show(*place, true),
                Change::Detached(place) => self.show(*place, false),
                Change::Unloaded { place, .. } => {
                    let gone = self.cells.remove(place).and_then(|cell| cell.scenery);
                    self.put_away(gone);
                }
            }
        }
        while let Ok(done) = self.done.try_recv() {
            self.keep(done);
        }
    }

    fn show(&mut self, place: Place, is_attached: bool) {
        if let Some(cell) = self.cells.get_mut(&place) {
            cell.is_attached = is_attached;
        }
    }

    /// Keeps what is ready, if it is still wanted.
    fn keep(&mut self, Done { place, visit, scenery }: Done<'a>) {
        match self.cells.get_mut(&place).filter(|cell| cell.visit == visit) {
            Some(cell) => cell.scenery = Some(scenery),
            None => self.put_away(Some(scenery)),
        }
    }

    /// Lets others take something from the graphics card that is gone, and forget what only that needed.
    fn put_away(&self, gone: Option<Box<Scenery<'a>>>) {
        let oldest = self.cells.values().map(|cell| cell.visit).min().unwrap_or(self.last_visit + 1);
        // Without anybody left to do it, all goes at once anyway.
        _ = self.tasks.send(Task::PutAway(gone, oldest));
    }

    /// Waits until everything is ready that the player can see.
    pub fn wait(&mut self) {
        while !self.is_complete()
            && let Ok(done) = self.done.recv()
        {
            self.keep(done);
        }
    }

    /// Whether everything is ready that the player can see.
    pub fn is_complete(&self) -> bool {
        self.cells.values().all(|cell| !cell.is_attached || cell.scenery.is_some())
    }

    /// Lets what changes by itself go on for some seconds, such as smoke and lamps.
    pub fn go_on(&mut self, seconds: f32, camera: Vec3, wind: Vec3) {
        for cell in self.cells.values_mut().filter(|cell| cell.is_attached) {
            if let Some(scenery) = &mut cell.scenery {
                scenery.clouds.go_on(seconds, camera, wind);
                scenery.lamps.iter_mut().for_each(|lamp| lamp.go_on(seconds, &mut self.random));
            }
        }
        self.collect_lamps();
    }

    /// What the player can see and what is ready, with the cells.
    pub fn seen(&self) -> impl Iterator<Item = (Place, &Scenery<'a>)> {
        let attached = self.cells.iter().filter(|(_, cell)| cell.is_attached);
        attached.filter_map(|(&place, cell)| Some((place, cell.scenery.as_deref()?)))
    }

    /// All cells of which there is something, or will be.
    #[cfg(test)]
    pub fn places(&self) -> impl Iterator<Item = Place> {
        self.cells.keys().copied()
    }

    /// The lamps of all of that as they were when it last went on, and the pictures in front of them.
    pub fn lamps(&self) -> (&[Lamp], &[TextureView]) {
        (&self.lamps, &self.masks)
    }

    fn collect_lamps(&mut self) {
        let (mut lamps, mut masks) = (Vec::new(), Vec::new());
        for (_, scenery) in self.seen() {
            let before = masks.len();
            let of_all = |lamp: Lamp| Lamp { mask: lamp.mask.map(|mask| mask + before), ..lamp };
            lamps.extend(scenery.lamps.iter().map(|lamp| of_all(lamp.now())));
            masks.extend_from_slice(&scenery.masks);
        }
        (self.lamps, self.masks) = (lamps, masks);
    }

    /// What there is to see, in words.
    pub fn summary(&self) -> String {
        let [things, heads] =
            self.seen().fold([0; 2], |all, (_, scenery)| [0, 1].map(|which| all[which] + scenery.counts[which]));
        let systems: usize = self.seen().map(|(_, scenery)| scenery.clouds.count()).sum();
        let lamps = self.lamps.len();
        format!("{things} things, {heads} heads of people, {lamps} lamps and {systems} particle systems")
    }
}

impl Job {
    /// Everything that is in a cell now. What is not there for now is left out.
    fn new(
        place: Place,
        visit: u64,
        engine: &Engine,
        sky_models: &HashSet<FormId>,
        (view, moment): (&View, &Moment<'_>),
    ) -> Self {
        let (references, cells) = (&engine.references, &engine.cells);
        let (mut things, mut boxes) = (Vec::new(), Vec::new());
        let record = |key: ReferenceKey| cells.record(key);
        for Thing { key, reference, record: thing } in things_in(place, engine) {
            if reference.base.is_some_and(|base| sky_models.contains(&base.id)) {
                continue;
            }
            if reference.base.is_some_and(|base| engine.forms.lights.get(base.id).is_some()) {
                let linked = references.extra.links.of(key).iter().filter_map(|link| references.key(link.object?.id));
                boxes.extend(linked.filter_map(record).cloned());
            }
            let (place, flags) = (reference.place(), reference.flags);
            things.push(Placed { thing, place, flags, is_open: is_open(reference, &engine.forms) });
        }
        let &Moment { sun, ambient, wind, .. } = moment;
        Self { place, visit, is_wanted: Weak::new(), things, boxes, view: *view, sun, ambient, wind }
    }
}

/// Everything that somebody needs to make cells ready.
struct Workshop<'a> {
    game: &'a Game,
    people: &'a People<'a>,
    library: Library<'a>,
    shared: SharedFiles,
    /// One for all, as it keeps what the graphics card needs a long time for.
    preparer: Mutex<Preparer<'a>>,
}

impl<'a> Workshop<'a> {
    /// Does what there is to do until nobody can ask for more.
    fn work(&self, to_do: &Mutex<Receiver<Task<'a>>>, results: &Sender<Done<'a>>) {
        let mut heads = Heads::new(self.game, self.people);
        let next = || to_do.lock().unwrap_or_else(PoisonError::into_inner).recv();
        while let Ok(task) = next() {
            match task {
                Task::Build(job) if job.is_wanted.strong_count() > 0 => {
                    let (place, visit) = (job.place, job.visit);
                    let scenery = Box::new(self.build(*job, &mut heads));
                    // Nobody wants the result any more once the window is closed.
                    if results.send(Done { place, visit, scenery }).is_err() {
                        break;
                    }
                }
                Task::Build(_) => {}
                Task::PutAway(scenery, oldest) => {
                    drop(scenery);
                    self.library.forget_before(oldest);
                }
            }
        }
    }

    fn build(&self, job: Job, heads: &mut Heads<'a>) -> Scenery<'a> {
        let Job { place, visit, things, boxes, view, sun, ambient, wind, .. } = job;
        let mut builder = Builder {
            game: self.game,
            painter: Painter::new(self.library.for_visit(visit)),
            lamps: Vec::new(),
            masks: Vec::new(),
            joined: HashSet::new(),
        };
        builder.joined = joined::add(&mut builder.painter, (self.game, &self.shared), place, &things);
        let boxes = boxes.iter().filter_map(|thing| match &**thing {
            PlacedThing::Object(form) => Some((form.id, &**form)),
            _ => None,
        });
        let boxes = boxes.collect();
        let mut counts = [0; 2];
        for placed in &things {
            match &*placed.thing {
                PlacedThing::Object(form) => {
                    counts[0] += usize::from(builder.add(placed, form, &boxes, &view));
                }
                PlacedThing::Person(person) => {
                    let base = person.data.base.map(|base| base.id);
                    let head = base.map_or(Ok(false), |base| heads.add(&mut builder.painter, base, &placed.place));
                    counts[1] += usize::from(builder.painter.library.noted("a head", head) == Some(true));
                }
                // These only fly, or hurt, and have no look yet.
                PlacedThing::Grenade(_)
                | PlacedThing::Missile(_)
                | PlacedThing::Arrow(_)
                | PlacedThing::Beam(_)
                | PlacedThing::Flame(_)
                | PlacedThing::Cone(_)
                | PlacedThing::Barrier(_)
                | PlacedThing::Hazard(_) => {}
            }
        }
        if let Place::Square(world, at) = place {
            let ground = builder.add_ground(world, at);
            builder.painter.library.noted("land", ground);
        }
        let Builder { painter, lamps, masks, .. } = builder;
        let library = painter.library.clone();
        let (things, mut clouds) = painter.finish();
        clouds.settle(view.position, wind);
        let lights = Lights { sun, ambient, lamps: Vec::new(), masks: Vec::new() };
        let mut preparer = self.preparer.lock().unwrap_or_else(PoisonError::into_inner);
        preparer.prepare_shaders(library.device(), &things, &clouds, (&view, &lights));
        let (solid, casters) = preparer.prepare(&library, &things);
        Scenery { things, solid, casters, clouds, lamps, masks, counts }
    }
}

/// Collects what there is in a cell.
struct Builder<'a> {
    game: &'a Game,
    painter: Painter<'a>,
    lamps: Vec<PlacedLamp<'a>>,
    masks: Vec<TextureView>,
    /// What is in joined meshes, which are drawn already.
    joined: HashSet<FormId>,
}

impl Builder<'_> {
    /// Adds a thing with its lamp and water, and says whether one sees it. It faces the camera if it turns to one.
    fn add(
        &mut self,
        &Placed { place, flags, is_open, .. }: &Placed,
        form: &Form<PlacedObject>,
        boxes: &HashMap<FormId, &Form<PlacedObject>>,
        view: &View,
    ) -> bool {
        let (forms, thing) = (&self.game.forms, &form.data);
        let look = Appearance::of(thing, forms);
        let water = thing.base.and_then(|base| forms.activators.get(base.id)?.data.water);
        let lamp = thing.base.and_then(|base| forms.lights.get(base.id));
        // Nobody needs the model of something in a joined mesh, but for what is not in there.
        let is_joined = self.joined.contains(&form.id);
        let look_alone = look.as_ref().filter(|_| !is_joined || water.is_some() || lamp.is_some());
        let model = look_alone.and_then(|look| self.painter.library.standing(look.path, is_open));
        if let Some((look, model)) = look.as_ref().zip(model.as_ref()) {
            if !is_joined {
                self.painter.add(look, model, &place);
            }
            let water = water.and_then(|water| forms.get(water)).map(|water| &water.data);
            self.painter.add_water(model, &place, water);
        }
        if let Some(lamp) = lamp {
            let source = model.map_or(place, |model| mesh::lamp_place(&model.file).in_world(&place, view));
            let area = light::lamp_box(thing, forms, boxes);
            if let Some(found) = light::lamp(&lamp.data, thing, flags, &source, area) {
                let mask = lamp.data.gobo.as_deref().and_then(|name| self.painter.library.mask(name));
                let found = Lamp { mask: mask.is_some().then_some(self.masks.len()), ..found };
                self.lamps.push(PlacedLamp::new(found, &lamp.data, source));
                self.masks.extend(mask);
            }
        }
        look.is_some()
    }

    /// Adds the land of a square of a world and the water on it, if a plugin has any for it.
    fn add_ground(&mut self, world: Link<World>, at: [i16; 2]) -> Result<()> {
        let (game, forms) = (self.game, &self.game.forms);
        let Some(world) = forms.get(world) else { return Ok(()) };
        let Some(cell) = world.data.cells.get(&at).and_then(|&cell| forms.get(cell)) else { return Ok(()) };
        let Some(land) = scene::land_of(game, world, cell)? else { return Ok(()) };
        for ground in &land.grounds {
            self.painter.add_land(forms, ground, &land.place);
        }
        let usual_height = Worldspace::of(world, forms).water_height();
        if let Some(place) = water::place(&cell.data, land.lowest, usual_height)
            && let Some(square) = self.painter.library.standing(water::SQUARE, false)
        {
            let own = cell.data.water.and_then(|water| forms.get(water)).map(|form| &form.data);
            self.painter.add_water(&square, &place, own.or_else(|| scene::usual_water(game, world)));
        }
        Ok(())
    }
}
