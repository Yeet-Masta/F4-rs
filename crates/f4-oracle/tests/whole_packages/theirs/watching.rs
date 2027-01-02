//! What the game asks and does for those who guard, flee and fly.

use f4_ai::{
    life::{Flight, Movement},
    packages::{
        inputs::made,
        rules::flags::Speed,
        tree::{
            walk::order::Where,
            whole::{Deed, Warp},
        },
    },
};
use f4_forms::FormId;
use f4_world::time::Clock;

use super::{StandIns, areas, base, by_handle, number, number_of_extra, requests::vector, thing, walking};
use crate::{
    answers,
    events::{Event, deed, did, note},
    memory::{Address, class, get, object, put, stop},
    scene::{COUNT, FIRST_ID, ME, key, scene},
};

unsafe extern "win64" fn count_as_fleeing(_: Address, flees: bool) {
    deed(Deed::CountAsFleeing(flees));
}

unsafe extern "win64" fn is_overburdened(_: Address) -> bool {
    scene().facts.is_overburdened
}

/// The bits of movements that say nothing of the speed.
const OTHER_BITS: u16 = 0x3f;
/// Some of them, which nobody else has. They tell a movement that is as fast as the package says.
const AS_PACKAGE_SAYS: u16 = 0x36;

/// Without what is only for the tests.
pub fn speed_of(movement: u16) -> Movement {
    Movement::from_bits_retain(movement & !OTHER_BITS)
}

/// Stands for `ActorState::GetMoveModeForMaxSpeed`.
unsafe extern "win64" fn movement_for(_: Address, speed: u32) -> u16 {
    let speed = Speed::from_number(speed as u8).unwrap_or(Speed::Walk);
    Movement::default().with_speed(speed).bits() | AS_PACKAGE_SAYS
}

/// Stands for `ActorState::DoSetMoveMode`.
unsafe extern "win64" fn set_movement(_: Address, movement: u16) -> bool {
    deed(match speed_of(movement) {
        _ if movement & OTHER_BITS == AS_PACKAGE_SAYS => Deed::TakeSpeed,
        gait => Deed::SetGait(gait),
    });
    true
}

unsafe extern "win64" fn end_interruption(_: Address, _: bool) {
    deed(Deed::EndInterruption);
}

pub unsafe extern "win64" fn end_movement(_: Address, is_complete: bool) {
    assert!(is_complete);
    deed(Deed::EndMovement);
}

unsafe extern "win64" fn is_player_talking(_: Address) -> bool {
    answers::is_player_talking(&scene())
}

/// Stands for `AIProcess::ProcessGreet`, by which those who fly cry out.
unsafe extern "win64" fn greet(_: Address, _: Address, _: u32, _: u32, _: Address) {
    deed(Deed::ShoutInFlight);
}

unsafe extern "win64" fn door_timer(_: Address) -> f32 {
    DOOR_TIMER.get()
}

unsafe extern "win64" fn set_door_timer(_: Address, seconds: f32) {
    DOOR_TIMER.set(seconds);
}

thread_local! {
    static DOOR_TIMER: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
    /// The door that was asked for its other side.
    static DOOR: std::cell::Cell<Address> = const { std::cell::Cell::new(0) };
}

pub fn begin() {
    DOOR_TIMER.set(0.0);
}

pub fn seconds_until_door() -> f32 {
    DOOR_TIMER.get()
}

unsafe extern "win64" fn goes_straight(_: Address, _: Address, to: Address, _: f32) -> bool {
    answers::can_go_straight_to(&scene(), vector(to))
}

/// Each door is its own teleport here.
unsafe extern "win64" fn teleport(reference: Address) -> Address {
    if answers::doors(&scene()).contains(&number(reference)) { reference } else { 0 }
}

unsafe extern "win64" fn other_side(door: Address, _: Address) {
    DOOR.set(door);
}

unsafe extern "win64" fn can_create_path() -> bool {
    answers::can_get_behind(&scene(), number(DOOR.get()))
}

/// Stands for `Pathing::MakePathingLocation` with a door.
unsafe extern "win64" fn location_behind(_: Address, location: Address, _: Address) -> Address {
    super::requests::write_behind(location, number(DOOR.get()));
    location
}

/// Stands for the loop over all references around a position. Only doors are there.
unsafe extern "win64" fn each_reference(
    _: Address,
    _: Address,
    _: Address,
    _: f32,
    _: Address,
    _: f32,
    visit: unsafe extern "win64" fn(Address, Address) -> bool,
    about: Address,
) {
    for door in answers::doors(&scene()) {
        // SAFETY: the game gives a function with this signature, and what belongs to it.
        if unsafe { visit(thing(door), about) } {
            return;
        }
    }
}

unsafe extern "win64" fn lock_of(reference: Address) -> Address {
    let lock = object(0x20);
    // The key is never looked at, only whether the person has it.
    put(lock, 8, reference);
    put(lock, 0x10, u8::from(answers::is_locked(&scene(), number(reference))));
    lock
}

/// Stands for `TESObjectREFR::IsAnOwner`.
unsafe extern "win64" fn is_owner(what: Address, who: Address, _: bool, needs_owner: bool) -> bool {
    answers::may_use(&scene(), number(what), number(who), needs_owner)
}

unsafe extern "win64" fn has_objects(_: Address, what: Address, _: u32, _: u32, _: u32) -> bool {
    answers::has_key(&scene(), number(what))
}

unsafe extern "win64" fn can_move(who: Address) -> bool {
    answers::can_move(&scene(), number(who))
}

unsafe extern "win64" fn is_mounted(who: Address) -> bool {
    answers::is_mounted(&scene(), number(who))
}

unsafe extern "win64" fn body_radius(_: Address) -> f32 {
    scene().facts.body_radius
}

unsafe extern "win64" fn one(_: Address) -> f32 {
    1.0
}

/// Stands for `Actor::GetNormalizedSpeedFromMoveMode`.
unsafe extern "win64" fn pace(_: Address, _: bool, _: bool) -> f32 {
    scene().facts.pace
}

unsafe extern "win64" fn mover(_: Address) -> Address {
    let mover = object(0x10);
    put(mover, 8, thing(ME));
    mover
}

unsafe extern "win64" fn animate_speed(_: Address) {
    deed(Deed::AnimateSpeed);
}

unsafe extern "win64" fn can_fly(_: Address) -> bool {
    scene().facts.can_fly
}

unsafe extern "win64" fn is_busy(_: Address) -> bool {
    scene().facts.is_busy
}

unsafe extern "win64" fn begin_flight(_: Address, flight: u32) {
    super::set_flight(flight);
    deed(Deed::BeginFlight(Flight::from_number(flight as u8)));
}

unsafe extern "win64" fn set_flight(_: Address, flight: u32) -> bool {
    super::set_flight(flight);
    deed(Deed::SetFlight(Flight::from_number(flight as u8)));
    true
}

unsafe extern "win64" fn kill(who: Address) {
    deed(Deed::Kill(key(number(who))));
}

unsafe extern "win64" fn queue_position(_: Address, _: Address, _: Address, position: Address, heading: f32) {
    let place = Where { position: vector(position), space: scene().space };
    deed(Deed::Warp { place, heading: Some(heading), kind: Warp::Queued });
}

unsafe extern "win64" fn nothing() -> Address {
    0
}

unsafe extern "win64" fn flee(
    _: Address,
    from: Address,
    distance: f32,
    goal_radius: f32,
    avoided_radius: f32,
    is_quiet: bool,
    faces_danger: bool,
) {
    let from = FormId(get(from, 0x14));
    deed(Deed::Flee(made::Flight { from, distance, goal_radius, avoided_radius, is_quiet, faces_danger }));
}

unsafe extern "win64" fn holder(extra: Address, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { handle.write(super::handle(answers::holder(&scene(), number_of_extra(extra)))) };
    handle
}

unsafe extern "win64" fn guard_thing(extra: Address, _: Address) {
    deed(Deed::GuardThing(key(number_of_extra(extra))));
}

/// Stands for `AIProcess::SetTarget`.
unsafe extern "win64" fn take_target(_: Address, _: Address, handle: *const u32) {
    // SAFETY: the game passes a handle.
    deed(Deed::Target(by_handle(unsafe { *handle }).map(key)));
}

/// What somebody knows of one of the others.
fn knowledge(who: usize) -> Address {
    let knowledge = object(0x20);
    put(knowledge, 0x14, super::handle(Some(who)));
    knowledge
}

/// Goes through everybody whom the person knows, until the game wants no more.
unsafe extern "win64" fn each_suspect(_: Address, search: Address) {
    const VISIT: usize = 0x1_406a_23e0;
    for who in answers::known(&scene()) {
        let known = knowledge(who);
        // SAFETY: this is the function that the game calls for each, with this signature.
        let goes_on = unsafe {
            let visit: unsafe extern "win64" fn(Address, u32, *const Address) -> u32 = std::mem::transmute(VISIT);
            visit(search, 0, &raw const known)
        };
        if goes_on == 0 {
            return;
        }
    }
}

/// A `DetectionState`.
fn state_of(who: usize) -> Address {
    let scene = scene();
    did("notice", &[who as f32]);
    let Some(awareness) = answers::awareness(&scene, who) else { return 0 };
    let state = object(0x60);
    // What saves have for a time is how far it is from the beginning, if the clock is there.
    put(state, 0x44, awareness.noticed_at.saved(Clock::default()));
    put(state, 0x4c, [awareness.levels.sight, awareness.levels.sound]);
    put(state, 0x50, u32::from(awareness.unobstructed) << 3 | u32::from(awareness.in_sight) << 2);
    state
}

unsafe extern "win64" fn look_at_known(knowledge: Address, _: u32) -> Address {
    by_handle(get(knowledge, 0x14)).map_or(0, state_of)
}

unsafe extern "win64" fn look_at_person(_: Address, who: Address, _: u32) -> Address {
    state_of(number(who))
}

unsafe extern "win64" fn is_owned(what: Address) -> bool {
    answers::is_owned(&scene(), number(what))
}

/// Stands for `Actor::GetShouldAttackActor`, which is asked for two reasons.
unsafe extern "win64" fn would_attack(_: Address, who: Address, was_attacked: i8) -> bool {
    match was_attacked {
        1 => answers::would_fight_back(&scene(), number(who)),
        _ => answers::would_attack(&scene(), number(who)),
    }
}

unsafe extern "win64" fn suspects_player(_: Address) -> bool {
    scene().facts.suspects_player
}

unsafe extern "win64" fn suspect_player(_: Address, suspects: bool) {
    deed(Deed::SuspectPlayer(suspects));
}

unsafe extern "win64" fn has_keyword(keywords: Address, _: Address) -> bool {
    const KEYWORDS: usize = 0x50;
    let who = (0..COUNT).find(|&number| [thing(number), base(number)].contains(&(keywords - KEYWORDS)));
    who.is_some_and(|who| answers::has_keyword(&scene(), who))
}

unsafe extern "win64" fn faction_rank(who: Address, _: Address, _: bool) -> i32 {
    answers::faction_rank(&scene(), number(who)).unwrap_or(-2)
}

unsafe extern "win64" fn linked(thing: Address, _: Address) -> Address {
    answers::linked(&scene(), number(thing)).map_or(0, super::thing)
}

/// Stands for `BGSEncounter`'s function that lets a guard warn somebody.
unsafe extern "win64" fn warn(
    _: Address,
    person: *const u32,
    guarded: Address,
    about: *const u32,
    suspects: Address,
    from: Address,
    warned: Address,
    attacked: Address,
) {
    // SAFETY: the game passes two handles.
    let [person, about] = unsafe { [by_handle(*person), by_handle(*about)] };
    let areas = [guarded, from, warned, attacked].map(areas::area_of);
    note(Event::Warns(person, about, suspects != 0, Box::new(areas)));
}

unsafe extern "win64" fn watch(_: Address, person: Address, while_in: Address, until_in: Address) {
    let [while_in, until_in] = [while_in, until_in].map(|area| f32::from(u8::from(area != 0)));
    did("watch", &[number(person) as f32, while_in, until_in]);
}

/// Where a controller and its parts have the number of whom they belong to.
pub const OWNER: usize = 0x18;

/// Stands for `MovementControllerNPC`, which has all that moves somebody.
pub fn controller(owner: usize) -> Address {
    thread_local! {
        static CLASS: Address = class("a controller", &[(0x18, part_of_movement as _)]);
    }
    let controller = object(0x20);
    put(controller, 0, CLASS.with(|&it| it));
    put(controller, 8, crate::memory::MANY);
    put(controller, OWNER, owner);
    controller
}

unsafe extern "win64" fn part_of_movement(controller: Address, name: Address) -> Address {
    const WAYS: usize = 0x1_4659_4838;
    const FOLLOWING: usize = 0x1_4659_48e0;
    const GOALS: usize = 0x1_4659_4830;
    thread_local! {
        static FOLLOWER: Address = class("who follows a way", &[
            (0x18, walking::place_on_way as _), (0x38, walking::follower_way as _), (0x40, walking::way_end as _),
            (0x48, way_left as _), (0x70, walking::after as _), (0x80, walking::closest as _), (0x90, way_left as _),
        ]);
        static GOAL: Address = class("who takes ways", &[(0x18, walking::change_to as _)]);
    }
    let class = match name {
        WAYS => return super::requests::arbiter(),
        FOLLOWING => FOLLOWER.with(|&it| it),
        GOALS => GOAL.with(|&it| it),
        _ => stop(format_args!("the game asks for the part {name:#x} of a controller")),
    };
    let part = object(0x20);
    put(part, 0, class);
    put(part, OWNER, get::<usize>(controller, OWNER));
    part
}

unsafe extern "win64" fn way_left(part: Address, left: *mut f32) -> bool {
    let way = if get::<usize>(part, OWNER) == ME { super::ways(|ways| ways.current) } else { 0 };
    let Some(length) = answers::way_left(&scene(), way) else { return false };
    // SAFETY: the game passes room for a number.
    unsafe { left.write(length) };
    true
}

/// Gives the form of somebody by the number that it has in saves.
unsafe extern "win64" fn form_by_number(id: u32) -> Address {
    let number = id.wrapping_sub(FIRST_ID) as usize;
    if number < COUNT { thing(number) } else { 0 }
}

/// What replaces functions of the game.
pub const STAND_INS: StandIns = &[
    (0x1_40e7_3bd0, count_as_fleeing as _),
    (0x1_40d8_7240, is_overburdened as _),
    (0x1_40e2_2e60, movement_for as _),
    (0x1_40e2_2fe0, set_movement as _),
    (0x1_40d8_92e0, end_interruption as _),
    (0x1_4042_ef20, end_movement as _),
    (0x1_40eb_2e80, is_player_talking as _),
    (0x1_40e3_a4d0, greet as _),
    (0x1_40e2_a1d0, door_timer as _),
    (0x1_40e2_a1e0, set_door_timer as _),
    (0x1_410b_4a90, goes_straight as _),
    (0x1_4076_88e0, location_behind as _),
    (0x1_4047_fc20, teleport as _),
    (0x1_400e_0160, other_side as _),
    (0x1_4248_ddb0, can_create_path as _),
    (0x1_4011_25e0, each_reference as _),
    (0x1_4047_fee0, lock_of as _),
    (0x1_4047_f770, is_owner as _),
    (0x1_40d9_0410, has_objects as _),
    (0x1_40df_f280, super::asking::is_in_combat as _),
    (0x1_40d8_9c60, can_move as _),
    (0x1_4002_4370, is_mounted as _),
    (0x1_40dc_36b0, body_radius as _),
    (0x1_40d8_75d0, one as _),
    (0x1_40d8_75a0, one as _),
    (0x1_40d8_72f0, pace as _),
    (0x1_40da_dfb0, mover as _),
    (0x1_406e_63c0, animate_speed as _),
    (0x1_40d7_1c70, can_fly as _),
    (0x1_40e0_0e60, is_busy as _),
    (0x1_40da_c770, begin_flight as _),
    (0x1_40db_8230, set_flight as _),
    (0x1_40d7_8330, kill as _),
    (0x1_4040_c060, nothing as _),
    (0x1_4040_d170, nothing as _),
    (0x1_40d5_b990, queue_position as _),
    (0x1_40d9_5a50, flee as _),
    (0x1_4008_b660, holder as _),
    (0x1_4009_75b0, guard_thing as _),
    (0x1_40e2_a2a0, take_target as _),
    (0x1_406e_3240, each_suspect as _),
    (0x1_40f5_d620, look_at_known as _),
    (0x1_40da_a340, look_at_person as _),
    (0x1_4047_f0b0, is_owned as _),
    (0x1_40d9_06e0, would_attack as _),
    (0x1_40e7_60b0, suspects_player as _),
    (0x1_40e7_60d0, suspect_player as _),
    (0x1_403f_6db0, has_keyword as _),
    (0x1_40da_3a30, faction_rank as _),
    (0x1_4048_1000, linked as _),
    (0x1_40d8_06e0, warn as _),
    (0x1_40d8_1990, watch as _),
    (0x1_4015_2c90, form_by_number as _),
];
