//! The names and numbers of transitions, which the conditions of animations have.

use std::{cell::RefCell, ffi::CStr};

use f4_navigation::walk::transitions::{From, To};
use f4_oracle::game::game;

use super::{
    original::call,
    stage::{Address, object},
};

type Parts = [u32; 2];

thread_local! {
    static VISITED: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
}

fn number([gait, direction]: Parts) -> u32 {
    gait << 16 | direction
}

unsafe extern "win64" fn visit(_: Address, state: *const Parts) -> u32 {
    /// Says that the game is to go on.
    const GO_ON: u32 = 1;
    // SAFETY: the game passes one of its states.
    let state = unsafe { *state };
    VISITED.with_borrow_mut(|visited| visited.push(number(state)));
    GO_ON
}

#[test]
#[ignore = "needs the game's executable"]
fn transitions_have_the_same_numbers_and_names() {
    let game = game();
    let parts = |number: u32| [number >> 16, number & 0xffff];
    let name = |to: bool, number: u32| {
        let mut buffer = [0u8; 64];
        let state = parts(number);
        if to {
            call!(game, 0x1_424f_38b0, (&Parts, *mut u8, u32), &state, buffer.as_mut_ptr(), 64);
        } else {
            call!(game, 0x1_424f_3830, (&Parts, *mut u8, u32), &state, buffer.as_mut_ptr(), 64);
        }
        CStr::from_bytes_until_nul(&buffer).unwrap().to_str().unwrap().to_owned()
    };
    let numbers = (0..5).flat_map(|gait| (0..9).map(move |direction| number([gait, direction])));
    let mut known = [0; 2];
    for number in numbers.chain([0x1_0000 * 7 + 1, 0x1_ffff, u32::MAX]) {
        let mut state = [9; 2];
        let is_known = call!(game, 0x1_424f_3490, (u32, *mut Parts) -> bool, number, &mut state);
        let from = From::from_number(number);
        assert_eq!(from.is_some(), is_known, "from {number:#x}");
        if let Some(from) = from {
            assert_eq!(state, parts(from.number()));
            assert_eq!(from.name(), name(false, number));
            known[0] += 1;
        }
        let is_known = call!(game, 0x1_424f_34c0, (u32, *mut Parts) -> bool, number, &mut state);
        let to = To::from_number(number);
        assert_eq!(to.is_some(), is_known, "to {number:#x}");
        if let Some(to) = to {
            assert_eq!(state, parts(to.number()));
            assert_eq!(to.name(), name(true, number));
            known[1] += 1;
        }
    }
    assert_eq!(known, [3 * 4, 3 * 7]);

    // The two kinds of visitors have their function at another place.
    let visitor = object(&[1, 2].map(|index| (index, visit as *const std::ffi::c_void)));
    call!(game, 0x1_424f_3970, (Address), visitor);
    assert_eq!(VISITED.take(), From::all().map(From::number).collect::<Vec<_>>());
    call!(game, 0x1_424f_39f0, (Address), visitor);
    assert_eq!(VISITED.take(), To::all().map(To::number).collect::<Vec<_>>());
}
