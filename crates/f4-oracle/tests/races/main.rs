//! What races, bodies, slots and perks give to people, compared with the game's own functions.

mod bodies;
mod faces;
mod links;
mod loaded;
mod made_up;
mod movements;
mod perks;
mod slots;

use f4_forms::{Form, race::Race};
use f4_oracle::{game::Game, records::GameForm};

use loaded::{Loaded, loaded};

/// A text that the game can look up by its address, as it does with names.
struct GameName([usize; 1]);

impl GameName {
    fn new(game: &Game, text: &str) -> Self {
        let text = std::ffi::CString::new(text).unwrap();
        let mut name = [0];
        // SAFETY: the signature is that of the constructor of `BSFixedString`, which fills the place. It is never freed.
        unsafe {
            let make = game.function::<unsafe extern "win64" fn(*mut usize, *const i8) -> usize>(0x1_41b4_1d40);
            make(name.as_mut_ptr(), text.as_ptr());
        }
        Self(name)
    }

    fn address(&self) -> usize {
        self.0.as_ptr().addr()
    }
}

/// The text at a place of an object of the game, in small letters.
///
/// # Safety
///
/// There must be a `BSFixedString` or a `BGSLocalizedString`.
unsafe fn text(game: &Game, form: &GameForm, offset: usize) -> String {
    // SAFETY: the caller vouches for it.
    unsafe { game.text(form.address + offset) }.to_lowercase()
}

/// The entries of a hash table of the game with a name and an address each.
///
/// # Safety
///
/// There must be one at the address.
unsafe fn entries(address: usize) -> Vec<GameForm> {
    const ENTRY: usize = 0x18;

    let map = GameForm { address };
    // SAFETY: the caller vouches for it. Only entries with a link to the next one are used.
    unsafe {
        let first: usize = map.get(0x28);
        let count = if first == 0 { 0 } else { map.get::<u32>(0xc) as usize };
        let all = (0..count).map(|place| GameForm { address: first + place * ENTRY });
        all.filter(|entry| entry.get::<usize>(0x10) != 0).collect()
    }
}

/// All races with those of the game.
fn races() -> impl Iterator<Item = (&'static Form<Race>, GameForm)> {
    let Loaded { forms, .. } = loaded();
    forms.races.iter().map(|race| (race, loaded().theirs(race.id)))
}
