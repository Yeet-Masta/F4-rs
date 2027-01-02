//! Bodies that move: a port of the original's engine, Havok.
//!
//! [`Engine`] takes bodies, knows how each of them moves, changes it when it is told to, finds where they touch, and
//! pushes them apart there, while [joints](joint) hold them together, until they come to [rest](sleep). A step has three
//! pieces: [`Engine::begin_step`], then [`Engine::solve`], which takes what else holds bodies, and then
//! [`Engine::finish`].
//!
//! # What a step needs, and where it is
//!
//! | State | Where |
//! |---|---|
//! | Places, boxes and what contacts may still think of them | [`Body`] |
//! | Centers, speeds, masses, and what was in the last step | [`Motion`], by [`Body::motion`] |
//! | Which bodies move, in the order in which pairs are made | [`Engine::awake`] |
//! | Which motions move, in the order in which contacts are solved | [`Engine::cells`] |
//! | What rests, and what is about to wake | [`Islands`] |
//! | What has to be done before the next step | [`Engine::todo`], [`Engine::new_pairs`] |
//! | What touches, and what is remembered of that from step to step | [`Engine::contacts`] |
//! | What pushed in the last step | [`Engine::pushes`] |
//! | Shapes, materials, layers, and all that questions ask | [`World`] |
//! | Joints, and the poses that they pull towards | [`Group`] |
//!
//! # Order
//!
//! The solver works off contacts one after the other, and each changes what the next one sees. So the same bodies give
//! another result in another order. These are kept as in the original:
//!
//! - **The keys of bodies.** The index of a key is the number that the original gives the body. A key is used again only
//!   after [`Engine::prepare`], the one that was freed last first.
//! - **The list of bodies that are awake.** If one leaves it, the last one takes its place.
//! - **The motions in each cell**, in the same way.
//! - **The bodies of a motion.** See [`Motion::bodies`].
//! - **Contacts.** See [`contact`].
//! - **The order in which islands were marked**, which is that in which their bodies become awake.
//!
//! One order differs: where a change wakes several islands at once, the original takes them as its tree of boxes finds
//! them, and here the island with the lowest number comes first.

pub mod body;
mod broad;
pub mod carry;
pub mod cells;
mod change;
pub mod contact;
pub mod grid;
pub mod islands;
pub mod joint;
mod member;
pub mod motion;
mod packed;
pub mod properties;
pub mod quality;
mod reach;
pub mod rules;
pub mod sleep;
pub mod solver;
mod step;
pub mod touches;
pub mod walker;
pub mod weight;

use f4_core::maths::Transform;
use glam::Vec3;
use slotmap::{SecondaryMap, SlotMap};

pub use self::{change::Pivot, member::Weighing};

use self::{
    body::Body,
    broad::Surroundings,
    cells::Cells,
    contact::Contacts,
    grid::{Box16, Grid},
    islands::Islands,
    joint::Held,
    motion::Motion,
    rules::{Exceeded, Rulebook},
    solver::Push,
    touches::Touches,
};
use crate::{
    BodyKey, CharacterKey, Drive, Filter, Layers, METER, Physics, SystemKey, World,
    body::{self as description, BodyState, Change, Pose, System},
    character::{Character, CharacterState, Steering},
    event::Event,
    query::{Hit, Near, Ray, Sought, Sweep},
    shape::Bounds,
};

slotmap::new_key_type! {
    /// How some bodies move that are held together for good.
    pub struct MotionKey;
}

/// A world of bodies that move.
///
/// Bodies can be added, changed and asked for. In a [step](Physics::step) they fall, and are pushed apart where they touch.
/// Joints hold them together until they break. Characters stay where they are put.
#[derive(Debug)]
pub struct Engine {
    world: World,
    bodies: SecondaryMap<BodyKey, Body>,
    motions: SlotMap<MotionKey, Motion>,
    /// Motions that are gone, whose keys are still taken.
    gone: Vec<MotionKey>,
    groups: SecondaryMap<SystemKey, Group>,
    awake: Vec<BodyKey>,
    triggers: Vec<BodyKey>,
    contacts: Contacts,
    cells: Cells,
    moving: Vec<Vec<MotionKey>>,
    islands: Islands,
    woken: Vec<BodyKey>,
    /// The bodies that somebody wants to rest. The next step sees to it.
    tired: Vec<BodyKey>,
    /// The bodies that woke for the last step, and those that came to rest in it.
    roused: Vec<BodyKey>,
    rested: Vec<BodyKey>,
    grid: Grid,
    /// The bodies that are in the world, by their cells on the grid.
    surroundings: Surroundings,
    todo: Vec<Todo>,
    /// Where each body is in the list of what has to be done.
    todo_places: SecondaryMap<BodyKey, usize>,
    new_pairs: Vec<[BodyKey; 2]>,
    /// What pushed in the last step.
    pushes: Vec<Push>,
    /// The first bodies of the joints that broke in the last step.
    broken: Vec<BodyKey>,
    /// How many joints there ever were.
    joints_made: u64,
    /// What surfaces do besides the usual.
    rulebook: Rulebook,
    exceeded: Vec<Exceeded>,
    characters: SlotMap<CharacterKey, (Character, CharacterState)>,
    /// How much faster everything falls after a second, in meters a second.
    gravity: Vec3,
    /// How long the last step was.
    seconds: f32,
}

/// Many threads ask at once.
const _: () = {
    const fn is_shared<T: Send + Sync>() {}
    is_shared::<Engine>();
};

/// What holds the bodies of a [`System`] together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    /// The joints with their bodies.
    pub joints: Vec<Held>,
    /// The pose that they pull towards.
    pub drive: Option<Drive>,
}

/// What has to be done for a body before or in the next step.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Todo {
    /// The body.
    pub body: BodyKey,
    /// Whether contacts with it have to be found anew, although it never moves.
    pub contacts: bool,
    /// Whether the weight of its motion has to be worked out anew.
    pub weight: bool,
    /// Whether it is gone, and its key can be used again.
    pub is_gone: bool,
}

/// How bodies begin.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Start {
    /// They can move at once.
    #[default]
    Awake,
    /// They rest until something wakes them, as what somebody has placed in a room. If they touch something that is
    /// awake, they are too.
    Resting,
}

/// What a change of place does to bodies that rest beside something.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Waking {
    /// Nothing.
    Nobody,
    /// All of them wake, whether it goes or comes.
    #[default]
    All,
    /// Those wake that it did not touch before, or does not touch any more.
    Changed,
}

/// How large a world is, and what it is like.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Space {
    /// Its middle, in units of the game.
    pub center: Vec3,
    /// How long its sides are, in units of the game. What is outside of it cannot be told apart.
    pub size: f32,
    /// How much faster everything falls after a second, in units of the game.
    pub gravity: Vec3,
}

impl Space {
    /// Outside. The original moves the middle along with the player.
    pub const EXTERIOR: Self =
        Self { center: Vec3::ZERO, size: 147_456.0, gravity: Vec3::new(0.0, 0.0, -9.81 * METER) };
}

impl Engine {
    /// A world without bodies.
    pub fn new(layers: Layers, space: Space) -> Self {
        /// How long a step is expected to be before the first one.
        const SECONDS: f32 = 1.0 / 30.0;

        let cells = Cells::new();
        Self {
            world: World::new(layers),
            bodies: SecondaryMap::new(),
            motions: SlotMap::with_key(),
            gone: Vec::new(),
            groups: SecondaryMap::new(),
            awake: Vec::new(),
            triggers: Vec::new(),
            contacts: Contacts::default(),
            moving: vec![Vec::new(); cells.all().len()],
            cells,
            islands: Islands::default(),
            woken: Vec::new(),
            tired: Vec::new(),
            roused: Vec::new(),
            rested: Vec::new(),
            grid: Grid::new(space.center / METER, space.size / METER),
            surroundings: Surroundings::default(),
            todo: Vec::new(),
            todo_places: SecondaryMap::new(),
            new_pairs: Vec::new(),
            pushes: Vec::new(),
            broken: Vec::new(),
            joints_made: 0,
            rulebook: Rulebook::default(),
            exceeded: Vec::new(),
            characters: SlotMap::with_key(),
            gravity: space.gravity / METER,
            seconds: SECONDS,
        }
    }

    /// An empty world whose solver has a single cell, as the original has with one thread. Large groups of bodies come out
    /// a little different then, as the cells decide in which order they are solved.
    pub fn with_one_cell(layers: Layers, space: Space) -> Self {
        Self { cells: Cells::one(), moving: vec![Vec::new()], ..Self::new(layers, space) }
    }

    /// Shapes, materials and places, for questions.
    pub fn world(&self) -> &World {
        &self.world
    }

    /// See [`World::group_for`].
    pub fn group_for(&mut self, first: Filter) -> u16 {
        self.world.group_for(first)
    }

    /// What is known of a body, if it is not gone.
    pub fn details(&self, body: BodyKey) -> Option<&Body> {
        self.bodies.get(body)
    }

    /// All bodies, also those that are hidden, in the order of their numbers.
    pub fn keys(&self) -> Vec<BodyKey> {
        let mut keys: Vec<_> = self.bodies.keys().collect();
        keys.sort_unstable();
        keys
    }

    /// The box that a body can come into during a step, in units of the game. It is made of whole cells of the space, which
    /// are a few units long, and so it is a little larger than the [box around it](World::bounds).
    pub fn reach(&self, body: BodyKey) -> Option<Bounds> {
        let Bounds { min, max } = self.grid.bounds(&self.bodies.get(body)?.bounds);
        Some(Bounds { min: min * METER, max: max * METER })
    }

    /// How a body moves, if it can.
    pub fn motion(&self, body: BodyKey) -> Option<&Motion> {
        self.motions.get(self.bodies.get(body)?.motion?)
    }

    /// The bodies that move or could at any time. Those that only the game moves are among them.
    pub fn awake(&self) -> &[BodyKey] {
        &self.awake
    }

    /// The bodies that only notice what comes into them, by their [description](crate::Body::is_trigger). They can be
    /// hidden.
    pub fn triggers(&self) -> &[BodyKey] {
        &self.triggers
    }

    /// Lets a trigger notice what comes near it instead of what touches it: everything whose [reach](Self::reach) has a cell
    /// in common with its own. That is faster, and early enough for what is fast.
    pub fn notice_boxes(&mut self, trigger: BodyKey) {
        if let Some(body) = self.bodies.get_mut(trigger) {
            body.notices_boxes = true;
        }
    }

    /// What moves and is so far outside of the space that nothing can touch it any more.
    pub fn outside(&self) -> impl Iterator<Item = BodyKey> + use<'_> {
        self.awake.iter().copied().filter(|&key| self.bodies.get(key).is_some_and(|body| body.bounds.is_outside()))
    }

    /// The cells of the solver, each with its motions that are awake.
    pub fn cells(&self) -> impl ExactSizeIterator<Item = (&cells::Cell, &[MotionKey])> {
        self.cells.all().iter().zip(self.moving.iter().map(Vec::as_slice))
    }

    /// The bodies that rest.
    pub fn islands(&self) -> &Islands {
        &self.islands
    }

    /// What has to be done before or in the next step, in the order in which it came up.
    pub fn todo(&self) -> &[Todo] {
        &self.todo
    }

    /// Pairs of bodies for which contacts have to be found although neither has come closer to the other. Some may be gone
    /// by now.
    pub fn new_pairs(&self) -> &[[BodyKey; 2]] {
        &self.new_pairs
    }

    /// The bodies that woke since the last step.
    pub fn woken(&self) -> &[BodyKey] {
        &self.woken
    }

    /// The bodies that somebody wants to [rest](Change::Sleep), which the next step sees to.
    pub fn tired(&self) -> &[BodyKey] {
        &self.tired
    }

    /// What holds the bodies of a system together.
    pub fn group(&self, system: SystemKey) -> Option<&Group> {
        self.groups.get(system)
    }

    /// How much faster everything falls after a second, in meters a second.
    pub fn gravity(&self) -> Vec3 {
        self.gravity
    }

    /// Lets everything fall in another way, in units of the game.
    pub fn set_gravity(&mut self, gravity: Vec3) {
        self.gravity = gravity / METER;
    }

    /// Does what has to be done before things move: weighs what was put together, lets other bodies have the keys of
    /// those that are gone, and wakes what was marked.
    pub fn prepare(&mut self) {
        for todo in self.todo.clone() {
            if todo.weight && !todo.is_gone {
                self.weigh(todo.body);
            }
        }
        let mut left = Vec::new();
        for todo in std::mem::take(&mut self.todo) {
            if todo.is_gone {
                self.world.forget(todo.body);
            } else {
                left.push(Todo { weight: false, ..todo });
            }
        }
        if left.len() < self.todo_places.len() {
            self.world.clean();
            self.contacts.clean();
        }
        self.todo_places = left.iter().enumerate().map(|(place, todo)| (todo.body, place)).collect();
        self.todo = left;
        for motion in self.gone.drain(..) {
            self.motions.remove(motion);
        }
        self.wake_marked();
    }

    /// Remembers the cells of all bodies that are awake, once it is known which others came into them. From the next step
    /// on, these are the [last ones](Body::last_bounds).
    pub fn remember_bounds(&mut self) {
        for key in &self.awake {
            if let Some(body) = self.bodies.get_mut(*key) {
                body.last_bounds = body.bounds;
            }
        }
    }

    /// The first half of a step: [prepares](Self::prepare) it, and finds all [contacts](Self::contacts). Tells what came into
    /// triggers and went out of them.
    pub fn begin_step(&mut self, seconds: f32, events: &mut Vec<Event>) {
        self.prepare();
        self.seconds = seconds;
        let mut touches = Touches::default();
        self.find_contacts(&mut touches);
        self.roused.clone_from(&self.woken);
        touches.tell(events);
    }

    /// Lets `go` move all motions that are awake, and takes their bodies along. This comes after the contacts of a step were
    /// solved, and before it is [finished](Self::finish).
    pub fn go(&mut self, mut go: impl FnMut(&mut Motion)) {
        for motion in self.moving.iter().flatten() {
            if let Some(motion) = self.motions.get_mut(*motion) {
                go(motion);
            }
        }
        self.settle();
        for key in self.awake.clone() {
            self.follow_step(key);
        }
    }

    /// The second half of a step, after [`begin_step`](Self::begin_step) and whatever else is to be done once all contacts are
    /// known: pushes bodies apart, lets them go on and rest, and tells what hit what and which joints broke.
    pub fn end_step(&mut self, events: &mut Vec<Event>) {
        self.solve(&mut ());
        events.extend(self.impacts().map(Event::Hit));
        events.extend(self.broken.iter().map(|&body| Event::Broke { body }));
        self.finish();
    }

    /// Forgets which contacts of moving bodies had to be found anew, as that has happened.
    fn settle(&mut self) {
        for key in &self.awake {
            if let Some(body) = self.bodies.get_mut(*key) {
                (body.needs_contacts, body.drops_contacts, body.has_new_bounds) = (false, false, false);
            }
        }
    }

    /// Forgets what was [to do](Self::todo), the [pairs](Self::new_pairs), and who [woke](Self::woken) or should
    /// [rest](Self::tired), at the end of a step that has seen to it.
    pub fn finish(&mut self) {
        for todo in self.todo.drain(..).filter(|todo| todo.contacts) {
            if let Some(body) = self.bodies.get_mut(todo.body).filter(|body| body.motion.is_none()) {
                body.last_bounds = body.bounds;
                (body.drift.turned, body.drift.moved) = (0, 0);
                body.needs_contacts = false;
                body.drops_contacts = false;
                body.has_new_bounds = false;
            }
        }
        self.todo_places.clear();
        self.new_pairs.clear();
        self.woken.clear();
        self.tired.clear();
    }

    /// The middle of the space, in units of the game.
    pub fn center(&self) -> Vec3 {
        self.grid.center() * METER
    }

    /// Moves the space by whole cells until a point is about in its middle, and returns the bodies that are outside
    /// then. All lengths are in units of the game.
    pub fn recenter(&mut self, center: Vec3) -> Vec<BodyKey> {
        let cells = self.grid.recenter(center / METER);
        let mut outside = Vec::new();
        for key in self.keys() {
            let Some(body) = self.bodies.get(key).filter(|body| body.is_added) else { continue };
            let bounds = body.bounds;
            // How far something goes beyond the border is not known from its cells.
            let bounds = if bounds.is_at_border() { self.reach_of(key) } else { bounds.shifted(cells) };
            let Some(body) = self.bodies.get_mut(key) else { continue };
            body.bounds = bounds;
            let last = body.last_bounds;
            let is_lost = last != Box16::EMPTY && last.is_at_border() && body.motion.is_none();
            if last != Box16::EMPTY {
                body.last_bounds = last.shifted(cells);
            }
            self.surround(key);
            if is_lost {
                self.todo_for(key).contacts = true;
            }
            if bounds.is_outside() {
                outside.push(key);
            }
        }
        outside
    }

    /// What has to be done for a body, to which something can be added.
    fn todo_for(&mut self, body: BodyKey) -> &mut Todo {
        let place = match self.todo_places.get(body) {
            Some(&place) => place,
            None => {
                let place = self.todo.len();
                self.todo_places.insert(body, place);
                self.todo.push(Todo { body, contacts: false, weight: false, is_gone: false });
                place
            }
        };
        &mut self.todo[place]
    }
}

impl Physics for Engine {
    fn add(&mut self, system: &System, place: &Transform) -> SystemKey {
        self.add_as(system, place, Start::Awake)
    }

    fn remove(&mut self, system: SystemKey) {
        self.remove_system(system);
    }

    fn bodies(&self, system: SystemKey) -> &[BodyKey] {
        self.world.bodies(system)
    }

    fn body(&self, body: BodyKey) -> Option<BodyState> {
        self.state(body)
    }

    fn change(&mut self, body: BodyKey, change: Change) {
        self.make(body, change);
    }

    fn sever(&mut self, body: BodyKey) {
        for group in self.groups.values_mut() {
            group.joints.retain(|held| !held.holds(body));
        }
    }

    fn drive(&mut self, system: SystemKey, drive: Option<&Drive>) {
        if let Some(group) = self.groups.get_mut(system) {
            let last = std::mem::replace(&mut group.drive, drive.cloned());
            if last.is_some() || drive.is_some() {
                group.joints.iter_mut().for_each(Held::switch_motors);
            }
        }
    }

    fn ray(&self, ray: &Ray) -> Option<Hit> {
        self.world.ray(ray)
    }

    fn ray_all(&self, ray: &Ray, hits: &mut Vec<Hit>) {
        self.world.ray_all(ray, hits);
    }

    fn sweep(&self, sweep: &Sweep<'_>) -> Option<Hit> {
        self.world.sweep(sweep)
    }

    fn sweep_all(&self, sweep: &Sweep<'_>, hits: &mut Vec<Hit>) {
        self.world.sweep_all(sweep, hits);
    }

    fn closest(&self, near: &Near<'_>, hits: &mut Vec<Hit>) {
        self.world.closest(near, hits);
    }

    fn bodies_in(&self, bounds: Bounds, sought: Sought, bodies: &mut Vec<BodyKey>) {
        self.world.bodies_in(bounds, sought, bodies);
    }

    fn add_character(&mut self, character: &Character, pose: Pose) -> CharacterKey {
        let state = CharacterState { pose, velocity: Vec3::ZERO, stance: Default::default(), support: None, fall: 0.0 };
        self.characters.insert((character.clone(), state))
    }

    fn remove_character(&mut self, character: CharacterKey) {
        self.characters.remove(character);
    }

    fn character(&self, character: CharacterKey) -> Option<CharacterState> {
        self.characters.get(character).map(|(_, state)| *state)
    }

    /// Does nothing yet.
    fn steer(&mut self, _: CharacterKey, _: &Steering) {}

    fn replace_character(&mut self, character: CharacterKey, settings: &Character, pose: Pose) {
        if let Some((known, state)) = self.characters.get_mut(character) {
            known.clone_from(settings);
            state.pose = pose;
        }
    }

    /// Lets everything fall, pushes apart what touches, lets rest what stands still, and tells what came into triggers and
    /// went out of them, and which joints broke. How hard something was hit is in [`Engine::pushes`], and who came to rest
    /// or woke in [`Engine::rested`] and [`Engine::roused`].
    fn step(&mut self, seconds: f32, events: &mut Vec<Event>) {
        self.begin_step(seconds, events);
        self.end_step(events);
    }
}

/// What can move a body by its description, which has no name of its own here.
type Mover = description::Motion;
