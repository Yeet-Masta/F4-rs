//! Somebody who moves, with a path and animations, for the game and for us: both ask the same made-up world.

use std::{
    cell::RefCell,
    ffi::c_void,
    ptr,
    sync::atomic::{AtomicU64, Ordering},
};

use f4_core::random::Random;
use f4_navigation::walk::{
    Body, Medium, Step,
    angles::{direction, wrapped},
    choice::{Animations, Candidate, Path, PathPlace, Release, TurnInPlace},
    correction::{Correction, Movement as Animated, Window},
    steering::{Errand, Freedom},
    transitions::Request,
};
use f4_oracle::game::Game;
use glam::Vec3;

use super::original::{Aligned, Choices};

pub type Address = *mut c_void;

/// A path that always turns as strongly.
#[derive(Clone, Copy, Debug)]
pub struct Arc {
    pub start: Vec3,
    pub heading: f32,
    /// How far it turns for each unit of its length.
    pub bend: f32,
    pub length: f32,
    pub turn_in_place: Option<TurnInPlace>,
    /// Whether nobody knows where it leads.
    pub is_vague: bool,
}

impl Arc {
    fn place(&self, distance: f32) -> PathPlace {
        let heading = self.heading + self.bend * distance;
        let middle = self.heading + self.bend * distance * 0.5;
        let way = Vec3::new(middle.sin(), middle.cos(), 0.0) * distance;
        let direction = if self.is_vague { Vec3::ZERO } else { Vec3::new(heading.sin(), heading.cos(), 0.0) * 3.0 };
        PathPlace { position: self.start + way, direction }
    }
}

impl Path for Arc {
    fn direction(&self) -> Option<Vec3> {
        (self.length > 30.0).then(|| self.place(0.0).direction)
    }

    fn after(&self, distance: f32) -> Option<PathPlace> {
        (distance <= self.length).then(|| self.place(distance))
    }

    fn closest(&self, position: Vec3) -> Option<(PathPlace, f32)> {
        let places =
            (0..=32).map(|part| part as f32 / 32.0 * self.length).map(|distance| (self.place(distance), distance));
        let far = |place: &PathPlace| place.position.distance_squared(position);
        let closest = places.min_by(|(first, _), (second, _)| far(first).total_cmp(&far(second)))?;
        (far(&closest.0) < 300.0 * 300.0).then_some(closest)
    }

    fn turn_in_place(&self) -> Option<TurnInPlace> {
        self.turn_in_place
    }

    fn direction_after(&self, distance: f32) -> Option<Vec3> {
        Some(self.after(distance)?.direction)
    }
}

/// What the animations were asked for and told.
#[derive(Clone, Debug)]
pub enum Event {
    Asked(Request),
    Played(u32, Correction),
    Forgotten,
    Stopped(f32),
}

/// The world around somebody. The game and we get the same one, but each notes what it did itself.
#[derive(Clone, Debug)]
pub struct Stage {
    pub body: Body,
    pub path: Option<Arc>,
    pub freedom: Freedom,
    pub errand: Option<Errand>,
    pub last: Option<Step>,
    pub is_waiting: bool,
    pub is_playing: bool,
    /// What the animations depend on.
    pub seed: u32,
    pub events: Vec<Event>,
    /// Which animations have been offered by the last question.
    pub offered: Vec<Candidate<u32>>,
    /// Both headings of a blend, as the game tells them.
    pub blends: Vec<(u32, f32)>,
}

impl Stage {
    pub fn new(body: Body, seed: u32) -> Self {
        Self {
            body,
            path: None,
            freedom: Freedom { moves_freely: true, turns_freely: false },
            errand: None,
            last: None,
            is_waiting: false,
            is_playing: false,
            seed,
            events: Vec::new(),
            offered: Vec::new(),
            blends: Vec::new(),
        }
    }

    fn asked(&self) -> u32 {
        self.events.iter().filter(|event| matches!(event, Event::Asked(_))).count() as u32
    }

    fn offer(&mut self, request: &Request) -> Vec<Candidate<u32>> {
        let mut choices = Choices(Random::new(self.seed.wrapping_add(self.asked() * 7919)));
        self.events.push(Event::Asked(*request));
        let count = [0, 1, 3, 40][choices.0.below(4) as usize];
        self.offered = (0..count).map(|number| candidate(&mut choices, request, number)).collect();
        if choices.one_in(4) {
            // They all end at the same place, so that something else has to decide.
            let way = self.offered.first().map_or(Vec3::ZERO, |first| first.movement.translation);
            self.offered.iter_mut().for_each(|candidate| candidate.movement.translation = way);
        }
        self.offered.clone()
    }
}

/// An animation that fits a request more or less.
pub fn candidate(choices: &mut Choices, request: &Request, number: u32) -> Candidate<u32> {
    let wanted = request.wanted;
    let slack = [0.02, 0.2, 1.0][choices.0.below(3) as usize];
    let turn = wanted.turned_by.z + choices.between(-slack, slack);
    let rotation = Vec3::new(0.0, 0.0, if choices.one_in(6) { 0.0 } else { turn });
    let mut near = |velocity: Vec3, heading: f32| {
        // The game and we can have another sign of 0 here, which must not make other animations.
        let velocity = velocity + Vec3::ZERO;
        let speed = velocity.length() * choices.between(1.0 - slack, 1.0 + slack);
        let speed = if choices.one_in(6) { choices.speed() } else { speed };
        let heading = velocity.x.atan2(velocity.y) + heading + choices.between(-slack, slack);
        direction(Vec3::new(0.0, 0.0, wrapped(heading))) * speed
    };
    let (start_velocity, end_velocity) = (near(request.velocity, 0.0), near(wanted.velocity, rotation.z));
    let duration = choices.between(0.3, 2.0);
    let way = if choices.one_in(3) { choices.between(0.0, 12.0) } else { choices.between(0.0, 150.0) };
    let translation = direction(Vec3::new(0.0, 0.0, choices.between(-0.6, 0.6))) * way;
    let release = choices.one_in(3).then(|| Release {
        translation: translation * choices.between(0.0, 1.0),
        velocity: end_velocity * choices.between(0.2, 1.0),
        turn: Vec3::new(0.0, 0.0, choices.between(-3.0, 3.0)),
    });
    let mut turns = || Vec3::new(0.0, 0.0, choices.between(-3.0, 3.0));
    let (start_turn, end_turn) = (turns(), turns());
    let average_turn = rotation * (1.0 / duration) * if choices.one_in(8) { -1.0 } else { 1.0 };
    let mut window = || {
        let start = choices.between(0.0, duration * 0.5);
        Window { start, end: choices.between(start, duration) }
    };
    let (window, turn_window) = (window(), window());
    let movement = Animated {
        translation,
        rotation,
        start_velocity,
        end_velocity,
        start_turn,
        end_turn,
        duration,
        window,
        turn_window,
    };
    Candidate { animation: number, movement, average_turn, release, steps: [None; 4] }
}

impl Animations for Stage {
    type Animation = u32;

    fn candidates(&mut self, request: &Request) -> Vec<Candidate<u32>> {
        self.offer(request)
    }

    fn play(&mut self, animation: u32, correction: Correction) {
        self.events.push(Event::Played(animation, correction));
    }

    fn forget(&mut self) {
        self.events.push(Event::Forgotten);
    }

    fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    fn is_playing(&self) -> bool {
        self.is_playing
    }

    fn stop(&mut self, seconds: f32) {
        self.events.push(Event::Stopped(seconds));
    }
}

/// `IdleResultMovementData`.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
pub struct Idle {
    pub vectors: [Aligned; 10],
    pub duration: f32,
    pub windows: [[f32; 2]; 2],
    pub steps: [f32; 4],
    pub has_release: bool,
    _a: [u32; 2],
    name: usize,
    pub number: u32,
}

impl From<&Candidate<u32>> for Idle {
    fn from(candidate: &Candidate<u32>) -> Self {
        let movement = candidate.movement;
        let release = candidate.release.unwrap_or_default();
        let vectors = [
            movement.translation,
            movement.rotation,
            movement.start_velocity,
            movement.end_velocity,
            movement.start_turn,
            movement.end_turn,
            candidate.average_turn,
            release.translation,
            release.velocity,
            release.turn,
        ];
        let window = |window: Window| [window.start, window.end];
        Self {
            vectors: vectors.map(Aligned::from),
            duration: movement.duration,
            windows: [window(movement.window), window(movement.turn_window)],
            has_release: candidate.release.is_some(),
            number: candidate.animation,
            ..Self::default()
        }
    }
}

const _: () = assert!(size_of::<Idle>() == 0xe0 && std::mem::offset_of!(Idle, name) == 0xd0);

/// `MovementCorrection`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Corrected {
    pub kind: u32,
    pub vectors: [[f32; 3]; 10],
    pub windows: [[f32; 2]; 2],
    pub duration: f32,
}

const _: () = assert!(size_of::<Corrected>() == 0x90);

impl From<&Correction> for Corrected {
    fn from(correction: &Correction) -> Self {
        let (kind, [position, angles, velocity, turn], movement) = match *correction {
            Correction::ToGoal { goal, keeps_facing, movement } => {
                (if keeps_facing { 3 } else { 1 }, [goal.position, goal.angles, goal.velocity, goal.turn], movement)
            }
            Correction::By { translation, rotation, movement } => {
                (2, [translation, rotation, Vec3::ZERO, Vec3::ZERO], movement)
            }
        };
        let vectors = [
            position,
            angles,
            velocity,
            movement.translation,
            movement.rotation,
            movement.start_velocity,
            movement.end_velocity,
            turn,
            movement.start_turn,
            movement.end_turn,
        ];
        let window = |window: Window| [window.start, window.end];
        Self {
            kind,
            vectors: vectors.map(|vector| vector.to_array()),
            windows: [window(movement.window), window(movement.turn_window)],
            duration: movement.duration,
        }
    }
}

impl Corrected {
    /// The places of the vectors that count for its kind.
    pub fn used(&self) -> &'static [usize] {
        if self.kind == 2 { &[0, 1, 3, 4] } else { &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9] }
    }
}

/// `IdleSelectionMovementData`.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
pub struct Asked {
    pub kind: i32,
    pub velocity: Aligned,
    pub turn: Aligned,
    pub position: Aligned,
    pub turned_by: Aligned,
    pub wanted: Aligned,
    pub wanted_turn: Aligned,
    pub speeds: [[f32; 4]; 7],
    pub is_quick: bool,
    /// Whether the animation has to be one that can be corrected. The game tells that with the filter.
    pub is_corrected: bool,
}

const _: () = assert!(size_of::<Asked>() == 0xf0);

impl Asked {
    /// All vectors, in the order of the game.
    pub fn vectors(&self) -> [Vec3; 6] {
        [self.velocity, self.turn, self.position, self.turned_by, self.wanted, self.wanted_turn].map(Vec3::from)
    }
}

impl From<&Request> for Asked {
    fn from(request: &Request) -> Self {
        Self {
            kind: request.purpose as i32,
            velocity: request.velocity.into(),
            turn: request.turn.into(),
            position: request.wanted.position.into(),
            turned_by: request.wanted.turned_by.into(),
            wanted: request.wanted.velocity.into(),
            wanted_turn: request.wanted.turn.into(),
            speeds: request.speeds,
            is_quick: request.is_quick_turn,
            is_corrected: request.is_corrected,
        }
    }
}

/// What the game did.
#[derive(Clone, Debug)]
pub enum Done {
    Asked(Asked),
    Played(u32, Corrected),
    Forgotten,
    Stopped(f32),
}

/// How many items are on a page of an arena.
const PAGE: usize = 32;

#[repr(C)]
struct Page {
    items: [Idle; PAGE],
    next: *const Page,
}

/// `BSTObjectArena` of idles.
#[repr(C)]
pub struct Arena {
    heap: usize,
    head: *const Page,
    tail: usize,
    current: *const Page,
    available: usize,
    end: *const Idle,
    start: *const Idle,
    count: u32,
    /// What the pointers lead to.
    pages: Vec<Box<Page>>,
}

impl Arena {
    pub fn new(candidates: &[Candidate<u32>]) -> Self {
        let mut pages: Vec<Box<Page>> = Vec::new();
        for chunk in candidates.chunks(PAGE).rev() {
            let mut items = [Idle::default(); PAGE];
            for (item, candidate) in items.iter_mut().zip(chunk) {
                *item = candidate.into();
            }
            let next = pages.last().map_or(ptr::null(), |page| &raw const **page);
            pages.push(Box::new(Page { items, next }));
        }
        let (Some(first), Some(last)) = (pages.last(), pages.first()) else {
            return Self {
                heap: 0,
                head: ptr::null(),
                tail: 0,
                current: ptr::null(),
                available: 0,
                end: ptr::null(),
                start: ptr::null(),
                count: 0,
                pages,
            };
        };
        let used = candidates.len() - (candidates.len() - 1) / PAGE * PAGE;
        Self {
            heap: 0,
            head: &raw const **first,
            tail: 0,
            current: &raw const **last,
            available: 0,
            end: last.items.as_ptr().wrapping_add(used),
            start: first.items.as_ptr(),
            count: candidates.len() as u32,
            pages,
        }
    }
}

thread_local! {
    /// What the game's stand-ins answer from.
    static STAGE: RefCell<Option<Stage>> = const { RefCell::new(None) };
    static DONE: RefCell<Vec<Done>> = const { RefCell::new(Vec::new()) };
    static ANSWERS: RefCell<Answers> = RefCell::new(Answers::default());
}

/// What the game gets by reference.
#[derive(Default)]
struct Answers {
    /// How far ahead the game looks on the path.
    distance: f32,
    last: Step,
    moved: Box<(Aligned, Aligned)>,
}

/// Does something with what the game knows.
fn with<R>(action: impl FnOnce(&mut Stage) -> R) -> R {
    STAGE.with_borrow_mut(|stage| match stage {
        Some(stage) => action(stage),
        None => {
            eprintln!("the game asks before there is a stage");
            std::process::abort()
        }
    })
}

/// Lets the game do something in a world, and gives back what it did.
pub fn act<R>(stage: &Stage, action: impl FnOnce() -> R) -> (R, Vec<Done>, Vec<(u32, f32)>) {
    DONE.take();
    STAGE.replace(Some(Stage { events: Vec::new(), blends: Vec::new(), ..stage.clone() }));
    let result = action();
    let stage = STAGE.take();
    (result, DONE.take(), stage.map(|stage| stage.blends).unwrap_or_default())
}

/// The stand-ins for the parts of somebody that the game asks.
mod answers {
    use super::*;

    /// How often the game asked something that has no answer here.
    pub static UNKNOWN: AtomicU64 = AtomicU64::new(0);

    pub unsafe extern "win64" fn unknown(object: Address) -> usize {
        UNKNOWN.fetch_add(1, Ordering::Relaxed);
        eprintln!("the game asks {object:?} something that has no answer");
        0
    }

    pub unsafe extern "win64" fn nothing(_: Address) -> usize {
        0
    }

    macro_rules! vectors {
        ($($name:ident: $value:expr;)*) => {$(
            pub unsafe extern "win64" fn $name(_: Address, place: *mut [f32; 3]) {
                let value: fn(&mut Stage) -> Vec3 = $value;
                // SAFETY: the game passes a place for three numbers.
                unsafe { place.write(with(value).to_array()) };
            }
        )*};
    }

    macro_rules! values {
        ($($name:ident -> $type:ty: $value:expr;)*) => {$(
            pub unsafe extern "win64" fn $name(_: Address) -> $type {
                let value: fn(&mut Stage) -> $type = $value;
                with(value)
            }
        )*};
    }

    vectors! {
        position: |stage| stage.body.position;
        angles: |stage| stage.body.angles;
        turn: |stage| stage.body.turn;
        motion: |stage| stage.body.motion.direction;
    }

    values! {
        speed -> f32: |stage| stage.body.motion.speed;
        animation_speed -> f32: |stage| stage.body.animation_speed;
        medium -> i32: |stage| if stage.body.medium == Medium::Open { 4 } else { 1 };
        can_turn -> bool: |stage| stage.body.can_turn;
        is_sprinting -> bool: |stage| stage.body.is_sprinting;
        ignores_target -> bool: |stage| !stage.body.must_face;
        is_waiting -> bool: |stage| stage.is_waiting;
        is_playing -> bool: |stage| stage.is_playing;
        moves_freely -> bool: |stage| stage.freedom.moves_freely;
        turns_freely -> bool: |stage| stage.freedom.turns_freely;
        usual_pace -> f32: |stage| stage.errand.and_then(|errand| errand.usual).map_or(0.0, |usual| usual.pace);
        usual_acceleration -> f32:
            |stage| stage.errand.and_then(|errand| errand.usual).map_or(0.0, |usual| usual.acceleration);
        turn_in_place -> u32: |stage| match stage.path.and_then(|path| path.turn_in_place) {
            None => 0,
            Some(TurnInPlace::BeforePath) => 1,
            Some(TurnInPlace::OnPath) => 2,
            Some(TurnInPlace::AfterPath) => 3,
            Some(TurnInPlace::WithoutPath) => 4,
        };
    }

    pub unsafe extern "win64" fn speeds(_: Address, speeds: *mut [[f32; 4]; 7]) -> bool {
        // SAFETY: the game passes a place for all of them.
        unsafe { speeds.write(with(|stage| stage.body.speeds)) };
        true
    }

    pub unsafe extern "win64" fn gets_slower_to_stop(_: Address, _: f32, way: *mut f32) -> bool {
        let stops = with(|stage| stage.body.stops_within);
        if let Some(distance) = stops {
            // SAFETY: the game passes a place for a number.
            unsafe { way.write(distance) };
        }
        stops.is_none()
    }

    pub unsafe extern "win64" fn last_speed(_: Address) -> f32 {
        ANSWERS.with_borrow(|answers| answers.last.motion.speed)
    }

    pub unsafe extern "win64" fn last_motion(_: Address) -> *const Aligned {
        ANSWERS.with_borrow(|answers| &raw const answers.moved.0)
    }

    pub unsafe extern "win64" fn last_turn(_: Address) -> *const Aligned {
        ANSWERS.with_borrow(|answers| &raw const answers.moved.1)
    }

    /// Notes what the game wants to know, lets its filter choose, and hands the choice over.
    pub unsafe extern "win64" fn select(
        _: Address,
        request: *const Asked,
        filter: *mut *const usize,
        result: *mut Idle,
    ) -> bool {
        type Choose = unsafe extern "win64" fn(*mut *const usize, *const Arena) -> *const Idle;
        type NeedsCorrection = unsafe extern "win64" fn(*mut *const usize) -> bool;
        // SAFETY: the game's own request, which lives during the call. The third function of a filter takes nothing else.
        let asked = unsafe {
            let needs_correction = std::mem::transmute::<usize, NeedsCorrection>(*(*filter).add(2));
            Asked { is_corrected: needs_correction(filter), ..request.read() }
        };
        DONE.with_borrow_mut(|done| done.push(Done::Asked(asked)));
        let candidates = with(|stage| {
            // What the animations depend on is the same in both.
            let request = request_of(&asked);
            stage.offer(&request)
        });
        if candidates.is_empty() {
            return false;
        }
        let arena = Arena::new(&candidates);
        // SAFETY: the second function of a filter takes the arena. What it gives is an item of that, or nothing.
        unsafe {
            let choose = std::mem::transmute::<usize, Choose>(*(*filter).add(1));
            let chosen = choose(filter, &arena);
            if chosen.is_null() {
                return false;
            }
            result.write(*chosen);
        }
        true
    }

    pub unsafe extern "win64" fn play(_: Address, number: u32, _: Address, correction: *const Corrected, _: Address) {
        // SAFETY: the game's own correction, which lives during the call.
        let correction = unsafe { *correction };
        DONE.with_borrow_mut(|done| done.push(Done::Played(number, correction)));
    }

    pub unsafe extern "win64" fn stop(_: Address, seconds: f32) -> bool {
        DONE.with_borrow_mut(|done| done.push(Done::Stopped(seconds)));
        true
    }

    pub unsafe extern "win64" fn forget(_: Address) {
        DONE.with_borrow_mut(|done| done.push(Done::Forgotten));
    }

    /// Writes a place of the path, if there is one.
    unsafe fn put(place: Option<PathPlace>, position: *mut [f32; 3], direction: *mut [f32; 3]) -> bool {
        let Some(place) = place else { return false };
        // SAFETY: the game passes places for three numbers, or nothing.
        unsafe {
            position.write(place.position.to_array());
            if !direction.is_null() {
                direction.write(place.direction.to_array());
            }
        }
        true
    }

    pub unsafe extern "win64" fn path_after(
        _: Address,
        distance: f32,
        position: *mut [f32; 3],
        direction: *mut [f32; 3],
        from: *const f32,
    ) -> bool {
        // SAFETY: as in `put`. The last argument says from where: -1 is where somebody is.
        unsafe {
            assert_eq!(*from, -1.0);
            put(with(|stage| stage.path.and_then(|path| path.after(distance))), position, direction)
        }
    }

    pub unsafe extern "win64" fn path_place_after(_: Address, distance: f32, position: *mut [f32; 3]) -> bool {
        // SAFETY: as in `put`.
        unsafe { put(with(|stage| stage.path.and_then(|path| path.after(distance))), position, ptr::null_mut()) }
    }

    pub unsafe extern "win64" fn path_closest(
        _: Address,
        position: *const [f32; 3],
        parameter: *mut f32,
        closest: *mut [f32; 3],
        direction: *mut [f32; 3],
    ) -> bool {
        // SAFETY: the game passes a position, and places for a number and two vectors.
        unsafe {
            let position = Vec3::from(*position);
            let Some((place, distance)) = with(|stage| stage.path.and_then(|path| path.closest(position))) else {
                return false;
            };
            // Other functions take this number back.
            parameter.write(distance);
            put(Some(place), closest, direction)
        }
    }

    pub unsafe extern "win64" fn path_length(_: Address, parameter: f32, length: *mut f32) -> bool {
        // SAFETY: a place for a number.
        unsafe { length.write(parameter) };
        true
    }

    pub unsafe extern "win64" fn path_direction(_: Address, direction: *mut [f32; 3]) -> bool {
        let Some(answer) = with(|stage| stage.path.and_then(|path| path.direction())) else { return false };
        // SAFETY: a place for a vector.
        unsafe { direction.write(answer.to_array()) };
        true
    }

    /// Stands for the function that finds a place on a whole path.
    pub unsafe extern "win64" fn point_on_path(_: Address, _: f32, distance: f32) -> bool {
        ANSWERS.with_borrow_mut(|answers| answers.distance = distance);
        with(|stage| stage.path.is_some_and(|path| path.direction_after(distance).is_some()))
    }

    /// Stands for the function that says where to go to follow a path.
    pub unsafe extern "win64" fn direction_on_path(_: Address, direction: *mut [f32; 3]) -> bool {
        let distance = ANSWERS.with_borrow(|answers| answers.distance);
        let Some(answer) = with(|stage| stage.path.and_then(|path| path.direction_after(distance))) else {
            return false;
        };
        // SAFETY: a place for a vector.
        unsafe { direction.write(answer.to_array()) };
        true
    }

    /// `MovementMessageFreezeDirection`: which heading it is, the old or the new one, and the heading.
    pub unsafe extern "win64" fn message(_: Address, message: *const u8) {
        // SAFETY: the fields are behind the table of functions and the count of references.
        let (which, heading) = unsafe { (*message.add(0x10).cast::<u32>(), *message.add(0x14).cast::<f32>()) };
        with(|stage| stage.blends.push((which, heading)));
    }
}

/// The request that the game's own is.
pub fn request_of(asked: &Asked) -> Request {
    use f4_navigation::walk::transitions::{Purpose, Wanted};
    Request {
        purpose: if asked.kind == 0 { Purpose::PathStart } else { Purpose::Transition },
        velocity: asked.velocity.into(),
        turn: asked.turn.into(),
        wanted: Wanted {
            position: asked.position.into(),
            turned_by: asked.turned_by.into(),
            velocity: asked.wanted.into(),
            turn: asked.wanted_turn.into(),
        },
        speeds: asked.speeds,
        is_quick_turn: asked.is_quick,
        is_corrected: asked.is_corrected,
    }
}

thread_local! {
    /// All memory for objects of the game since the last [`Parts::new`].
    static MEMORY: RefCell<Vec<Box<[u128]>>> = const { RefCell::new(Vec::new()) };
}

/// Memory for an object of the game. It stays until this thread makes other [`Parts`].
pub fn memory(size: usize) -> Address {
    let mut memory = vec![0u128; size.div_ceil(16)].into_boxed_slice();
    let address = memory.as_mut_ptr().cast();
    MEMORY.with_borrow_mut(|all| all.push(memory));
    address
}

/// Writes a value into an object of the game.
pub fn put<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the objects are made by `memory` and larger than all offsets that are used here.
    unsafe { object.byte_add(offset).cast::<T>().write(value) };
}

/// Reads a value from an object of the game.
pub fn get<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { object.byte_add(offset).cast::<T>().read() }
}

/// An object with a table of functions. Those that are not in the list say that they are missing.
pub fn object(functions: &[(usize, *const c_void)]) -> Address {
    const COUNT: usize = 64;
    let table = memory(COUNT * 8);
    for index in 0..COUNT {
        put(table, index * 8, answers::unknown as *const c_void);
    }
    for &(index, function) in functions {
        put(table, index * 8, function);
    }
    let object = memory(0x200);
    put(object, 0, table);
    object
}

/// What a walker of the game asks for everything else.
pub struct Parts {
    /// `IMovementState`.
    pub state: Address,
    /// `IMovementControllerRegisterInterface`, which has the others by their names.
    pub registry: Address,
    request: Address,
    parameters: Address,
}

/// The name of each part of a controller, as the address where the game keeps it, and the part itself.
struct Registry {
    parts: Vec<(usize, Address)>,
}

thread_local! {
    static REGISTRY: RefCell<Registry> = const { RefCell::new(Registry { parts: Vec::new() }) };
    static REQUEST: std::cell::Cell<Address> = const { std::cell::Cell::new(ptr::null_mut()) };
    static SOLUTION: std::cell::Cell<Address> = const { std::cell::Cell::new(ptr::null_mut()) };
}

unsafe extern "win64" fn find_part(_: Address, name: usize) -> Address {
    let has_path = with(|stage| stage.path.is_some());
    let has_last = with(|stage| stage.last.is_some());
    let part =
        REGISTRY.with_borrow(|registry| registry.parts.iter().find(|(other, _)| *other == name).map(|(_, part)| *part));
    if part.is_none() {
        eprintln!("the game looks for a part that is not there: {name:#x}");
        answers::UNKNOWN.fetch_add(1, Ordering::Relaxed);
    }
    let is_there = match name {
        PATH_FOLLOWING => has_path,
        LAST_STEP => has_last,
        _ => true,
    };
    part.filter(|_| is_there).unwrap_or(ptr::null_mut())
}

unsafe extern "win64" fn give_request(_: Address, place: *mut Address) {
    let has_errand = with(|stage| stage.errand.is_some());
    // SAFETY: the game passes a smart pointer, which is empty.
    unsafe { place.write(if has_errand { REQUEST.get() } else { ptr::null_mut() }) };
}

unsafe extern "win64" fn give_solution(_: Address, place: *mut Address) -> bool {
    // SAFETY: as above.
    unsafe { place.write(SOLUTION.get()) };
    true
}

const PATH_FOLLOWING: usize = 0x1_4659_48e0;
const LAST_STEP: usize = 0x1_4659_4b18;

impl Parts {
    pub fn new(game: &mut Game) -> Self {
        // Nothing uses the objects of the test before any more.
        MEMORY.take();
        let replaced: [(usize, *const c_void); 2] = [
            (0x1_4249_df60, answers::point_on_path as *const c_void),
            (0x1_4256_8cd0, answers::direction_on_path as *const c_void),
        ];
        for (address, function) in replaced {
            // SAFETY: the stand-ins take the first arguments of the originals, and nothing else here needs these.
            unsafe { game.replace(address, function) };
        }
        let state = object(&[
            (3, answers::position as *const c_void),
            (4, answers::angles as *const c_void),
            (5, answers::speed as *const c_void),
            (6, answers::animation_speed as *const c_void),
            (8, answers::turn as *const c_void),
            (9, answers::motion as *const c_void),
            (10, answers::speeds as *const c_void),
            (21, answers::medium as *const c_void),
            (24, answers::can_turn as *const c_void),
            (28, answers::gets_slower_to_stop as *const c_void),
            (31, answers::is_sprinting as *const c_void),
        ]);
        let request_source = object(&[(1, give_request as *const c_void), (2, give_solution as *const c_void)]);
        let last = object(&[
            (1, answers::last_speed as *const c_void),
            (2, answers::last_motion as *const c_void),
            (3, answers::last_turn as *const c_void),
        ]);
        let freedom = object(&[
            (1, answers::nothing as *const c_void),
            (2, answers::nothing as *const c_void),
            (4, answers::moves_freely as *const c_void),
            (6, answers::turns_freely as *const c_void),
        ]);
        let path = object(&[
            (14, answers::path_after as *const c_void),
            (15, answers::path_place_after as *const c_void),
            (16, answers::path_closest as *const c_void),
            (17, answers::path_length as *const c_void),
            (26, answers::path_direction as *const c_void),
            (27, answers::turn_in_place as *const c_void),
        ]);
        let animations = object(&[
            (1, answers::select as *const c_void),
            (3, answers::play as *const c_void),
            (4, answers::stop as *const c_void),
            (5, answers::forget as *const c_void),
            (6, answers::is_waiting as *const c_void),
            (7, answers::is_playing as *const c_void),
        ]);
        let messages = object(&[(3, answers::message as *const c_void)]);
        let facing = object(&[(2, answers::ignores_target as *const c_void)]);
        let parts = vec![
            (0x1_4659_4838, request_source),
            (LAST_STEP, last),
            (0x1_4659_46b8, freedom),
            (PATH_FOLLOWING, path),
            (0x1_4659_46a0, messages),
            (0x1_4659_4690, animations),
            (0x1_4659_4890, facing),
        ];
        REGISTRY.replace(Registry { parts });
        let registry = object(&[(1, answers::nothing as *const c_void), (3, find_part as *const c_void)]);

        let request = object(&[]);
        // So many references that the game never frees it.
        put(request, 8, 1u32 << 30);
        let parameters =
            object(&[(1, answers::usual_pace as *const c_void), (2, answers::usual_acceleration as *const c_void)]);
        let solution = memory(0x100);
        put(solution, 0, 1u32 << 30);
        REQUEST.set(request);
        SOLUTION.set(solution);
        // The manager of all movement, which the game gives to animations.
        // SAFETY: the game keeps its address there.
        unsafe { *game.global(0x1_4659_3dc0) = memory(0x100) };
        Self { state, registry, request, parameters }
    }

    /// A part, by the address of its name.
    pub fn part(&self, name: usize) -> Address {
        let part = REGISTRY
            .with_borrow(|registry| registry.parts.iter().find(|(other, _)| *other == name).map(|(_, part)| *part));
        part.unwrap_or(ptr::null_mut())
    }

    /// Gives a part that others do not have, by the address of its name, or takes it away.
    pub fn set_part(&mut self, name: usize, part: Option<Address>) {
        let part = part.unwrap_or(ptr::null_mut());
        REGISTRY.with_borrow_mut(|registry| match registry.parts.iter_mut().find(|(other, _)| *other == name) {
            Some((_, place)) => *place = part,
            None => registry.parts.push((name, part)),
        });
    }

    /// Adds another function to the state.
    pub fn add_to_state(&mut self, index: usize, function: *const c_void) {
        put(get(self.state, 0), index * 8, function);
    }

    /// Prepares what the game reads without asking.
    pub fn set(&self, stage: &Stage) {
        let errand = stage.errand;
        put(self.request, 0x90, errand.map_or(0.0, |errand| errand.end_pace));
        let usual = errand.and_then(|errand| errand.usual);
        put(self.request, 0x100, usual.map_or(ptr::null_mut(), |_| self.parameters));
        ANSWERS.with_borrow_mut(|answers| {
            answers.last = stage.last.unwrap_or_default();
            *answers.moved = (answers.last.motion.direction.into(), answers.last.turn.into());
        });
    }

    /// Whether the game asked only what it can know here.
    pub fn is_complete() -> bool {
        answers::UNKNOWN.load(Ordering::Relaxed) == 0
    }
}
