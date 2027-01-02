//! Objects of the game, as far as it reads them here.

use std::{cell::RefCell, ffi::c_void};

/// The address of something in the game's memory.
pub type Address = usize;

/// So many users that the game never frees it.
pub const MANY: u32 = 1 << 30;

thread_local! {
    /// All objects since the last [`forget`].
    static OBJECTS: RefCell<Vec<Box<[u128]>>> = const { RefCell::new(Vec::new()) };
}

/// Frees the objects of the package before.
pub fn forget() {
    OBJECTS.take();
}

/// Room for an object, which is all 0. It is there until the next package.
pub fn object(size: usize) -> Address {
    let mut words = vec![0_u128; size.div_ceil(16)].into_boxed_slice();
    let address = words.as_mut_ptr().expose_provenance();
    OBJECTS.with_borrow_mut(|objects| objects.push(words));
    address
}

/// The same for as long as the process runs.
pub fn room(size: usize) -> Address {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// Writes a value into an object.
pub fn put<T>(object: Address, offset: usize, value: T) {
    // SAFETY: the objects here are larger than all offsets that are used with them, and only one thread has them.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Reads a value from an object.
pub fn get<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: as for `put`.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Where the game has its code.
const CODE: std::ops::Range<usize> = 0x1_4000_1000..0x1_42c0_0000;

/// Ends the process with a message, as nothing can be thrown through the game.
pub fn stop(what: std::fmt::Arguments<'_>) -> ! {
    // Who has called is somewhere on the stack.
    let here = 0_usize;
    let stack = std::ptr::from_ref(&here).expose_provenance();
    let callers = (0..0x200).map(|place| get::<usize>(stack, place * 8));
    let callers: Vec<_> =
        callers.filter(|address| CODE.contains(address)).take(12).map(|address| format!("{address:#x}")).collect();
    eprintln!("{what}, in {}, called by {}", crate::context(), callers.join(" "));
    std::process::abort()
}

unsafe extern "win64" fn unknown<const SLOT: usize>(object: Address) -> usize {
    let name: &&str = {
        let place: Address = get(get(object, 0), SLOTS * 8);
        // SAFETY: `class` has put it there.
        unsafe { &*std::ptr::with_exposed_provenance(place) }
    };
    stop(format_args!("the game calls function {SLOT:#x} of {name}, which has no answer"))
}

/// How many functions a table has.
const SLOTS: usize = 0x120;

/// A table of virtual functions of what has this name, of which all others end the process with a message. It is never freed.
pub fn class(name: &'static str, functions: &[(usize, *const c_void)]) -> Address {
    let table = room(SLOTS * 8 + 8);
    put(table, SLOTS * 8, std::ptr::from_ref(Box::leak(Box::new(name))).expose_provenance());
    macro_rules! fill {
        ($($high:literal)*) => { $(fill!(@ $high 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15);)* };
        (@ $high:literal $($low:literal)*) => { $(
            put(table, ($high * 16 + $low) * 8, unknown::<{ ($high * 16 + $low) * 8 }> as *const c_void);
        )* };
    }
    fill!(0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15 16 17);
    for &(offset, function) in functions {
        put(table, offset, function);
    }
    table
}
