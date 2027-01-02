//! Somebody on a path, and what surrounds them, made up for the game and for us.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_core::random::Random;
use f4_forms::{Any, Link, form::FormId, navigation::Navigation, navmesh::Place};
use f4_navigation::{
    Action, Facing, Footing, PathPoint,
    follow::{
        Around, Course, Event, Hold, Now, PathAnimations, Sight, Task,
        facing::{FaceTarget, LookAt, Viewer},
        traveler::Places,
    },
    walk::{
        Ahead, Body, Medium,
        choice::{Animations, Candidate, Path as Walked},
        correction::Correction,
        transitions::{Purpose, Request},
    },
};
use f4_oracle::game::Game;
use glam::Vec3;

use crate::{
    original::{Aligned, Choices},
    solution::{Address, MANY_USERS, NODE, get, memory, object, put, solution},
    stage::{Arena, Asked, Corrected, Idle, candidate, request_of},
};

/// What was asked and told, in its order.
#[derive(Clone, Debug)]
pub enum Did {
    /// An animation of a save, and what it is for.
    Restored(u32, i32),
    /// The animations that lead onto the path were asked for. These are the ways of those that there were.
    AskedStart(Request, Vec<Vec3>),
    /// An animation along the path was asked for, with the goal, its speed, and how fast they get slower.
    AskedAlong(Request, [f32; 3]),
    Began(u32, Option<Corrected>),
    Forgot,
    Stopped(f32),
    AskedSteps([f32; 2]),
}

/// The animations of somebody, which depend on a number.
#[derive(Clone, Debug, Default)]
pub struct Band {
    pub seed: u32,
    pub is_waiting: bool,
    /// Whether an animation cannot play, and ends at once.
    pub fails: bool,
    /// Which one a save has.
    pub restored: Option<Candidate<u32>>,
    pub did: Vec<Did>,
}

impl Band {
    fn choices(&self) -> Choices {
        Choices(Random::new(self.seed.wrapping_add(self.did.len() as u32 * 7919)))
    }

    fn offer(&mut self, request: &Request) -> Vec<Candidate<u32>> {
        let mut choices = self.choices();
        let count = [0, 1, 3, 8][choices.0.below(4) as usize];
        let offered: Vec<_> = (0..count).map(|number| candidate(&mut choices, request, number)).collect();
        let ways = offered.iter().map(|candidate| candidate.movement.translation).collect();
        self.did.push(Did::AskedStart(*request, ways));
        offered
    }

    fn along(&mut self, request: &Request, goal: [f32; 3]) -> Option<Candidate<u32>> {
        let mut choices = self.choices();
        self.did.push(Did::AskedAlong(*request, goal));
        let steps = [0; 4].map(|_| Some(choices.between(0.0, 1.0)));
        (!choices.one_in(3)).then(|| Candidate { steps, ..candidate(&mut choices, request, 7) })
    }

    fn steps(&mut self, numbers: [f32; 2]) -> Option<f32> {
        let mut choices = self.choices();
        self.did.push(Did::AskedSteps(numbers));
        (!choices.one_in(4)).then(|| choices.between(0.0, 400.0))
    }
}

impl Animations for Band {
    type Animation = u32;

    fn candidates(&mut self, request: &Request) -> Vec<Candidate<u32>> {
        self.offer(request)
    }

    fn play(&mut self, _: u32, _: Correction) {
        unreachable!("who follows a path only begins animations");
    }

    fn forget(&mut self) {
        self.did.push(Did::Forgot);
    }

    fn is_waiting(&self) -> bool {
        self.is_waiting
    }

    fn is_playing(&self) -> bool {
        unreachable!("who follows a path waits for the end");
    }

    fn stop(&mut self, seconds: f32) {
        self.did.push(Did::Stopped(seconds));
    }
}

impl PathAnimations for Band {
    fn along_path(
        &mut self,
        request: &Request,
        _: &Body,
        _: &dyn Walked,
        goal: Ahead,
        deceleration: f32,
    ) -> Option<Candidate<u32>> {
        self.along(request, [goal.distance, goal.speed, deceleration])
    }

    fn begin(&mut self, animation: u32, correction: Option<&Correction>) -> bool {
        self.did.push(Did::Began(animation, correction.map(Corrected::from)));
        !self.fails
    }

    fn speed_for_steps(&mut self, speed: f32, distance: f32, steps: &[Option<f32>; 4]) -> Option<f32> {
        assert!(steps.iter().all(|step| step.is_some()) || steps == &[None; 4]);
        self.steps([speed, distance])
    }

    fn restore(&mut self, animation: u32, purpose: Purpose) -> Option<Candidate<u32>> {
        self.did.push(Did::Restored(animation, purpose as i32));
        Some(Candidate { animation, ..self.restored? })
    }
}

/// The world around somebody.
#[derive(Clone, Debug)]
pub struct Scenery {
    /// On which mesh they stand, or 0, and whether the triangle is known.
    pub mesh: u32,
    pub has_triangle: bool,
    pub has_others: bool,
    /// When they would hit somebody, if they avoid others.
    pub hit: Option<f32>,
    pub sight: Sight,
    /// What each door does: from how far it opens, and its heading.
    pub doors: [(f32, Option<f32>); 4],
    /// The velocities and ways that were asked for.
    pub asked: Vec<[Vec3; 2]>,
}

fn mesh_of(footing: Footing) -> u32 {
    match footing {
        Footing::Mesh(mesh) => mesh.id.0,
        Footing::Triangle(_) | Footing::Unknown => 0,
    }
}

impl Around for Scenery {
    fn is_on(&self, footing: Footing) -> bool {
        // No point of these tests has a triangle.
        mesh_of(footing) == self.mesh || !self.has_triangle
    }

    fn has_others(&self) -> bool {
        self.has_others
    }

    fn seconds_to_others(&self, _: Vec3) -> Option<f32> {
        self.hit
    }

    fn door_distance(&self, door: Link<Any>) -> f32 {
        self.doors[door.id.0 as usize].0
    }

    fn door_heading(&self, door: Link<Any>) -> Option<f32> {
        self.doors[door.id.0 as usize].1
    }

    fn look_along(&mut self, from: Vec3, to: Vec3, radius: f32) {
        self.asked.extend([[from, to], [Vec3::splat(radius); 2]]);
    }

    fn sight(&mut self) -> Sight {
        self.sight
    }
}

/// Everything about somebody in a frame.
#[derive(Clone, Debug)]
pub struct World {
    pub body: Body,
    pub viewer: Viewer,
    pub target: Option<FaceTarget>,
    pub path_radius: f32,
    pub radius: f32,
    pub current_speed: f32,
    /// How they move, as the game numbers it, from standing to floating.
    pub gait: u32,
    pub moves_freely: bool,
    pub time_ms: u64,
    pub seconds: f32,
    pub max_angles: Vec3,
    pub band: Option<Band>,
    pub scenery: Scenery,
    /// Which messages the game sent.
    pub sent: Vec<Address>,
    /// Where it put them.
    pub warps: Vec<(Vec3, Address, Vec3)>,
    /// The cell around them.
    pub place: Place,
    /// Whether this is something that flies, for which there is only one kind of message.
    pub flies: bool,
    /// Whether travels stand still.
    pub is_paused: bool,
}

impl World {
    pub fn new(choices: &mut Choices, seed: u32, position: Vec3) -> Self {
        let motion = choices.motion();
        let body = Body {
            position,
            angles: Vec3::new(0.0, 0.0, choices.angle()),
            motion: f4_navigation::walk::Motion { direction: Vec3::new(0.0, 0.0, choices.angle()), ..motion },
            turn: Vec3::new(0.0, 0.0, choices.between(-3.0, 3.0)),
            speeds: choices.speeds(),
            can_turn: !choices.one_in(6),
            ..Body::default()
        };
        let mut world = Self {
            body,
            viewer: Viewer::default(),
            target: None,
            path_radius: choices.between(5.0, 80.0),
            radius: choices.between(5.0, 80.0),
            current_speed: 0.0,
            gait: if choices.one_in(3) { choices.0.below(7) } else { 0 },
            moves_freely: true,
            time_ms: u64::from(choices.0.below(1 << 22)),
            seconds: 0.0,
            max_angles: Vec3::new(1.0, 1.0, 1.0),
            band: (!choices.one_in(5)).then(|| Band { seed, ..Band::default() }),
            scenery: Scenery {
                mesh: 0,
                has_triangle: false,
                has_others: false,
                hit: None,
                sight: Sight::Unknown,
                doors: [0; 4].map(|_| {
                    let distance = if choices.one_in(2) { 0.0 } else { choices.between(1.0, 300.0) };
                    (distance, (!choices.one_in(3)).then(|| choices.angle()))
                }),
                asked: Vec::new(),
            },
            sent: Vec::new(),
            warps: Vec::new(),
            place: Place::Cell(Some(Link::new(FormId(1)))),
            flies: false,
            is_paused: false,
        };
        world.change(choices);
        world
    }

    /// Changes what can change from frame to frame.
    pub fn change(&mut self, choices: &mut Choices) {
        self.seconds = choices.seconds();
        self.time_ms += (self.seconds * 1000.0) as u64;
        self.current_speed = choices.speed();
        self.body.medium = if self.gait <= 2 { Medium::Ground } else { Medium::Open };
        if choices.one_in(40) {
            self.target = (!choices.one_in(2)).then(|| any_target(choices, self.body.position));
            self.body.must_face = choices.one_in(3);
        }
        // What moves can be somewhere else once an animation begins that was chosen for it.
        if let Some(FaceTarget { at: LookAt::Heading(heading), .. }) = &mut self.target
            && choices.one_in(30)
        {
            // Up to 30 degrees, the animation still fits.
            let turn = if choices.one_in(2) { choices.between(0.48, 0.56) } else { choices.between(-0.7, 0.7) };
            *heading = f4_navigation::walk::angles::wrapped(*heading + turn);
        }
        if choices.one_in(30) {
            self.moves_freely = !choices.one_in(4);
            self.scenery.has_others = choices.one_in(3);
            self.scenery.hit = choices.one_in(3).then(|| choices.between(0.0, 2.0));
        }
        self.scenery.sight = match choices.0.below(8) {
            0 => Sight::Blocked,
            1 => Sight::Free,
            2 => Sight::Pending,
            _ => Sight::Unknown,
        };
        (self.scenery.mesh, self.scenery.has_triangle) = (choices.0.below(3), choices.one_in(2));
        self.viewer = Viewer {
            position: self.body.position + choices.vector(60.0),
            angles: self.body.angles + choices.angles() * 0.2,
            height: choices.between(0.0, 120.0),
            leans: choices.one_in(3),
        };
        if let Some(band) = &mut self.band {
            band.is_waiting = choices.one_in(4);
            band.fails = choices.one_in(8);
        }
    }

    pub fn now(&self) -> Now<'_> {
        Now {
            body: &self.body,
            viewer: self.viewer,
            target: self.target,
            path_radius: self.path_radius,
            radius: self.radius,
            current_speed: self.current_speed,
            hold: match self.gait {
                0 | 6 => Hold::Level,
                1 | 2 => Hold::Falling,
                _ => Hold::Free,
            },
            moves_freely: self.moves_freely,
            time: self.time_ms as f32 * 0.001,
            seconds: self.seconds,
        }
    }
}

pub fn any_target(choices: &mut Choices, around: Vec3) -> FaceTarget {
    let point = around + choices.vector(400.0);
    FaceTarget {
        at: match choices.0.below(3) {
            0 => LookAt::Heading(choices.angle()),
            1 => LookAt::Point(point),
            _ => LookAt::Level(point),
        },
        left: choices.between(0.0, 0.5),
        right: choices.between(0.0, 0.5),
    }
}

/// `BSPathingFaceTarget`.
pub fn target_of_game(target: Option<&FaceTarget>) -> [u32; 7] {
    let Some(target) = target else { return [0; 7] };
    let (kind, point, heading) = match target.at {
        LookAt::Heading(heading) => (1, Vec3::ZERO, heading),
        LookAt::Point(point) => (2, point, 0.0),
        LookAt::Level(point) => (3, point, 0.0),
    };
    let numbers = [point.x, point.y, point.z, heading, target.left, target.right].map(f32::to_bits);
    std::array::from_fn(|place| if place == 0 { kind } else { numbers[place - 1] })
}

thread_local! {
    /// What the game's stand-ins answer from.
    static WORLD: RefCell<Option<World>> = const { RefCell::new(None) };
    static PARTS: RefCell<Vec<(usize, Address)>> = const { RefCell::new(Vec::new()) };
    static TARGET: RefCell<Box<[u32; 7]>> = RefCell::default();
}

fn with<R>(action: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with_borrow_mut(|world| match world {
        Some(world) => action(world),
        None => {
            eprintln!("the game asks before there is a world");
            std::process::abort()
        }
    })
}

/// Lets the game do something in a world, and gives back the world with what it did.
pub fn act<R>(world: &World, game: &Game, action: impl FnOnce() -> R) -> (R, World) {
    /// Where the game has the milliseconds since its start.
    const TIME: usize = 0x1_45b5_b6d8;
    // SAFETY: the game's variable.
    unsafe { *game.global(TIME) = world.time_ms };
    TARGET.with_borrow_mut(|target| **target = target_of_game(world.target.as_ref()));
    WORLD.set(Some(world.clone()));
    let result = action();
    (result, WORLD.take().unwrap())
}

mod answers {
    use super::*;

    macro_rules! vectors {
        ($($name:ident: $value:expr;)*) => {$(
            pub unsafe extern "win64" fn $name(_: Address, place: *mut [f32; 3]) {
                let value: fn(&World) -> Vec3 = $value;
                // SAFETY: the game passes a place for three numbers.
                unsafe { place.write(with(|world| value(world)).to_array()) };
            }
        )*};
    }

    macro_rules! values {
        ($($name:ident -> $type:ty: $value:expr;)*) => {$(
            pub unsafe extern "win64" fn $name(_: Address) -> $type {
                let value: fn(&World) -> $type = $value;
                with(|world| value(world))
            }
        )*};
    }

    vectors! {
        position: |world| world.body.position;
        angles: |world| world.body.angles;
        turn: |world| world.body.turn;
        motion: |world| world.body.motion.direction;
        max_angles: |world| world.max_angles;
    }

    values! {
        speed -> f32: |world| world.body.motion.speed;
        current_speed -> f32: |world| world.current_speed;
        radius -> f32: |world| world.radius;
        path_radius -> f32: |world| world.path_radius;
        looking_height -> f32: |world| world.viewer.height;
        gait -> u32: |world| world.gait;
        avoids_others -> bool: |_| true;
        filter -> u32: |_| 0;
        can_turn -> bool: |world| world.body.can_turn;
        leans -> bool: |world| world.viewer.leans;
        is_sprinting -> bool: |world| world.body.is_sprinting;
        number -> u32: |_| 20;
        moves_freely -> bool: |world| world.moves_freely;
        ignores_target -> bool: |world| !world.body.must_face;
        is_paused -> bool: |world| world.is_paused;
        has_others -> bool: |world| world.scenery.has_others;
        is_waiting -> bool: |world| world.band.as_ref().is_some_and(|band| band.is_waiting);
    }

    pub unsafe extern "win64" fn speeds(_: Address, speeds: *mut [[f32; 4]; 7]) -> bool {
        // SAFETY: the game passes a place for all of them.
        unsafe { speeds.write(with(|world| world.body.speeds)) };
        true
    }

    pub unsafe extern "win64" fn viewer(_: Address, position: *mut [f32; 3], angles: *mut [f32; 3]) {
        let viewer = with(|world| world.viewer);
        // SAFETY: places for two vectors.
        unsafe {
            position.write(viewer.position.to_array());
            angles.write(viewer.angles.to_array());
        }
    }

    pub unsafe extern "win64" fn location(_: Address, place: Address) {
        let (position, mesh, has_triangle) =
            with(|world| (world.body.position, world.scenery.mesh, world.scenery.has_triangle));
        put(place, 0, position.to_array());
        put(place, 0x10, mesh as usize);
        put(place, 0x20, cell(with(|world| world.place)));
        put(place, 0x28, if has_triangle { 3 } else { u16::MAX });
    }

    pub unsafe extern "win64" fn target(_: Address) -> *const [u32; 7] {
        TARGET.with_borrow(|target| &raw const **target)
    }

    /// The object that somebody is, of which the game wants the position.
    pub unsafe extern "win64" fn somebody(manager: Address, _: u32) -> Address {
        get(manager, 0x18)
    }

    /// Says that there are others, without giving any. [`hits`] says whether they are in the way.
    pub unsafe extern "win64" fn others(_: Address, arena: Address) -> bool {
        const COUNT: usize = 0x38;
        put(arena, COUNT, 1u32);
        with(|world| world.scenery.hit.is_some())
    }

    pub unsafe extern "win64" fn hits(arena: Address, _: Address, _: Address, _: bool, when: *mut f32) -> bool {
        const COUNT: usize = 0x38;
        put(arena, COUNT, 0u32);
        let hit = with(|world| world.scenery.hit);
        // SAFETY: a place for a number.
        unsafe { when.write(hit.unwrap_or(f32::MAX)) };
        hit.is_none()
    }

    pub unsafe extern "win64" fn look_along(_: Address, from: &[f32; 3], to: &[f32; 3], radius: f32, _: u32) {
        let (from, to) = (Vec3::from(*from), Vec3::from(*to));
        with(|world| world.scenery.look_along(from, to, radius));
    }

    pub unsafe extern "win64" fn sight(_: Address) -> i32 {
        match with(|world| world.scenery.sight) {
            Sight::Unknown => -1,
            Sight::Pending => 0,
            Sight::Free => 1,
            Sight::Blocked => 2,
        }
    }

    pub unsafe extern "win64" fn send(_: Address, message: *const Address) {
        // SAFETY: a smart pointer to a message, which has its door at 0x10.
        let message = unsafe { *message };
        if with(|world| world.flies) {
            // `MovementMessageWarpToLocation`.
            let [position, angles] = [0x10, 0x40].map(|place| Vec3::from(get::<[f32; 3]>(message, place)));
            with(|world| world.warps.push((position, get(message, 0x30), angles)));
            return;
        }
        let is_ours = MESSAGES.with_borrow(|messages| messages.contains(&message));
        let door = if is_ours { ptr::null_mut() } else { get(message, 0x10) };
        with(|world| world.sent.extend(if is_ours { [message, ptr::null_mut()] } else { [ptr::null_mut(), door] }));
    }

    pub unsafe extern "win64" fn warp(_: Address, place: Address, angles: &[f32; 3]) {
        let position = Vec3::from(get::<[f32; 3]>(place, 0));
        with(|world| world.warps.push((position, get(place, 0x20), Vec3::from(*angles))));
    }

    pub unsafe extern "win64" fn door_distance(door: Address) -> f32 {
        let number: usize = get(door, 0x10);
        with(|world| world.scenery.doors[number].0)
    }

    pub unsafe extern "win64" fn door_heading(door: Address, place: *mut f32) -> bool {
        let number: usize = get(door, 0x10);
        let heading = with(|world| world.scenery.doors[number].1);
        if let Some(heading) = heading {
            // SAFETY: a place for a number.
            unsafe { place.write(heading) };
        }
        heading.is_some()
    }

    fn band<R>(action: impl FnOnce(&mut Band) -> R) -> R {
        with(|world| match &mut world.band {
            Some(band) => action(band),
            None => std::process::abort(),
        })
    }

    /// Lets the game's own filter choose one of the animations.
    pub unsafe extern "win64" fn select(
        _: Address,
        request: *const Asked,
        filter: *mut *const usize,
        result: *mut Idle,
    ) -> bool {
        type Choose = unsafe extern "win64" fn(*mut *const usize, *const Arena) -> *const Idle;
        type NeedsCorrection = unsafe extern "win64" fn(*mut *const usize) -> bool;
        // SAFETY: as in the tests of walking: the second function of a filter chooses, and the third takes nothing else.
        unsafe {
            let needs_correction = std::mem::transmute::<usize, NeedsCorrection>(*(*filter).add(2));
            let asked = Asked { is_corrected: needs_correction(filter), ..request.read() };
            let candidates = band(|band| band.offer(&request_of(&asked)));
            if candidates.is_empty() {
                return false;
            }
            let arena = Arena::new(&candidates);
            let choose = std::mem::transmute::<usize, Choose>(*(*filter).add(1));
            let chosen = choose(filter, &arena);
            if chosen.is_null() {
                return false;
            }
            result.write(*chosen);
        }
        true
    }

    /// Stands for the choice of an animation along a path.
    pub unsafe extern "win64" fn along(
        _: Address,
        _: Address,
        _: Address,
        request: *const Asked,
        deceleration: f32,
        distance: f32,
        speed: f32,
        _: bool,
        _: bool,
        result: *mut Idle,
    ) -> bool {
        // SAFETY: the game's own request, and a place for an animation.
        unsafe {
            let request = Request { is_corrected: true, ..request_of(&request.read()) };
            let found = band(|band| band.along(&request, [distance, speed, deceleration]));
            if let Some(found) = &found {
                let steps = found.steps.map(Option::unwrap_or_default);
                let mut idle = Idle::from(found);
                idle.steps = steps;
                result.write(idle);
            }
            found.is_some()
        }
    }

    pub unsafe extern "win64" fn restore(
        _: Address,
        animation: u32,
        _: Address,
        purpose: *const i32,
        result: *mut Idle,
    ) -> bool {
        // SAFETY: the game passes its own number.
        let purpose = unsafe { purpose.read() };
        let found = band(|band| {
            band.did.push(Did::Restored(animation, purpose));
            band.restored
        });
        if let Some(found) = &found {
            // SAFETY: a place for what an animation does, which ends before its name.
            unsafe {
                result.cast::<u8>().copy_from((&raw const *Box::new(Idle::from(found))).cast(), 0xd0);
            }
        }
        found.is_some()
    }

    pub unsafe extern "win64" fn play(
        _: Address,
        number: u32,
        _: Address,
        correction: *const Corrected,
        result: *const Address,
    ) {
        // SAFETY: the game's own correction, and a smart pointer to who wants to know when the animation is over. That
        // has a function for it at the place after its destructor.
        unsafe {
            let correction = correction.read();
            let fails = band(|band| {
                band.did.push(Did::Began(number, (correction.kind != 0).then_some(correction)));
                band.fails
            });
            if fails {
                end_animation(*result);
            }
        }
    }

    pub unsafe extern "win64" fn stop(_: Address, seconds: f32) -> bool {
        band(|band| band.did.push(Did::Stopped(seconds)));
        true
    }

    pub unsafe extern "win64" fn forget(_: Address) {
        band(|band| band.did.push(Did::Forgot));
    }

    pub unsafe extern "win64" fn steps(_: Address, speed: f32, distance: f32, _: Address, result: *mut f32) {
        if let Some(wanted) = band(|band| band.steps([speed, distance])) {
            // SAFETY: a place for a number.
            unsafe { result.write(wanted) };
        }
    }

    pub unsafe extern "win64" fn part(_: Address, name: usize) -> Address {
        const ANIMATIONS: usize = 0x1_4659_4690;
        if name == ANIMATIONS && with(|world| world.band.is_none()) {
            return ptr::null_mut();
        }
        let part = PARTS.with_borrow(|parts| parts.iter().find(|(other, _)| *other == name).map(|(_, part)| *part));
        part.unwrap_or_else(|| {
            eprintln!("the game looks for a part that is not there: {name:#x}");
            std::process::abort()
        })
    }
}

/// Tells a follower of the game that its animation is over.
///
/// # Safety
///
/// This has to be its part that wants to know.
pub unsafe fn end_animation(result: Address) {
    // SAFETY: the follower's own function, which takes nothing else.
    unsafe {
        let end: unsafe extern "win64" fn(Address) = get(get(result, 0), 8);
        end(result);
    }
}

thread_local! {
    /// The messages that are on the points of the path.
    static MESSAGES: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
}

/// The objects of the game that answer from a [`World`].
pub struct Parts {
    /// `IMovementState`.
    pub state: Address,
    /// `IMovementControllerRegisterInterface`.
    pub registry: Address,
    doors: [Address; 4],
}

impl Parts {
    pub fn new(game: &mut Game) -> Self {
        use answers as it;
        let replaced = [
            (0x1_424f_3d30, it::along as *const c_void),
            (0x1_4253_b780, it::hits as *const c_void),
            (0x1_4256_9b40, it::look_along as *const c_void),
            (0x1_4256_9df0, it::sight as *const c_void),
        ];
        for (address, function) in replaced {
            // SAFETY: the stand-ins have the signatures of the originals, and nothing else here needs these.
            unsafe { game.replace(address, function) };
        }
        let state = object(&[
            (1, it::number as *const c_void),
            (2, it::location as *const c_void),
            (3, it::position as *const c_void),
            (4, it::angles as *const c_void),
            (5, it::speed as *const c_void),
            (7, it::current_speed as *const c_void),
            (8, it::turn as *const c_void),
            (9, it::motion as *const c_void),
            (10, it::speeds as *const c_void),
            (11, it::radius as *const c_void),
            (16, it::looking_height as *const c_void),
            (17, it::path_radius as *const c_void),
            (21, it::gait as *const c_void),
            (22, it::avoids_others as *const c_void),
            (23, it::filter as *const c_void),
            (24, it::can_turn as *const c_void),
            (26, it::viewer as *const c_void),
            (27, it::leans as *const c_void),
            (29, it::max_angles as *const c_void),
            (31, it::is_sprinting as *const c_void),
        ]);
        let animations = object(&[
            (1, it::select as *const c_void),
            (2, it::restore as *const c_void),
            (3, it::play as *const c_void),
            (4, it::stop as *const c_void),
            (5, it::forget as *const c_void),
            (6, it::is_waiting as *const c_void),
            (8, it::steps as *const c_void),
        ]);
        let parts = vec![
            (0x1_4659_4690, animations),
            (0x1_4659_46a0, object(&[(1, it::warp as *const c_void), (2, it::send as *const c_void)])),
            (0x1_4659_46b8, object(&[(4, it::moves_freely as *const c_void)])),
            (0x1_4659_4890, object(&[(1, it::target as *const c_void), (2, it::ignores_target as *const c_void)])),
            (0x1_4659_4d48, object(&[(1, it::has_others as *const c_void), (2, it::others as *const c_void)])),
            (STATE, state),
        ];
        PARTS.set(parts);
        MESSAGES.take();
        CELLS.take();
        let somebody = object(&[(3, it::position as *const c_void)]);
        let manager = object(&[(1, it::somebody as *const c_void), (4, it::is_paused as *const c_void)]);
        put(manager, 0x18, somebody);
        /// Where the game has who finds somebody by their number.
        const PEOPLE: usize = 0x1_45ad_27f8;
        // SAFETY: the game's variable.
        unsafe { *game.global(PEOPLE) = manager };
        let doors = [0, 1, 2, 3].map(|number: usize| {
            let functions = [(12, it::door_heading as *const c_void), (14, it::door_distance as *const c_void)];
            let door = object(&functions);
            put(door, 0x10, number);
            door
        });
        Self { state, registry: object(&[(3, it::part as *const c_void)]), doors }
    }

    /// Adds the path that somebody follows as a part, which their animations need.
    pub fn add_path(&self, query: Address) {
        PARTS.with_borrow_mut(|parts| {
            parts.retain(|(name, _)| *name != PATH);
            parts.push((PATH, query));
        });
    }

    fn message(&self, game: &Game, action: Action) -> Address {
        let message = memory(0x28);
        match action {
            Action::Door(door) => {
                // SAFETY: the signature is that of the original, which gets a smart pointer to a door.
                unsafe {
                    let create: unsafe extern "win64" fn(Address, &Address) -> Address = game.function(0x1_4253_4da0);
                    create(message, &self.doors[door.id.0 as usize]);
                }
            }
            Action::Jump => {
                put(message, 0, 0x1_4303_3218_usize);
                put(message, 0x10, 0x1_4303_3258_usize);
                put(message, 0x1c, true);
            }
        }
        put(message, 8, MANY_USERS);
        MESSAGES.with_borrow_mut(|messages| messages.push(message));
        message
    }

    /// The `BSPathingSolution` of a course.
    pub fn course(&self, game: &Game, course: &Course) -> Address {
        let points = &course.path.points;
        let solution = solution(points);
        let nodes: Address = get(solution, 0x90);
        for (number, point) in points.iter().enumerate() {
            put(nodes, NODE * number + 0x10, mesh_of(point.footing) as usize);
            put(nodes, NODE * number + 0x2b, if point.is_in_water { 0x10u8 } else { 0 });
            if let Some(action) = point.action {
                put(nodes, NODE * number + 0x30, self.message(game, action));
            }
        }
        let loaded = course.path.loaded.as_ref().map_or([-1, -1], |it| [*it.start() as i32, *it.end() as i32]);
        const STOP: usize = 0x38;
        let stops = memory(STOP * course.path.stops.len().max(1));
        for (number, stop) in course.path.stops.iter().enumerate() {
            put(stops, STOP * number, stop.position.to_array());
            put(stops, STOP * number + 0x20, cell(stop.place));
            if let Some(door) = stop.door {
                put(stops, STOP * number + 0x30, self.message(game, Action::Door(door)));
            }
        }
        put(solution, 8, course.path.stops.len() as u32);
        put(solution, 0x10, stops);
        put(solution, 0x80, course.path.stops.len() as u32);
        put(solution, 0x88, loaded);
        put(solution, 0xa8, course.radius.unwrap_or(-1.0));
        put(solution, 0xac, course.path.outcome == f4_navigation::Outcome::Incomplete);
        put(solution, 0xad, course.is_elsewhere);
        solution
    }

    /// The `BSPathingRequest` of a task.
    pub fn task(&self, task: &Task) -> Address {
        let request = object(&[]);
        let all = memory(0x140);
        put(all, 0, get::<Address>(request, 0));
        put(all, 8, MANY_USERS);
        put(all, 0x10, task.start.to_array());
        let (target, facing): ([f32; 3], u8) = match task.goal.facing {
            None => ([0.0; 3], 0),
            Some(Facing::Heading(heading)) => ([heading, 0.0, 0.0], 1 << 2),
            Some(Facing::Toward(point)) => (point.into(), 3 << 2),
        };
        put(all, 0x48, target);
        put(all, 0x54, task.facing_tolerance);
        put(all, 0x58, task.goal.position.to_array());
        put(all, 0x78, cell(task.goal.place));
        put(all, 0x82, if task.is_open { 2u8 } else { 0 });
        put(all, 0x83, facing | u8::from(task.is_soft));
        put(all, 0x88, [task.goal.height_difference, task.goal.radius, task.end_pace]);
        put(all, 0xba, if task.cuts_corners { 0x80u8 } else { 0 });
        put(all, 0xc0, task.radius);
        put(all, 0xc8, task.float_height.unwrap_or(0.0));
        put(all, 0xdc, if task.float_height.is_some() { 8u8 } else { 1 });
        put(all, 0x138, [task.manner.corrects_start, task.manner.needs_start, task.manner.skips_end]);
        let usual = memory(0x30);
        let functions = [usual_number::<0> as *const c_void, usual_number::<1> as _, usual_number::<2> as _];
        let table = object(&[(1, functions[0]), (2, functions[1]), (3, functions[2])]);
        put(usual, 0, get::<Address>(table, 0));
        put(usual, 8, MANY_USERS);
        put(usual, 0x10, [task.usual.pace, task.usual.acceleration, task.deceleration]);
        put(all, 0x100, usual);
        all
    }

    /// What the game sent as messages.
    pub fn events(&self, sent: &[Address], points: &[PathPoint], nodes: Address) -> Vec<Event> {
        sent.chunks(2)
            .map(|sent| {
                if sent[0].is_null() {
                    let number = self.doors.iter().position(|door| *door == sent[1]).unwrap();
                    Event::Approaches(Link::new(FormId(number as u32)))
                } else {
                    let action = |number: usize| get::<Address>(nodes, NODE * number + 0x30);
                    Event::Acts((0..points.len()).find(|&number| action(number) == sent[0]).unwrap())
                }
            })
            .collect()
    }
}

/// The name of the path and of the state among the parts.
const PATH: usize = 0x1_4659_48e0;
const STATE: usize = 0x1_4659_4918;

/// A number of `IMovementParameters`, which this keeps at 0x10.
unsafe extern "win64" fn usual_number<const PLACE: usize>(usual: Address) -> f32 {
    get(usual, 0x10 + PLACE * 4)
}

/// The mesh with a number.
pub fn mesh(number: u32) -> Footing {
    if number == 0 { Footing::Unknown } else { Footing::Mesh(Link::<Navigation>::new(FormId(number))) }
}

/// Whether two vectors are as good as the same.
pub fn is_close(ours: Vec3, theirs: Vec3, tolerance: f32) -> bool {
    (ours - theirs).abs().max_element() <= tolerance
}

/// A vector of the game.
pub fn vector(object: Address, offset: usize) -> Vec3 {
    Vec3::from(get::<Aligned>(object, offset))
}

/// Cells for the game, which knows only whether two of them are in the same space, and the manager that finds them.
pub struct Cells;

thread_local! {
    static CELLS: RefCell<Vec<(Place, Address)>> = const { RefCell::new(Vec::new()) };
}

/// The cell around a position, as the made-up world has it: squares of 1000 units in a world, and none far in the west.
pub fn cell_at(position: Vec3, near: Place) -> Option<Place> {
    if position.x < -900.0 {
        return None;
    }
    Some(match near {
        Place::World { world, .. } => {
            let [x, y] = [position.x, position.y].map(|side| (side / 1000.0).floor() as i16);
            Place::World { world, x, y }
        }
        Place::Cell(_) => near,
    })
}

/// Whether two places are close, as the made-up world has it.
pub fn is_near(here: (Vec3, Place), there: (Vec3, Place), distance: f32) -> bool {
    is_same_space(here.1, there.1) && here.0.distance(there.0) < distance
}

fn is_same_space(here: Place, there: Place) -> bool {
    match (here, there) {
        (Place::World { world: here, .. }, Place::World { world: there, .. }) => here == there,
        (Place::Cell(here), Place::Cell(there)) => here == there,
        _ => false,
    }
}

impl Places for Cells {
    fn is_close(&self, here: (Vec3, Place), there: (Vec3, Place), distance: f32) -> bool {
        is_near(here, there, distance)
    }

    fn cell_at(&self, position: Vec3, near: Place) -> Option<Place> {
        cell_at(position, near)
    }
}

/// The cell of the game for a place.
pub fn cell(place: Place) -> Address {
    let found = CELLS.with_borrow(|cells| cells.iter().find(|(other, _)| *other == place).map(|(_, cell)| *cell));
    found.unwrap_or_else(|| {
        let cell = object(&[(11, same_space as *const c_void)]);
        CELLS.with_borrow_mut(|cells| cells.push((place, cell)));
        cell
    })
}

pub fn place_of(cell: Address) -> Place {
    CELLS.with_borrow(|cells| cells.iter().find(|(_, other)| *other == cell).unwrap().0)
}

unsafe extern "win64" fn same_space(here: Address, there: *const Address) -> bool {
    // SAFETY: a smart pointer to a cell.
    is_same_space(place_of(here), place_of(unsafe { *there }))
}

unsafe extern "win64" fn find_cell(_: Address, position: &[f32; 3], near: *const Address, place: *mut Address) -> bool {
    // SAFETY: a smart pointer to a cell.
    let found = cell_at(Vec3::from(*position), place_of(unsafe { *near }));
    if let Some(found) = found {
        // SAFETY: a smart pointer for a cell.
        unsafe { place.write(cell(found)) };
    }
    found.is_some()
}

unsafe extern "win64" fn close_cells(
    _: Address,
    here: &[f32; 3],
    here_cell: *const Address,
    there: &[f32; 3],
    there_cell: *const Address,
    distance: f32,
) -> bool {
    // SAFETY: smart pointers to cells.
    let cells = unsafe { [*here_cell, *there_cell] }.map(place_of);
    is_near((Vec3::from(*here), cells[0]), (Vec3::from(*there), cells[1]), distance)
}

unsafe extern "win64" fn no_meshes(_: Address, _: Address) -> Address {
    ptr::null_mut()
}

impl Cells {
    pub fn new(game: &Game) -> Self {
        /// Where the game has its only `BSPathingCellManager`.
        const MANAGER: usize = 0x1_45a0_60e0;
        let manager = object(&[(1, find_cell as *const c_void), (2, close_cells as *const c_void)]);
        /// Where it has its only `BSPathing`, which knows the meshes in a cell. Here there are none.
        const PATHING: usize = 0x1_458c_eb18;
        // SAFETY: the game's variables.
        unsafe {
            *game.global(MANAGER) = manager;
            *game.global(PATHING) = object(&[(1, no_meshes as *const c_void)]);
        }
        Self
    }
}
