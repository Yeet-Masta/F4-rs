//! What the tests need to call the game: objects whose functions are ours, and made-up values.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_core::random::Random;
use f4_forms::movement::Speeds;
use f4_navigation::walk::{Body, Motion};
use glam::Vec3;

pub type Address = *mut c_void;

/// Calls a function of the game with these arguments.
macro_rules! call {
    ($game:expr, $address:literal, ($($type:ty),*) $(-> $result:ty)?, $($argument:expr),*) => {
        // SAFETY: the signature is that of the original, and what the arguments point to lives until it returns.
        unsafe { $game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    };
}
pub(crate) use call;

/// Lets the game call functions of ours instead of its own, by their addresses.
macro_rules! replace {
    ($game:expr, $($address:literal => $function:path,)*) => {
        // SAFETY: the stand-ins take the first arguments of the originals, and no test needs the originals.
        unsafe { $($game.replace($address, $function as *const c_void);)* }
    };
}
pub(crate) use replace;

/// So many users that the game never frees an object. Some objects have other numbers above the lowest ten bits.
pub const MANY_USERS: u32 = 1 << 30 | 1 << 9;

/// A point that the game keeps in a vector register.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aligned(pub [f32; 3]);

impl From<Vec3> for Aligned {
    fn from(vector: Vec3) -> Self {
        Self(vector.to_array())
    }
}

impl From<Aligned> for Vec3 {
    fn from(Aligned(parts): Aligned) -> Self {
        parts.into()
    }
}

/// The bits of a vector. A 0 has no sign here.
pub fn bits(vector: impl Into<Vec3>) -> [u32; 3] {
    (vector.into() + 0.0).to_array().map(f32::to_bits)
}

thread_local! {
    /// All memory for objects of the game since the last [`begin`].
    static MEMORY: RefCell<Vec<Box<[u128]>>> = const { RefCell::new(Vec::new()) };
    /// Functions that have been called although no test expects it.
    static UNKNOWN: RefCell<u32> = const { RefCell::new(0) };
}

/// Forgets the objects of the test before.
pub fn begin() {
    MEMORY.take();
    UNKNOWN.take();
}

/// Whether the game has asked only what has an answer.
pub fn is_complete() -> bool {
    UNKNOWN.take() == 0
}

/// Memory for an object of the game. It stays until this thread calls [`begin`].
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

/// A part of an object.
pub fn part(object: Address, offset: usize) -> Address {
    object.wrapping_byte_add(offset)
}

unsafe extern "win64" fn unknown(object: Address) -> usize {
    eprintln!("the game asks {object:?} something that has no answer");
    UNKNOWN.with_borrow_mut(|count| *count += 1);
    0
}

/// Gives a part of an object a table of functions. Those that are not in the list say that they are missing.
pub fn set_functions(object: Address, offset: usize, functions: &[(usize, *const c_void)]) {
    let count = functions.iter().map(|(index, _)| index + 1).max().unwrap_or(0).max(64);
    let table = memory(count * 8);
    (0..count).for_each(|index| put(table, index * 8, unknown as *const c_void));
    functions.iter().for_each(|&(index, function)| put(table, index * 8, function));
    put(object, offset, table);
}

/// An object with a table of functions, and many users at the usual place.
pub fn object(functions: &[(usize, *const c_void)]) -> Address {
    let object = memory(0x200);
    set_functions(object, 0, functions);
    put(object, 8, MANY_USERS);
    object
}

/// Writes what the game wants to have at a place.
pub unsafe fn answer<T>(place: Address, value: T) {
    // SAFETY: the caller got the place from the game, for a value of this type.
    unsafe { place.cast::<T>().write(value) };
}

thread_local! {
    static BODY: RefCell<Body> = RefCell::default();
    /// What a controller has, by the address of its name.
    static PARTS: RefCell<Vec<(usize, Address)>> = const { RefCell::new(Vec::new()) };
}

/// Says how somebody moves, to whom the next calls of the game belong.
pub fn set_body(body: &Body) {
    BODY.replace(*body);
}

pub fn body<R>(ask: impl FnOnce(&Body) -> R) -> R {
    BODY.with_borrow(ask)
}

mod state {
    use super::*;

    pub unsafe extern "win64" fn position(_: Address, place: Address) {
        // SAFETY: the game passes places for what it asks for, here and below.
        unsafe { answer(place, body(|body| body.position.to_array())) };
    }

    pub unsafe extern "win64" fn angles(_: Address, place: Address) {
        // SAFETY: as above.
        unsafe { answer(place, body(|body| body.angles.to_array())) };
    }

    pub unsafe extern "win64" fn speed(_: Address) -> f32 {
        body(|body| body.motion.speed)
    }

    pub unsafe extern "win64" fn turn(_: Address, place: Address) {
        // SAFETY: as above.
        unsafe { answer(place, body(|body| body.turn.to_array())) };
    }

    pub unsafe extern "win64" fn direction(_: Address, place: Address) {
        // SAFETY: as above.
        unsafe { answer(place, body(|body| body.motion.direction.to_array())) };
    }

    pub unsafe extern "win64" fn speeds(_: Address, place: Address) -> bool {
        // SAFETY: as above.
        unsafe { answer(place, body(|body| body.speeds)) };
        true
    }

    pub unsafe extern "win64" fn is_sprinting(_: Address) -> bool {
        body(|body| body.is_sprinting)
    }

    pub unsafe extern "win64" fn nothing(_: Address) -> usize {
        0
    }

    /// Where the eyes look from, and how the head is turned.
    pub unsafe extern "win64" fn gaze(state: Address, place: Address, angle: Address) {
        // SAFETY: as above.
        unsafe {
            position(state, place);
            angles(state, angle);
        }
    }

    pub unsafe extern "win64" fn no_height(_: Address) -> f32 {
        0.0
    }
}

/// `IMovementState` of somebody, with more functions.
pub fn state_with(more: &[(usize, *const c_void)]) -> Vec<(usize, *const c_void)> {
    let usual: [(usize, *const c_void); 7] = [
        (3, state::position as *const c_void),
        (4, state::angles as *const c_void),
        (5, state::speed as *const c_void),
        (8, state::turn as *const c_void),
        (9, state::direction as *const c_void),
        (10, state::speeds as *const c_void),
        (31, state::is_sprinting as *const c_void),
    ];
    usual.iter().chain(more).copied().collect()
}

/// `IMovementState` of somebody who can also look somewhere.
pub fn state() -> Address {
    object(&state_with(&[
        (16, state::no_height as *const c_void),
        (26, state::gaze as *const c_void),
        (27, state::nothing as *const c_void),
    ]))
}

unsafe extern "win64" fn find_part(_: Address, name: usize) -> Address {
    let part = PARTS.with_borrow(|parts| parts.iter().find(|(other, _)| *other == name).map(|(_, part)| *part));
    part.unwrap_or(ptr::null_mut())
}

/// `IMovementControllerRegisterInterface` with these parts, each by the address where the game has its name.
pub fn registry(parts: &[(usize, Address)]) -> Address {
    PARTS.replace(parts.to_vec());
    object(&[(3, find_part as *const c_void)])
}

/// Values at random, which are often at the limits that formulas have.
pub struct Choices(pub Random);

impl Choices {
    pub fn new(seed: u32) -> Self {
        Self(Random::new(seed))
    }

    pub fn one_in(&mut self, count: u32) -> bool {
        self.0.below(count) == 0
    }

    pub fn one_of<T: Copy>(&mut self, values: &[T]) -> T {
        values[self.0.below(values.len() as u32) as usize]
    }

    pub fn between(&mut self, low: f32, high: f32) -> f32 {
        // With fewer bits, sums would be exact, and the order of additions would not show.
        let part = f64::from(self.0.below(u32::MAX)) / f64::from(u32::MAX);
        low + (high - low) * part as f32
    }

    pub fn vector(&mut self, longest: f32) -> Vec3 {
        Vec3::from([0; 3].map(|_| if self.one_in(8) { 0.0 } else { self.between(-longest, longest) }))
    }

    pub fn speed(&mut self) -> f32 {
        match self.0.below(8) {
            0 => 0.0,
            1 => 5.0,
            2 => self.between(0.0, 10.0),
            _ => self.between(0.0, 700.0),
        }
    }

    /// Speeds of a movement type. Some kinds cannot do everything.
    pub fn speeds(&mut self) -> Speeds {
        let mut speeds = Speeds::default();
        for (axis, speeds) in speeds.iter_mut().enumerate() {
            let most = if axis < 4 { 600.0 } else { 8.0 };
            let can = !self.one_in(4);
            speeds.fill_with(|| if can { self.between(0.0, most) } else { 0.0 });
            speeds.sort_by(f32::total_cmp);
        }
        speeds
    }

    pub fn seconds(&mut self) -> f32 {
        if self.one_in(16) { self.between(0.1, 1.0) } else { self.between(0.004, 0.05) }
    }

    pub fn body(&mut self) -> Body {
        Body {
            position: self.vector(4000.0),
            angles: self.vector(3.2),
            motion: Motion { direction: self.vector(3.2), speed: self.speed() },
            turn: self.vector(4.0),
            speeds: self.speeds(),
            is_sprinting: self.one_in(3),
            ..Body::default()
        }
    }
}
