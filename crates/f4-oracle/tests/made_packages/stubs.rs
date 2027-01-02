//! Stand-ins for many functions of the game at once, which only write down that they were called.

use std::{cell::RefCell, collections::HashMap, ffi::c_void};

use f4_oracle::game::Game;

use super::stage::{Object, room, write};

/// A call of a stand-in: of which function, and its first eight arguments.
///
/// Arguments that the function does not have are whatever was in their place, and so are numbers with a fraction.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Call {
    pub function: usize,
    pub arguments: [usize; 8],
    /// What the third argument pointed to, for [`pointing`].
    pub pointed: u32,
}

thread_local! {
    static CALLS: RefCell<Vec<Call>> = const { RefCell::new(Vec::new()) };
    /// The classes that were made up so far, by their functions.
    static CLASSES: RefCell<HashMap<Vec<(usize, usize)>, Object>> = RefCell::default();
    static ANSWERS: RefCell<HashMap<usize, usize>> = RefCell::default();
}

/// Stands for the function at an address, or for one of a made-up class. It gives the answer that was set for it, or 0.
pub extern "win64" fn stub<const AT: usize>(
    a: usize,
    b: usize,
    c: usize,
    d: usize,
    e: usize,
    f: usize,
    g: usize,
    h: usize,
) -> usize {
    note(Call { function: AT, arguments: [a, b, c, d, e, f, g, h], pointed: 0 })
}

/// The same for functions whose third argument is the address of a handle.
pub extern "win64" fn pointing<const AT: usize>(a: usize, b: usize, c: &u32) -> usize {
    note(Call { function: AT, arguments: [a, b, 0, 0, 0, 0, 0, 0], pointed: *c })
}

fn note(call: Call) -> usize {
    CALLS.with_borrow_mut(|calls| calls.push(call));
    ANSWERS.with_borrow(|answers| answers.get(&call.function).copied().unwrap_or(0))
}

/// Stand-ins for the functions at these addresses.
macro_rules! stubs {
    ($($address:literal)*) => {
        &[$(($address, super::stubs::stub::<$address> as *const std::ffi::c_void)),*]
    };
}

pub(crate) use stubs;

/// Says what a stand-in gives from now on.
pub fn answer(function: usize, value: usize) {
    ANSWERS.with_borrow_mut(|answers| answers.insert(function, value));
}

/// The calls since the last time.
pub fn calls() -> Vec<Call> {
    CALLS.take()
}

/// Forgets all answers and calls.
pub fn reset() {
    ANSWERS.take();
    CALLS.take();
}

const JUMP: usize = 12;

/// Runs something while stand-ins take the place of functions of the game. Afterwards these are themselves again, as other
/// tests need them.
pub fn with_stubs<R>(game: &mut Game, stubs: &[(usize, *const c_void)], action: impl FnOnce(&Game) -> R) -> R {
    /// The start of each function. They are put back also if `action` panics.
    struct Originals(Vec<(usize, [u8; JUMP])>);
    impl Drop for Originals {
        fn drop(&mut self) {
            for &(address, start) in self.0.iter().rev() {
                // SAFETY: the image is writable, and no other thread runs its code while this test holds the game.
                unsafe { (address as *mut [u8; JUMP]).write(start) };
            }
        }
    }

    let mut originals = Originals(Vec::new());
    for &(address, stub) in stubs {
        // SAFETY: there is a function at each address, and the game's code can be read.
        originals.0.push((address, unsafe { (address as *const [u8; JUMP]).read() }));
        // SAFETY: a stand-in takes no more than the caller gives, and the results of the originals fit a register.
        unsafe { game.replace(address, stub) };
    }
    action(game)
}

/// An object whose class does nothing, but for these functions, by their place in bytes.
pub fn fake(words: usize, functions: &[(usize, *const c_void)]) -> Object {
    const FUNCTIONS: usize = 0x130;
    extern "win64" fn nothing() -> usize {
        0
    }
    let key: Vec<_> = functions.iter().map(|&(place, function)| (place, function.expose_provenance())).collect();
    let class = CLASSES.with_borrow_mut(|classes| {
        *classes.entry(key).or_insert_with_key(|functions| {
            let class = room(FUNCTIONS);
            (0..FUNCTIONS).for_each(|place| write(class, place * 8, (nothing as *const c_void).expose_provenance()));
            functions.iter().for_each(|&(place, function)| write(class, place, function));
            class
        })
    });
    let object = room(words);
    write(object, 0, class);
    object
}
