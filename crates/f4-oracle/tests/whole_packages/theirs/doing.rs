//! What people do in the game, as the deeds that ours have for it.

use f4_ai::packages::tree::{
    simple::HoldPosition,
    walk::order::Where,
    whole::{Deed, Warp},
};

use super::{StandIns, areas, by_handle, inputs, number, requests::vector, space_of, watching::speed_of, ways};
use crate::{
    events::{deed, did, has_joined_player, was},
    memory::{Address, stop},
    scene::{ME, PLAYER, key},
};

pub unsafe extern "win64" fn get_up(who: Address) {
    if number(who) != ME {
        stop(format_args!("somebody else gets up"));
    }
    deed(Deed::GetUp);
}

/// Stands for `Actor::DrawWeaponMagicHands`.
pub unsafe extern "win64" fn draw_weapon(_: Address, draws: bool) {
    deed(Deed::DrawWeapon(draws));
}

unsafe extern "win64" fn stop_moving(_: Address, _: f32) {
    deed(Deed::Stop);
}

unsafe extern "win64" fn set_movement(_: Address, _: Address, movement: i32, as_package_says: bool) {
    let movement = speed_of(movement as u16);
    deed(Deed::Move { movement, as_package_says });
}

unsafe extern "win64" fn allow_warp(_: Address, allows: bool) {
    deed(Deed::AllowWarp(allows));
}

unsafe extern "win64" fn be_blocked(_: Address) {
    deed(Deed::BeBlocked);
}

unsafe extern "win64" fn land(_: Address, target: Address, _: bool, searches: bool) {
    deed(Deed::LandOn { target: key(number(target)), searches });
}

unsafe extern "win64" fn land_in(_: Address, place: Address, _: bool, searches: bool, _: bool) {
    deed(Deed::LandIn { input: inputs::number_of_place(place), searches });
}

unsafe extern "win64" fn stop_flying(_: Address, _: bool) {
    deed(Deed::StopFlying);
}

unsafe extern "win64" fn remember(_: Address, position: Address) {
    deed(Deed::Remember(vector(position)));
}

unsafe extern "win64" fn rest_idles(_: Address) {
    deed(Deed::RestIdles);
}

unsafe extern "win64" fn turn(_: Address, heading: f32, tolerance: f32) -> bool {
    did("turn", &[heading, tolerance]);
    true
}

unsafe extern "win64" fn face(_: Address, heading: f32) {
    deed(Deed::TurnAtOnce(heading));
}

unsafe extern "win64" fn reconsider(_: Address, _: f32) {
    deed(Deed::Reconsider);
}

unsafe extern "win64" fn disarm(_: Address, _: Address, _: Address, _: bool) {
    deed(Deed::Disarm);
}

unsafe extern "win64" fn nothing(_: Address, _: u32, _: Address) {}

unsafe extern "win64" fn count_search(_: Address) {
    did("count search", &[]);
}

unsafe extern "win64" fn warp(
    _: Address,
    position: Address,
    heading: f32,
    _: f32,
    cell: Address,
    world: Address,
    _: bool,
    _: bool,
    _: bool,
) {
    let place = Where { position: vector(position), space: space_of(cell, world) };
    deed(Deed::Warp { place, heading: Some(heading), kind: Warp::Together });
}

unsafe extern "win64" fn forget_way(_: Address) {
    ways(|ways| ways.current = 0);
    super::requests::sync();
    deed(Deed::ForgetWay);
}

/// Stands for `AIProcess::SetSandboxLocation`.
unsafe extern "win64" fn stay_in(_: Address, area: Address) {
    deed(Deed::StayIn(areas::area_of(area)));
}

unsafe extern "win64" fn reconsider_combat(_: Address, _: Address, _: bool) {
    deed(Deed::ReconsiderCombat);
}

/// Stands for `TaskQueueInterface::QueueAddFollower`.
unsafe extern "win64" fn join(_: Address, leader: *const u32, _: *const u32, distance: f32) {
    // SAFETY: the game passes two handles.
    let leader = by_handle(unsafe { *leader });
    match leader {
        Some(PLAYER) => deed(Deed::FollowPlayer { distance }),
        Some(leader) => deed(Deed::Join { leader: key(leader), distance }),
        None => stop(format_args!("somebody follows nobody")),
    }
}

/// Some procedures note their leader twice when they begin, and who joins the player is told so as well. Ours do not do
/// that, as it makes no difference.
unsafe extern "win64" fn follow(_: Address, leader: *const u32) {
    // SAFETY: the game passes a handle.
    let leader = by_handle(unsafe { *leader });
    let follows = Deed::Follow(leader.map(key));
    if !was(&follows) && !(leader == Some(PLAYER) && has_joined_player()) {
        deed(follows);
    }
}

/// Stands for the function that gives the areas to whoever fights.
unsafe extern "win64" fn hold_position(
    _: Address,
    _: Address,
    hold: Address,
    preferred: Address,
    until_engaged: Address,
) {
    let [hold, preferred, until_engaged] = [hold, preferred, until_engaged].map(areas::area_of);
    deed(Deed::HoldPosition(HoldPosition { hold, preferred, until_engaged }));
}

/// What replaces functions of the game.
pub const STAND_INS: StandIns = &[
    (0x1_408a_0c10, hold_position as _),
    (0x1_40da_eda0, stop_moving as _),
    (0x1_40e3_bc40, set_movement as _),
    (0x1_40db_0f00, allow_warp as _),
    (0x1_40d8_1060, be_blocked as _),
    (0x1_40d8_12f0, land as _),
    (0x1_40d8_1530, land_in as _),
    (0x1_40da_c8e0, stop_flying as _),
    (0x1_40e3_6080, remember as _),
    (0x1_40e7_38c0, rest_idles as _),
    (0x1_40da_ea10, turn as _),
    (0x1_40d7_20c0, face as _),
    (0x1_40e3_bf50, reconsider as _),
    (0x1_40e1_c650, disarm as _),
    (0x1_4070_5010, nothing as _),
    (0x1_406a_2df0, count_search as _),
    (0x1_40d8_5160, warp as _),
    (0x1_40da_eec0, forget_way as _),
    (0x1_40e3_7870, stay_in as _),
    (0x1_40e2_b950, reconsider_combat as _),
    (0x1_40d5_ea30, join as _),
    (0x1_40e2_a2f0, follow as _),
];
