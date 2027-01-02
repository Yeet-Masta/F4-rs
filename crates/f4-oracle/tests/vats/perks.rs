//! Perks that change each number by its place, for both sides, and what was asked about.

use std::{
    ffi::c_void,
    sync::{
        Mutex,
        atomic::{AtomicUsize, Ordering::Relaxed},
    },
};

use f4_ai::perks::Place;

/// `BGSEntryPoint::HandleEntryPoint`, and what stands for it.
pub const ASK_PERKS: (usize, *const c_void) = (0x1_4056_0d00, answer as *const c_void);

/// What the perks do.
#[derive(Clone, Copy, Debug, Default)]
pub struct Perks {
    pub factor: f32,
    pub bonus: f32,
}

static PERKS: Mutex<(Perks, Vec<Place>)> = Mutex::new((Perks { factor: 1.0, bonus: 0.0 }, Vec::new()));

/// Chooses what perks do, and forgets what was asked.
pub fn set(perks: Perks) {
    *PERKS.lock().unwrap() = (perks, Vec::new());
}

/// The places about which the game asked.
pub fn asked() -> Vec<Place> {
    std::mem::take(&mut PERKS.lock().unwrap().1)
}

impl Perks {
    /// What perks make of a number.
    pub fn change(self, place: Place, number: f32) -> f32 {
        if number == f32::MAX {
            // Without a perk, a number of targets is above all others.
            return if self.bonus < 0.1 { number } else { 1.0 + self.bonus * 6.0 };
        }
        number * self.factor + self.bonus * (place.0 % 3 + 1) as f32
    }
}

/// The place for spells that come with critical blows.
const SPELL_OF_BLOW: Place = Place(0x9b);

/// The address of that spell.
pub static SPELL: AtomicUsize = AtomicUsize::new(0);

/// How many arguments the game gives between the one whose perks they are and the number.
fn arguments_before(place: Place) -> usize {
    match place.0 {
        0x6d | 0x6f | 0x7b | 0x87 | 0x89..=0x8c => 0,
        0x4f | 0x6b | 0x6c => 2,
        _ => 1,
    }
}

unsafe extern "win64" fn answer(place: u32, _: usize, first: *mut f32, second: *mut f32, third: *mut f32) {
    let place = Place(place as u8);
    if place == SPELL_OF_BLOW {
        // SAFETY: this one gives a place for the address of a spell.
        return unsafe { third.cast::<usize>().write(SPELL.load(Relaxed)) };
    }
    let mut perks = PERKS.lock().unwrap();
    perks.1.push(place);
    let number = [first, second, third][arguments_before(place)];
    // SAFETY: the game gives the number last.
    unsafe { *number = perks.0.change(place, *number) };
}
