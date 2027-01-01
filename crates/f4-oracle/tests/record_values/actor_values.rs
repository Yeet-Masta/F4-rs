//! Actor values, and the properties that give them to something.

use std::ffi::CStr;

use f4_core::name::Name;
use f4_forms::{Forms, actor_value::ActorValue, class::Properties};
use f4_oracle::{game::game, records::GameForm};

use crate::{Special, shown, text};

pub const SPECIAL: Special = Special::NONE;

pub fn same_actor_value(ours: &ActorValue, theirs: &GameForm) {
    // SAFETY: the places and types are those of `ActorValueInfo`.
    unsafe {
        assert_eq!([shown(&ours.title), shown(&ours.abbreviation)], [0x28, 0x160].map(|at| text(theirs, at)));
        assert_eq!(ours.flags, theirs.get::<u32>(0x16c));
        // The original keeps numbers of kinds that do not exist.
        let kind = theirs.get::<u32>(0x170);
        assert_eq!(ours.kind as u32, if kind < 10 { kind } else { 8 });
        assert_eq!([ours.default.to_bits(), ours.order], [theirs.get::<u32>(0x184), theirs.get(0x188)]);
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn built_in_actor_values_are_the_same() {
    const OLD_NUMBER: usize = 0x1_4069_b3a0;
    let theirs = game().actor_values();
    let forms = Forms::default();
    assert_eq!(forms.actor_values.len(), theirs.len());
    for (ours, theirs) in forms.actor_values.iter().zip(&theirs) {
        // SAFETY: a form has its number here.
        assert_eq!(ours.id.0, unsafe { theirs.get::<u32>(0x14) });
        // SAFETY: an actor value has its name here.
        let name = unsafe { CStr::from_ptr(theirs.get(0x68)) };
        assert_eq!(ours.name, Some(Name::new(name.to_str().unwrap())));
        same_actor_value(&ours.data, theirs);
    }
    for number in (0..300).chain([u32::MAX]) {
        let game = game();
        let theirs = game.with_actor_values(|| {
            // SAFETY: the signature is that of the original.
            unsafe { game.function::<unsafe extern "win64" fn(u32) -> usize>(OLD_NUMBER)(number) }
        });
        // SAFETY: as above.
        let theirs = (theirs != 0).then(|| unsafe { GameForm { address: theirs }.get::<u32>(0x14) });
        assert_eq!(ActorValue::from_old_number(number).map(|link| link.id.0), theirs, "{number}");
    }
}

/// Compares properties with those that a pointer at this offset leads to.
pub fn same_properties(ours: &Properties, theirs: &GameForm, offset: usize) {
    // SAFETY: the callers know that there is a pointer to an array, whose items have a form and a value.
    let theirs = unsafe {
        let address = theirs.get::<usize>(offset);
        if address == 0 { Vec::new() } else { GameForm { address }.array::<[u32; 4]>(0) }
    };
    let ours: Vec<_> = ours.0.iter().map(|(link, value)| [link.id.0, 0, value.to_bits()]).collect();
    assert_eq!(ours, theirs.iter().map(|&[link, zero, value, _]| [link, zero, value]).collect::<Vec<_>>());
}
