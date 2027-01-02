//! Followers in saves: the game and we write the same, and go on in the same way after reading it.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{
    follow::{Course, Task, saved::PathArchive},
    walk::saved::Archive,
};
use f4_oracle::game::Game;
use proptest::prelude::*;

use crate::solution::{Address, get, object, put};

/// A value in a save.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Value {
    /// The bits of a number. 0 has no sign here.
    Number(u32),
    Whole(u32),
    Flag(bool),
    /// An animation by its number only.
    Animation(u32),
    /// Whether there is a task, and a path.
    Task(bool),
    Course(bool),
    Listener,
}

/// A save that is read from its start, or written to its end.
#[derive(Clone, Debug, Default)]
pub struct Tape {
    pub values: Vec<Value>,
    place: usize,
    is_read: bool,
    /// What there is to do, and the path, here and in the game.
    pub kept: (Option<Task>, Option<Course>),
    pub addresses: [Option<Address>; 2],
}

impl Tape {
    /// A save with one number.
    pub fn of_whole(value: u32) -> Self {
        Self { values: vec![Value::Whole(value)], ..Self::default() }
    }

    /// The same save from its start.
    pub fn rewound(&self) -> Self {
        Self { place: 0, is_read: true, ..self.clone() }
    }

    fn pass(&mut self, value: Value) -> Value {
        if !self.is_read {
            self.values.push(value);
            return value;
        }
        self.place += 1;
        let found = self.values[self.place - 1];
        let (found_kind, kind) = (std::mem::discriminant(&found), std::mem::discriminant(&value));
        assert_eq!(found_kind, kind, "value {}", self.place);
        found
    }

    pub fn is_over(&self) -> bool {
        self.place == self.values.len()
    }
}

fn bits(value: f32) -> u32 {
    (value + 0.0).to_bits()
}

impl Archive for Tape {
    fn version(&self) -> u32 {
        33
    }

    fn number(&mut self, value: &mut f32) {
        if let Value::Number(found) = self.pass(Value::Number(bits(*value))) {
            *value = f32::from_bits(found);
        }
    }

    fn whole(&mut self, value: &mut u32) {
        if let Value::Whole(found) = self.pass(Value::Whole(*value)) {
            *value = found;
        }
    }

    fn flag(&mut self, value: &mut bool) {
        if let Value::Flag(found) = self.pass(Value::Flag(*value)) {
            *value = found;
        }
    }
}

impl PathArchive<u32> for Tape {
    fn task(&mut self, task: &mut Option<Task>) {
        self.pass(Value::Task(task.is_some()));
        if self.is_read { *task = self.kept.0 } else { self.kept.0 = *task }
    }

    fn course(&mut self, course: &mut Option<Course>) {
        self.pass(Value::Course(course.is_some()));
        if self.is_read { *course = self.kept.1.clone() } else { self.kept.1.clone_from(course) }
    }

    fn listener(&mut self) {
        self.pass(Value::Listener);
    }

    fn animation(&mut self, animation: &mut Option<u32>) {
        let mut number = animation.unwrap_or_default();
        self.whole(&mut number);
        *animation = Some(number);
    }

    fn animation_number(&mut self, animation: &mut Option<u32>) {
        if let Value::Animation(found) = self.pass(Value::Animation(animation.unwrap_or_default())) {
            *animation = Some(found);
        }
    }
}

thread_local! {
    static TAPE: RefCell<Tape> = RefCell::default();
}

fn pass(value: Value) -> Value {
    TAPE.with_borrow_mut(|tape| tape.pass(value))
}

/// The game's streams for saves.
mod stream {
    use super::*;

    pub unsafe extern "win64" fn write_name(_: Address, _: Address) {}

    pub unsafe extern "win64" fn write_number(_: Address, value: f32) {
        pass(Value::Number(bits(value)));
    }

    pub unsafe extern "win64" fn write_whole(_: Address, value: u32) {
        pass(Value::Whole(value));
    }

    pub unsafe extern "win64" fn write_flag(_: Address, value: u8) {
        pass(Value::Flag(value != 0));
    }

    pub unsafe extern "win64" fn write_animation(_: Address, number: u32) {
        pass(Value::Animation(number));
    }

    unsafe fn write_pointer<const WHICH: usize>(pointer: *const Address) {
        // SAFETY: the game passes a smart pointer.
        let address = Some(unsafe { *pointer }).filter(|address| !address.is_null());
        TAPE.with_borrow_mut(|tape| tape.addresses[WHICH] = address);
        pass(if WHICH == 0 { Value::Task(address.is_some()) } else { Value::Course(address.is_some()) });
    }

    pub unsafe extern "win64" fn write_task(_: Address, pointer: *const Address) {
        // SAFETY: as there.
        unsafe { write_pointer::<0>(pointer) };
    }

    pub unsafe extern "win64" fn write_course(_: Address, pointer: *const Address) {
        // SAFETY: as there.
        unsafe { write_pointer::<1>(pointer) };
    }

    pub unsafe extern "win64" fn write_listener(_: Address, _: Address) {
        pass(Value::Listener);
    }

    pub unsafe extern "win64" fn read_name(_: Address, _: Address) -> bool {
        true
    }

    pub unsafe extern "win64" fn read_number(_: Address, place: *mut f32) -> bool {
        let Value::Number(bits) = pass(Value::Number(0)) else { return false };
        // SAFETY: the game passes a place for it.
        unsafe { place.write(f32::from_bits(bits)) };
        true
    }

    pub unsafe extern "win64" fn read_whole(_: Address, place: *mut u32) -> bool {
        let Value::Whole(value) = pass(Value::Whole(0)) else { return false };
        // SAFETY: as above.
        unsafe { place.write(value) };
        true
    }

    pub unsafe extern "win64" fn read_flag(_: Address, place: *mut bool) -> bool {
        let Value::Flag(value) = pass(Value::Flag(false)) else { return false };
        // SAFETY: as above.
        unsafe { place.write(value) };
        true
    }

    pub unsafe extern "win64" fn read_animation(_: Address, place: *mut u32) -> bool {
        let Value::Animation(value) = pass(Value::Animation(0)) else { return false };
        // SAFETY: as above.
        unsafe { place.write(value) };
        true
    }

    pub unsafe extern "win64" fn read_task(_: Address, pointer: *mut Address) -> bool {
        pass(Value::Task(false));
        let address = TAPE.with_borrow(|tape| tape.addresses[0]);
        // SAFETY: a smart pointer. What it had before has many users.
        unsafe { pointer.write(address.unwrap_or(std::ptr::null_mut())) };
        true
    }

    pub unsafe extern "win64" fn read_course(_: Address, pointer: *mut Address) -> bool {
        pass(Value::Course(false));
        let address = TAPE.with_borrow(|tape| tape.addresses[1]);
        // SAFETY: as above.
        unsafe { pointer.write(address.unwrap_or(std::ptr::null_mut())) };
        true
    }

    pub unsafe extern "win64" fn read_listener(_: Address, _: Address) -> bool {
        pass(Value::Listener);
        true
    }

    pub unsafe extern "win64" fn version(_: Address) -> u32 {
        33
    }
}

/// Lets the game write an agent.
pub fn save(game: &Game, function: usize, agent: Address) -> Tape {
    let stream = object(&[
        (0, stream::write_name as *const c_void),
        (1, stream::write_number as *const c_void),
        (4, stream::write_whole as *const c_void),
        (5, stream::write_whole as *const c_void),
        (10, stream::write_flag as *const c_void),
        (11, stream::write_animation as *const c_void),
        (12, stream::write_task as *const c_void),
        (13, stream::write_course as *const c_void),
        (14, stream::write_listener as *const c_void),
    ]);
    TAPE.replace(Tape::default());
    // SAFETY: the function takes the agent and a stream.
    unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(function)(agent, stream) };
    TAPE.take()
}

/// Lets the game read an agent. Fails if it has not read all.
pub fn load(game: &Game, function: usize, agent: Address, tape: &Tape) {
    let stream = object(&[
        (0, stream::read_name as *const c_void),
        (1, stream::read_number as *const c_void),
        (4, stream::read_whole as *const c_void),
        (5, stream::read_whole as *const c_void),
        (10, stream::read_flag as *const c_void),
        (12, stream::read_animation as *const c_void),
        (13, stream::read_task as *const c_void),
        (14, stream::read_course as *const c_void),
        (15, stream::read_listener as *const c_void),
        (19, stream::version as *const c_void),
    ]);
    TAPE.replace(tape.rewound());
    // SAFETY: the function takes the agent and a stream.
    unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(function)(agent, stream) };
    assert!(TAPE.take().is_over());
}

/// Clears what a `BSPathingFaceTarget` of the game has, but does not use.
pub fn clear_target(target: Address) {
    const HEADING: usize = 0x10;
    match get::<u32>(target, 0) {
        0 => {
            put(target, 4, [f32::MAX; 3]);
            put(target, HEADING, [0.0, f32::MAX, f32::MAX]);
        }
        1 => put(target, 4, [0u32; 3]),
        _ => put(target, HEADING, 0u32),
    }
}

/// Fails if a [`Follower`](f4_navigation::follow::walker::Follower) here and one in the game write different things.
///
/// What the game has, but does not use, can be anything: most of a correction that only says how much further to go, and
/// all of one that is none. A correction that was turned also differs a little: the game has another formula for sines
/// there.
pub fn compare_followers(ours: &Tape, theirs: &Tape) -> Result<(), TestCaseError> {
    /// Where it says whether there is an animation, and how many numbers its correction has after the kind.
    const CHOICE: usize = 23;
    const NUMBERS: usize = 35;
    const TOLERANCE: f32 = 2e-3;
    let used = |tape: &Tape| {
        let mut values = tape.values.clone();
        if let [Value::Flag(true), Value::Whole(kind), numbers @ ..] = &mut values[CHOICE..] {
            let is_used = |vector| match kind {
                0 => false,
                2 => matches!(vector, 0 | 1 | 3 | 4 | 10..),
                _ => true,
            };
            let unused = numbers[..NUMBERS].iter_mut().enumerate().filter(|(number, _)| !is_used(number / 3));
            unused.for_each(|(_, number)| *number = Value::Number(0));
        }
        values
    };
    let (ours, theirs) = (used(ours), used(theirs));
    let differs = ours.iter().zip(&theirs).enumerate().find(|&(place, both)| match both {
        (ours, theirs) if ours == theirs => false,
        (&Value::Number(ours), &Value::Number(theirs)) if (CHOICE + 2..CHOICE + 2 + NUMBERS).contains(&place) => {
            (f32::from_bits(ours) - f32::from_bits(theirs)).abs() > TOLERANCE
        }
        _ => true,
    });
    prop_assert!(differs.is_none() && ours.len() == theirs.len(), "here and in the game: {:?}", differs);
    Ok(())
}
