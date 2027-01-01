//! `f4_ai`'s way through the steps of a package against the game's.
//!
//! The game loads packages, and goes through their steps with its own functions. Only what a step asks the world, and
//! what procedures do, is answered by functions here. The answers follow from a seed and from what happened before in
//! the frame, so both sides get the same ones as long as they ask the same.

use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    ffi::c_void,
    fs,
    ptr::null,
    sync::{MutexGuard, Once},
};

use f4_ai::packages::{
    rules::flags::{Behavior, Flags, Manner, Speed},
    tree::{
        Current, Outcome, Performer, Progress, Turn,
        behavior::{Person, Request},
        go_on,
    },
};
use f4_core::random::Random;
use f4_formats::plugin::{self, Field, Fields, GroupKind, Item, Items, Record, Tag};
use f4_forms::{
    Form, FormType,
    condition::Conditions,
    load_order::{Plugin, Slot},
    package::{Package, Procedure, ProcedureName, Step, StepKind, StepOrder},
    record::Origin,
};
use f4_oracle::{
    data,
    game::{Game, game},
    records::GameForm,
};

/// The newest version of the editor's format.
const VERSION: u16 = 131;
const PACKAGE: Tag = Package::TAG;

/// Something that one side asked or did.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Event {
    /// It asked whether the conditions of a step hold.
    Hold(u32, bool),
    /// It asked whether there is an input.
    HasInput(u8, bool),
    /// It began to remember something of a procedure.
    Begin(u32),
    /// It went on with a procedure.
    GoOn(u32, Answer),
    /// It ended a procedure.
    Stop(u32),
    ForgetSandboxPlace,
    ReconsiderCombat,
    IsFighting(bool),
    FollowsPlayer(bool),
    Request(Request),
}

/// What a procedure says after a frame.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Answer {
    outcome: Outcome,
    is_done: bool,
    goes_on_at_once: bool,
    controls_speed_at_goal: bool,
}

/// The answers that one side gets, and what it asked.
#[derive(Debug, Default)]
struct World {
    seed: u32,
    frame: u32,
    events: Vec<Event>,
    /// The numbers of steps, by the addresses of their conditions and procedures.
    steps: HashMap<usize, u32>,
}

impl World {
    /// A number below `count` that follows from what happened before.
    fn chance(&self, count: u32) -> u32 {
        let mut number = self.seed ^ self.frame.wrapping_mul(0x9e37_79b1) ^ (self.events.len() as u32) << 20;
        for _ in 0..2 {
            number = (number ^ number >> 15).wrapping_mul(0x2c1b_3c6d);
            number = (number ^ number >> 12).wrapping_mul(0x297a_2d39);
        }
        (number ^ number >> 15) % count
    }

    fn hold(&mut self, conditions: usize) -> bool {
        let answer = self.chance(5) != 0;
        self.events.push(Event::Hold(self.steps[&conditions], answer));
        answer
    }

    fn has_input(&mut self, input: u8) -> bool {
        let answer = self.chance(25) != 0;
        self.events.push(Event::HasInput(input, answer));
        answer
    }

    fn begin(&mut self, procedure: usize) -> u32 {
        let step = self.steps[&procedure];
        self.events.push(Event::Begin(step));
        step
    }

    fn go_on(&mut self, procedure: usize) -> Answer {
        let chance = self.chance(1 << 16);
        let outcome = match chance % 32 {
            0..16 => Outcome::Continues,
            16..26 => Outcome::Succeeded,
            26..31 => Outcome::Failed,
            _ => Outcome::Left,
        };
        let answer = Answer {
            outcome,
            is_done: (chance >> 5).is_multiple_of(32),
            goes_on_at_once: (chance >> 10).is_multiple_of(4),
            controls_speed_at_goal: (chance >> 12) == 0,
        };
        self.events.push(Event::GoOn(self.steps[&procedure], answer));
        answer
    }

    fn is_fighting(&mut self) -> bool {
        let answer = self.chance(4) == 0;
        self.events.push(Event::IsFighting(answer));
        answer
    }

    fn follows_player(&mut self) -> bool {
        let answer = self.chance(2) == 0;
        self.events.push(Event::FollowsPlayer(answer));
        answer
    }

    /// Whether the person has a weapon drawn in this frame.
    fn has_weapon_drawn(&self) -> bool {
        self.frame.is_multiple_of(3)
    }
}

thread_local! {
    /// The world of the game.
    static WORLD: RefCell<World> = RefCell::default();
    /// The one person in it.
    static PERSON: GamePerson = GamePerson::new();
}

fn with_world<R>(action: impl FnOnce(&mut World) -> R) -> R {
    WORLD.with_borrow_mut(action)
}

/// Writes into an object of the game.
///
/// # Safety
///
/// There must be a `T` at this place, which nothing else uses now.
unsafe fn write<T>(address: usize, offset: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ((address + offset) as *mut T).write_unaligned(value) };
}

/// Room that is never freed, filled with zeros.
fn room(words: usize) -> usize {
    Box::leak(vec![0_u64; words].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

fn address_of<T>(value: &T) -> usize {
    std::ptr::from_ref(value).addr()
}

fn function(function: *const c_void) -> usize {
    function.expose_provenance()
}

/// Objects of the game that it only reads a few fields of.
struct GamePerson {
    /// An `Actor`.
    actor: usize,
    /// Its `AIProcess`, which begins with three pointers, before the package.
    process: usize,
    /// A `MiddleHighProcessData` with another package, which then counts as the one that the person has.
    other_package: usize,
    /// A `BGSVisitProceduresProcess`.
    visitor: usize,
}

/// Where an actor has its process and the state of its weapon, and a process the package.
const PROCESS: usize = 0x300;
const WEAPON_STATE: usize = 0x134;
const WEAPON_DRAWN: u32 = 3 << 1;
const MIDDLE_HIGH: usize = 0x8;
const PACKAGE_OF_PROCESS: usize = 0x18;
/// Where that has the package's form, what is remembered of it, and the flags that steps change.
const FORM: usize = 0x8;
const REMEMBERED: usize = 0x10;
const FLAGS: usize = 0x24;
const BEHAVIOR: usize = 0x28;
const SPEED: usize = 0x2b;

impl GamePerson {
    fn new() -> Self {
        /// `BGSVisitProceduresProcess`.
        const VISITOR_CLASS: usize = 0x1_42d4_2050;
        const DRAW_WEAPON: usize = 0x648 / 8;
        let (actor, process, other_package, visitor) = (room(0x92), room(0x20), room(0x20), room(2));
        let class = room(0x200);
        // SAFETY: all of this is in the new objects.
        unsafe {
            write(class, DRAW_WEAPON * 8, function(draw_weapon as *const c_void));
            write(actor, 0, class);
            write(actor, PROCESS, process);
            write(other_package, 0x68, 1_usize);
            write(visitor, 0, VISITOR_CLASS);
        }
        Self { actor, process, other_package, visitor }
    }
}

/// Stands for `TESCondition::IsTrue`.
unsafe extern "win64" fn hold(conditions: usize, _: usize) -> bool {
    with_world(|world| world.hold(conditions))
}

/// Stands for `BGSPackageDataList::GetByUID`. What it gives can only say whether it is valid.
unsafe extern "win64" fn find_input(_: usize, input: u8) -> *const usize {
    unsafe extern "win64" fn is_valid(input: *const [usize; 2], _: usize) -> bool {
        // SAFETY: the game passes what `find_input` gave.
        unsafe { (*input)[1] != 0 }
    }
    thread_local! {
        static INPUTS: [usize; 2] = [false, true].map(|is_valid_now| {
            let class = room(6);
            let input = room(2);
            // SAFETY: there is so much room.
            unsafe {
                write(class, 5 * 8, function(is_valid as *const c_void));
                write(input, 0, class);
                write(input, 8, usize::from(is_valid_now));
            }
            input
        });
    }
    if input == u8::MAX {
        return null();
    }
    let has_input = with_world(|world| world.has_input(input));
    // What is not there and what stands for nothing is the same.
    if !has_input && input.is_multiple_of(2) { null() } else { INPUTS.with(|inputs| inputs[usize::from(has_input)]) as _ }
}

/// Stands for `CreateExecState` of procedures.
unsafe extern "win64" fn begin(procedure: usize) -> usize {
    unsafe extern "win64" fn stop(state: *const u64, _: usize) {
        // SAFETY: the game passes what `begin` gave.
        let number = unsafe { *state.add(1) };
        with_world(|world| world.events.push(Event::Stop(number as u32)));
    }
    unsafe extern "win64" fn no_name(_: usize) -> *const usize {
        // So the game does not know how to free it.
        &0
    }
    thread_local! {
        static CLASS: usize = {
            let class = room(10);
            // SAFETY: there is so much room.
            unsafe {
                write(class, 8, function(stop as *const c_void));
                write(class, 5 * 8, function(no_name as *const c_void));
            }
            class
        };
    }
    let state = room(2);
    let number = with_world(|world| world.begin(procedure));
    // SAFETY: there is so much room.
    unsafe {
        write(state, 0, CLASS.with(|&class| class));
        write(state, 8, u64::from(number));
    }
    state
}

/// Stands for `Process` of procedures.
unsafe extern "win64" fn process(procedure: usize, context: *mut usize) {
    const SUCCEED: usize = 0x1_4071_70e0;
    const FAIL: usize = 0x1_4071_7100;
    let Answer { outcome, is_done, goes_on_at_once, controls_speed_at_goal } =
        with_world(|world| world.go_on(procedure));
    // SAFETY: the context begins with a pointer to what procedures share, which has these flags there. The two
    // functions of the game only take the context.
    unsafe {
        let shared = *context;
        for (flag, offset) in [(is_done, 0x30), (goes_on_at_once, 0x32), (controls_speed_at_goal, 0x33)] {
            if flag {
                write(shared, offset, true);
            }
        }
        let call = |address: usize| {
            std::mem::transmute::<usize, unsafe extern "win64" fn(*mut usize)>(address)(context);
        };
        match outcome {
            Outcome::Continues => {}
            Outcome::Succeeded => call(SUCCEED),
            Outcome::Failed => call(FAIL),
            Outcome::Left => PERSON.with(|person| write(person.process, MIDDLE_HIGH, person.other_package)),
        }
    }
}

/// Stands for `AIProcess::SetSandboxLocation`.
unsafe extern "win64" fn set_sandbox_place(_: usize, place: usize) {
    assert_eq!(place, 0);
    with_world(|world| world.events.push(Event::ForgetSandboxPlace));
}

unsafe extern "win64" fn reconsider_combat(_: usize, _: usize, _: bool) {
    with_world(|world| world.events.push(Event::ReconsiderCombat));
}

unsafe extern "win64" fn is_fighting(_: usize) -> bool {
    with_world(World::is_fighting)
}

/// Stands for `AIProcess::SetActorsAnimation`.
unsafe extern "win64" fn take_speed(_: usize, _: usize, _: i32, takes_speed_of_package: bool) {
    assert!(takes_speed_of_package);
    with_world(|world| world.events.push(Event::Request(Request::TakeSpeed)));
}

/// Stands for `Actor::DrawWeaponMagicHands`.
unsafe extern "win64" fn draw_weapon(_: usize, draws: bool) {
    assert!(!draws);
    with_world(|world| world.events.push(Event::Request(Request::PutWeaponAway)));
}

/// Stands for `GetSmartPointer`, which finds what a handle means.
unsafe extern "win64" fn find_nobody(_: *const u32, found: *mut usize) {
    // SAFETY: the game passes room for a pointer.
    unsafe { *found = 0 };
}

/// Stands for `Actor::GetActorHandle`.
unsafe extern "win64" fn handle_of(_: usize, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { *handle = 1 };
    handle
}

/// Stands for `TaskQueueInterface::QueueAddFollower`.
unsafe extern "win64" fn add_follower(_: usize, leader: *const u32, _: *const u32, distance: f32) {
    // SAFETY: the game passes two handles.
    assert_eq!(unsafe { *leader }, PLAYER);
    with_world(|world| world.events.push(Event::Request(Request::FollowPlayer { distance })));
}

unsafe extern "win64" fn follows_player(_: usize, _: usize) -> bool {
    with_world(World::follows_player)
}

/// Stands for `AIProcess::SetFollowTarget`.
unsafe extern "win64" fn set_leader(_: usize, leader: *const u32) {
    // SAFETY: the game passes a handle. Who follows the player is told so right before.
    if unsafe { *leader } != PLAYER {
        with_world(|world| world.events.push(Event::Request(Request::StopFollowing)));
    }
}

/// The handle that the player has here.
const PLAYER: u32 = 0x1234;

/// The game in the made-up world. Other functions stand there for the rest of the process.
fn made_up_world() -> MutexGuard<'static, Game> {
    const PLAYER_HANDLE: usize = 0x1_45aa_4390;
    /// Tells the game's classes of what packages consist of. The game does it when it starts.
    const REGISTER_CLASSES: usize = 0x1_406b_2eb0;
    const REPLACED: [(usize, *const c_void); 11] = [
        (0x1_4072_afe0, hold as *const c_void),
        (0x1_406a_7120, find_input as *const c_void),
        (0x1_40e3_7870, set_sandbox_place as *const c_void),
        (0x1_40e2_b950, reconsider_combat as *const c_void),
        (0x1_40df_f2b0, is_fighting as *const c_void),
        (0x1_40e3_bc40, take_speed as *const c_void),
        (0x1_4002_3740, find_nobody as *const c_void),
        (0x1_40d8_9690, handle_of as *const c_void),
        (0x1_40d5_ea30, add_follower as *const c_void),
        (0x1_40da_6f10, follows_player as *const c_void),
        (0x1_40e2_a2f0, set_leader as *const c_void),
    ];
    static ONCE: Once = Once::new();

    let mut game = game();
    ONCE.call_once(|| {
        for (address, function) in REPLACED {
            // SAFETY: the functions here have the signatures of those that they replace.
            unsafe { game.replace(address, function) };
        }
        // SAFETY: the game has the handle of the player there, and the signature is that of the original.
        unsafe {
            *game.global::<u32>(PLAYER_HANDLE) = PLAYER;
            game.function::<unsafe extern "win64" fn()>(REGISTER_CLASSES)();
        }
    });
    game
}

/// One person who does a package in the game.
struct TheirSide<'a> {
    game: &'a Game,
    /// The `ActorPackage`.
    package: usize,
}

impl<'a> TheirSide<'a> {
    fn new(game: &'a Game, form: &GameForm) -> Self {
        /// The constructor of `CustomActorPackageData`.
        const REMEMBER: usize = 0x1_40f5_1ee0;
        let package = PERSON.with(|person| person.process) + PACKAGE_OF_PROCESS;
        // SAFETY: the signature is that of the original, and there is so much room in the objects.
        unsafe {
            let remembered = room(5);
            game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(REMEMBER)(remembered, form.address);
            write(package, 0, [0_u64; 6]);
            write(package, FORM, form.address);
            write(package, REMEMBERED, remembered);
        }
        Self { game, package }
    }

    fn go_on(&self, turn: Turn) -> Turn {
        const VISIT: usize = 0x1_40e2_8af0;
        type Visit =
            unsafe extern "win64" fn(usize, usize, usize, usize, f32, bool, bool, bool) -> bool;
        PERSON.with(|person| {
            // SAFETY: the signature is that of the original, and the objects have these places.
            unsafe {
                let weapon = if with_world(|world| world.has_weapon_drawn()) { WEAPON_DRAWN } else { 0 };
                write(person.actor, WEAPON_STATE, weapon);
                write(person.visitor, 8, turn.keeps_speed_at_goal);
                let is_done = self.game.function::<Visit>(VISIT)(
                    person.process,
                    person.actor,
                    self.package,
                    person.visitor,
                    0.1,
                    turn.rechecks,
                    turn.is_done,
                    false,
                );
                write(person.process, MIDDLE_HIGH, 0_usize);
                let keeps_speed_at_goal = GameForm { address: person.visitor }.get(8);
                Turn { is_done, keeps_speed_at_goal, ..turn }
            }
        })
    }

    fn manner(&self) -> Manner {
        let package = GameForm { address: self.package };
        // SAFETY: the package has its flags there.
        unsafe {
            Manner {
                flags: Flags::from_bits_retain(package.get(FLAGS)),
                behavior: Behavior::from_bits_retain(package.get(BEHAVIOR)),
                speed: Speed::from_number(package.get(SPEED)),
            }
        }
    }

    /// How far the person is with the package.
    fn progress(&self, step: &Step) -> Option<Progress<u32>> {
        // SAFETY: what is remembered of the package is there, and how far the person is in that.
        unsafe {
            let remembered = GameForm { address: GameForm { address: self.package }.get(REMEMBERED) };
            their_progress(step, remembered.get(0x20))
        }
    }
}

/// Reads an `IProcedureTreeExecState`.
///
/// # Safety
///
/// It has to belong to the step.
unsafe fn their_progress(step: &Step, address: usize) -> Option<Progress<u32>> {
    let state = GameForm { address };
    if address == 0 {
        return None;
    }
    let StepKind::Steps(group) = &step.what else {
        // SAFETY: `begin` made it.
        return Some(Progress::Procedure(unsafe { state.get(8) }));
    };
    // SAFETY: the places and types are those of the original's classes.
    unsafe {
        let current = |place_of_step: &dyn Fn(u32) -> u32| {
            let place: u32 = state.get(0x10);
            let progress = match state.get::<usize>(8) {
                0 => None,
                child => their_progress(&group.steps[place_of_step(place) as usize], child).map(Box::new),
            };
            Current { place, progress }
        };
        Some(match group.order {
            StepOrder::Sequence => Progress::Sequence(current(&|place| place)),
            StepOrder::Stacked => Progress::Stacked(current(&|place| place)),
            StepOrder::Random => {
                let order = state.array::<u32>(0x18);
                Progress::Random { current: current(&|place| order[place as usize]), order }
            }
            StepOrder::Simultaneous => {
                let running = state.array::<(u32, usize)>(8).into_iter();
                let running = running.map(|(place, child)| {
                    (place, their_progress(&group.steps[place as usize], child).unwrap())
                });
                Progress::Simultaneous(running.collect())
            }
        })
    }
}

/// The same person here.
struct OurSide {
    world: World,
    manner: Manner,
    random: Random,
}

impl Person for OurSide {
    fn manner(&mut self) -> &mut Manner {
        &mut self.manner
    }

    fn reconsider_combat(&mut self) {
        self.world.events.push(Event::ReconsiderCombat);
    }

    fn is_fighting(&mut self) -> bool {
        self.world.is_fighting()
    }

    fn has_weapon_drawn(&self) -> bool {
        self.world.has_weapon_drawn()
    }

    fn follows_player(&mut self) -> bool {
        self.world.follows_player()
    }

    fn request(&mut self, request: Request) {
        self.world.events.push(Event::Request(request));
    }
}

impl Performer for OurSide {
    type State = u32;

    fn hold(&mut self, conditions: &Conditions) -> bool {
        self.world.hold(address_of(conditions))
    }

    fn has_input(&mut self, input: u8) -> bool {
        self.world.has_input(input)
    }

    fn begin(&mut self, procedure: &Procedure) -> u32 {
        self.world.begin(address_of(procedure))
    }

    fn go_on(&mut self, procedure: &Procedure, state: &mut u32, turn: &mut Turn) -> Outcome {
        assert_eq!(*state, self.world.steps[&address_of(procedure)]);
        let answer = self.world.go_on(address_of(procedure));
        turn.is_done |= answer.is_done;
        turn.goes_on_at_once |= answer.goes_on_at_once;
        turn.controls_speed_at_goal |= answer.controls_speed_at_goal;
        answer.outcome
    }

    fn stop(&mut self, state: u32) {
        self.world.events.push(Event::Stop(state));
    }

    fn forget_sandbox_place(&mut self) {
        self.world.events.push(Event::ForgetSandboxPlace);
    }

    fn random(&mut self) -> &mut Random {
        &mut self.random
    }
}

/// Gives the steps on both sides the same numbers, and lets the functions here answer for the procedures.
fn number_steps(ours: &Step, theirs: usize, our_steps: &mut HashMap<usize, u32>, their_steps: &mut HashMap<usize, u32>) {
    const PROCESS_SLOT: usize = 12;
    const BEGIN_SLOT: usize = 8;
    let number = our_steps.len() as u32;
    our_steps.insert(address_of(&ours.conditions.list), number);
    their_steps.insert(theirs + 8, number);
    let theirs = GameForm { address: theirs };
    // SAFETY: the places and types are those of the classes made from `IProcedureTreeItem`, and the game's tables of
    // functions can be written.
    unsafe {
        match &ours.what {
            StepKind::Procedure(procedure) => {
                let address = theirs.get::<usize>(0x10);
                our_steps.insert(address_of(procedure), number);
                their_steps.insert(address, number);
                let class: usize = GameForm { address }.get(0);
                write(class, PROCESS_SLOT * 8, function(process as *const c_void));
                write(class, BEGIN_SLOT * 8, function(begin as *const c_void));
            }
            StepKind::Steps(steps) => {
                let children = theirs.array::<usize>(0x10);
                assert_eq!(steps.steps.len(), children.len());
                for (ours, theirs) in steps.steps.iter().zip(children) {
                    number_steps(ours, theirs, our_steps, their_steps);
                }
            }
        }
    }
}

/// A package with its steps, as both sides read it.
struct Loaded {
    ours: Package,
    theirs: GameForm,
}

impl Loaded {
    fn new(game: &Game, version: u16, data: &[u8]) -> Self {
        let theirs = game.load_form(PACKAGE, version, data);
        // SAFETY: the quest is there, which would be looked up.
        unsafe { write(theirs.address, 0x70, 0_usize) };
        Self { ours: read(version, data), theirs }
    }

    /// The first step in the game.
    fn their_step(&self) -> usize {
        // SAFETY: the package has data, and that the steps.
        unsafe { GameForm { address: self.theirs.get(0x30) }.get(0x20) }
    }
}

/// Lets somebody do a package on both sides for so many frames.
fn compare(game: &Game, package: &Loaded, seed: u32, frames: u32, seen: &mut BTreeSet<&'static str>) {
    let step = package.ours.procedures.as_ref().unwrap();
    let (mut our_steps, mut their_steps) = (HashMap::new(), HashMap::new());
    number_steps(step, package.their_step(), &mut our_steps, &mut their_steps);

    with_world(|world| *world = World { seed, steps: their_steps, ..World::default() });
    let theirs = TheirSide::new(game, &package.theirs);
    let mut ours = OurSide {
        world: World { seed, steps: our_steps, ..World::default() },
        manner: Manner::from(&package.ours),
        random: game.random(seed),
    };
    let mut progress = None;
    for frame in 0..frames {
        with_world(|world| (world.frame, world.events) = (frame, Vec::new()));
        (ours.world.frame, ours.world.events) = (frame, Vec::new());
        let turn = Turn {
            rechecks: frame == 0 || ours.world.chance(4) == 0,
            is_done: ours.world.chance(50) == 1,
            ..Turn::default()
        };
        let their_turn = theirs.go_on(turn);
        let our_turn = go_on(&package.ours, step, &mut progress, &mut ours, turn);

        let what = || format!("seed {seed}, frame {frame}, {turn:?} of {step:#?}");
        with_world(|world| assert_eq!(ours.world.events, world.events, "{}", what()));
        assert_eq!(our_turn.is_done, their_turn.is_done, "{}", what());
        assert_eq!(our_turn.keeps_speed_at_goal, their_turn.keeps_speed_at_goal, "{}", what());
        assert_eq!(ours.manner, theirs.manner(), "{}", what());
        assert_eq!(progress, theirs.progress(step), "{}", what());
        note_what_was_seen(&ours.world.events, our_turn, seen);
    }
}

/// Collects what happened, so that the tests can tell that all of it did.
fn note_what_was_seen(events: &[Event], turn: Turn, seen: &mut BTreeSet<&'static str>) {
    for event in events {
        seen.insert(match event {
            Event::Hold(_, true) => "holds",
            Event::Hold(_, false) => "does not hold",
            Event::HasInput(_, true) => "has an input",
            Event::HasInput(_, false) => "lacks an input",
            Event::Begin(_) => "begins",
            Event::GoOn(_, answer) => match answer.outcome {
                Outcome::Continues => "continues",
                Outcome::Succeeded => "succeeds",
                Outcome::Failed => "fails",
                Outcome::Left => "leaves",
            },
            Event::Stop(_) => "stops",
            Event::ForgetSandboxPlace => "forgets the place",
            Event::ReconsiderCombat => "reconsiders",
            Event::IsFighting(_) => "asks for a fight",
            Event::FollowsPlayer(_) => "asks for the leader",
            Event::Request(Request::TakeSpeed) => "takes the speed",
            Event::Request(Request::PutWeaponAway) => "puts the weapon away",
            Event::Request(Request::FollowPlayer { .. }) => "follows",
            Event::Request(Request::StopFollowing) => "stops to follow",
            Event::Request(Request::StopMoving) => "stands",
        });
    }
    if turn.is_done {
        seen.insert("is done");
    }
    if turn.keeps_speed_at_goal {
        seen.insert("keeps the speed");
    }
}

/// Gives the packages in the owner's plugins to `use_record`.
fn each_package(mut use_record: impl FnMut(&Record<'_>)) {
    fn visit(items: Items<'_>, use_record: &mut impl FnMut(&Record<'_>)) {
        for item in items {
            match item.unwrap() {
                Item::Record(record) if record.tag == PACKAGE => use_record(&record),
                Item::Record(_) => {}
                Item::Group(group) if matches!(group.kind, GroupKind::Type(tag) if tag != PACKAGE) => {}
                Item::Group(group) => visit(group.items, use_record),
            }
        }
    }
    for path in data::files("esm") {
        visit(plugin::read(&fs::read(path).unwrap()).unwrap().1, &mut use_record);
    }
}

/// Reads a package and leaves links as they are in it, as the game does at first.
fn read(version: u16, data: &[u8]) -> Package {
    let plugin = Plugin {
        name: String::new(),
        header: plugin::Header::default(),
        slot: Slot::Normal(0xff),
        masters: (0..=0xff).map(Slot::Normal).collect(),
    };
    let record = Record::new(PACKAGE, 0x800, version, data);
    Form::<Package>::read(&record, Origin { plugin: &plugin, texts: None }, None).unwrap().0.data
}

/// The fields of a package that are about its flags, inputs and steps. Others would be looked up.
fn steps_only(data: &[u8]) -> Vec<u8> {
    let mut is_about_steps = false;
    let mut kept = Vec::new();
    for read in Fields::new(data) {
        let Field { tag, data: value } = read.unwrap();
        match &tag.0 {
            b"PKCU" => is_about_steps = true,
            b"POBA" | b"POEA" | b"POCA" => is_about_steps = false,
            _ => {}
        }
        if is_about_steps || &tag.0 == b"PKDT" {
            kept.extend(field(&tag.0, value));
        }
    }
    kept
}

fn field(tag: &[u8; 4], value: &[u8]) -> Vec<u8> {
    [tag, &(value.len() as u16).to_le_bytes()[..], value].concat()
}

fn numbers(tag: &[u8; 4], numbers: &[u32]) -> Vec<u8> {
    field(tag, &numbers.iter().flat_map(|number| number.to_le_bytes()).collect::<Vec<_>>())
}

fn name(tag: &[u8; 4], name: &str) -> Vec<u8> {
    field(tag, format!("{name}\0").as_bytes())
}

/// The start of a package with these numbers, up to its steps.
fn package_start(flags: u32, interrupt: u8, speed: u8) -> Vec<u8> {
    let mut start = flags.to_le_bytes().to_vec();
    start.extend([18, interrupt, speed, 0, 0xff, 0x0f, 0, 0]);
    [field(b"PKDT", &start), numbers(b"PKCU", &[0, 0, 1]), field(b"XNAM", &[0])].concat()
}

/// Flags that steps look at or change, and some others.
fn some_flags(random: &mut Random) -> u32 {
    (random.number() & random.number() | random.number() & 1 << 3) & !(1 << 15)
}

fn made_up_changes(random: &mut Random) -> Vec<u8> {
    let mut changes = [some_flags(random), some_flags(random), random.number()].map(u32::to_le_bytes).concat();
    changes.extend([random.below(5) as u8, 0, 0, 0]);
    field(b"PFO2", &changes)
}

/// The fields of a step with up to so many levels below it.
fn made_up_step(random: &mut Random, levels: u32) -> Vec<u8> {
    let no_conditions = numbers(b"CITC", &[0]);
    if levels == 0 || random.below(3) == 0 {
        let procedure = ProcedureName::ALL[random.below(ProcedureName::ALL.len() as u32) as usize];
        let inputs = (0..procedure.inputs() as u8).map(|input| if random.below(40) == 0 { u8::MAX } else { input });
        let inputs: Vec<u8> = inputs.flat_map(|input| field(b"PKC2", &[input])).collect();
        let changes = if random.below(3) == 0 { made_up_changes(random) } else { Vec::new() };
        let flags = numbers(b"FNAM", &[random.below(4)]);
        return [
            name(b"ANAM", "Procedure"),
            no_conditions,
            name(b"PNAM", &format!("{procedure:?}")),
            flags,
            inputs,
            changes,
        ]
        .concat();
    }
    let order = ["Sequence", "Random", "Stacked", "Simultaneous"][random.below(4) as usize];
    let count = random.below(5) + u32::from(random.below(8) != 0);
    // A list of steps by chance that is empty would stop the game.
    let count = if order == "Random" { count.max(1) } else { count };
    let mut step = [name(b"ANAM", order), no_conditions, numbers(b"PRCB", &[count, random.below(8)])].concat();
    for _ in 0..count {
        step.extend(made_up_step(random, levels - 1));
    }
    step
}

#[test]
#[ignore = "needs private/kit, private/pdb and the game's plugins"]
fn people_do_the_same_steps_of_real_packages() {
    let game = made_up_world();
    let (mut packages, mut seen) = (HashSet::new(), BTreeSet::new());
    each_package(|record| {
        let data = record.data().unwrap();
        let package = read(record.version, &data);
        let Some(step) = &package.procedures else { return };
        if !packages.insert(format!("{:?} {} {step:?}", package.flags, package.interrupt)) {
            return;
        }
        let package = Loaded::new(&game, record.version, &steps_only(&data));
        assert_eq!(package.ours.procedures.as_ref(), Some(step));
        for seed in 0..4 {
            compare(&game, &package, record.id ^ seed << 24, 40, &mut seen);
        }
    });
    println!("{} different packages with steps, and people {seen:?}", packages.len());
    assert!(packages.len() > 100);
}

#[test]
#[ignore = "needs private/kit and private/pdb"]
fn people_do_the_same_steps_of_made_up_packages() {
    let game = made_up_world();
    let mut seen = BTreeSet::new();
    for seed in 1..1500 {
        let mut random = Random::new(seed);
        // 4 is for a fight.
        let interrupt = if random.below(3) == 0 { 4 } else { random.below(8) as u8 };
        let mut data = package_start(some_flags(&mut random), interrupt, random.below(5) as u8);
        data.extend(made_up_step(&mut random, 3));
        compare(&game, &Loaded::new(&game, VERSION, &data), seed, 40, &mut seen);
    }
    assert_eq!(seen.len(), 20, "{seen:?}");
}
