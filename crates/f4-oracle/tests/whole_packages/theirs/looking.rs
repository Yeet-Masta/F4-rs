//! What people look at in the game.

use f4_ai::packages::tree::whole::Deed;

use super::{StandIns, number, requests::vector};
use crate::{events::deed, memory::Address, scene::key};

unsafe extern "win64" fn turn_to(_: Address, position: Address, tolerance: f32) -> bool {
    deed(Deed::TurnTo { position: vector(position), tolerance });
    true
}

/// Stands for `AIProcess::SetProcedureHeadTrackTarget`.
unsafe extern "win64" fn watch(_: Address, _: Address, who: Address) {
    deed(Deed::WatchTarget((who != 0).then(|| key(number(who)))));
}

/// Stands for `AIProcess::ClearProcedureHeadTrackTarget`.
unsafe extern "win64" fn watch_nobody(_: Address, _: Address, at_once: bool) {
    deed(if at_once { Deed::WatchTarget(None) } else { Deed::StopWatching });
}

/// Stands for `AIProcess::SetActionHeadTrackTarget`.
unsafe extern "win64" fn look_at(_: Address, _: Address, what: Address) {
    deed(Deed::LookAt(key(number(what))));
}

unsafe extern "win64" fn look_away(_: Address, _: Address, _: bool) {
    deed(Deed::LookAway);
}

/// Stands for `Actor::SetLookAtTarget`.
unsafe extern "win64" fn face(_: Address, position: Address, tolerance: f32) {
    /// How exactly people turn if nobody says it.
    const USUAL: f32 = 0.0;
    deed(Deed::Face { position: vector(position), tolerance: (tolerance != USUAL).then_some(tolerance) });
}

unsafe extern "win64" fn look_ahead(_: Address) {
    deed(Deed::LookAhead);
}

/// Stands for `AIProcess::ClearDefaultHeadTrackTarget`.
unsafe extern "win64" fn stop_looking_around(_: Address, _: Address) {
    deed(Deed::StopLookingAround);
}

/// What replaces functions of the game.
pub const STAND_INS: StandIns = &[
    (0x1_40da_e940, turn_to as _),
    (0x1_40e4_53e0, watch as _),
    (0x1_40e4_5650, watch_nobody as _),
    (0x1_40e4_5250, look_at as _),
    (0x1_40e4_54a0, look_away as _),
    (0x1_40e4_5440, stop_looking_around as _),
    (0x1_40da_fad0, face as _),
    (0x1_40da_fed0, look_ahead as _),
];
