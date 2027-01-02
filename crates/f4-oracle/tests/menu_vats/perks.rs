//! Perks that change each number by its place, for both sides.

use std::{cell::Cell, ffi::c_void};

use f4_ai::perks::Place;
use f4_gameplay::vats::{chance, plan::places};

/// `BGSEntryPoint::HandleEntryPoint`, and what stands for it.
pub const ASK_PERKS: (usize, *const c_void) = (0x1_4056_0d00, answer as *const c_void);

/// What the perks do.
#[derive(Clone, Copy, Debug)]
pub struct Perks {
    pub factor: f32,
    pub bonus: f32,
}

thread_local!(static PERKS: Cell<Perks> = const { Cell::new(Perks { factor: 1.0, bonus: 0.0 }) });

/// Chooses what perks do.
pub fn set(perks: Perks) {
    PERKS.set(perks);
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

unsafe extern "win64" fn answer(place: u32, _: usize, first: *mut f32, second: *mut f32, third: *mut f32) {
    let place = Place(place as u8);
    // The game gives the number last, after the weapon and the target if they matter.
    let number = match place {
        places::COST | places::CHANCE_FOR_SAME_LIMB | places::CHANCE_FOR_HELD => third,
        places::DAMAGE_FOR_SAME_LIMB | chance::places::CHANCE | Place::RELOAD_COST_IN_VATS => first,
        _ => second,
    };
    // SAFETY: as above.
    unsafe { *number = PERKS.get().change(place, *number) };
}
