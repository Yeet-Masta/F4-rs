//! `f4_ai::looking::tracking` against the game: heads, eyes and lids of somebody in a made-up world, frame by frame.

use std::{
    ffi::c_void,
    sync::{
        Mutex, PoisonError,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_ai::{
    faces::{
        Blink, BlinkSettings, EXPRESSIONS, Emotions, Expressions, Face, FaceFrame, FaceRules, FaceSettings, Speech,
    },
    looking::{
        EyeSettings, EyeView, Eyes, HeadTracking, LookSettings, Observer, Reason, Viewer,
        tracking::{
            Body, Fight, Goal, Model, Moment, Path, PathSettings, Request, SceneRole, Surroundings, Thing, ThingKind,
            Tracking, TrackingRules, TrackingSettings, Walker,
        },
    },
};
use f4_core::{formulas::BodySize, random::Random};
use f4_formats::face::read_emotions;
use f4_oracle::game::{Game, game};
use f4_world::ReferenceKey;
use glam::{EulerRot, Mat3, Vec2, Vec3};
use proptest::prelude::*;
use slotmap::SlotMap;

/// How many things there are. The first is the one whose head turns.
const THINGS: usize = 6;
/// Behind what the game looks at in a reference, and what stand-ins answer about it.
const SIZE: usize = 0xe00;
/// Where a reference counts who uses it.
const USERS: usize = 0x28;
/// Enough users that the game does not take something down.
const IN_USE: u32 = 5;
/// Where an actor has the part that holds its behavior graphs, and the one that knows how it moves.
const GRAPHS: usize = 0x48;
const STATE: usize = 0x128;

/// What stand-ins answer about a reference. It lies in the reference, where the game does not look.
mod answer {
    pub const DISTANCE: usize = 0xd00;
    pub const BEST: usize = 0xd04;
    pub const SPEED: usize = 0xd08;
    pub const LENGTH: usize = 0xd0c;
    pub const LOOKED_AT: usize = 0xd10;
    pub const FEET: usize = 0xd20;
    pub const EYE_PLACE: usize = 0xd30;
    pub const MODEL: usize = 0xd40;
    pub const SCENE: usize = 0xd48;
    /// The object in its model that stands for its eyes.
    pub const EYES: usize = 0xd50;
    pub const FACE: usize = 0xd58;
    pub const IS_MISSING: usize = 0xd60;
    pub const CAN_BE_SEEN: usize = 0xd61;
    pub const IS_DEAD: usize = 0xd62;
    pub const MOVES: usize = 0xd63;
    pub const IS_PATHING: usize = 0xd64;
    pub const AVOIDS_TALK: usize = 0xd65;
    pub const IS_MOBILE: usize = 0xd66;
    pub const IN_COMBAT: usize = 0xd67;
    pub const TALKS: usize = 0xd68;
    pub const IN_THIRD_PERSON: usize = 0xd69;
    pub const HEAD_IS_AT_END: usize = 0xd6a;
}

/// What stand-ins answer about the process of an actor, behind what the game looks at there.
mod process {
    pub const BODY: usize = 0x200;
    pub const PACKAGE: usize = 0x208;
    /// What is known of the player: 0 if nothing is.
    pub const DETECTION: usize = 0x210;
}

/// Where the objects that stand for the path and for the place that the body faces have their numbers.
mod path {
    pub const START: usize = 0x10;
    pub const DIRECTION: usize = 0x20;
    pub const LENGTH: usize = 0x30;
    pub const HAS_POINTS: usize = 0x34;
    pub const HAS_GOAL: usize = 0x35;
    pub const IS_FACED: usize = 0x10;
}

/// Memory that the game takes for one of its objects. All of it is zero at first.
struct Object(Box<[u128]>);

impl Object {
    fn new(size: usize) -> Self {
        Self(vec![0; size.div_ceil(16)].into())
    }

    /// A table of functions that do nothing, but for some.
    fn functions(functions: &[(usize, *const c_void)]) -> Self {
        let table = Self::new(0x1000);
        for offset in (0..0x1000).step_by(8) {
            table.set(offset, nothing as *const () as usize);
        }
        for &(offset, function) in functions {
            table.set(offset, function.addr());
        }
        table
    }

    fn address(&self) -> usize {
        self.0.as_ptr().expose_provenance()
    }

    fn place<T>(&self, offset: usize) -> *mut T {
        assert!(offset + size_of::<T>() <= size_of_val(&*self.0));
        // The game changes the memory behind Rust's back, so that all goes through the exposed address.
        std::ptr::with_exposed_provenance_mut(self.address() + offset)
    }

    fn set<T: Copy>(&self, offset: usize, value: T) {
        // SAFETY: `place` has checked that it lies within the object, which only this thread uses.
        unsafe { self.place::<T>(offset).write_unaligned(value) };
    }

    fn get<T: Copy>(&self, offset: usize) -> T {
        // SAFETY: as in `set`. Tests only ask for numbers and arrays of them.
        unsafe { self.place::<T>(offset).read_unaligned() }
    }
}

/// Changes a global variable of the game.
fn set_global<T>(game: &Game, address: usize, value: T) {
    // SAFETY: the tests give the address and type of a variable, and nothing else runs in the game.
    unsafe { *game.global::<T>(address) = value };
}

/// The address of the first of the references, which lie behind each other. The handle of each is its number, from 1.
static REFERENCES: AtomicUsize = AtomicUsize::new(0);

/// What the game has done with the body, and whom it has met.
static DONE: Mutex<Vec<Done>> = Mutex::new(Vec::new());

/// A [`Request`], as the game makes it.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Done {
    /// Two handles.
    Meet(u32, u32),
    /// The place, and then how exactly and how fast.
    Face(Vec3, [f32; 3]),
    StopFacing,
    TurnTo(Vec3, f32),
}

fn done(what: Done) {
    DONE.lock().unwrap_or_else(PoisonError::into_inner).push(what);
}

extern "win64" fn nothing() -> usize {
    0
}

/// A function that answers with what lies `AT` a place in its first argument, which is a part of an object that begins
/// `PART` bytes behind its start.
extern "win64" fn of_first<T: Copy, const AT: usize, const PART: usize>(part: *const u8) -> T {
    // SAFETY: the game gives one of the objects of this test, which have an answer of this type there.
    unsafe { part.sub(PART).add(AT).cast::<T>().read_unaligned() }
}

/// The same for the second argument.
extern "win64" fn of_second<T: Copy, const AT: usize>(_first: usize, object: *const u8) -> T {
    of_first::<T, AT, 0>(object)
}

/// A function that gives its first argument, or what lies `AT` a place in it.
extern "win64" fn same<const AT: usize>(object: usize) -> usize {
    object + AT
}

/// A function that writes a place, which lies `AT` a place in its first argument, to where the second one says.
extern "win64" fn place_of<const AT: usize>(object: *const u8, place: *mut Vec3) -> *mut Vec3 {
    // SAFETY: as in `of_first`, and the game gives a place for the result.
    unsafe { *place = of_first::<Vec3, AT, 0>(object) };
    place
}

/// Stands in for the function that gives the handle of a reference.
extern "win64" fn handle_of(handle: *mut u32, reference: usize) -> *mut u32 {
    let first = REFERENCES.load(Ordering::Relaxed);
    // SAFETY: the game gives a place for the handle.
    unsafe { *handle = if reference == 0 { 0 } else { ((reference - first) / SIZE) as u32 + 1 } };
    handle
}

/// Stands in for the functions that find the reference for a handle. They count who uses it, which the game takes back
/// afterwards.
extern "win64" fn find(handle: *const u32, found: *mut usize) -> bool {
    // SAFETY: the game gives a handle, and a place for the reference.
    unsafe {
        let handle = *handle as usize;
        let reference = REFERENCES.load(Ordering::Relaxed) + handle.saturating_sub(1) * SIZE;
        let is_there = handle != 0 && !of_first::<bool, { answer::IS_MISSING }, 0>(reference as *const u8);
        *found = if is_there { reference } else { 0 };
        if is_there {
            *((reference + USERS) as *mut u32) += 1;
        }
        is_there
    }
}

/// Stands in for the function that looks for the best default target.
extern "win64" fn best(actor: *const u8, found: *mut usize) {
    // SAFETY: the game gives one of the references and a place for the result, which is empty.
    unsafe { find(actor.add(answer::BEST).cast(), found) };
}

/// Stands in for the function that finds a part of a model. The head part of somebody is the actor here, so that the
/// name of the eyes lies in the actor.
extern "win64" fn part(model: *const usize, name: usize) -> usize {
    const MADE_TO_BE_LOOKED_AT: usize = 0x1458d53f0;
    const NAME: usize = 0x170;

    if name == MADE_TO_BE_LOOKED_AT {
        // SAFETY: models of this test are the address of that part.
        unsafe { model.read() }
    } else {
        of_first::<usize, { answer::EYES }, NAME>(name as *const u8)
    }
}

/// Stands in for `AIProcess::CreateActorKnowledge`, which knows nothing of somebody about themselves.
extern "win64" fn knowledge(process: usize, owner: usize, target: usize) -> usize {
    if owner == target { 0 } else { process }
}

/// Stands in for `ActorKnowledge::RequestDetectionState`.
extern "win64" fn detection(process: *const u8, priority: u32) -> usize {
    const NORMAL: u32 = 3;
    if priority == NORMAL { of_first::<usize, { process::DETECTION }, 0>(process) } else { 0 }
}

/// Stands in for `PlayerCamera::QCameraEquals`.
extern "win64" fn is_camera(camera: *const u32, state: u32) -> bool {
    // SAFETY: the camera of this test begins with its state.
    unsafe { camera.read() == state }
}

extern "win64" fn point_on_path(path: *const u8, distance: f32, place: *mut Vec3) -> bool {
    let is_there = of_first::<bool, { path::HAS_POINTS }, 0>(path);
    if !is_there || distance > of_first::<f32, { path::LENGTH }, 0>(path) {
        return false;
    }
    let start = of_first::<Vec3, { path::START }, 0>(path);
    // SAFETY: the game gives a place for the result, here and in the next two functions.
    unsafe { *place = start + of_first::<Vec3, { path::DIRECTION }, 0>(path) * distance };
    true
}

extern "win64" fn distance_to_goal(path: *const u8, distance: *mut f32) -> bool {
    // SAFETY: see above.
    unsafe { *distance = of_first::<f32, { path::LENGTH }, 0>(path) };
    of_first::<bool, { path::HAS_GOAL }, 0>(path)
}

extern "win64" fn goal(path: *const u8, place: *mut Vec3, _radius: *mut f32) -> bool {
    let length = of_first::<f32, { path::LENGTH }, 0>(path);
    let start = of_first::<Vec3, { path::START }, 0>(path);
    // SAFETY: see above.
    unsafe { *place = start + of_first::<Vec3, { path::DIRECTION }, 0>(path) * length };
    true
}

/// Stands in for the function that gives an interface of whoever moves somebody. Here it has the two at its start.
extern "win64" fn interface(mover: *const usize, name: usize) -> usize {
    let index = match name {
        0x1465948e0 => 1,
        0x146594890 => 2,
        _ => return 0,
    };
    // SAFETY: the object of this test, which has them behind its table.
    unsafe { mover.add(index).read() }
}

/// Stands in for the function that reads a variable of a behavior graph.
extern "win64" fn graph_variable(graphs: *const u8, name: usize, value: *mut bool) -> bool {
    const OUT_OF_RANGE: usize = 0x1458d5218;
    assert_eq!(name, OUT_OF_RANGE);
    // SAFETY: the game gives a place for the value.
    unsafe { *value = of_first::<bool, { answer::HEAD_IS_AT_END }, GRAPHS>(graphs) };
    true
}

extern "win64" fn face_place(_actor: usize, place: *const Vec3, tolerance: f32, speed: f32, acceleration: f32) {
    // SAFETY: the game gives a place, here and in the next function.
    done(Done::Face(unsafe { *place }, [tolerance, speed, acceleration]));
}

extern "win64" fn turn_to_place(_actor: usize, place: *const Vec3, tolerance: f32) -> bool {
    // SAFETY: see above.
    done(Done::TurnTo(unsafe { *place }, tolerance));
    true
}

extern "win64" fn stop_facing(_actor: usize) {
    done(Done::StopFacing);
}

/// Stands in for `BGSStoryEventManager::AddEvent`.
extern "win64" fn story_event(_manager: usize, _kind: u32, event: *const u32) {
    // SAFETY: the event of two who meet has their handles behind the place where it happens.
    unsafe { done(Done::Meet(event.add(2).read(), event.add(3).read())) };
}

fn replace(game: &mut Game) {
    let functions = [
        (0x14000a8a0, handle_of as *const c_void),
        (0x14000ab60, find as *const c_void),
        (0x14000ac90, find as *const c_void),
        (0x140dc2180, best as *const c_void),
        (0x140db62f0, of_second::<bool, { answer::CAN_BE_SEEN }> as *const c_void),
        // Eyes: the face, who somebody is, and which part of the head are their eyes.
        (0x140e703c0, of_second::<usize, { answer::FACE }> as *const c_void),
        (0x140da4320, same::<0> as *const c_void),
        (0x1405b5730, same::<0> as *const c_void),
        (0x141c93980, part as *const c_void),
        (0x140405e50, of_first::<usize, { answer::MODEL }, 0> as *const c_void),
        (0x14040f6f0, of_second::<f32, { answer::DISTANCE }> as *const c_void),
        (0x140e72d50, of_first::<usize, { process::BODY }, 0> as *const c_void),
        (0x140e2a710, of_first::<usize, { process::PACKAGE }, 0> as *const c_void),
        (0x140e46390, knowledge as *const c_void),
        (0x140f5d620, detection as *const c_void),
        (0x140db86e0, of_first::<bool, { answer::MOVES }, 0> as *const c_void),
        (0x140dadfb0, same::<0> as *const c_void),
        (0x140f20d70, of_first::<bool, { answer::IS_PATHING }, 0> as *const c_void),
        (0x140d72c90, of_first::<bool, { answer::AVOIDS_TALK }, 0> as *const c_void),
        (0x140d89ba0, of_first::<bool, { answer::IS_MOBILE }, 0> as *const c_void),
        (0x140d704e0, same::<{ answer::FEET }> as *const c_void),
        (0x142534a00, of_first::<bool, { path::IS_FACED }, 0> as *const c_void),
        // The name of the menu for looks, and whether it is open, which here lies in the list of menus.
        (0x14204b8b0, nothing as *const c_void),
        (0x142042160, of_first::<bool, 0, 0> as *const c_void),
        (0x14124e7f0, is_camera as *const c_void),
        (0x140dafad0, face_place as *const c_void),
        (0x140dae940, turn_to_place as *const c_void),
        (0x140dafed0, stop_facing as *const c_void),
        (0x14040eff0, nothing as *const c_void),
        (0x14038ad70, nothing as *const c_void),
        (0x1407ed840, story_event as *const c_void),
        // Nobody speaks: the line that moves the face, the system of sounds, and the end of a line.
        (0x140669050, nothing as *const c_void),
        (0x141ac9a70, nothing as *const c_void),
        (0x140668040, nothing as *const c_void),
    ];
    for (address, function) in functions {
        // SAFETY: the signatures of the originals, or as much of them as the stand-ins use.
        unsafe { game.replace(address, function) };
    }
}

/// One of the things that can be looked at.
#[derive(Clone, Copy, Debug)]
struct State {
    position: Vec3,
    looked_at: Vec3,
    eyes: Option<Vec3>,
    marked: Option<Vec3>,
    is_actor: bool,
    is_door: bool,
    has_model: bool,
    is_dead: bool,
    in_scene: bool,
    is_missing: bool,
    can_be_seen: bool,
}

/// What both sides know in a frame.
#[derive(Clone, Debug)]
struct World {
    keys: Vec<ReferenceKey>,
    things: Vec<State>,
    player: usize,
    /// Whether they spend most of their life in scenes, in which time flies.
    lives_in_scenes: bool,
    observer: Observer,
    walker: Walker,
    in_third_person: bool,
    partner: Option<usize>,
    seconds: f32,
    world_seconds: f32,
    race_looks: bool,
    has_face: bool,
    player_distance: f32,
    is_processed: bool,
    /// The game's numbers for these two states.
    life: u32,
    flight: u32,
    in_combat: bool,
    ignores_combat: bool,
    /// Whether there is a combat controller, and the place that it gives.
    controller: Option<Option<Vec3>>,
    talks: bool,
    saving_is_disabled: bool,
    talks_to_player: bool,
    greets: bool,
    /// The game's number for the kind of the package.
    package: Option<u8>,
    avoids_talk: bool,
    /// The game's number for what the camera does.
    camera: u32,
    changes_looks: bool,
    should_turn: bool,
    is_mobile: bool,
    is_pathing: bool,
    faces_place: Option<bool>,
    head_is_at_end: bool,
    /// The levels for what somebody sees and hears of the player.
    detection: Option<[i16; 2]>,
    best: Option<usize>,
    has_mover: bool,
    has_points: bool,
    has_goal: bool,
    path_start: Vec3,
    path_direction: Vec3,
    path_length: f32,
    head: Mat3,
}

fn chance(random: &mut Random, percent: u32) -> bool {
    random.below(100) < percent
}

fn place(random: &mut Random) -> Vec3 {
    Vec3::new(random.signed_unit(), random.signed_unit(), random.signed_unit()) * 1000.0
}

fn maybe_place(random: &mut Random, percent: u32) -> Option<Vec3> {
    let place = place(random);
    chance(random, percent).then_some(place)
}

impl World {
    const DIALOGUE_CAMERA: u32 = 12;
    const ESCORT: u8 = 2;

    fn new(random: &mut Random) -> Self {
        let mut keys = SlotMap::with_key();
        let keys = (0..THINGS).map(|_| keys.insert(())).collect();
        let things = (0..THINGS).map(|index| {
            let is_actor = index < 2 || chance(random, 60);
            State {
                position: place(random),
                looked_at: place(random),
                eyes: maybe_place(random, 80).filter(|_| is_actor),
                marked: maybe_place(random, 40),
                is_actor,
                is_door: !is_actor && chance(random, 30),
                has_model: true,
                is_dead: false,
                in_scene: false,
                is_missing: false,
                can_be_seen: true,
            }
        });
        let sizes = [BodySize::Small, BodySize::Medium, BodySize::Large, BodySize::VeryLarge];
        let things: Vec<_> = things.collect();
        let player = usize::from(chance(random, 75));
        Self {
            keys,
            player,
            lives_in_scenes: chance(random, 33),
            observer: Observer {
                position: things[0].position,
                heading: 0.0,
                size: sizes[random.below(4) as usize],
                is_dog: false,
                is_player: player == 0,
                is_moving: false,
                rests: false,
                talks_with_player: false,
                from_player: None,
            },
            things,
            walker: Walker { speed: 0.0, length: 0.0, eyes: 0.0, feet: 0.0 },
            in_third_person: true,
            partner: None,
            seconds: 0.1,
            world_seconds: 0.1,
            race_looks: chance(random, 90),
            has_face: chance(random, 80),
            player_distance: 0.0,
            is_processed: true,
            life: 0,
            flight: 0,
            in_combat: false,
            ignores_combat: false,
            controller: None,
            talks: false,
            saving_is_disabled: false,
            talks_to_player: false,
            greets: false,
            package: None,
            avoids_talk: false,
            camera: 0,
            changes_looks: false,
            should_turn: true,
            is_mobile: true,
            is_pathing: false,
            faces_place: None,
            head_is_at_end: false,
            detection: None,
            best: None,
            has_mover: true,
            has_points: true,
            has_goal: true,
            path_start: Vec3::ZERO,
            path_direction: Vec3::X,
            path_length: 0.0,
            head: Mat3::IDENTITY,
        }
    }

    /// Changes some of the world. Most of it stays as it is for some frames.
    fn go_on(&mut self, random: &mut Random) {
        /// Gives some values another chance, each with how likely it is, in percent.
        macro_rules! flip {
            ($random:ident, $($flag:expr => $percent:literal),* $(,)?) => {
                $(if chance($random, 10) { $flag = chance($random, $percent); })*
            };
        }
        flip!(random,
            self.observer.is_moving => 30, self.observer.talks_with_player => 20, self.in_third_person => 50,
            self.is_processed => 90, self.in_combat => 30, self.ignores_combat => 30, self.talks => 30,
            self.saving_is_disabled => 20, self.talks_to_player => 20, self.greets => 20, self.avoids_talk => 30,
            self.changes_looks => 30, self.should_turn => 80, self.is_mobile => 80, self.is_pathing => 50,
            self.head_is_at_end => 50, self.has_mover => 80, self.has_points => 70, self.has_goal => 70,
        );
        for thing in &mut self.things {
            flip!(random, thing.has_model => 85, thing.is_dead => 25, thing.in_scene => 40, thing.can_be_seen => 70);
            if chance(random, 30) {
                [thing.position, thing.looked_at] = [place(random), place(random)];
            }
        }
        if self.lives_in_scenes {
            self.things[0].in_scene = chance(random, 98);
        }
        if chance(random, 10) {
            self.partner = chance(random, 70).then_some(1 + random.below(THINGS as u32 - 1) as usize);
            self.life = if chance(random, 80) { 0 } else { random.below(16) };
            self.flight = if chance(random, 80) { 0 } else { random.below(8) };
            self.package = chance(random, 70).then(|| random.below(5) as u8);
            self.camera = if chance(random, 50) { Self::DIALOGUE_CAMERA } else { random.below(14) };
            let fight = maybe_place(random, 70);
            self.controller = chance(random, 50).then_some(fight);
            let levels = [0, 0].map(|_| if chance(random, 60) { 0 } else { random.integer_between(-50, 50) as i16 });
            self.detection = chance(random, 80).then_some(levels);
            self.faces_place = chance(random, 80).then(|| chance(random, 40));
        }
        let farthest = if self.observer.size == BodySize::VeryLarge { 15000.0 } else { 2500.0 };
        if chance(random, 5) {
            let distance = if chance(random, 10) { -1.0 } else { random.between(0.0, farthest) };
            self.observer.from_player = chance(random, 50).then_some(distance);
            self.player_distance = if chance(random, 5) { f32::MAX } else { random.between(0.0, farthest).powi(2) };
        }
        self.observer.position = self.things[0].position;
        let speed = if chance(random, 30) { 0.0 } else { random.between(0.0, 400.0) };
        let [length, eyes, feet] = [0; 3].map(|_| random.between(0.0, 100.0));
        self.walker = Walker { speed, length, eyes, feet };
        self.path_start = place(random);
        self.path_direction = place(random) * 0.001;
        self.path_length = random.between(0.0, 800.0);
        // Half seconds in scenes, so that they end exactly at the numbers of the game's settings now and then.
        let in_scenes = self.lives_in_scenes;
        let mut time = || if in_scenes { random.below(4) as f32 * 0.5 } else { random.between(0.0, 0.4) };
        let [own, world] = [time(), time()];
        self.world_seconds = if chance(random, 5) { 0.0 } else { world };
        self.seconds = if chance(random, 80) { self.world_seconds } else { own };
        let best = random.below(THINGS as u32) as usize;
        self.best = (chance(random, 70) && !self.things[best].is_missing).then_some(best);
        self.head = Mat3::from_euler(EulerRot::XYZ, random.angle(), random.angle(), random.angle());
    }

    /// Some things are gone, and come back later.
    fn lose_things(&mut self, random: &mut Random) {
        for thing in &mut self.things[1..] {
            if chance(random, 5) {
                thing.is_missing = chance(random, 50);
            }
        }
        self.best = self.best.filter(|&best| !self.things[best].is_missing);
    }

    fn index(&self, key: ReferenceKey) -> usize {
        self.keys.iter().position(|&known| known == key).unwrap()
    }

    fn is_there(&self, key: ReferenceKey) -> bool {
        !self.things[self.index(key)].is_missing
    }

    fn viewer(&self) -> Viewer {
        if self.observer.is_player && !self.in_third_person {
            Viewer::FirstPerson { talks_to: self.partner.map(|partner| self.keys[partner]) }
        } else {
            Viewer::Anybody
        }
    }

    fn moment(&self) -> Moment<'_> {
        let model = Model { has_face: self.has_face, player_distance_squared: self.player_distance };
        let fights = self.in_combat && !self.ignores_combat;
        Moment {
            key: self.keys[0],
            player: self.keys[self.player],
            observer: &self.observer,
            walker: self.walker,
            viewer: self.viewer(),
            seconds: self.seconds,
            world_seconds: self.world_seconds,
            race_looks: self.race_looks,
            model: self.things[0].has_model.then_some(model),
            is_processed: self.is_processed,
            is_helpless: matches!(self.life, 1..=5 | 8..),
            in_combat: self.in_combat,
            fight: self.controller.filter(|_| fights).map(|place| Fight { place }),
            scene: self.things[0].in_scene.then_some(SceneRole { talks: self.talks }),
            saving_is_disabled: self.saving_is_disabled,
            minds_player: self.talks_to_player || self.greets || self.package == Some(Self::ESCORT),
            avoids_talk: self.avoids_talk,
            player_is_filmed: self.camera == Self::DIALOGUE_CAMERA || self.changes_looks,
            body: Body {
                should_turn: self.should_turn,
                can_turn: self.is_mobile && matches!(self.flight, 0 | 3),
                is_pathing: self.is_pathing,
                faces_place: self.faces_place.filter(|_| self.has_mover),
                head_is_at_end: self.head_is_at_end,
            },
        }
    }

    fn view(&self, seen: Option<ReferenceKey>) -> EyeView {
        let target = seen.and_then(|key| self.things[self.index(key)].eyes);
        EyeView { middle: self.walker_eyes(), origin: self.walker_eyes() + Vec3::X, head: self.head, target }
    }

    fn walker_eyes(&self) -> Vec3 {
        self.things[0].looked_at
    }
}

impl Path for World {
    fn point_ahead(&self, distance: f32) -> Option<Vec3> {
        let is_there = self.has_mover && self.has_points && distance <= self.path_length;
        is_there.then(|| self.path_start + self.path_direction * distance)
    }

    fn goal(&self) -> Option<Goal> {
        let place = self.path_start + self.path_direction * self.path_length;
        (self.has_mover && self.has_goal).then_some(Goal { place, distance: self.path_length })
    }
}

impl Surroundings for World {
    fn thing(&self, target: ReferenceKey) -> Option<Thing> {
        let thing = self.things[self.index(target)];
        let kind = if thing.is_actor {
            let is_gone = thing.is_dead && !thing.has_model;
            ThingKind::Actor { looked_at: thing.looked_at, is_gone, in_scene: thing.in_scene }
        } else if thing.is_door {
            ThingKind::Door
        } else {
            ThingKind::Object
        };
        let marked = thing.marked.filter(|_| thing.has_model);
        (!thing.is_missing).then_some(Thing { position: thing.position, marked, kind })
    }

    fn has_noticed_player(&mut self) -> Option<bool> {
        self.detection.map(|levels| levels.into_iter().any(|level| level > 0))
    }

    fn best_target(&mut self) -> Option<ReferenceKey> {
        self.best.map(|best| self.keys[best])
    }

    fn can_look_at(&mut self, target: ReferenceKey) -> bool {
        self.things[self.index(target)].can_be_seen
    }
}

/// The functions of references, of their graphs, of how they move, of who moves them, of paths and of places that the
/// body faces.
fn tables() -> [Object; 6] {
    let references = Object::functions(&[
        (0x270, of_first::<bool, { answer::TALKS }, 0> as *const c_void),
        (0x2e0, of_first::<usize, { answer::SCENE }, 0> as *const c_void),
        (0x3d8, place_of::<{ answer::LOOKED_AT }> as *const c_void),
        (0x460, of_first::<usize, { answer::MODEL }, 0> as *const c_void),
        (0x470, of_first::<bool, { answer::IN_THIRD_PERSON }, 0> as *const c_void),
        (0x600, of_first::<bool, { answer::IS_DEAD }, 0> as *const c_void),
        (0x7f0, of_first::<bool, { answer::IN_COMBAT }, 0> as *const c_void),
        (0x898, place_of::<{ answer::EYE_PLACE }> as *const c_void),
    ]);
    let graphs = Object::functions(&[(0xa8, graph_variable as *const c_void)]);
    let states = Object::functions(&[
        (0x28, of_first::<f32, { answer::SPEED }, STATE> as *const c_void),
        (0x68, of_first::<f32, { answer::LENGTH }, STATE> as *const c_void),
    ]);
    let movers = Object::functions(&[(0x18, interface as *const c_void)]);
    let paths = Object::functions(&[
        (0x40, goal as *const c_void),
        (0x48, distance_to_goal as *const c_void),
        (0x78, point_on_path as *const c_void),
    ]);
    let faced_places = Object::functions(&[(0x8, same::<0> as *const c_void)]);
    [references, graphs, states, movers, paths, faced_places]
}

/// The same world in the game.
struct Original<'a> {
    game: &'a Game,
    things: Object,
    process: Object,
    near: Object,
    nearer: Object,
    race: Object,
    body: Object,
    package: Object,
    controller: Object,
    fight: Object,
    detection: Object,
    mover: Object,
    path: Object,
    faced: Object,
    topics: Object,
    camera: Object,
    menus: Object,
    /// What stands for the eyes of each thing, for its marked part, and for its model, which has the address of that.
    eyes: Vec<Object>,
    marked: Vec<Object>,
    models: Vec<Object>,
    face: Object,
    own_eyes: Object,
    head: Object,
    shading: Object,
    material: Object,
    character: Object,
    _others: Vec<Object>,
}

impl<'a> Original<'a> {
    const TARGETS: usize = 0x234;
    const HAS_TARGET: usize = 0x24c;
    const FOLLOWED: usize = 0x270;
    const SCENE_TIME: usize = 0x494;
    const UNTIL_CHOICE: usize = 0x2d4;
    const MIDDLE: usize = 0xb0;
    const EYE_COUNT: usize = 0x145a5d3a0;

    fn new(game: &'a Game, world: &World, settings: &TrackingSettings) -> Self {
        const SOMEBODY: u8 = 0x41;
        const SOMETHING: u8 = 0x40;
        const DOOR: u8 = 0x20;
        const STATUE: u8 = 0x24;

        let tables = tables();
        let [references, graphs, states, movers, paths, faced_places] = &tables;
        let things = Object::new(SIZE * THINGS);
        REFERENCES.store(things.address(), Ordering::Relaxed);
        let objects = |size: usize| (0..THINGS).map(|_| Object::new(size)).collect::<Vec<_>>();
        let (eyes, marked, models, bases) = (objects(0x180), objects(0x180), objects(0x10), objects(0x20));
        for (index, thing) in world.things.iter().enumerate() {
            let start = index * SIZE;
            things.set(start, references.address());
            things.set(start + 0x20, references.address());
            things.set(start + GRAPHS, graphs.address());
            things.set(start + STATE, states.address());
            things.set(start + USERS, IN_USE);
            things.set(start + 0x1a, if thing.is_actor { SOMEBODY } else { SOMETHING });
            bases[index].set(0x1a, if thing.is_door { DOOR } else { STATUE });
            things.set(start + 0xe0, bases[index].address());
            eyes[index].set(8, 1_000_000u32);
            things.set(start + answer::EYES, if thing.eyes.is_some() { eyes[index].address() } else { 0 });
            models[index].set(0, if thing.marked.is_some() { marked[index].address() } else { 0 });
        }
        let [process, near, nearer, race] = [0x300, 0x600, 0x600, 0x200].map(Object::new);
        let [body, package, controller, fight] = [0x400, 0x40, 0x100, 0x20].map(Object::new);
        let [detection, mover, path, faced] = [0x60, 0x20, 0x40, 0x20].map(Object::new);
        let [topics, camera, menus] = [0x40, 0x10, 0x10].map(Object::new);
        process.set(8, [near.address(), nearer.address()]);
        nearer.set(Self::SCENE_TIME, settings.scene_time);
        mover.set(0, [movers.address(), path.address(), faced.address()]);
        // The game counts who uses it while it asks.
        path.set(0, paths.address());
        faced.set(0, faced_places.address());
        things.set(0x300, process.address());
        things.set(0x418, race.address());
        race.set(0x1ac, world.observer.size as u32);
        race.set(0x1a0, u32::from(world.race_looks) << 15);

        let player = things.address() + world.player * SIZE;
        set_global(game, 0x1459d6fd0, player);
        set_global(game, 0x145aa4388, player);
        set_global(game, 0x145aa4390, world.player as u32 + 1);
        set_global(game, 0x1458ceb30, topics.address());
        set_global(game, 0x1458ceb28, camera.address());
        set_global(game, 0x1458d0898, menus.address());
        // Nobody else waits to turn the head.
        set_global(game, 0x145ac74d0, 0u32);

        // The actor as the modifier of a behavior graph finds them.
        let [character, graph, holder] = [0x10, 0x40, 0x390].map(Object::new);
        character.set(8, graph.address());
        graph.set(0x30, holder.address());
        holder.set(0x380, things.address());

        // What faces look at: whether they move at all, and V.A.T.S.
        let [faces, vats] = [0x3500, 0x100].map(Object::new);
        faces.set(0x34f0, true);
        set_global(game, 0x1458d0880, faces.address());
        set_global(game, 0x1458e2a30, vats.address());

        let mut others = bases;
        others.extend(tables);
        others.extend([graph, holder, faces, vats]);
        Self {
            game,
            things,
            process,
            near,
            nearer,
            race,
            body,
            package,
            controller,
            fight,
            detection,
            mover,
            path,
            faced,
            topics,
            camera,
            menus,
            eyes,
            marked,
            models,
            face: Object::new(0x2e8),
            own_eyes: Object::new(0x180),
            head: Object::new(0x180),
            shading: Object::new(0x80),
            material: Object::new(0x40),
            character,
            _others: others,
        }
    }

    /// Puts the eyes and the face into the lists of the game.
    fn add_eyes(&self) {
        let game = self.game;
        self.own_eyes.set(0x138, self.shading.address());
        self.shading.set(0x58, self.material.address());
        set_global(game, 0x145a5d660, self.own_eyes.address());
        set_global(game, 0x145a5d750, self.head.address());
        set_global(game, 0x145a5d570, 0usize);
        set_global(game, 0x145a5daa0, self.face.address());
        set_global(game, 0x145a5d3b0, 0u32);
        set_global(game, 0x145a5d430, -1.0f32);
        set_global(game, 0x145a5d4f0, 0.0f32);
        set_global(game, 0x145a5d930, [0.0f32; 3]);
        set_global(game, 0x145a5d4a8, 0x10u16);
        // No list of points beside the target yet, and nobody of them has a target.
        set_global(game, 0x145a5db90, 0usize);
        set_global(game, Self::EYE_COUNT, [1u32, 0]);
    }

    fn set_world(&self, world: &World) {
        let things = &self.things;
        let pointer = |is_there: bool, object: &Object| if is_there { object.address() } else { 0 };
        for (index, thing) in world.things.iter().enumerate() {
            let start = index * SIZE;
            things.set(start + 0xd0, thing.position);
            things.set(start + answer::LOOKED_AT, thing.looked_at);
            things.set(start + answer::MODEL, pointer(thing.has_model, &self.models[index]));
            things.set(start + answer::SCENE, usize::from(thing.in_scene));
            things.set(start + answer::IS_MISSING, thing.is_missing);
            things.set(start + answer::CAN_BE_SEEN, thing.can_be_seen);
            things.set(start + answer::IS_DEAD, thing.is_dead);
            things.set(start + answer::IN_THIRD_PERSON, index != 0 || world.in_third_person);
            self.eyes[index].set(Self::MIDDLE, thing.eyes.unwrap_or_default());
            self.marked[index].set(0xa0, thing.marked.unwrap_or_default());
        }
        things.set(answer::DISTANCE, world.player_distance);
        things.set(answer::BEST, world.best.map_or(0, |best| best as u32 + 1));
        things.set(answer::SPEED, world.walker.speed);
        things.set(answer::LENGTH, world.walker.length);
        things.set(answer::FEET, Vec3::Z * world.walker.feet);
        things.set(answer::EYE_PLACE, Vec3::Z * world.walker.eyes);
        things.set(answer::FACE, pointer(world.has_face, &self.face));
        things.set(answer::MOVES, world.observer.is_moving);
        things.set(answer::IS_PATHING, world.is_pathing);
        things.set(answer::AVOIDS_TALK, world.avoids_talk);
        things.set(answer::IS_MOBILE, world.is_mobile);
        things.set(answer::IN_COMBAT, world.in_combat);
        things.set(answer::TALKS, world.talks);
        things.set(answer::HEAD_IS_AT_END, world.head_is_at_end);
        let looks: u32 = things.get::<u32>(0x130) & 1 << 31;
        things.set(0x130, looks | world.life << 17 | world.flight << 14);
        things.set(0x2d0, u32::from(world.is_processed) << 1 | u32::from(world.should_turn) << 22);
        things.set(0x440, u32::from(world.observer.talks_with_player) << 3);
        things.set(0x318, pointer(world.has_mover, &self.mover));
        things.set(0x328, pointer(world.controller.is_some(), &self.controller));
        things.set(world.player * SIZE + 0xcf2, u8::from(world.saving_is_disabled) << 2);

        let fight = world.controller.flatten();
        self.controller.set(0xd8, pointer(fight.is_some(), &self.fight));
        self.fight.set(0x10, fight.unwrap_or_default());
        self.process.set(0xe1, world.ignores_combat);
        self.process.set(process::BODY, pointer(world.observer.from_player.is_some(), &self.body));
        self.body.set(0x37c, world.observer.from_player.unwrap_or_default());
        self.process.set(process::PACKAGE, pointer(world.package.is_some(), &self.package));
        self.package.set(0x24, world.package.unwrap_or_default());
        self.process.set(process::DETECTION, pointer(world.detection.is_some(), &self.detection));
        self.detection.set(0x4c, world.detection.unwrap_or_default());
        self.nearer.set(0x574, world.talks_to_player);
        self.nearer.set(0x570, world.greets);
        self.topics.set(0x14, world.partner.map_or(0, |partner| partner as u32 + 1));
        self.camera.set(0, world.camera);
        self.menus.set(0, world.changes_looks);
        self.mover.set(0x10, pointer(world.faces_place.is_some(), &self.faced));
        self.faced.set(path::IS_FACED, world.faces_place.unwrap_or_default());
        self.path.set(path::START, world.path_start);
        self.path.set(path::DIRECTION, world.path_direction);
        self.path.set(path::LENGTH, world.path_length);
        self.path.set(path::HAS_POINTS, world.has_points);
        self.path.set(path::HAS_GOAL, world.has_goal);
        set_global(self.game, 0x145b5b6d0, world.world_seconds);

        let view = world.view(None);
        self.own_eyes.set(0xa0, view.origin);
        self.own_eyes.set(Self::MIDDLE, view.middle);
        for (index, axis) in view.head.to_cols_array_2d().into_iter().enumerate() {
            self.head.set(0x70 + 16 * index, axis);
        }
    }

    /// Calls a function of `AIProcess` that takes the actor and something else.
    fn call<T>(&self, address: usize, argument: T) {
        // SAFETY: the functions of `AIProcess` that the test calls, and that take these three.
        unsafe {
            let function: unsafe extern "win64" fn(usize, usize, T) = self.game.function(address);
            function(self.process.address(), self.things.address(), argument);
        }
    }

    fn body_target(&self) -> u32 {
        let mut handle = 0;
        // SAFETY: the signature of `GetPathLookAtTarget`.
        unsafe {
            let function: unsafe extern "win64" fn(usize, &mut u32) -> usize = self.game.function(0x140e462f0);
            function(self.process.address(), &mut handle);
        }
        handle
    }

    /// Where the behavior graph is told to look.
    fn place(&self) -> Option<Vec3> {
        let (mut looks, mut place) = (false, [0.0f32; 4]);
        // SAFETY: the signature of `BSLookAtModifierInterface::GetTargetInfoImpl`, which does not use itself.
        unsafe {
            let function: unsafe extern "win64" fn(usize, usize, &mut bool, &mut [f32; 4]) =
                self.game.function(0x140834960);
            function(0, self.character.address(), &mut looks, &mut place);
        }
        looks.then(|| Vec3::new(place[0], place[1], place[2]))
    }

    fn blink(&self) -> Blink {
        let left = self.face.get(0x2ac);
        match self.face.get::<u32>(0x2a8) {
            0 => Blink::Waiting(left),
            1 => Blink::Closing(left),
            2 => Blink::Opening(left),
            other => panic!("nobody here closes the eyes for long: {other}"),
        }
    }
}

/// Gives both sides an emotion that stays. The game keeps the table for as long as it runs.
fn one_emotion(game: &Game) -> Emotions {
    const NAME: &[u8] = b"AnimFaceArchetypeNeutral\0\0\0\0";
    let start = 20 + NAME.len() as u32;
    let header = [0x57a7_face, 2, 24, 1, start].map(u32::to_le_bytes);
    // All expressions are 0, and nothing follows the emotion.
    let table = [header.as_flattened(), NAME, &[0; 4 * (EXPRESSIONS + 2)]].concat();
    let emotions = Emotions::new(&read_emotions(&table).unwrap()).unwrap();
    let table = table.leak();
    // SAFETY: the signature of `SetupStateMachineData`, which takes the bytes of the file.
    let result = unsafe {
        game.function::<unsafe extern "win64" fn(*mut u8, usize) -> i32>(0x1409c25f0)(table.as_mut_ptr(), table.len())
    };
    assert_eq!(result, 0);
    emotions
}

/// Settings of eyes that move, and not backward. Otherwise both sides would divide 0 by 0.
fn eye_settings(game: &Game, seed: u32) -> EyeSettings {
    const SLOWEST: f32 = 0.01;

    let mut settings: EyeSettings = game.settings(seed);
    settings.side_speed = settings.side_speed.abs().max(SLOWEST);
    settings.height_speed = settings.height_speed.abs().max(SLOWEST);
    set_global(game, 0x143733110, settings.side_speed);
    set_global(game, 0x143733128, settings.height_speed);
    settings
}

/// Lets the game work out what it keeps of the settings of eyes and lids.
fn settings_changed(game: &Game) {
    let handlers = [
        (0x1409bdfd0, 0x143733090),
        (0x1409be030, 0x1437330a8),
        (0x1409be090, 0x1437330d8),
        (0x1409be130, 0x143733150),
        (0x1409be1d0, 0x143733180),
        (0x1409be270, 0x1437331e0),
        (0x1409be2c0, 0x1437331b0),
        (0x140669560, 0x143733360),
        (0x1406695e0, 0x143733378),
    ];
    for (handler, setting) in handlers {
        // SAFETY: the functions that the game calls with a setting that has changed.
        unsafe { game.function::<unsafe extern "win64" fn(usize)>(handler)(setting) };
    }
}

/// How often each thing happened, to see that the test tries all of them.
#[derive(Clone, Copy, Debug, Default)]
struct Seen {
    places: u32,
    meets: u32,
    faces: u32,
    stops: u32,
    turns: u32,
    eyes: u32,
}

struct Both<'a> {
    world: World,
    theirs: Original<'a>,
    ours: Tracking,
    face: Face,
    emotions: Emotions,
    tracking: TrackingSettings,
    look: LookSettings,
    reach: HeadTracking,
    path: PathSettings,
    eyes: EyeSettings,
    blinking: BlinkSettings,
    face_settings: FaceSettings,
    random: Random,
    seen: Seen,
}

impl<'a> Both<'a> {
    fn new(game: &'a Game, settings: u32, chances: &mut Random) -> Self {
        // Other numbers for each group, but the defaults for 0.
        let seed = |group: u32| if settings == 0 { 0 } else { settings.saturating_add(group) };
        let world = World::new(chances);
        let emotions = one_emotion(game);
        let tracking = game.settings(seed(0));
        let eyes = eye_settings(game, seed(1));
        let face_settings = game.settings(seed(2));
        let mut blinking: BlinkSettings = game.settings(seed(3));
        // With more, the game would write behind the face.
        blinking.right = blinking.right.min(EXPRESSIONS as u32 - 1);
        set_global(game, 0x143733410, blinking.right);
        settings_changed(game);
        let mut random = game.random(chances.number());

        let theirs = Original::new(game, &world, &tracking);
        // SAFETY: the signatures of `FaceEmotionalIdles::InitSDM` and of the constructor of a face.
        unsafe {
            game.function::<unsafe extern "win64" fn()>(0x1409c1640)();
            game.function::<unsafe extern "win64" fn(usize)>(0x140668430)(theirs.face.address());
        }
        let rules = FaceRules { emotions: &emotions, settings: &face_settings, blinking: &blinking };
        let face = Face::new(rules, &mut random);
        theirs.add_eyes();
        theirs.things.set(0x130, 1u32 << 31);
        Self {
            ours: Tracking::new(Some(Eyes::new(Vec2::ZERO)), &tracking),
            world,
            theirs,
            face,
            emotions,
            tracking,
            look: game.settings(seed(4)),
            reach: game.settings(seed(5)),
            path: game.settings(seed(6)),
            eyes,
            blinking,
            face_settings,
            random,
            seen: Seen::default(),
        }
    }

    /// Something that others want of the head.
    fn wish(&mut self, random: &mut Random) {
        let Self { world, theirs, ours, look, .. } = self;
        let viewer = world.viewer();
        let index = random.below(THINGS as u32) as usize;
        let (key, thing) = (world.keys[index], theirs.things.address() + index * SIZE);
        let handle = index as u32 + 1;
        let wish = random.below(16);
        match if world.lives_in_scenes && chance(random, 50) { 2 } else { wish } {
            0 => {
                theirs.call(0x140e451f0, thing);
                ours.attend(look, |attention| attention.look_at(Reason::Default, key, viewer));
            }
            1 => {
                theirs.call(0x140e45380, thing);
                ours.attend(look, |attention| attention.look_at(Reason::Dialogue, key, viewer));
            }
            2..=4 => {
                theirs.call(0x140e452b0, thing);
                ours.look_only_at(world.keys[0], key, viewer, look);
            }
            5 => {
                theirs.call(0x140e453e0, thing);
                ours.attend(look, |attention| attention.look_at(Reason::Procedure, key, viewer));
            }
            6 => {
                theirs.call(0x140e45500, false);
                ours.stop_looking_only(viewer, look);
            }
            // Not with somebody who vanished in this moment. Then the game keeps the old default target, and `Attention`
            // has none.
            7 if ours.attention().target_for(Reason::Dialogue).is_none_or(|partner| world.is_there(partner)) => {
                theirs.call(0x140e455d0, true);
                ours.attend(look, |attention| attention.end_slowly(Reason::Dialogue, viewer, look));
            }
            7..=9 => {
                theirs.call(0x140e45650, false);
                ours.attend(look, |attention| attention.end(Reason::Procedure, viewer));
            }
            10 => {
                // SAFETY: the signature of `Actor::TurnOffHeadtracking`.
                unsafe {
                    let function: unsafe extern "win64" fn(usize) = theirs.game.function(0x140dadf50);
                    function(theirs.things.address());
                }
                let request = ours.turn_off(viewer, world.race_looks, world.in_combat, look);
                let expected = request.map(|_| Done::StopFacing);
                let did = std::mem::take(&mut *DONE.lock().unwrap_or_else(PoisonError::into_inner));
                assert_eq!(did, Vec::from_iter(expected));
            }
            11..=13 => {
                theirs.things.set(0x130, theirs.things.get::<u32>(0x130) | 1 << 31);
                ours.is_on = true;
            }
            14 => {
                // SAFETY: the signature of `SetPathLookAtTarget`, here and for `ClearPathLookTarget`.
                unsafe {
                    let function: unsafe extern "win64" fn(usize, &u32) = theirs.game.function(0x140e46320);
                    function(theirs.process.address(), &handle);
                }
                ours.set_body_target(Some(key));
            }
            _ => {
                // Mostly the right one, as it would stay otherwise.
                let (key, handle) = match ours.body_target().filter(|_| chance(random, 80)) {
                    Some(key) => (key, world.index(key) as u32 + 1),
                    None => (key, handle),
                };
                // SAFETY: see above.
                unsafe {
                    let function: unsafe extern "win64" fn(usize, &u32) = theirs.game.function(0x140e46340);
                    function(theirs.process.address(), &handle);
                }
                ours.forget_body_target(key);
            }
        }
    }

    fn notice_missing(&mut self) {
        let Self { world, theirs, ours, look, .. } = self;
        // SAFETY: the signatures of `UpdateHeadTrackTargets`, and of `ReleaseAtExtents` and `MaintainAtExtents`.
        unsafe {
            let update: unsafe extern "win64" fn(usize, usize, usize, usize) = theirs.game.function(0x140e63060);
            update(theirs.nearer.address(), theirs.near.address(), theirs.things.address(), theirs.face.address());
            let is_on = theirs.things.get::<u32>(0x130) >> 31 != 0;
            let extents = if is_on { 0x1409c0b80 } else { 0x1409c0af0 };
            theirs.game.function::<unsafe extern "win64" fn(u32)>(extents)(0);
        }
        ours.notice_missing(world.viewer(), look, |key| world.is_there(key));
    }

    fn track(&mut self, gives_model: bool) -> Result<(), TestCaseError> {
        let Self { world, theirs, ours, tracking, look, reach, path, random, seen, .. } = self;
        let model = if gives_model { theirs.things.get::<usize>(answer::MODEL) } else { 0 };
        // SAFETY: the signature of `Actor::ProcessTracking`.
        unsafe {
            let function: unsafe extern "win64" fn(usize, f32, usize) = theirs.game.function(0x140dc15f0);
            function(theirs.things.address(), world.seconds, model);
        }
        let did = std::mem::take(&mut *DONE.lock().unwrap_or_else(PoisonError::into_inner));

        let mut surroundings = world.clone();
        let rules = TrackingRules { tracking, look, reach, path };
        let requests = ours.track(&world.moment(), rules, &mut surroundings, random);
        let wanted: Vec<_> = requests
            .iter()
            .map(|request| match *request {
                Request::Meet(other) => Done::Meet(1, world.index(other) as u32 + 1),
                Request::Face(place) => Done::Face(place, [f32::MIN_POSITIVE, 1.0, 1.0]),
                Request::StopFacing => Done::StopFacing,
                Request::TurnTo(place) => Done::TurnTo(place, f32::MIN_POSITIVE),
            })
            .collect();
        for request in requests {
            *match request {
                Request::Meet(_) => &mut seen.meets,
                Request::Face(_) => &mut seen.faces,
                Request::StopFacing => &mut seen.stops,
                Request::TurnTo(_) => &mut seen.turns,
            } += 1;
        }
        prop_assert_eq!(wanted, did);
        Ok(())
    }

    fn move_face(&mut self) {
        let Self { world, theirs, ours, face, emotions, eyes, blinking, face_settings, random, .. } = self;
        let seconds = world.world_seconds;
        // SAFETY: what the eyes in the list of the game look at.
        let keeps_eyes = unsafe { *theirs.game.global::<usize>(0x145a5d570) } != 0;
        // SAFETY: the signatures of `UpdateEyeTracking`, `PendingHeadTrackQueue::Update` and
        // `BSFaceGenAnimationData::Update`.
        unsafe {
            theirs.game.function::<unsafe extern "win64" fn(f32)>(0x1409c0410)(seconds);
            theirs.game.function::<unsafe extern "win64" fn(f32)>(0x140e61420)(seconds);
            let update: unsafe extern "win64" fn(usize, f32, bool) -> bool = theirs.game.function(0x1406689d0);
            update(theirs.face.address(), seconds, true);
        }
        // For the one frame until somebody who is gone is forgotten, the game still has the model of their eyes if it
        // looked at it before. Somebody else who is gone has no eyes.
        let seen = ours.seen().filter(|&key| world.is_there(key) || keeps_eyes);
        ours.move_eyes(world.view(seen), seconds, eyes, random, face, blinking);
        ours.move_head(seconds, world.is_processed);
        let rules = FaceRules { emotions, settings: face_settings, blinking };
        face.update(FaceFrame { seconds, blinks: true, speech: Speech::Silence }, rules, random);
    }

    fn compare(&mut self) -> Result<(), TestCaseError> {
        let Self { world, theirs, ours, face, seen, .. } = self;
        let key = |handle: u32| (handle as usize).checked_sub(1).map(|index| world.keys[index]);
        let handles: [u32; 6] = theirs.nearer.get(Original::TARGETS);
        let has_target: [u8; 6] = theirs.nearer.get(Original::HAS_TARGET);
        for (reason, (handle, has_target)) in Reason::ALL.into_iter().zip(handles.into_iter().zip(has_target)) {
            prop_assert_eq!(ours.attention().target_for(reason), key(handle).filter(|_| has_target != 0));
        }
        prop_assert_eq!(ours.attention().followed(), key(theirs.nearer.get(Original::FOLLOWED)));
        prop_assert_eq!(ours.place(), theirs.place());
        prop_assert_eq!(ours.until_choice, theirs.things.get::<f32>(Original::UNTIL_CHOICE));
        prop_assert_eq!(ours.body_target(), key(theirs.body_target()));
        let offset: Vec2 = theirs.material.get(0xc);
        prop_assert_eq!(ours.eyes.as_ref().map(Eyes::offset), Some(offset));
        let shown: Expressions = theirs.face.get(0x18);
        prop_assert_eq!(face.shown(), &shown);
        prop_assert_eq!(face.blink(), theirs.blink());
        prop_assert_eq!(theirs.race.get::<u32>(0x1a0) != 0, world.race_looks);
        seen.places += u32::from(ours.place().is_some());
        seen.eyes += u32::from(ours.seen().is_some());
        Ok(())
    }
}

/// Lets somebody live for some frames on both sides.
fn live(game: &Game, settings: u32, seed: u32, frames: u32) -> Result<Seen, TestCaseError> {
    let mut chances = Random::new(seed);
    let random = &mut chances;
    let mut both = Both::new(game, settings, random);
    DONE.lock().unwrap_or_else(PoisonError::into_inner).clear();
    for _ in 0..frames {
        both.world.go_on(random);
        both.theirs.set_world(&both.world);
        if chance(random, 8) {
            both.wish(random);
        }
        both.notice_missing();
        both.world.lose_things(random);
        both.theirs.set_world(&both.world);
        both.track(chance(random, 50))?;
        both.move_face();
        both.compare()?;
    }
    set_global(game, Original::EYE_COUNT, 0u32);
    set_global(game, 0x145ac74d0, 0u32);
    Ok(both.seen)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(3_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn heads_follow_the_same_targets(
        settings in prop_oneof![Just(0), any::<u32>()],
        seed: u32,
        frames in 1u32..400,
    ) {
        let mut game = game();
        replace(&mut game);
        live(&game, settings, seed, frames)?;
    }
}

/// The made-up worlds have to let everything happen, or the comparison says little.
#[test]
#[ignore = "needs the game's executable"]
fn heads_have_all_kinds_of_lives() {
    let mut game = game();
    replace(&mut game);
    let lives = (1..=500).map(|seed| live(&game, 0, seed, 300).unwrap());
    let all = lives.fold([0; 6], |sum, Seen { places, meets, faces, stops, turns, eyes }| {
        let counts = [places, meets, faces, stops, turns, eyes];
        std::array::from_fn(|index| sum[index] + counts[index])
    });
    println!("places, meets, faces, stops, turns, eyes: {all:?}");
    assert!(all.iter().all(|&count| count >= 50), "{all:?}");
}

/// With nothing in between, in frames that end exactly when a turn does.
#[test]
#[ignore = "needs the game's executable"]
fn scenes_and_other_targets_take_turns() {
    const OTHER: usize = 1;
    const WANTED: usize = 2;

    let mut game = game();
    replace(&mut game);
    let mut random = Random::new(1);
    let mut both = Both::new(&game, 0, &mut random);
    let Both { world, theirs, ours, look, .. } = &mut both;
    world.player = 3;
    (world.race_looks, world.observer.is_player) = (true, false);
    (world.seconds, world.world_seconds) = (0.5, 0.5);
    for thing in &mut world.things {
        thing.in_scene = true;
    }
    theirs.race.set(0x1a0, 1u32 << 15);
    theirs.set_world(world);
    let thing = |index: usize| theirs.things.address() + index * SIZE;
    theirs.call(0x140e452b0, thing(WANTED));
    ours.look_only_at(world.keys[0], world.keys[WANTED], Viewer::Anybody, look);
    theirs.call(0x140e451f0, thing(OTHER));
    ours.attend(look, |attention| attention.look_at(Reason::Default, world.keys[OTHER], Viewer::Anybody));

    let mut changes = 0;
    let mut last = None;
    for _ in 0..200 {
        both.track(false).unwrap();
        both.move_face();
        both.compare().unwrap();
        let place = both.ours.place();
        changes += u32::from(std::mem::replace(&mut last, place) != place);
    }
    set_global(&game, Original::EYE_COUNT, 0u32);
    // The first look, and then away and back every 23.5 seconds.
    assert_eq!(changes, 9);
}
