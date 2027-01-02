//! The game's own `GameVM`, of which the parts are there that run scripts in a frame.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
};

use f4_gameplay::scripts::{
    debug::Logging,
    frame::{Clocks, Loading},
    later::Line,
};
use f4_oracle::game::Game;

use super::{
    deeds::THEIRS,
    kitchen::{Chore, due},
    original::{Original, Variable, functions, get, memory},
};

thread_local! {
    /// The address of the `GameVM`.
    static KEEPER: Cell<usize> = const { Cell::new(0) };
    /// What was put off, by the number.
    static CHORES: RefCell<HashMap<u32, Chore>> = RefCell::default();
    /// How many days have passed.
    static DAYS: Cell<f32> = const { Cell::new(0.0) };
    /// The jobs that a list got.
    static JOBS: RefCell<Vec<(usize, usize)>> = RefCell::default();
}

/// The type of whole numbers.
const INTEGER: usize = 3;

/// Calls a function of the `GameVM` that takes a number of milliseconds.
fn spend(function: usize, keeper: usize, milliseconds: f32) {
    // SAFETY: all uses are functions with this signature.
    let function: unsafe extern "win64" fn(usize, f32) = unsafe { std::mem::transmute(function as *const c_void) };
    // SAFETY: as above, with the address of the keeper.
    unsafe { function(keeper, milliseconds) };
}

/// Ends the wait of a stack.
fn end_wait(stack: u32, number: i32) {
    let result = Variable { kind: INTEGER, value: number as u32 as usize };
    call!(0x1_4273_6f10, get::<usize>(KEEPER.get(), 0xb0), stack, &raw const result => usize);
}

extern "win64" fn nothing() -> usize {
    0
}

/// Stands in for `TimerEventHandler::Update`. What the clocks say comes from the game's functions for them.
extern "win64" fn end_what_is_due(_: usize, _count: usize) {
    let [played, with_menus, calendar] =
        [0x1_4137_4e60_usize, 0x1_4137_4ed0, 0x1_4137_4f40].map(|clock| call!(clock, KEEPER.get() => u32));
    let clocks = Clocks { played, with_menus, calendar };
    let stacks = THEIRS.with_borrow_mut(|diary| {
        let stacks = due(&diary.waiting, &clocks);
        diary.act("Spend", played, "timers", 1);
        diary.waiting.retain(|stack| !stacks.contains(stack));
        stacks
    });
    stacks.into_iter().for_each(|stack| end_wait(stack, calendar as i32));
}

/// Stands in for `Calendar::GetDaysPassedExact`.
extern "win64" fn days(_: usize) -> f32 {
    DAYS.get()
}

/// Stands in for `BSJobs::JobList::AddJob`.
extern "win64" fn add_job(_: usize, function: usize, argument: usize, _name: usize) {
    JOBS.with_borrow_mut(|jobs| jobs.push((function, argument)));
}

/// Where a `DelayFunctor` has its stack, and where those of the test have their number, and whether they are over.
const STACK: usize = 0xc;
const NUMBER: usize = 0x10;
const IS_OVER: usize = 0x14;

/// Stands in for `DelayFunctor::Run`.
extern "win64" fn run(functor: usize, result: *mut Variable) -> *mut Variable {
    let (stack, number) = (get(functor, STACK), get(functor, NUMBER));
    let mut chore = CHORES.with_borrow_mut(|chores| chores.remove(&number).unwrap());
    let is_over = THEIRS.with_borrow_mut(|diary| chore.attempt(diary, stack));
    if let Some(line) = chore.adds.filter(|_| is_over) {
        assert!(put_off(line, stack, chore.child()));
    }
    // SAFETY: a field of the functor, and room for the result.
    unsafe {
        *((functor + IS_OVER) as *mut bool) = is_over;
        *result = Variable { kind: INTEGER, value: chore.answer() as u32 as usize };
    }
    CHORES.with_borrow_mut(|chores| chores.insert(number, chore));
    result
}

/// Stands in for `DelayFunctor::IsLatent`.
extern "win64" fn is_latent(functor: usize) -> bool {
    CHORES.with_borrow(|chores| chores[&get(functor, NUMBER)].has_waiter)
}

/// Stands in for `DelayFunctor::WantsRequeue`.
extern "win64" fn wants_more(functor: usize) -> bool {
    !get::<bool>(functor, IS_OVER)
}

/// Puts something off with `GameVM::QueueRenderSafeCall` or `QueuePostRenderCall`. Returns whether there is room.
pub fn put_off(line: Line, stack: u32, chore: Chore) -> bool {
    /// Somebody has it until the test ends.
    const COUNT: usize = 8;

    let functor = memory(0x20);
    // SAFETY: fields of an object that was just made.
    unsafe {
        *(functor as *mut usize) =
            functions(&[(1, run as _), (2, is_latent as _), (3, wants_more as _)]).expose_provenance();
        *((functor + COUNT) as *mut u32) = 1;
        *((functor + STACK) as *mut u32) = stack;
        *((functor + NUMBER) as *mut u32) = chore.number;
    }
    CHORES.with_borrow_mut(|chores| chores.insert(chore.number, chore));
    let queue: usize = match line {
        Line::Casts => 0x1_4137_30b0,
        Line::Changes => 0x1_4137_3170,
    };
    call!(queue, KEEPER.get(), &raw const functor => bool)
}

/// Replaces what the functions of a frame need of the rest of the game. It stays so, as all tests of this program want it.
pub fn prepare(game: &mut Game) {
    // Finds all settings with the values that they have before a test changes some.
    game.settings::<Loading>(0);
    /// `TimerEventHandler::Update`.
    const TIMERS: usize = 0x1_4146_ca80;
    /// `LOSEventHandler::Update`, `DistanceEventHandler::Update`, `HandlePolicy::UpdatePersistence`, and who is told how
    /// many timers there are.
    const OTHERS: [usize; 4] = [0x1_4132_fea0, 0x1_4147_a4c0, 0x1_412e_3de0, 0x1_4138_2d10];
    // SAFETY: the stand-ins have the signatures of the originals. For those that do nothing, it does not matter.
    unsafe {
        game.replace(TIMERS, end_what_is_due as _);
        OTHERS.into_iter().for_each(|address| game.replace(address, nothing as _));
        game.replace(0x1_40d1_db20, days as _);
        game.replace(0x1_41b5_03d0, add_job as _);
        // `BSPrecisionTimer::fFrequencyMSRecip`, which the game sets when it starts.
        *game.global::<f32>(0x1_4384_5854) = 1e-4;
    }
}

/// What the game's settings are.
#[derive(Clone, Copy, Debug)]
pub struct Budgets {
    pub update: f32,
    pub scripts: f32,
    pub loading: f32,
}

/// Writes a variable of the game or a field of an object.
///
/// # Safety
///
/// There has to be a `T` at this address.
unsafe fn put<T>(address: usize, value: T) {
    // SAFETY: the caller vouches for it. Nothing else runs in the game.
    unsafe { *(address as *mut T) = value };
}

/// Gives the settings of the game these values.
pub fn set(budgets: Budgets, logging: &Logging) {
    const UPDATE: usize = 0x1_4381_5050;
    const SCRIPTS: usize = 0x1_4381_5068;
    const LOADING: usize = 0x1_4381_5080;
    const HAS_LOGS: usize = 0x1_4380_e140;
    const HAS_TRACES: usize = 0x1_4381_8dc0;
    // SAFETY: the values of five settings.
    unsafe {
        put(UPDATE, budgets.update);
        put(SCRIPTS, budgets.scripts);
        put(LOADING, budgets.loading);
        put(HAS_LOGS, logging.is_on);
        put(HAS_TRACES, logging.has_traces);
    }
}

/// Where the game has the address of `Main`.
const PROGRAM: usize = 0x1_45aa_4278;

/// The `GameVM` around a machine.
pub struct Keeper {
    pub address: usize,
    machine: usize,
    /// The program, which knows whether there is a menu.
    program: usize,
}

impl Keeper {
    pub fn new(original: &Original<'_>) -> Self {
        let Original { keeper: address, machine, .. } = *original;
        CHORES.take();
        KEEPER.set(address);
        for (place, queue) in [0x8728, 0x8730, 0x8740, 0x8748].map(|place| (place, queue())) {
            // SAFETY: where the keeper has its queues.
            unsafe { put(address + place, queue) };
        }
        // What a hash table without anything looks like: the logs of users.
        const USERS_END: usize = 0x8770;
        const NO_ENTRY: usize = 0x1_4381_51a0;
        /// The part of the machine that describes stacks.
        const DESCRIBER: usize = 0xc0;
        /// Where both have who knows what things are. It is the same one.
        const THINGS: usize = 0x1e0;
        const THINGS_OF_MACHINE: usize = 0x90;
        /// How many have the machine. Some functions free it if they are the last.
        const COUNT: usize = 8;
        let program = memory(0x200);
        // SAFETY: fields of the keeper, the program, and the address of the keeper.
        unsafe {
            put(address + USERS_END, NO_ENTRY);
            put(address + DESCRIBER, machine + 0x20);
            put(address + THINGS, get::<usize>(get(machine, THINGS_OF_MACHINE), 0));
            put(machine + COUNT, 1000);
            put(PROGRAM, program);
            put(0x1_458d_3308, address);
        }
        Self { address, machine, program }
    }

    /// `GameVM::UpdateTime`.
    pub fn tick(&self, seconds: f32, is_in_menu: bool, days: f32) {
        DAYS.set(days);
        // SAFETY: how long the frame took, and whether there is a menu.
        unsafe {
            put(0x1_45b5_b6d0, seconds);
            put(self.program + 0x1d0, is_in_menu);
        }
        call!(0x1_4137_1fd0, self.address => usize);
    }

    /// What the clocks say.
    pub fn clocks(&self) -> Clocks {
        let [played, with_menus, calendar] = [0x60c, 0x610, 0x614].map(|place| get(self.address, place));
        Clocks { played, with_menus, calendar }
    }

    /// `GameVM::Update`, and then the jobs that `JobListManager::VMUpdate` makes of it.
    pub fn update(&self) -> Vec<(usize, usize)> {
        spend(0x1_4137_2150, self.address, 0.0);
        self.jobs()
    }

    /// `VirtualMachine::TasksToJobs`.
    fn jobs(&self) -> Vec<(usize, usize)> {
        call!(0x1_4273_faf0, self.machine, 0 => usize);
        JOBS.take()
    }

    /// Runs the jobs, one after the other.
    pub fn take_turns(&self, jobs: Vec<(usize, usize)>) {
        for (function, argument) in jobs {
            call!(function, argument => usize);
        }
    }

    /// `JobListManager::VMRenderSafe` and `VMTasksToJobsPostRender`.
    pub fn do_deeds(&self) -> Vec<(usize, usize)> {
        spend(0x1_4137_23e0, self.address, 0.0);
        spend(0x1_4137_24f0, self.address, 0.5);
        self.jobs()
    }

    /// What `Main::OnIdle` does with scripts while a menu stops the game: first this, and [`do_few_deeds`] after the
    /// picture.
    ///
    /// [`do_few_deeds`]: Self::do_few_deeds
    pub fn run_in_menu(&self) {
        spend(0x1_4137_2150, self.address, 0.0);
        spend(0x1_4137_23b0, self.address, 0.0);
    }

    pub fn do_few_deeds(&self) {
        spend(0x1_4137_24f0, self.address, 0.0);
    }

    /// `GameVM::ForceFullUpdate`.
    pub fn catch_up(&self) {
        /// The value of `fPostLoadUpdateTimeMS`, with which the original calls it.
        const BUDGET: usize = 0x1_4381_5080;
        spend(0x1_4137_2600, self.address, get(BUDGET, 0));
    }

    /// Lets everything stand still, or go on. Here this is only what the keeper itself does then.
    pub fn freeze(&self, is_frozen: bool) {
        // SAFETY: a flag of the keeper.
        unsafe { put(self.address + 0x600, is_frozen) };
    }

    /// `GameVM::DispatchRenderSafeCalls` and `DispatchPostRenderCalls`, while everything stands still.
    pub fn swap_queues(&self) {
        spend(0x1_4137_23e0, self.address, 0.0);
        spend(0x1_4137_24f0, self.address, 0.5);
    }
}

/// A `BSTCommonLLMessageQueue` with its `BSTStaticFreeList`, as the constructor of `GameVM` makes them.
fn queue() -> usize {
    const FUNCTIONS: usize = 0x1_42d9_26f8;
    const ITEMS: usize = 0x10;
    const FIRST: usize = 0x18;
    const END: usize = 0x20;
    /// 512 items with a pointer to the next one, and the head of the list.
    const LIST: usize = 512 * 16 + 0x18;

    let (queue, items) = (memory(0x28), memory(LIST));
    call!(0x1_4137_d260, items => usize);
    // SAFETY: fields of a queue without anything.
    unsafe {
        *(queue as *mut usize) = FUNCTIONS;
        *((queue + ITEMS) as *mut usize) = items;
        *((queue + END) as *mut usize) = queue + FIRST;
    }
    queue
}
