//! Which inputs procedures cannot do without.

use std::ops::Range;

use f4_forms::package::{Procedure, ProcedureName};

/// The places of the inputs that a procedure needs. It can do without the others.
const fn needed(name: ProcedureName) -> &'static [Range<usize>] {
    use ProcedureName as Name;

    #[expect(clippy::single_range_in_vec_init, reason = "these are ranges, and most procedures have one")]
    match name {
        Name::Done | Name::Eat | Name::HoldPosition | Name::PlayIdle | Name::Range => &[],
        Name::Acquire
        | Name::Guard
        | Name::GuardArea
        | Name::Headtrack
        | Name::LockDoors
        | Name::Pursue
        | Name::Sit
        | Name::Sleep
        | Name::Travel
        | Name::UnlockDoors
        | Name::UseIdleMarker => &[0..1],
        Name::Activate | Name::Find | Name::FlightGrab | Name::Hover | Name::Wait | Name::Wander => &[0..2],
        Name::DialogueActivate | Name::Follow | Name::ForceGreet | Name::Patrol => &[0..3],
        Name::Orbit => &[0..4],
        Name::Dialogue => &[0..5],
        Name::Escort => &[0..6],
        Name::Sandbox => &[0..7],
        Name::UseMagic => &[0..10],
        Name::KeepAnEyeOn => &[1..2],
        Name::StayAway => &[1..4],
        Name::Flee => &[2..6],
        Name::FollowTo | Name::Say => &[0..1, 2..5],
        Name::UseWeapon => &[1..4, 5..14],
    }
}

/// Whether all inputs that a procedure needs are there, as `has_input` tells. It asks no more after the first no.
///
/// A procedure that the game does not know can never be done. The original would crash.
pub(super) fn has_what_it_needs(procedure: &Procedure, mut has_input: impl FnMut(u8) -> bool) -> bool {
    procedure.name.is_some_and(|name| {
        needed(name)
            .iter()
            .flat_map(Range::clone)
            .all(|place| procedure.inputs.get(place).copied().flatten().is_some_and(&mut has_input))
    })
}
