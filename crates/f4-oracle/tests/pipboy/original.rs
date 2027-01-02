//! What all tests here need to work with objects of the game.

use std::ffi::{CString, c_char, c_void};

use f4_oracle::game::{Game, game, text};

pub type Address = *mut c_void;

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

/// Reads a field of an object of the game.
///
/// # Safety
///
/// There must be one of this type.
pub unsafe fn field<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { ((object + offset) as *const T).read_unaligned() }
}

/// Changes a field of an object of the game.
///
/// # Safety
///
/// There must be one of this type, and nobody may refer to it.
pub unsafe fn set_field<T>(object: usize, offset: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ((object + offset) as *mut T).write_unaligned(value) };
}

/// The text of the `BSFixedString` at an address, for functions that the game calls.
///
/// # Safety
///
/// There must be one.
pub unsafe fn name_at(address: usize) -> String {
    type Read = unsafe extern "win64" fn(usize) -> *const u8;
    // SAFETY: `BSFixedString::QString` has this signature, and the game is loaded, as it calls this.
    unsafe {
        let chars = std::mem::transmute::<usize, Read>(0x1_41b4_1fe0)(address);
        if chars.is_null() { String::new() } else { text(chars) }
    }
}

/// Makes a `BSFixedString`, which is never freed.
pub fn fixed(game: &Game, text: &str) -> usize {
    let text = CString::new(text).expect("no zero bytes");
    let mut made = 0;
    call!(game, 0x1_41b4_1d40, (*mut usize, *const c_char) -> Address, &mut made, text.as_ptr());
    made
}

/// Lets the game work with other functions in the place of its own.
///
/// The functions must have the signatures of those that they stand for, and the calling convention `extern "win64"`.
pub fn with_replaced<R>(functions: &[(usize, *const c_void)], action: impl FnOnce(&Game) -> R) -> R {
    type Action<'a, R> = Box<dyn FnOnce(&Game) -> R + 'a>;
    fn replace<R>(game: &mut Game, rest: &[(usize, *const c_void)], action: Action<'_, R>) -> R {
        let Some(((address, function), rest)) = rest.split_first() else { return action(game) };
        let game: *mut Game = game;
        // SAFETY: the signatures fit. Only the start of other functions is replaced meanwhile, through the same game,
        // which nobody else has.
        unsafe { (*game).with_replaced(*address, *function, |_| replace(&mut *game, rest, action)) }
    }
    replace(&mut game(), functions, Box::new(action))
}

/// Does nothing, in the place of something that is not there.
pub unsafe extern "win64" fn nothing() -> usize {
    0
}
