//! What the game asks of people and things.

use std::ffi::c_void;

use f4_ai::{
    life::Flight,
    packages::{
        places::Space,
        tree::whole::{Deed, Errand},
    },
};
use f4_core::random::Random;

use super::{RANDOM, StandIns, by_handle, number, objects_of, process, requests::vector, walking::motion};
use crate::{
    answers,
    events::{deed, did},
    memory::{Address, get, object, put, room, stop},
    scene::{ME, scene},
};

/// The virtual functions of people and things.
pub const OF_THINGS: &[(usize, *const c_void)] = &[
    (0x68, yes as _),
    (0x2d0, floats as _),
    (0x338, room_around as _),
    (0x460, model as _),
    (0x578, super::watching::end_movement as _),
    (0x600, is_dead as _),
    (0x638, heading as _),
    (0x648, super::doing::draw_weapon as _),
    (0x7c8, super::doing::get_up as _),
    (0x7f0, is_in_combat as _),
];
/// Those of how somebody moves.
pub const OF_MOVEMENT: &[(usize, *const c_void)] = &[
    (0x20, motion::angles as _),
    (0x28, motion::speed as _),
    (0x40, motion::turn as _),
    (0x48, motion::direction as _),
    (0x50, motion::speeds as _),
    (0xe0, motion::stop_distance as _),
    (0xf8, motion::is_sprinting as _),
    (0x118, super::walking::set_posture as _),
    (0x58, body_radius as _),
    (0x100, is_hovering as _),
    (0x120, posture as _),
];
/// Those of what things are made from.
pub const OF_BASES: &[(usize, *const c_void)] = &[(0x280, yes as _)];

macro_rules! facts {
    ($($name:ident: $type:ty = $facts:ident => $answer:expr;)*) => {$(
        unsafe extern "win64" fn $name(_: Address) -> $type {
            let $facts = &scene().facts;
            $answer
        }
    )*};
}
facts! {
    is_immobile: u32 = facts => facts.is_immobile.into();
    is_animated: bool = facts => facts.is_animated;
    is_passenger: bool = facts => facts.is_passenger;
    is_turning: bool = facts => facts.is_turning;
    looks_at_something: u32 = facts => facts.looks_at_something.into();
    command: u32 = facts => facts.has_command.into();
    body_radius: f32 = facts => facts.body_radius;
    hour: f32 = facts => facts.hour;
    day: u32 = facts => facts.day;
    seconds_since: f32 = facts => facts.seconds_since;
    is_fighting: bool = facts => facts.is_fighting;
    level: u32 = facts => facts.closeness.map_or(u32::MAX, |closeness| closeness as u32);
}

unsafe extern "win64" fn yes(_: Address) -> bool {
    true
}

unsafe extern "win64" fn no(_: Address) -> bool {
    false
}

unsafe extern "win64" fn floats(who: Address) -> bool {
    scene().things[number(who)].floats
}

unsafe extern "win64" fn room_around(who: Address) -> f32 {
    answers::room_around(&scene(), number(who))
}

/// Stands for `TESObjectREFR::Get3D`.
unsafe extern "win64" fn model(who: Address) -> Address {
    if number(who) != ME || scene().facts.has_model { who } else { 0 }
}

unsafe extern "win64" fn is_dead(who: Address, _: bool) -> bool {
    scene().things[number(who)].is_dead
}

unsafe extern "win64" fn heading(who: Address) -> f32 {
    scene().things[number(who)].angles.z
}

pub unsafe extern "win64" fn is_in_combat(who: Address) -> bool {
    answers::is_in_combat(&scene(), number(who))
}

unsafe extern "win64" fn is_moving(who: Address) -> bool {
    match number(who) {
        ME => scene().facts.is_moving,
        other => scene().things[other].speed > 0.0,
    }
}

unsafe extern "win64" fn is_hovering(movement: Address) -> bool {
    get::<u32>(movement, 8) >> 14 & 7 == Flight::Hovering as u32
}

/// Gets how somebody moves, which is a part of them.
unsafe extern "win64" fn posture(movement: Address) -> u32 {
    answers::posture(&scene(), number(movement - super::MOVEMENT)) as u32
}

unsafe extern "win64" fn has_time_to_search(_: Address) -> bool {
    answers::has_time_to_search(&scene())
}

unsafe extern "win64" fn may_search(_: Address) -> bool {
    did("may search", &[]);
    !super::ask_again("may search", 4)
}

unsafe extern "win64" fn mount(_: Address, rides: bool) -> bool {
    did("mount", &[f32::from(rides)]);
    super::ask_again("mount", 10)
}

unsafe extern "win64" fn remembered(_: Address) -> Address {
    scene().facts.remembered.map_or(0, |goal| {
        let place = object(0x10);
        put(place, 0, goal.to_array());
        place
    })
}

/// Stands for `AIProcess::CalculateMoveMode`.
unsafe extern "win64" fn movement_for(
    _: Address,
    _: Address,
    distance: f32,
    short: f32,
    long: f32,
    _: bool,
    only_travels: bool,
) -> u32 {
    let errand = if only_travels { Errand::Travel } else { Errand::Approach { distance, limits: [short, long] } };
    answers::movement_for(&scene(), errand).bits().into()
}

unsafe extern "win64" fn follows(who: Address, _: Address) -> bool {
    match number(who) {
        ME => scene().facts.follows_player,
        other => answers::follows_escort(&scene(), other),
    }
}

/// Everybody is in the same room or world.
unsafe extern "win64" fn is_in_same_space(_: Address, _: Address, _: bool) -> bool {
    true
}

/// Stands for `AIProcess::SetupSpecialIdle`.
unsafe extern "win64" fn play(_: Address, _: Address, action: u32, _: Address, _: bool, _: Address) -> bool {
    const STAND_AROUND: u32 = 0x35;
    if action == STAND_AROUND {
        deed(Deed::StandAround);
        return true;
    }
    stop(format_args!("somebody plays the idle {action:#x}"))
}

unsafe extern "win64" fn stop_idle(_: Address, _: Address, _: bool, _: bool) -> bool {
    deed(Deed::StopIdle);
    true
}

unsafe extern "win64" fn world_of(_: Address) -> Address {
    objects_of(scene().space.filter(|space| matches!(space, Space::World(_))))[1]
}

unsafe extern "win64" fn handle_of(thing: Address, found: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { found.write(super::handle(Some(number(thing)))) };
    found
}

unsafe extern "win64" fn make_handle(found: *mut u32, thing: Address) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { found.write(super::handle((thing != 0).then(|| number(thing)))) };
    found
}

unsafe extern "win64" fn is_there(handle: *const u32) -> bool {
    // SAFETY: the game passes a handle.
    by_handle(unsafe { *handle }).is_some()
}

/// Stands for `TESCondition::IsTrue` of a step.
unsafe extern "win64" fn holds(conditions: Address, _: Address) -> bool {
    crate::holds(crate::their_step(conditions))
}

unsafe extern "win64" fn between(least: f32, most: f32) -> f32 {
    RANDOM.with_borrow_mut(|random| random.between(least, most))
}

unsafe extern "win64" fn integer(least: i32, most: i32) -> i32 {
    RANDOM.with_borrow_mut(|random| random.integer_between(least, most))
}

unsafe extern "win64" fn unit() -> f32 {
    RANDOM.with_borrow_mut(Random::unit)
}

unsafe extern "win64" fn signed_unit() -> f32 {
    RANDOM.with_borrow_mut(Random::signed_unit)
}

unsafe extern "win64" fn water_height(_: Address, position: Address) -> f32 {
    answers::water_height(&scene(), vector(position))
}

/// Stands for `AIProcess::GetActorPackageThatIsRunning`, which is the only one here.
unsafe extern "win64" fn package(_: Address) -> Address {
    process() + super::PACKAGE_OF_PROCESS
}

/// Stands for `Actor::GetTraversalFlags`: they can walk and swim.
unsafe extern "win64" fn passes(_: Address) -> u8 {
    3
}

/// What replaces functions of the game.
pub const STAND_INS: StandIns = &[
    (0x1_4040_5e50, model as _),
    (0x1_40d7_1b70, passes as _),
    (0x1_403e_b220, is_in_same_space as _),
    (0x1_4000_a8a0, make_handle as _),
    (0x1_4002_29c0, make_handle as _),
    (0x1_40e3_5510, play as _),
    (0x1_40e3_58c0, stop_idle as _),
    (0x1_40e2_90b0, seconds_since as _),
    (0x1_40db_86e0, is_moving as _),
    (0x1_40d1_dae0, hour as _),
    (0x1_40d1_dbd0, day as _),
    (0x1_40da_75a0, is_immobile as _),
    (0x1_40d8_9e60, is_animated as _),
    (0x1_40e0_fe20, is_passenger as _),
    (0x1_40e4_5ec0, is_turning as _),
    (0x1_40e4_5df0, looks_at_something as _),
    (0x1_40e3_b0b0, command as _),
    (0x1_40db_8920, level as _),
    (0x1_406a_2db0, has_time_to_search as _),
    (0x1_406a_2e00, may_search as _),
    (0x1_406c_0d00, mount as _),
    (0x1_40e3_60b0, remembered as _),
    (0x1_40e3_bae0, movement_for as _),
    (0x1_40df_f2b0, is_fighting as _),
    (0x1_40da_6f10, follows as _),
    (0x1_4040_f290, world_of as _),
    (0x1_4041_1410, handle_of as _),
    (0x1_40d8_9690, handle_of as _),
    (0x1_4000_aef0, is_there as _),
    (0x1_4072_afe0, holds as _),
    (0x1_40e2_adf0, no as _),
    (0x1_403f_73d0, no as _),
    (0x1_41b1_2e50, between as _),
    (0x1_41b1_2de0, integer as _),
    (0x1_41b1_2ec0, unit as _),
    (0x1_41b1_2f30, signed_unit as _),
    (0x1_400f_ae30, water_height as _),
];

/// A table of things that are never asked for more.
#[expect(dead_code, reason = "the next procedures need it")]
fn nothing() -> Address {
    let nothing = room(0x40);
    let _: u32 = get(nothing, 0);
    nothing
}
