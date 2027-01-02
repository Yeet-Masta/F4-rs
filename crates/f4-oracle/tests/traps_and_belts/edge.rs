//! The edge of what is loaded: `LoadedAreaBound` of the game is around a `bhkWorld` of its own, and ours around the same
//! bodies. What is asked of cells, of ways and of things has made-up answers, which are the same for both.

use std::{
    cell::RefCell,
    collections::{BTreeMap, BTreeSet},
    ffi::c_void,
    ptr,
};

use f4_core::{maths::Transform, random::Random};
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_physics::{BodyKey, Bounds, Change, Event, Layers, METER, Physics, Pose, Velocity};
use f4_world::{
    ReferenceKey,
    physics::{
        CellPhysics, Pace,
        edge::{Edge, Guide, Land, Lost, Person},
    },
};
use glam::{Mat3, Vec3, Vec4};
use slotmap::SlotMap;

use crate::{
    both::{self, Kind, Sample, any_turn, any_vector, number, samples},
    original::Number,
    stage::{Stage, prepare},
};

/// What is known of a thing.
#[derive(Clone, Copy, Debug, Default)]
pub struct Known {
    pub is_person: bool,
    /// Where somebody is who walks.
    pub place: Vec3,
    way: Option<Vec3>,
    home: Option<Vec3>,
    height: Option<f32>,
}

/// What the stand-ins of the game's functions answer.
#[derive(Default)]
pub struct Answers {
    pub world: usize,
    pub cell: usize,
    /// All but the walls.
    pub bodies: BTreeSet<Number>,
    /// The place of the thing of each body among the things.
    pub owners: BTreeMap<Number, usize>,
    pub things: Vec<(Known, &'static Memory)>,
    /// The thing that was asked for last.
    pub last: usize,
    pub lands: Vec<(Bounds, Option<f32>)>,
    /// Where people were put, and whose limbs were to be looked after.
    pub put: Vec<Vec3>,
    pub freed: usize,
}

thread_local! {
    pub static ANSWERS: RefCell<Answers> = RefCell::default();
}

pub fn ask<R>(question: impl FnOnce(&mut Answers) -> R) -> R {
    ANSWERS.with_borrow_mut(question)
}

/// Where somebody appears in a cell, for a place in it.
fn arrival(at: Vec3) -> Vec3 {
    Vec3::new(at.x * 0.5, at.y * 0.5, 40.0)
}

/// Each stands for a function of the game, with the arguments that it has as far as they matter.
mod stand_ins {
    use super::*;

    /// `TESObjectCELL::GetbhkWorld`
    pub extern "win64" fn world() -> usize {
        ask(|answers| answers.world)
    }
    /// `TESHavokUtilities::FindBodyIdRef`
    pub extern "win64" fn thing(_: usize, body: Number) -> usize {
        ask(|answers| {
            let Some(&owner) = answers.owners.get(&body) else { return 0 };
            answers.last = owner;
            answers.things[owner].1.address()
        })
    }
    /// `bhkUtilFunctions::GetAVObjectFromBodyID`. Only the walls have none.
    pub extern "win64" fn object(_: usize, body: Number) -> usize {
        ask(|answers| usize::from(answers.bodies.contains(&body)))
    }
    /// `TES::GetCellForPoint`
    pub extern "win64" fn cell() -> usize {
        ask(|answers| answers.cell)
    }
    /// What finds the next triangle of a navigation mesh.
    pub unsafe extern "win64" fn way(location: *mut u8) -> bool {
        const TRIANGLE: usize = 0x28;
        let Some(way) = ask(|answers| answers.things[answers.last].0.way) else { return false };
        // SAFETY: a `BSPathingLocation` begins with its place, and has the number of its triangle here.
        unsafe {
            location.cast::<[f32; 3]>().write(way.to_array());
            location.add(TRIANGLE).cast::<u16>().write(7);
        }
        true
    }
    /// `Actor::GetEditorLocationInteriorCell`
    pub extern "win64" fn cell_of_home() -> usize {
        ask(|answers| answers.things[answers.last].0.home.map_or(0, |_| answers.cell))
    }
    /// The virtual `TESObjectREFR::GetEditorLocation`
    pub unsafe extern "win64" fn home(_: usize, place: *mut [f32; 3]) -> bool {
        let Some(home) = ask(|answers| answers.things[answers.last].0.home) else { return false };
        // SAFETY: the game has a place for the answer.
        unsafe { place.write(home.to_array()) };
        true
    }
    /// `Pathing::GetNavMeshZForLocation`, whose fifth argument is the place for the answer.
    pub unsafe extern "win64" fn height(_: usize, _: usize, _: usize, _: usize, height: *mut f32) -> bool {
        let Some(known) = ask(|answers| answers.things[answers.last].0.height) else { return false };
        // SAFETY: as above.
        unsafe { height.write(known) };
        true
    }
    /// `TESObjectCELL::GetCOCPlacementInfo`
    pub unsafe extern "win64" fn arrive(_: usize, place: *mut [f32; 3]) {
        // SAFETY: as above. The place is where the thing would be otherwise.
        unsafe { place.write(arrival((*place).into()).to_array()) };
    }
    /// The virtual `TESObjectREFR::SetPosition`
    pub unsafe extern "win64" fn put(_: usize, place: *const [f32; 3]) {
        // SAFETY: the game hands over a place.
        let place = unsafe { *place };
        ask(|answers| answers.put.push(place.into()));
    }
    /// `Actor::GetRagdollPenetrationUtil`, which has nothing to give here.
    pub extern "win64" fn limbs() -> bool {
        ask(|answers| answers.freed += 1);
        false
    }
    /// `GridCellArray::Get`. Cells are their own numbers, but for the first one, as 0 would be none.
    pub unsafe extern "win64" fn cell_of_grid(grid: *const Memory, x: u32, y: u32) -> usize {
        // SAFETY: the grid of the test, whose cells begin here.
        unsafe { (*grid).address() + GRID_CELLS + (x * (*grid).get::<u32>(GRID_SIZE) + y) as usize * 8 }
    }
    /// What gives the ground of a cell for its extra data, which is the number of the cell here.
    pub extern "win64" fn ground(number: usize) -> usize {
        number
    }
    /// `CellHfCollision::CalcAabb`
    pub unsafe extern "win64" fn size(number: usize, bounds: *mut [[f32; 4]; 2]) {
        let Bounds { min, max } = ask(|answers| answers.lands[number - 1].0);
        // SAFETY: a `hkAabb`.
        unsafe {
            let [low, high] = (*bounds).map(|corner| Vec4::from(corner).truncate());
            *bounds = [low.min(min / METER), high.max(max / METER)].map(|corner| corner.extend(0.0).to_array());
        }
    }
    /// `TESObjectCELL::GetMaxHeight`
    pub unsafe extern "win64" fn highest(cell: *const Memory, height: *mut f32) -> bool {
        // SAFETY: one of the cells of the test, and a place for the answer.
        unsafe {
            let known = ask(|answers| answers.lands[(*cell).get::<usize>(EXTRA) - 1].1);
            known.map(|known| height.write(known)).is_some()
        }
    }
}

const GRID_SIZE: usize = 0x10;
const LEAVING: usize = 0x40;
const GRID_CELLS: usize = 0x100;
/// Where a cell has its state and its extra data.
pub const STATE: usize = 0x44;
const EXTRA: usize = 0x48;
pub const LOADED: u8 = 8;

pub fn replace(game: &mut Game) {
    prepare(game);
    let replaced: [(usize, *const c_void); 16] = [
        (0x1_403b_49a0, stand_ins::world as *const c_void),
        (0x1_4063_baf0, stand_ins::thing as *const c_void),
        (0x1_41d8_c5f0, stand_ins::object as *const c_void),
        (0x1_400f_8c40, stand_ins::cell as *const c_void),
        // Makes a `BSPathingLocation`, and destroys it.
        (0x1_4076_8690, nothing as *const c_void),
        (0x1_4248_91c0, nothing as *const c_void),
        (0x1_4248_a810, stand_ins::way as *const c_void),
        (0x1_40d7_5490, stand_ins::cell_of_home as *const c_void),
        (0x1_4076_b890, stand_ins::height as *const c_void),
        (0x1_403b_afb0, stand_ins::arrive as *const c_void),
        (0x1_40d7_3bd0, stand_ins::limbs as *const c_void),
        (0x1_401d_2d00, stand_ins::cell_of_grid as *const c_void),
        (0x1_4009_5130, stand_ins::ground as *const c_void),
        (0x1_4005_c3f0, stand_ins::size as *const c_void),
        (0x1_403b_6c80, stand_ins::highest as *const c_void),
        // `Actor::GetCharController`
        (0x1_40d7_3a00, nothing as *const c_void),
    ];
    for (address, function) in replaced {
        // SAFETY: the signatures of these functions, as far as their stand-ins look at the arguments.
        unsafe { game.replace(address, function) };
    }
}

/// A `TESObjectREFR`, as far as the game looks at it here.
pub fn reference(known: &Known) -> &'static Memory {
    const KIND: usize = 0x1a;
    const CELL: usize = 0xb8;
    const PLACE: usize = 0xd0;
    const HOME: usize = 0x2d8;
    const GET_HOME: usize = 0x268;
    const PUT: usize = 0x650;
    const PERSON: u8 = 0x41;

    let (functions, thing) = (Box::leak(Memory::new()), Box::leak(Memory::new()));
    functions.set(GET_HOME, stand_ins::home as *const c_void);
    functions.set(PUT, stand_ins::put as *const c_void);
    thing.set(0, functions.address());
    thing.set(KIND, if known.is_person { PERSON } else { 0x40 });
    thing.set(CELL, ask(|answers| answers.cell));
    thing.set(PLACE, known.place.to_array());
    thing.set(HOME, known.home.unwrap_or_default().to_array());
    thing
}

/// A `LoadedAreaBound`.
pub struct Theirs<'a> {
    game: &'a Game,
    pub bound: &'static mut Memory,
    grid: Option<&'static Memory>,
}

impl<'a> Theirs<'a> {
    pub fn new(game: &'a Game) -> Self {
        let bound = Box::leak(Memory::new());
        // SAFETY: the signatures of `InitSDM` and of the constructor.
        unsafe {
            game.function::<unsafe extern "win64" fn()>(0x1_4063_71f0)();
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4063_6550)(bound);
        }
        Self { game, bound, grid: None }
    }

    /// `LoadedAreaBound::Update`
    fn update(&mut self) {
        let grid = self.grid.map_or(ptr::null(), ptr::from_ref);
        // SAFETY: its signature.
        unsafe {
            type Update = unsafe extern "win64" fn(*mut Memory, usize, *const Memory);
            self.game.function::<Update>(0x1_4063_66a0)(self.bound, ask(|answers| answers.cell), grid);
        }
    }

    /// The box that it keeps things in, in units of the game.
    fn inside(&self) -> Bounds {
        const INSIDE: usize = 0x10;
        let [min, max] = self.bound.get::<[Vec4; 2]>(INSIDE).map(|corner| corner.truncate() * METER);
        Bounds { min, max }
    }

    /// What has come to which wall since the last frame.
    fn hits(&self) -> BTreeSet<(Number, usize)> {
        /// A list of a body with the body of a wall each, and how many there are.
        const HITS: usize = 0x1_459d_b768;
        const COUNT: usize = 0x1_459d_b778;
        const WALLS: usize = 0x1_459d_b700;
        // SAFETY: these globals, and the signature of `bhkNPCollisionObject::GetBodyId`.
        unsafe {
            let hits = *self.game.global::<*const [Number; 2]>(HITS);
            if hits.is_null() {
                return BTreeSet::new();
            }
            let walls = (*self.game.global::<[usize; 6]>(WALLS)).map(|wall| {
                let mut body = 0;
                let find: unsafe extern "win64" fn(usize, *mut Number) -> usize = self.game.function(0x1_41d7_f7c0);
                find(wall, &raw mut body);
                body
            });
            let hits = std::slice::from_raw_parts(hits, *self.game.global::<u32>(COUNT) as usize);
            hits.iter().map(|&[body, wall]| (body, walls.iter().position(|other| *other == wall).unwrap())).collect()
        }
    }

    /// Lets go of the walls: `LoadedAreaBound::Clear`.
    fn clear(&mut self) {
        // SAFETY: its signature.
        unsafe { self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4063_7140)(self.bound) };
    }
}

/// Our side of the same answers.
#[derive(Default)]
pub struct Ours {
    pub things: Vec<(ReferenceKey, Known)>,
    pub owners: BTreeMap<BodyKey, usize>,
    pub put: Vec<Vec3>,
    pub freed: usize,
}

impl Ours {
    fn known(&self, thing: ReferenceKey) -> Known {
        self.things.iter().find(|(key, _)| *key == thing).unwrap().1
    }
}

impl Guide for Ours {
    fn thing_of(&self, body: BodyKey) -> Option<Lost> {
        let (thing, known) = self.things[*self.owners.get(&body)?];
        let person = known.is_person.then_some(Person { place: known.place, is_leaving: false });
        Some(Lost { thing, person })
    }
    fn nearest_way(&self, thing: ReferenceKey, _: Vec3) -> Option<Vec3> {
        self.known(thing).way
    }
    fn home(&self, thing: ReferenceKey) -> Option<Vec3> {
        self.known(thing).home
    }
    fn height_of_way(&self, thing: ReferenceKey, _: Vec3) -> Option<f32> {
        self.known(thing).height
    }
    fn arrival(&self, _: Option<ReferenceKey>, at: Vec3) -> Option<Vec3> {
        Some(arrival(at))
    }
    fn put(&mut self, _: ReferenceKey, place: Vec3) {
        self.put.push(place);
    }
    fn free_limbs(&mut self, _: ReferenceKey) {
        self.freed += 1;
    }
}

/// Both worlds with the same bodies.
struct Worlds<'a> {
    stage: Stage<'a>,
    theirs: Theirs<'a>,
    ours: CellPhysics,
    edge: Edge,
    guide: Ours,
    bodies: Vec<(BodyKey, Number)>,
    pace: Pace,
    keys: SlotMap<ReferenceKey, ()>,
}

fn layers() -> Layers {
    Layers { collides: [u64::MAX; 64], triggers: 0 }
}

impl<'a> Worlds<'a> {
    fn new(game: &'a Game, is_room: bool) -> Self {
        const FLAGS: usize = 0x40;
        let stage = Stage::new(game, is_room, Vec3::ZERO);
        stage.forget_time();
        let cell = Box::leak(Memory::new());
        cell.set(FLAGS, u32::from(is_room));
        cell.set(STATE, LOADED);
        ANSWERS.set(Answers { world: stage.address, cell: cell.address(), ..Answers::default() });
        let ours = if is_room { CellPhysics::of_room } else { CellPhysics::outside }(layers(), Vec3::ZERO);
        Self {
            stage,
            theirs: Theirs::new(game),
            ours,
            edge: Edge::default(),
            guide: Ours::default(),
            bodies: Vec::new(),
            pace: Pace::default(),
            keys: SlotMap::with_key(),
        }
    }

    fn add(&mut self, sample: &Sample, pose: Pose, known: Option<Known>) {
        let place = Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 };
        let system = self.ours.engine.add(&sample.ours, &place);
        let key = self.ours.engine.bodies(system)[0];
        let group = self.ours.engine.world().filter(key).unwrap().group;
        let number = self.stage.physics.add(sample.theirs, pose, group, false).bodies()[0];
        self.bodies.push((key, number));
        ask(|answers| answers.bodies.insert(number));
        let Some(known) = known else { return };
        let thing = reference(&known);
        self.guide.owners.insert(key, self.guide.things.len());
        self.guide.things.push((self.keys.insert(()), known));
        ask(|answers| {
            answers.owners.insert(number, answers.things.len());
            answers.things.push((known, thing));
        });
    }

    /// Lets both go on for a frame, and then look at the edge. Returns which bodies have come to which walls, in ours and in
    /// that of the game.
    fn go_on(&mut self, seconds: f32) -> [BTreeSet<(Number, usize)>; 2] {
        self.stage.set_time(seconds, 1.0);
        let steps = self.pace.begin_frame(seconds, 1.0);
        self.stage.update();
        let mut events = Vec::new();
        self.ours.update(&mut self.pace, &steps, &mut [], &mut events);
        for event in &events {
            self.edge.hear(event, &self.ours.engine);
        }
        let first = self.ours.engine.triggers()[0];
        let ours = events.iter().filter_map(|event| match *event {
            Event::Entered { trigger, body } => Some((number(body), (number(trigger) - number(first)) as usize)),
            _ => None,
        });
        let hits = [ours.collect(), self.theirs.hits()];
        // So that both begin from the same state.
        self.follow();
        self.theirs.update();
        self.edge.update(&mut self.ours.engine, &mut self.guide);
        hits
    }

    /// Takes all bodies of ours to where they are in the world of the game, so that the next frame begins from the same state.
    fn follow(&mut self) {
        let Self { stage, ours, bodies, .. } = self;
        ours.engine.go(|motion| {
            let number = bodies.iter().find(|(key, _)| *key == motion.bodies[0]).unwrap().1;
            let key = stage.physics.body(number).motion;
            let [steps, sights] = stage.physics.rest_of(key);
            (motion.rest.steps, motion.rest.sights) = (steps, (sights != u8::MAX).then_some(sights));
            let theirs = stage.physics.motion(key);
            motion.center = theirs.center.vector();
            // Of two that mean the same rotation, both worlds may have begun with another one.
            let axes = theirs.axes.rotation();
            motion.axes = if axes.dot(motion.axes) < 0.0 { -axes } else { axes };
            (motion.velocity, motion.spin) = (theirs.velocity.vector(), theirs.spin.vector());
            (motion.last_velocity, motion.last_spin) = (theirs.last_velocity.vector(), theirs.last_spin.vector());
        });
    }

    /// How far each body is from where it is in the world of the game, in meters, and how much its velocity differs.
    fn apart(&self) -> Vec<(Number, [f32; 2])> {
        let moving = self.bodies.iter().filter(|(key, _)| self.ours.engine.motion(*key).is_some());
        let difference = |&(key, number): &(BodyKey, Number)| {
            let own = self.ours.engine.motion(key).unwrap();
            let other = self.stage.physics.motion(self.stage.physics.body(number).motion);
            let differences = [(own.center, other.center), (own.velocity, other.velocity), (own.spin, other.spin)];
            let [center, velocity, spin] = differences.map(|(own, other)| own.distance(other.vector()));
            (number, [center, velocity.max(spin)])
        };
        moving.map(difference).collect()
    }
}

pub fn any_known(random: &mut Random) -> Option<Known> {
    let place = |random: &mut Random| (random.below(2) == 0).then(|| any_vector(random) * 9.0 * METER);
    (random.below(4) != 0).then(|| Known {
        is_person: random.below(3) == 0,
        place: any_vector(random) * 20.0 * METER,
        way: place(random),
        home: place(random),
        height: (random.below(2) == 0).then(|| random.signed_unit() * 100.0),
    })
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn what_comes_to_the_edge_comes_back_as_in_the_game() {
    /// How long a cell of the space of a room is, in meters. Those outside are shorter.
    const CELL: f32 = 3250.0 / 32_767.0 + 1e-3;
    const FRAMES: usize = 240;
    let mut game = game();
    replace(&mut game);
    let [floors, movers] = [Kind::FixedSolid, Kind::Solid].map(|kind| samples(&game, 97, kind));
    let mut random = Random::new(16);
    let (mut hits, mut corners, mut others, mut cells) = ([0; 2], 0, 0, 0);
    for round in 0..40 {
        let is_room = round % 2 == 0;
        let (mut worlds, lands) = any_worlds(&game, is_room, &floors, &movers, &mut random);
        // Both measure what is loaded, build walls and bring back what is outside.
        worlds.theirs.update();
        let loaded = if is_room { worlds.ours.size_of_room() } else { worlds.ours.size_of_lands(&lands) };
        worlds.edge.build(&mut worlds.ours, loaded.unwrap(), &mut worlds.guide);
        let [ours, theirs] = [worlds.edge.inside().unwrap(), worlds.theirs.inside()];
        assert!(ours.min.abs_diff_eq(theirs.min, 0.1) && ours.max.abs_diff_eq(theirs.max, 0.1), "{ours:?}, {theirs:?}");
        for (body, [way, speed]) in worlds.apart() {
            // How high something is counts in cells, and the last bit of a number decides which one it is now and then.
            assert!(way < CELL && speed < 1e-3, "{body} in {round}: {way} meters and {speed} meters a second");
            cells += usize::from(way > 1e-3);
        }
        for frame in 0..FRAMES {
            // Somebody throws things about.
            if frame % 80 == 0 {
                for &(key, number) in &worlds.bodies[2..] {
                    let (velocity, spin) = (any_vector(&mut random) * 20.0, any_vector(&mut random));
                    let change = Velocity { linear: velocity * METER, angular: spin };
                    worlds.ours.engine.change(key, Change::Velocity(change));
                    worlds.stage.physics.set_speed(number, velocity, spin);
                }
            }
            let [ours, theirs] = worlds.go_on(1.0 / 60.0);
            let apart = worlds.apart();
            if ours != theirs {
                // One of both was a cell nearer to a wall.
                others += 1;
                continue;
            }
            hits[usize::from(is_room)] += ours.len();
            for (body, [way, speed]) in apart {
                if ours.iter().filter(|(other, _)| *other == body).count() > 1 {
                    // The tree of the game decides which wall it tells of first, and that one throws it back.
                    corners += 1;
                    continue;
                }
                assert!(
                    way < CELL && speed < 1e-2,
                    "{body} in {round}, {frame}: {way} meters, {speed} meters a second"
                );
                cells += usize::from(way > 1e-3);
            }
        }
        worlds.theirs.clear();
    }
    println!(
        "{hits:?} times something came to a wall outside and in rooms, {corners} times to two at once; in {others} frames \
         only in one world, and {cells} came back a cell higher in one"
    );
    assert!(hits.iter().all(|&hits| hits > 100), "{hits:?}");
    assert!(others < 15 && corners < 100 && cells < 10);
}

/// Two worlds with two pieces of ground and three things, some of which are outside of what is loaded.
fn any_worlds<'a>(
    game: &'a Game,
    is_room: bool,
    floors: &[Sample],
    movers: &[Sample],
    random: &mut Random,
) -> (Worlds<'a>, Vec<Land>) {
    let (mut worlds, mut lands) = (Worlds::new(game, is_room), Vec::new());
    for _ in 0..2 {
        let pose = Pose { position: any_vector(random) * 4.0 * METER, ..Pose::default() };
        let floor = &floors[random.below(floors.len() as u32) as usize];
        worlds.add(floor, pose, None);
        let highest = (random.below(2) == 0).then(|| random.signed_unit() * 1000.0);
        lands.push(Land { ground: vec![worlds.bodies.last().unwrap().0], highest });
    }
    for _ in 0..3 {
        let pose = Pose { position: any_vector(random) * 12.0 * METER, rotation: any_turn(random) };
        let known = any_known(random);
        worlds.add(&movers[random.below(movers.len() as u32) as usize], pose, known);
    }
    if !is_room {
        give_lands(&mut worlds, &lands);
    }
    (worlds, lands)
}

thread_local! {
    static LEFT: RefCell<Vec<Number>> = const { RefCell::new(Vec::new()) };
}

/// Hears of a `hknpBodyExitedBroadPhaseEvent`.
unsafe extern "win64" fn leaves(_: *const c_void, event: *const [u32; 3]) {
    // SAFETY: the number of the body comes after the first two numbers.
    LEFT.with_borrow_mut(|left| left.push(unsafe { (*event)[2] }));
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn what_leaves_the_world_comes_back_as_in_the_game() {
    const LEAVES: i32 = 12;
    let mut game = game();
    replace(&mut game);
    let [floors, movers] = [Kind::FixedSolid, Kind::Solid].map(|kind| samples(&game, 97, kind));
    let mut random = Random::new(17);
    let mut frames = 0;
    for round in 0..20 {
        let (mut worlds, _) = any_worlds(&game, true, &floors, &movers, &mut random);
        worlds.stage.physics.listen(LEAVES, leaves);
        // One is near the side of the world, and goes out of it.
        let out = any_vector(&mut random).normalize();
        let border = out * (CellPhysics::SIZE_OF_ROOM / 2.0 / out.abs().max_element() - METER);
        let sample = &movers[random.below(movers.len() as u32) as usize];
        worlds.add(sample, Pose { position: border, ..Pose::default() }, any_known(&mut random));
        let &(key, number) = worlds.bodies.last().unwrap();
        for _ in 0..30 {
            worlds
                .ours
                .engine
                .change(key, Change::Velocity(Velocity { linear: out * 30.0 * METER, ..Velocity::default() }));
            worlds.stage.physics.set_speed(number, out * 30.0, Vec3::ZERO);
            worlds.stage.set_time(1.0 / 60.0, 1.0);
            let steps = worlds.pace.begin_frame(1.0 / 60.0, 1.0);
            worlds.stage.update();
            worlds.ours.update(&mut worlds.pace, &steps, &mut [], &mut Vec::new());
            let theirs = LEFT.take();
            if steps.count > 0 {
                let ours = worlds.ours.engine.outside().next().map(|key| both::number(key));
                assert_eq!(ours, theirs.first().copied(), "{round}");
                frames += usize::from(ours.is_some());
            }
        }
        assert!(worlds.ours.engine.outside().next().is_some());
        // From there, both bring it back.
        worlds.theirs.update();
        let loaded = worlds.ours.size_of_room().unwrap();
        worlds.edge.build(&mut worlds.ours, loaded, &mut worlds.guide);
        worlds.edge.update(&mut worlds.ours.engine, &mut worlds.guide);
        worlds.theirs.clear();
        let (_, [way, speed]) = *worlds.apart().last().unwrap();
        assert!(way < 1e-3 && speed < 1e-3, "{way} meters and {speed} meters a second in {round}");
    }
    assert!(frames > 100, "only {frames} steps with something outside");
}

/// Lets the game know of cells outside, of which the last one is being taken away.
fn give_lands(worlds: &mut Worlds, lands: &[Land]) {
    let grid = Box::leak(Memory::new());
    grid.set(GRID_SIZE, 1_u32);
    let [leaving, all] = [(); 2].map(|()| Box::leak(Memory::new()));
    for (index, land) in lands.iter().enumerate() {
        let bounds = worlds.ours.engine.world().bounds(land.ground[0]).unwrap();
        ask(|answers| answers.lands.push((bounds, land.highest)));
        let cell = Box::leak(Memory::new());
        cell.set(EXTRA, index + 1);
        cell.set(STATE, LOADED);
        if index + 1 < lands.len() {
            grid.set(GRID_CELLS, cell.address());
        } else {
            all.set(0, cell.address());
        }
    }
    leaving.set(0, 0_u32);
    grid.set(LEAVING, all.address());
    grid.set(LEAVING + 0x10, 1_u32);
    worlds.theirs.grid = Some(grid);
}
