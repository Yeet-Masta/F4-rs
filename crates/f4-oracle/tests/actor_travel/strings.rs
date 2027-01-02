//! Stand-ins for the game's shared texts and for what plays actions, so that a test can see what was played.

use std::ffi::{CStr, c_char};

use f4_oracle::game::Game;

use super::{
    original::{Address, get, memory, put},
    stage::{self, ME, Restored, place, stand_in},
};

/// A text, as the stand-ins keep it: only where its letters are.
pub fn text(letters: &'static CStr) -> Address {
    letters.as_ptr().cast_mut().cast()
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn empty(text: Address) -> Address {
        put(text, 0, 0_usize);
        text
    }

    pub unsafe extern "win64" fn new(text: Address, letters: *const c_char) -> Address {
        put(text, 0, letters);
        text
    }

    pub unsafe extern "win64" fn assign(text: Address, other: Address) -> Address {
        put(text, 0, get::<usize>(other, 0));
        text
    }

    pub unsafe extern "win64" fn nothing() {}

    /// The default objects. Each is only its place.
    pub unsafe extern "win64" fn objects() -> Address {
        let objects = memory(0x1000);
        (0..0x18a).for_each(|place| put(objects, 0x20 + 8 * place, place));
        objects
    }

    pub unsafe extern "win64" fn play(_: Address, action: Address) -> bool {
        let target: Address = get(action, 0x10);
        let target = if target.is_null() { 0 } else { get(target, place::FORM) };
        assert_eq!(get::<u32>(get(action, 8), place::FORM), ME);
        let numbers = [get::<u32>(action, 0x18), get(action, 0x20), target, name(get(action, 0x28))];
        stage::log("play", numbers);
        stage::actor(|actor| actor.plays)
    }
}

/// A number for a text, which is 0 if there is none.
pub fn name(letters: *const c_char) -> u32 {
    if letters.is_null() {
        return 0;
    }
    // SAFETY: all texts of the tests and of the game end with a zero byte.
    number(unsafe { CStr::from_ptr(letters) }.to_bytes())
}

/// The same number for a text of ours.
pub fn number(letters: &[u8]) -> u32 {
    f4_core::crc::crc32(1, letters.iter().copied())
}

/// Lets actions only be written down: the place of the action, its priority, its target, and the animation.
pub fn prepare(game: &mut Game) -> Restored {
    stand_in! { *game,
        0x1_41b4_1ca0 => answers::empty,
        0x1_41b4_1d40 => answers::new,
        0x1_41b4_1ed0 => answers::assign,
        0x1_41b4_1e60 => answers::nothing,
        0x1_4006_b2a0 => answers::objects,
        0x1_40e2_0fb0 => answers::play,
    }
}
