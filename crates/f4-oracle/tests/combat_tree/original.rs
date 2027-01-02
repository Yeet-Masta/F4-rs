//! The game's own machine in made-up trees: its nodes, with functions of ours where they ask somebody.

use std::{
    ffi::{CString, c_void},
    ptr,
    sync::{Mutex, MutexGuard, Once, PoisonError},
};

use f4_ai::combat::tree::{After, By, Claiming, Kind, Next, Number, Test, Then, Value};
use f4_core::name::Name;
use f4_oracle::game::Game;

use crate::{
    made::{Answers, Event, MadeNode, Mark, RESOURCE, Seen, TREES, Task, root_name},
    name_classes,
};

/// A node of the game with room for what it has of its own, and our marks behind that.
#[repr(C)]
struct Node {
    functions: *const usize,
    name: usize,
    parent: *const Node,
    children: *const *const Node,
    count: u32,
    /// What follows depends on the class.
    own: [u64; 7],
    /// Who is asked for the value of the node.
    value_mark: Mark,
    /// Who is asked in the node itself.
    mark: Mark,
}

const _: () = assert!(std::mem::offset_of!(Node, own) == 0x28);

/// A tree of the game.
#[repr(C)]
struct Tree {
    functions: usize,
    name: usize,
    root: *const Node,
}

/// The parts of a thread that the tests look at.
#[repr(C)]
struct Thread {
    /// What its nodes remember.
    memory: *const u8,
    unused: [u8; 0x118],
    /// Where that of the last one begins.
    last: u32,
    unused_2: [u8; 0x14],
    node: *const Node,
    previous: *const Node,
    status: u32,
    course: u32,
    marks: u32,
    unused_3: [u8; 4],
    machine: *mut u64,
    parent: *mut Thread,
    /// The highest bit says that the threads below stand here, and not elsewhere.
    children_room: u32,
    children: ChildThreads,
    children_count: u32,
}

impl Thread {
    /// The threads that it has started.
    unsafe fn children(&mut self) -> &mut [*const Self] {
        if self.children_count == 0 {
            return &mut [];
        }
        // SAFETY: the caller vouches for a thread of the game, which has as many.
        unsafe {
            let children = if self.children_room >> 31 == 1 {
                (&raw mut self.children).cast::<*const Self>()
            } else {
                self.children.elsewhere
            };
            std::slice::from_raw_parts_mut(children, self.children_count as usize)
        }
    }
}

/// The list of threads that a thread has started.
#[repr(C)]
union ChildThreads {
    here: [*const Thread; 4],
    elsewhere: *mut *const Thread,
}

const _: () = assert!(std::mem::offset_of!(Thread, children_count) == 0x190);

/// The data of a save while it is written. It has enough room and never grows.
#[repr(C)]
struct SaveBuffer {
    functions: usize,
    data: *mut u8,
    room: u32,
    length: u32,
    rest: [u64; 4],
}

/// The data of a save while it is read.
#[repr(C)]
struct LoadBuffer {
    functions: usize,
    data: *const u8,
    unused: [u64; 2],
    length: u32,
    position: u32,
    rest: [u64; 8],
}

/// What the game's functions find, as they get nothing from us.
struct Shared {
    answers: Answers,
    /// The trees of the case by name.
    trees: Vec<(Name, *const Tree)>,
    /// Whether the game has lost its way, see `destroy_thread`.
    is_lost: bool,
    /// The name of the resource that somebody takes away.
    resource: usize,
}

// SAFETY: one test at a time has the game, and all of it runs on that test's thread.
unsafe impl Send for Shared {}

static SHARED: Mutex<Option<Shared>> = Mutex::new(None);

fn shared<R>(action: impl FnOnce(&mut Shared) -> R) -> R {
    let mut shared = SHARED.lock().unwrap_or_else(PoisonError::into_inner);
    action(shared.as_mut().expect("a case is going on"))
}

/// A `CombatController`, which begins with the source of events.
const FIGHTER_SIZE: usize = 0x190 / 8;
const MACHINE_SIZE: usize = 0x78 / 8;

pub struct Original {
    game: MutexGuard<'static, Game>,
    fighter: *mut [u64; FIGHTER_SIZE],
    machine: *mut [u64; MACHINE_SIZE],
}

/// Memory for the game that nobody takes back.
fn keep<T>(value: T) -> *mut T {
    Box::leak(Box::new(value))
}

/// The time of `AITimer`.
const TIME: usize = 0x1_45ac_7a08;

impl Original {
    pub fn new(mut game: MutexGuard<'static, Game>, trees: &[(Name, MadeNode)], answers: Answers) -> Self {
        static REPLACED: Once = Once::new();
        REPLACED.call_once(|| replace_functions(&mut game));
        name_classes(&game);

        let trees = trees
            .iter()
            .map(|(name, tree)| {
                let root: *const Node = make(&game, tree, ptr::null());
                (*name, keep(Tree { functions: 0, name: 0, root }).cast_const())
            })
            .collect();
        let resource = text(&game, RESOURCE);
        *SHARED.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(Shared { answers, trees, is_lost: false, resource });

        let fighter = keep([0; FIGHTER_SIZE]);
        // SAFETY: the signature of `CombatEventSource`'s constructor, for memory that is large enough. Nobody looks at
        // the state and the inventory behind the next two pointers.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut [u64; FIGHTER_SIZE])>(0x1_408a_7270)(fighter);
            (*fighter)[0x48 / 8] = 1;
            (*fighter)[0x50 / 8] = 1;
            *game.global::<f32>(TIME) = 0.0;
        }
        let machine = new_machine(&game, fighter);
        Self { game, fighter, machine }
    }

    /// Calls a function that takes the machine and something else.
    fn call<T>(&self, address: usize, argument: T) {
        // SAFETY: all callers give what the function at the address takes.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut [u64; MACHINE_SIZE], T)>(address)(
                self.machine,
                argument,
            );
        }
    }

    pub fn start(&self) {
        self.call(0x1_410b_f710, root(TREES[0]));
    }

    pub fn update(&self, seconds: f32) {
        // SAFETY: a number of the game.
        unsafe { *self.game.global::<f32>(TIME) += seconds };
        self.call(0x1_410b_f7e0, ());
    }

    pub fn stop(&self) {
        shared(|shared| shared.answers.is_stopping = true);
        self.call(0x1_410b_fa50, ());
        shared(|shared| shared.answers.is_stopping = false);
    }

    pub fn abort_at(&self, tree: &str) {
        self.call(0x1_410b_fbb0, root(tree));
    }

    pub fn tell(&self, event: Event) {
        let notify = match event {
            Event::NewThreat => 0x1_4109_04f0,
            Event::UnreachableTarget => 0x1_4109_0500,
        };
        // SAFETY: the signature of `CombatEventSource::Notify`. Both events are empty.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut [u64; FIGHTER_SIZE], &u8)>(notify)(self.fighter, &0);
        };
        // Who was woken stands in the list of threads for this frame now, and the next frame adds everybody to it. So
        // it would run twice, the second time perhaps after it has ended, which the game does not survive.
        // SAFETY: the machine has the length of that list there.
        unsafe { (*self.machine)[WAITING_COUNT] &= !0xffff_ffff };
    }

    pub fn save(&self) -> Vec<u8> {
        let mut data = vec![0u8; 1 << 16];
        let mut buffer = SaveBuffer { functions: 0, data: data.as_mut_ptr(), room: 1 << 16, length: 0, rest: [0; 4] };
        self.call(0x1_410c_03c0, &raw mut buffer);
        data.truncate(buffer.length as usize);
        data
    }

    /// Goes on with a new machine from a save.
    pub fn load(&mut self, data: &[u8]) {
        self.machine = new_machine(&self.game, self.fighter);
        let length = data.len() as u32;
        let mut buffer =
            LoadBuffer { functions: 0, data: data.as_ptr(), unused: [0; 2], length, position: 0, rest: [0; 8] };
        self.call(0x1_410c_0570, &raw mut buffer);
        assert_eq!(buffer.position, length, "the game leaves something");
    }

    /// Whether a mistake of the game has happened that leads anywhere.
    pub fn is_lost(&self) -> bool {
        shared(|shared| shared.is_lost)
    }

    /// What was seen since the last time.
    pub fn seen(&self) -> Vec<Seen> {
        shared(|shared| std::mem::take(&mut shared.answers.seen))
    }

    pub fn random(&self, seed: u32) -> f4_core::random::Random {
        self.game.random(seed)
    }
}

fn new_machine(game: &Game, fighter: *mut [u64; FIGHTER_SIZE]) -> *mut [u64; MACHINE_SIZE] {
    let machine = keep([0; MACHINE_SIZE]);
    // SAFETY: the signature of `CombatBehaviorController`'s constructor, for memory that is large enough.
    unsafe {
        type Construct = unsafe extern "win64" fn(*mut [u64; MACHINE_SIZE], *mut [u64; FIGHTER_SIZE]);
        game.function::<Construct>(0x1_410b_f5b0)(machine, fighter);
    }
    machine
}

fn root(tree: &str) -> *const Node {
    let name = Name::new(tree);
    // SAFETY: trees are never freed.
    shared(|shared| shared.trees.iter().find(|(other, _)| *other == name).map(|(_, tree)| unsafe { (**tree).root }))
        .expect("a tree of the case")
}

/// Makes the game's node for one of ours, with all below it.
fn make(game: &Game, node: &MadeNode, parent: *const Node) -> *const Node {
    let made = make_one(game, node, parent);
    let children: Vec<_> = node.children.iter().map(|child| make(game, child, made)).collect();
    // SAFETY: nobody else knows the node yet.
    unsafe {
        (*made).count = children.len() as u32;
        (*made).children = children.leak().as_ptr();
    }
    made
}

/// Makes a node without children. If it has a value, the game wants a node for that around the other.
fn make_one(game: &Game, node: &MadeNode, parent: *const Node) -> *mut Node {
    let (class, mark, own) = class(game, &node.kind);
    let inner = construct(game, node.name, parent, class, own);
    // SAFETY: nobody else knows the nodes yet.
    unsafe { (*inner).mark = mark };
    let Some(value) = &node.value else { return inner };

    /// `CombatBehaviorTreeValueNodeT<unsigned int, int>`, whose value is a number of its own.
    const FIXED: usize = 0x1_42d0_bf28;
    let (functions, value_mark, number) = match value {
        Value::Choice(Number::Fixed(number)) => (FIXED, 0, *number),
        Value::Choice(Number::Asked(mark)) => (with_function(game, FIXED, 10, choose as *const c_void), *mark, 0),
        Value::Amount(Number::Asked(mark)) => (with_function(game, FIXED, 10, weigh as *const c_void), *mark, 0),
        Value::Test(Test::Yes(mark)) => (with_function(game, FIXED, 10, test_value as *const c_void), *mark, 0),
        Value::Amount(Number::Fixed(_)) | Value::Test(_) => unreachable!("nobody makes them up"),
    };
    let inner: *const Node = inner;
    let outer = construct(game, node.name, parent, functions, [inner.expose_provenance() as u64, number.into(), 0]);
    // SAFETY: as above.
    unsafe { ((*outer).value_mark, (*outer).mark) = (value_mark, mark) };
    outer
}

fn construct(game: &Game, name: Name, parent: *const Node, functions: usize, own: [u64; 3]) -> *mut Node {
    let node = keep(Node {
        functions: ptr::null(),
        name: 0,
        parent: ptr::null(),
        children: ptr::null(),
        count: 0,
        own: [0; 7],
        value_mark: 0,
        mark: 0,
    });
    // SAFETY: the signature of `CombatBehaviorTreeNode`'s constructor, for memory that is large enough.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Node)>(0x1_410c_b900)(node);
        (*node).functions = functions as *const usize;
        (*node).name = text(game, &name);
        (*node).parent = parent;
        (&raw mut (*node).own).cast::<[u64; 3]>().write(own);
    }
    node
}

/// Makes a `BSFixedString`.
fn text(game: &Game, text: &str) -> usize {
    let (mut made, text) = (0, CString::new(text).unwrap());
    // SAFETY: the signature of its constructor from a text, which the game copies.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut usize, *const i8)>(0x1_41b4_1d40)(&mut made, text.as_ptr());
    };
    made
}

/// Copies a table of functions, with another function in one place.
fn with_function(game: &Game, table: usize, place: usize, function: *const c_void) -> usize {
    with_functions(game, table, &[(place, function)])
}

fn with_functions(game: &Game, table: usize, others: &[(usize, *const c_void)]) -> usize {
    /// Before the first function is the description of the class.
    const COUNT: usize = 12;
    // SAFETY: tables of nodes have eleven functions at most, and there is more behind the last of them.
    let mut functions = unsafe { *game.global::<[usize; COUNT]>(table - 8) };
    for &(place, function) in others {
        functions[place + 1] = function.expose_provenance();
    }
    keep(functions).expose_provenance() + 8
}

fn address(function: *const c_void) -> u64 {
    function.expose_provenance() as u64
}

fn bits(number: f32) -> u64 {
    number.to_bits().into()
}

/// The table of functions for a kind of node, who is asked in it, and what it has of its own.
fn class(game: &Game, kind: &Kind<Task, Mark>) -> (usize, Mark, [u64; 3]) {
    let none = [0; 3];
    match kind {
        Kind::Root => (0x1_42d6_62d8, 0, none),
        Kind::Link(tree) => (0x1_42d6_6338, 0, [text(game, tree) as u64, 0, 0]),
        Kind::Sequence => (0x1_42d0_ad98, 0, none),
        Kind::Loop => (0x1_42d7_8718, 0, none),
        Kind::Choose { by, then } => {
            let table = match (by, then) {
                (By::Order, Then::TryOthers) => 0x1_42d0_acd8,
                (By::Order, Then::TryOthersAtOnce) => 0x1_42d6_8b38,
                (By::Order, Then::TryOthersAndRepeat) => 0x1_42d0_d7c8,
                (By::Condition, Then::End) => 0x1_42d6_9c78,
                (By::Match, Then::End) => 0x1_42d6_7868,
                (By::Place, Then::End) => 0x1_42d0_d708,
                (By::Coin, Then::End) => 0x1_42d7_88f8,
                (By::Chance, Then::End) => 0x1_42d0_bac8,
                (By::Chance, Then::TryOthers) => 0x1_42d7_8d18,
                (By::Weight, Then::TryOthers) => 0x1_42d6_fe88,
                _ => unreachable!("the game has no such node"),
            };
            (table, 0, none)
        }
        Kind::Watch(interval) => (0x1_42d0_b5e8, 0, [bits(*interval), 0, 0]),
        Kind::While => (0x1_42d6_77a8, 0, none),
        Kind::If { test, or_fail } => {
            /// `RandomBoolChance`.
            const ROLL: u64 = 0x1_4087_a320;
            let (mark, [judge, ask]) = match test {
                Test::Yes(mark) => {
                    (*mark, [address(is_positive as *const c_void), address(test_here as *const c_void)])
                }
                Test::Chance(Number::Asked(mark)) => (*mark, [ROLL, address(weigh_here as *const c_void)]),
                _ => unreachable!("nobody makes them up"),
            };
            (0x1_42d0_c178, mark, [judge, ask, (*or_fail).into()])
        }
        Kind::Parallel(_) => (0x1_42d6_6588, 0, none),
        Kind::Spawn { count: Number::Asked(mark), together } => {
            (0x1_42d6_7628, *mark, [address(choose_here as *const c_void), together.bits().into(), 0])
        }
        Kind::Repeat { after, pause } => match (*after == After::all(), *pause == 0.001) {
            (true, true) => (0x1_42d0_ac18, 0, none),
            (true, false) => (0x1_42d6_6b88, 0, [bits(*pause), 0, 0]),
            (false, _) => (0x1_42d7_02a8, 0, [after.bits().into(), 0, 0]),
        },
        Kind::Wait => (0x1_42d7_3b38, 0, none),
        Kind::Idle(Number::Fixed(seconds)) => (0x1_42d0_b948, 0, [bits(*seconds), 0, 0]),
        Kind::Idle(Number::Asked(mark)) => (0x1_42d7_3a78, *mark, [address(weigh_here as *const c_void), 0, 0]),
        Kind::Pause => (0x1_42d6_7bc8, 0, none),
        Kind::Await(Task::Await(Event::NewThreat)) => (0x1_42d6_8a18, 0, none),
        Kind::Await(_) => (0x1_42d7_3118, 0, none),
        Kind::Claim { resource, priority, manner } => {
            let (resource, priority) = (text(game, resource) as u64, *priority as u64);
            if *manner == Claiming::empty() {
                (0x1_42d0_cae8, 0, [resource, priority, 0])
            } else {
                (0x1_42d6_6d08, 0, [resource, priority | u64::from(manner.bits()) << 32, 0])
            }
        }
        Kind::Reset(resource) => (0x1_42d6_8f58, 0, [text(game, resource) as u64, 0, 0]),
        Kind::Reprioritize { resource, priority } => {
            (0x1_42d7_4968, 0, [text(game, resource) as u64, *priority as u64, 0])
        }
        Kind::Check(Test::Yes(mark)) => (0x1_42d6_f288, *mark, [address(check_here as *const c_void), 0, 0]),
        Kind::Check(Test::Not(test)) => {
            let Test::Yes(mark) = **test else { unreachable!("nobody makes them up") };
            (0x1_42d6_efe8, mark, [address(check_here as *const c_void), 0, 0])
        }
        Kind::Tell(mark) => (0x1_42d0_af88, *mark, [address(tell_context as *const c_void), 0, 0]),
        Kind::WaitWhile(Test::Not(test)) => {
            let Test::Yes(mark) = **test else { unreachable!("nobody makes them up") };
            (0x1_42d7_70c8, mark, [address(check_here as *const c_void), 0, 0])
        }
        // `CombatBehaviorContextChargingMovement`, all functions of which are replaced.
        Kind::Context(Task::Around(mark)) => (0x1_42d0_ab58, *mark, none),
        Kind::Do(Task::Act(mark)) => (act(game, enter_act as *const c_void, exit_act as *const c_void), *mark, none),
        Kind::Do(Task::Seize(mark)) => {
            (act(game, enter_seizing as *const c_void, exit_seizing as *const c_void), *mark, none)
        }
        _ => unreachable!("nobody makes them up"),
    }
}

/// A table of functions for a task.
fn act(game: &Game, enter: *const c_void, exit: *const c_void) -> usize {
    /// The node of `CombatBehaviorForceFail`, of which the others are copied.
    const ANY: usize = 0x1_42d0_b6a8;

    let nothing = nothing as *const c_void;
    let (update, abort) = (update_act as *const c_void, abort_act as *const c_void);
    with_functions(game, ANY, &[(2, enter), (3, exit), (4, update), (5, abort), (6, nothing), (7, nothing)])
}

/// The thread that runs now.
fn current() -> *mut Thread {
    /// Where the game has it among the variables of each thread of the processor.
    const CURRENT: usize = 0x8f0;
    let list: *const *const u8;
    // SAFETY: the game's code runs now, so its variables are there.
    unsafe {
        std::arch::asm!("mov {}, gs:[0x58]", out(reg) list, options(nostack, readonly, preserves_flags));
        *(*list).add(CURRENT).cast::<*mut Thread>()
    }
}

/// Who is asked at the node where the thread is that runs now.
fn mark_here() -> Mark {
    // SAFETY: a thread runs, and it is at a node of ours.
    unsafe { (*(*current()).node).mark }
}

extern "win64" fn choose(node: &Node) -> u32 {
    shared(|shared| shared.answers.choice(node.value_mark))
}

extern "win64" fn weigh(node: &Node) -> f32 {
    shared(|shared| shared.answers.amount(node.value_mark))
}

extern "win64" fn test_value(node: &Node) -> u32 {
    shared(|shared| shared.answers.test(node.value_mark)).into()
}

extern "win64" fn choose_here(_: usize) -> u32 {
    shared(|shared| shared.answers.choice(mark_here()))
}

extern "win64" fn weigh_here() -> f32 {
    shared(|shared| shared.answers.amount(mark_here()))
}

extern "win64" fn check_here(_: usize) -> bool {
    shared(|shared| shared.answers.test(mark_here()))
}

extern "win64" fn test_here() -> f32 {
    f32::from(u8::from(check_here(0)))
}

extern "win64" fn is_positive(number: f32) -> bool {
    number > 0.0
}

/// Calls a function of the game that takes a thread and a number.
fn move_thread(address: usize, thread: *mut Thread, number: u32) {
    // SAFETY: the signatures of `Ascend`, `Restart`, `Descend` and `SetFailed`. The first two do not look at the
    // number.
    unsafe {
        let function: unsafe extern "win64" fn(*mut Thread, u32) = std::mem::transmute(address);
        function(thread, number);
    }
}

/// Does what a task answered, as tasks of the game do it.
fn follow(next: Next, thread: *mut Thread) {
    const ASCEND: usize = 0x1_410c_7be0;
    const DESCEND: usize = 0x1_410c_7c40;
    const RESTART: usize = 0x1_410c_7cb0;
    const SET_FAILED: usize = 0x1_410c_7fd0;
    match next {
        Next::Stay => {}
        // SAFETY: the thread runs now.
        Next::Pause => unsafe { (*thread).marks |= 1 },
        Next::Descend => move_thread(DESCEND, thread, 0),
        Next::Ascend => move_thread(ASCEND, thread, 0),
        Next::Succeed | Next::Fail => {
            move_thread(SET_FAILED, thread, (next == Next::Fail).into());
            move_thread(ASCEND, thread, 0);
        }
        Next::Restart => move_thread(RESTART, thread, 0),
    }
}

/// Whether the node of a task has children. If it has a value, they belong to the node around it.
fn has_child(thread: *const Thread) -> bool {
    // SAFETY: the thread runs now, and is at the node.
    unsafe { (*(*thread).node).count > 0 }
}

extern "win64" fn enter_act(node: &Node, thread: *mut Thread) {
    let next = shared(|shared| shared.answers.next(Seen::Enter(node.mark), node.mark, has_child(thread)));
    follow(next, thread);
}

extern "win64" fn update_act(node: &Node, thread: *mut Thread) {
    // SAFETY: the signatures of `GetInitialUpdate` and `GetAscendingUpdate`.
    let how = [0x1_410c_7cf0_usize, 0x1_410c_7d20].map(|address| unsafe {
        std::mem::transmute::<usize, unsafe extern "win64" fn(*mut Thread) -> bool>(address)(thread)
    });
    let next = shared(|shared| shared.answers.next(Seen::Update(node.mark, how), node.mark, has_child(thread)));
    follow(next, thread);
}

extern "win64" fn abort_act(node: &Node, thread: *mut Thread) {
    let next = shared(|shared| shared.answers.after_abort(node.mark));
    follow(next, thread);
}

extern "win64" fn exit_act(node: &Node, _: *mut Thread) {
    shared(|shared| shared.answers.seen.push(Seen::Exit(node.mark)));
}

/// Gives what makes up the movement of a thread to a function that takes it away or gives it back.
fn with_resource<R>(thread: *mut Thread, address: usize) -> R {
    /// `CombatBehaviorController::GetResource`.
    const GET: usize = 0x1_410c_00d0;

    // SAFETY: the signatures of all three functions. The resource counts who holds it, and its second function frees
    // it.
    unsafe {
        let machine = (*thread).machine;
        let name = resource_name();
        let mut resource: *mut Resource = ptr::null_mut();
        std::mem::transmute::<usize, unsafe extern "win64" fn(*mut u64, &usize, &mut *mut Resource) -> bool>(GET)(
            machine,
            &name,
            &mut resource,
        );
        let result = std::mem::transmute_copy::<usize, unsafe extern "win64" fn(*mut Resource, *mut Thread) -> R>(
            &address,
        )(resource, thread);
        (*resource).holders -= 1;
        if (*resource).holders == 0 {
            (*(*resource).functions.add(1))(resource);
        }
        result
    }
}

/// What the tests need of a resource.
#[repr(C)]
struct Resource {
    functions: *const unsafe extern "win64" fn(*mut Resource),
    holders: u32,
    unused: [u64; 2],
    owner: *const Thread,
    /// Threads that were interrupted.
    interrupted: *mut *const Thread,
    unused_2: u64,
    interrupted_count: u32,
    unused_3: [u64; 2],
    claims_count: u32,
}

const _: () = assert!(std::mem::offset_of!(Resource, claims_count) == 0x50);

/// Whether the resource goes on to have a thread as its owner that is freed now.
fn resource_remembers(thread: *mut Thread) -> bool {
    /// Looks, and forgets the thread, so that the frame can end.
    extern "win64" fn look(resource: &mut Resource, thread: *const Thread) -> bool {
        let count = resource.interrupted_count as usize;
        let interrupted = if count == 0 {
            &mut []
        } else {
            // SAFETY: the resource has a list of that many threads.
            unsafe { std::slice::from_raw_parts_mut(resource.interrupted, count) }
        };
        // The node that had it and this function hold it. Without others, it goes away with the node.
        let stays = resource.claims_count > 0 || resource.holders > 2;
        let has_it = ptr::eq(resource.owner, thread);
        if has_it {
            resource.owner = ptr::null();
        }
        let place = interrupted.iter().position(|&other| ptr::eq(other, thread));
        if let Some(place) = place {
            interrupted[place..].rotate_left(1);
            resource.interrupted_count -= 1;
        }
        (stays && has_it) || place.is_some()
    }

    with_resource(thread, (look as *const c_void).expose_provenance())
}

/// The name of the resource as a `BSFixedString`.
fn resource_name() -> usize {
    shared(|shared| shared.resource)
}

/// Does what `CombatBehaviorGunReloadBehindCover` does about a resource.
extern "win64" fn enter_seizing(node: &Node, thread: *mut Thread) {
    /// `CombatBehaviorController::GetResourcePriority` and `CombatBehaviorResource::ForceAcquireResource`.
    const PRIORITY: usize = 0x1_410c_0210;
    const SEIZE: usize = 0x1_410c_5ba0;

    // SAFETY: the signature of the first function.
    let priority = unsafe {
        let priority: unsafe extern "win64" fn(*mut u64, &usize) -> u32 = std::mem::transmute(PRIORITY);
        priority((*thread).machine, &resource_name())
    };
    let is_seized = with_resource(thread, SEIZE);
    shared(|shared| shared.answers.seen.push(Seen::Seized(priority, is_seized)));
    enter_act(node, thread);
}

extern "win64" fn exit_seizing(node: &Node, thread: *mut Thread) {
    /// `CombatBehaviorResource::ForceReleaseResource`.
    const GIVE_BACK: usize = 0x1_410c_5c20;

    with_resource::<()>(thread, GIVE_BACK);
    exit_act(node, thread);
}

extern "win64" fn nothing() {}

/// Does what the destructor of a thread does, but for its memory, which is lost.
///
/// If the thread has not ended, the game leaves it in the list of those that run, and goes on with what is no thread
/// any more. So it is taken out of that, and the case ends after the frame.
extern "win64" fn destroy_thread(thread: *mut Thread) {
    // SAFETY: the game gives a thread of its own, and the one that started it and the machine live for longer.
    unsafe {
        let has_ended = (*thread).node.is_null();
        if !has_ended {
            forget(thread);
        }
        // A thread that ends while it has a resource that others want, or while it was interrupted for it, is
        // remembered by that. What the game does then depends on what comes to stand in its place.
        if resource_remembers(thread) || !has_ended {
            shared(|shared| shared.is_lost = true);
            // Nobody else runs in this frame.
            (*(*thread).machine.add(WAITING_COUNT)) &= !0xffff_ffff;
        }
        // After `CombatBehaviorResource::FinishReset`, the first child of a thread gets the resource, whether there is
        // one or not. So that there is none then, nothing may be left in the lists.
        (*thread).children.here = [ptr::null(); 4];
        let Some(parent) = (*thread).parent.as_mut() else { return };
        let children = parent.children();
        if let Some(place) = children.iter().position(|&child| ptr::eq(child, thread)) {
            children[place..].rotate_left(1);
            children[children.len() - 1] = ptr::null();
            parent.children_count -= 1;
        }
    }
}

/// Where the machine has how many threads are yet to run in this frame.
const WAITING_COUNT: usize = 0x58 / 8;

/// Takes a thread and all that it has started out of the lists of the machine.
///
/// # Safety
///
/// They must be threads of a machine that is still there.
unsafe fn forget(thread: *mut Thread) {
    /// Where the machine has the threads that run, and those that are yet to run in this frame: their places, and how
    /// many they are.
    const LISTS: [(usize, usize); 2] = [(0x30 / 8, 0x40 / 8), (0x48 / 8, WAITING_COUNT)];

    // SAFETY: the caller vouches for it.
    unsafe {
        for child in (*thread).children().to_vec() {
            forget(child.cast_mut());
        }
        let machine = (*thread).machine;
        for (place, count) in LISTS {
            let threads = (*machine.add(place) as *mut *const Thread).cast();
            let count = machine.add(count).cast::<u32>();
            if *count > 0 {
                let list: &mut [*const Thread] = std::slice::from_raw_parts_mut(threads, *count as usize);
                while let Some(place) = list[..*count as usize].iter().position(|&other| ptr::eq(other, thread)) {
                    list[place..].rotate_left(1);
                    *count -= 1;
                }
            }
        }
    }
}

/// What our context remembers in the place of the game's.
#[repr(C)]
struct Context {
    memory: u32,
    mark: Mark,
}

extern "win64" fn construct_context(context: *mut Context) -> *mut Context {
    // SAFETY: the game's context needs much more room.
    unsafe { *context = Context { memory: 0, mark: mark_here() } };
    context
}

extern "win64" fn destroy_context(context: &Context) {
    shared(|shared| shared.answers.seen.push(Seen::ExitContext(context.mark, context.memory)));
}

extern "win64" fn enter_context(context: &Context) {
    shared(|shared| shared.answers.seen.push(Seen::EnterContext(context.mark)));
}

extern "win64" fn update_context(context: &mut Context) {
    context.memory += 1;
    if !shared(|shared| shared.answers.holds(context.mark, context.memory)) {
        /// `CombatBehaviorContext::Fail`, which contexts call when they no longer hold.
        const FAIL: usize = 0x1_4087_0210;
        /// `CombatBehaviorThread::Abort`.
        const ABORT: usize = 0x1_410c_7e40;

        let thread = current();
        // If the thread is about to enter the node below the context, as after a restart of that, the game leaves that
        // one in the place of the context. From then on what it takes for the memory of a node is that of another one.
        // So it is told to break off what is below, as it does when the thread has entered that node.
        // SAFETY: a thread runs, and both are functions with one pointer as their argument.
        unsafe {
            let is_last = ptr::eq((*thread).memory.add((*thread).last as usize).cast(), &raw const *context);
            let is_between = (*thread).course == 2 && is_last;
            let (function, argument) =
                if is_between { (ABORT, thread.cast::<c_void>()) } else { (FAIL, (&raw mut *context).cast()) };
            std::mem::transmute::<usize, unsafe extern "win64" fn(*mut c_void)>(function)(argument);
        }
    }
}

extern "win64" fn save_context(context: &Context, buffer: &mut SaveBuffer) {
    // SAFETY: the buffer has more room than a case needs.
    unsafe { buffer.data.add(buffer.length as usize).cast::<u32>().write_unaligned(context.memory) };
    buffer.length += 4;
}

extern "win64" fn load_context(context: &mut Context, buffer: &mut LoadBuffer) {
    // SAFETY: there is a number, as `save_context` wrote it.
    context.memory = unsafe { buffer.data.add(buffer.position as usize).cast::<u32>().read_unaligned() };
    buffer.position += 4;
}

extern "win64" fn tell_context(context: &mut Context) {
    context.memory += 10;
    shared(|shared| shared.answers.seen.push(Seen::Told(mark_here(), context.memory)));
}

/// Finds a tree by its name, for `CombatController::GetBehaviorTree`.
extern "win64" fn find_tree(_: usize, name: &usize) -> *const Tree {
    let name = Name::new(&read_text(name));
    shared(|shared| shared.trees.iter().find(|(other, _)| *other == name).map_or(ptr::null(), |&(_, tree)| tree))
}

/// Finds the top of a tree by its own name, for `CombatBehaviorTreeManager::FindRootNode`.
extern "win64" fn find_root(_: usize, name: &usize) -> *const Node {
    let name = read_text(name);
    TREES.iter().find(|tree| root_name(tree) == name).map_or(ptr::null(), |tree| root(tree))
}

fn read_text(name: &usize) -> String {
    // SAFETY: `BSFixedString::QString`, and a text that it gives.
    unsafe {
        let text: unsafe extern "win64" fn(&usize) -> *const u8 = std::mem::transmute(0x1_41b4_1fe0_usize);
        f4_oracle::game::text(text(name))
    }
}

/// Gives the game our functions where it would ask a fighter who is not there, for as long as the process runs.
fn replace_functions(game: &mut Game) {
    /// The manager of saves, and where it says that nothing is written in truth.
    const SAVE_MANAGER: usize = 0x1_45a7_35c8;

    // SAFETY: the signatures of all of them, as far as the replacements look at the arguments.
    unsafe {
        for (address, function) in [
            (0x1_408a_2410, find_tree as *const c_void),
            (0x1_410c_a1b0, find_root as *const c_void),
            (0x1_410c_7810, destroy_thread as *const c_void),
            (0x1_4084_6430, construct_context as *const c_void),
            (0x1_4084_6590, destroy_context as *const c_void),
            (0x1_410f_7360, enter_context as *const c_void),
            (0x1_4084_67a0, update_context as *const c_void),
            (0x1_4084_83a0, save_context as *const c_void),
            (0x1_4084_8570, load_context as *const c_void),
        ] {
            game.replace(address, function);
        }
        let manager = game.global::<usize>(SAVE_MANAGER);
        if *manager == 0 {
            *manager = keep([0u64; 0x40]).expose_provenance();
        }
    }
}
