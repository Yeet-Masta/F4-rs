//! What the player pays for something new, and whether they can have it at all.

use std::ffi::c_void;

use f4_gameplay::settlement::placing::{Offer, Rules};
use glam::Vec3;

use crate::{
    frames::{at, begin, handle},
    grounds::Both,
    original::{self, read, write},
    stage::{known, prepare},
    world::{PARTS, load},
};

/// Settings and the container with all components of the workshops that are joined.
const KEEPS_COMPONENTS: usize = 0x1_436d_bf78;
const COMPONENTS: usize = 0x1_458d_fe3c;

extern "win64" fn fits() -> bool {
    true
}

#[test]
#[ignore = "needs the game's executable and files"]
fn something_new_costs_the_same() {
    let parts = load(&PARTS[..1]);
    let mut game = prepare();
    let rules: Rules = game.settings(0);
    const IS_LOCATION_VALID: usize = 0x1_4020_8cc0;
    original::with_stand_in(&mut game, IS_LOCATION_VALID, fits as *const c_void, |game| {
        for case in 0..64_u32 {
            let is = |bit: u32| case & 1 << bit != 0;
            let mut both = Both::new(game);
            let bench = both.stage.open_workshop();
            both.add(&parts[0], Vec3::ZERO, 0.0, false);
            begin(&both.stage, &both.placed[0], bench);
            write(COMPONENTS, 0, handle(&both.stage, bench));
            let offer = Offer { is_stored: is(0), is_moved: is(1), is_free: is(2), has_components: is(3) };
            let rules = Rules { keeps_components: is(4), ..rules.clone() };
            write(at::EDITS, 0, offer.is_moved);
            write(KEEPS_COMPONENTS, 0, rules.keeps_components);
            write(at::SHOWN_STATUS, 0, u8::from(is(5)));
            let theirs = both.stage.put_down(offer);
            assert_eq!(offer.price(&rules).filter(|_| is(5)), theirs, "{offer:?} {}", is(5));
            // The game lets go of what was put down, and it belongs to the settlement.
            assert_eq!(read::<u32>(at::HELD, 0) == 0, theirs.is_some());
            let member = both.stage.linked(both.placed[0].reference, original::known::ITEM);
            assert_eq!(member, if theirs.is_some() { bench } else { 0 });
            assert_eq!(both.stage.linked(both.placed[0].reference, known::STANDS_ON), 0);
        }
    });
    write(KEEPS_COMPONENTS, 0, rules.keeps_components);
}
