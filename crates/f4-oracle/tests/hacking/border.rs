//! Where the game's code ends in these tests: what it calls there, and what it says to movies.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_oracle::game::{Game, text};

/// The address of an object of the game.
pub type Address = usize;

/// Calls the game's function at an address.
///
/// It is `unsafe` in the same way as what it calls: the signature has to be right, and so have the arguments.
macro_rules! call {
    ($game:expr, $address:expr, ($($type:ty),*) $(-> $result:ty)?, $($argument:expr),* $(,)?) => {{
        let game: &f4_oracle::game::Game = $game;
        // SAFETY: the signatures in these files are those of the decompilation, and were compared with the machine code.
        // Objects are alive: the tests hold what they give to the game.
        unsafe { game.function::<unsafe extern "win64" fn($($type),*) $(-> $result)?>($address)($($argument),*) }
    }};
}
pub(crate) use call;

thread_local! {
    /// What the game did, and then what we did.
    static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    /// How often the game looked at the clock of Windows since [`reset_clock`].
    static LOOKS: Cell<u64> = const { Cell::new(0) };
}

/// Writes something down.
pub fn say(what: impl Into<String>) {
    LOG.with_borrow_mut(|log| log.push(what.into()));
}

/// Takes what was written down.
pub fn heard() -> Vec<String> {
    LOG.take()
}

/// Reads a field of an object of the game.
pub fn field<T: Copy>(object: Address, offset: usize) -> T {
    // SAFETY: the tests name fields of objects that are there, with the types of the decompilation.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Changes a field of an object of the game.
pub fn set_field<T>(object: Address, offset: usize, value: T) {
    // SAFETY: as in `field`. Nobody refers to it, as only the game's code uses these objects.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// Text of the game that ends with a zero byte, or nothing for no address.
pub fn text_at(address: Address) -> String {
    // SAFETY: what the game gives as text is one.
    if address == 0 { String::new() } else { unsafe { text(address as *const u8) } }
}

/// What stands in the place of a function of the game.
pub type Replacement = (usize, *const c_void);

/// Lets the game work with other functions in the place of its own.
pub fn with_replaced(game: &mut Game, functions: &[Replacement], action: &mut dyn FnMut(&Game)) {
    let Some(((address, function), rest)) = functions.split_first() else { return action(game) };
    let game: *mut Game = game;
    // SAFETY: the signatures fit. Only the start of other functions is replaced meanwhile, through the same game, which
    // nobody else has.
    unsafe { (*game).with_replaced(*address, *function, |_| with_replaced(&mut *game, rest, action)) }
}

/// A stand-in for what does not matter here.
pub extern "win64" fn nothing() -> usize {
    0
}

/// `UIUtils::PlayMenuSound`.
pub extern "win64" fn play(sound: Address) {
    say(format!("sound {}", text_at(sound)));
}

/// How often the original tries to find words in the tenth of a second that it has, if [`Dictionary`] does it as often.
///
/// [`Dictionary`]: f4_gameplay::hacking::Dictionary
const ROUNDS: u64 = 100;

/// A clock for the search for words: one look when it begins, then one before each try, and one that ends it.
pub extern "win64" fn clock() -> u64 {
    const LOOKS_IN_SEARCH: u64 = ROUNDS + 2;
    let looks = LOOKS.replace(LOOKS.get() + 1);
    looks / LOOKS_IN_SEARCH * 1000 + (looks % LOOKS_IN_SEARCH).saturating_sub(1)
}

/// Lets the next search for words begin.
pub fn reset_clock() {
    LOOKS.set(0);
}

/// `GFx::Value`, as far as the tests look at it.
pub mod value {
    use super::{Address, field, set_field, text_at};

    /// How large one is.
    pub const SIZE: usize = 0x20;
    const TYPE: usize = 8;
    const CONTENT: usize = 0x10;
    const OBJECT: u32 = 8;

    /// Makes an object of the movie out of a value.
    pub fn set_object(value: Address, number: u64) {
        set_field(value, TYPE, OBJECT);
        set_field(value, CONTENT, number);
    }

    /// Describes a value.
    pub fn describe(value: Address) -> String {
        match field::<u32>(value, TYPE) & 0xf {
            0 => "undefined".into(),
            1 => "null".into(),
            2 => field::<bool>(value, CONTENT).to_string(),
            3 => field::<i32>(value, CONTENT).to_string(),
            4 => field::<u32>(value, CONTENT).to_string(),
            5 => field::<f64>(value, CONTENT).to_string(),
            6 => match field::<Address>(value, CONTENT) {
                0 => "no text".into(),
                text => format!("{:?}", text_at(text)),
            },
            OBJECT => format!("#{}", field::<u64>(value, CONTENT)),
            other => format!("type {other}"),
        }
    }
}

/// `GFx::Value::ObjectInterface::Invoke`, without a result.
pub extern "win64" fn invoke(
    _: Address,
    object: u64,
    _result: Address,
    name: Address,
    arguments: Address,
    number: u64,
    _: bool,
) -> bool {
    let arguments: Vec<_> =
        (0..number as usize).map(|index| value::describe(arguments + index * value::SIZE)).collect();
    say(format!("#{object} {}({})", text_at(name), arguments.join(", ")));
    true
}
