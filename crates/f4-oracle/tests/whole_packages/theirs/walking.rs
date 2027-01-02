//! What the game asks and does for those who follow, escort and wander.

use std::cell::{Cell, RefCell};

use f4_ai::{
    life::Movement,
    packages::tree::{
        live::Posture,
        walk::escort::Lead,
        whole::{Deed, Journey},
    },
};
use f4_navigation::PathPoint;

use super::{
    StandIns, ask_again, number, objects_of,
    requests::{self, read, vector, write_where},
    ways,
};
use crate::{
    answers,
    events::{Event, deed, did, note},
    memory::{Address, MANY, get, object, put, stop},
    scene::{ME, PLAYER, key, scene},
};

/// Where a way has its points, how many these are, and how large each is with its tangent.
const POINTS: usize = 0x90;
const POINT_COUNT: usize = 0xa0;
const POINT: usize = 0x48;
const TANGENT: usize = 0x38;
/// Where a way has these things here. The game has nothing else there.
const LENGTH: usize = 0xa8;
const IS_VALID: usize = 0xac;
/// Where a request says how wide a way has to be. Only those who measure ways ask for that.
const WIDTH: usize = 0xc0;

thread_local! {
    /// What was looked for, and not found yet: for each list of answers, the requests with the numbers of their ways.
    static SEARCHES: RefCell<Vec<(Address, Address, u32)>> = const { RefCell::new(Vec::new()) };
    /// Where the next way joins the one that they are on.
    static JOINS_AT: Cell<Option<f32>> = const { Cell::new(None) };
}

pub fn begin() {
    SEARCHES.take();
    JOINS_AT.set(None);
}

/// A `BSPathingSolution`.
fn solution(points: &[PathPoint]) -> Address {
    let (way, list) = (object(0xb0), object(points.len().max(1) * POINT));
    for (index, point) in points.iter().enumerate() {
        let at = list + index * POINT;
        write_where(at, f4_ai::packages::tree::walk::order::Where { position: point.position, space: scene().space });
        put(at, TANGENT, point.tangent.to_array());
    }
    put(way, 0, MANY);
    put(way, POINTS, list);
    put(way, POINT_COUNT, points.len() as u32);
    put(way, IS_VALID, true);
    way
}

/// Stands for `Actor::GetCurrentPathingSolution`.
unsafe extern "win64" fn current_solution(who: Address, found: *mut Address) {
    let way = if number(who) == ME { ways(|ways| ways.current) } else { 0 };
    let way = if way == 0 { 0 } else { solution(answers::points(&scene(), way)) };
    // SAFETY: the game passes room for a pointer.
    unsafe { found.write(way) };
}

/// Stands for `BSPathManager::BuildPath`.
unsafe extern "win64" fn look_for(_: Address, request: *const Address, answers: *const Address, _: bool) -> bool {
    // SAFETY: the game passes a request, and where the answer comes to.
    let (request, answers) = unsafe { (*request, *answers) };
    let journey = read(request);
    let way = requests::keep_search(request, &journey);
    SEARCHES.with_borrow_mut(|searches| searches.push((answers, request, way)));
    if get::<f32>(request, WIDTH) == 0.0 {
        note(Event::LooksFor(Box::new(journey), way));
    } else {
        let Journey { order, .. } = journey;
        let start = order.start.unwrap_or(scene().place_of(ME)).position;
        did("measure", &[start.x, start.y, order.goal.position.x, order.goal.position.y, order.radius]);
    }
    true
}

/// Stands for `BSActorPathingMessageQueue::TryPop`. Those who measure two ways get the answers in their order.
unsafe extern "win64" fn take_answer(answers: Address, message: Address) -> bool {
    let scene = scene();
    let found = SEARCHES.with_borrow_mut(|searches| {
        let is_ready = |way: u32| answers::search_result(&scene, way).is_some();
        let measures = |request: Address| get::<f32>(request, WIDTH) != 0.0;
        let its =
            |&(list, request, way): &(Address, Address, u32)| list == answers && (measures(request) || is_ready(way));
        let index = searches.iter().position(its).filter(|&index| is_ready(searches[index].2))?;
        Some(searches.remove(index))
    });
    let Some((_, request, way)) = found else { return false };
    let result = answers::search_result(&scene, way).flatten();
    put(request, 8, get::<u32>(request, 8) + 1);
    let solution = solution(result.unwrap_or_default());
    put(solution, IS_VALID, result.is_some());
    put(solution, LENGTH, answers::length(&scene, way));
    put(message, 0, usize::from(result.is_none()));
    put(message, 8, [request, solution]);
    true
}

unsafe extern "win64" fn is_valid(way: Address) -> bool {
    get(way, IS_VALID)
}

unsafe extern "win64" fn length(way: Address) -> f32 {
    get(way, LENGTH)
}

/// Stands for the function of a list that puts an answer back.
unsafe extern "win64" fn put_back(answers: Address, message: Address) -> bool {
    let request = get(message, 8);
    SEARCHES.with_borrow_mut(|searches| searches.insert(0, (answers, request, requests::number(request))));
    true
}

/// Stands for the destructor of a list of answers.
unsafe extern "win64" fn forget_answers(answers: Address, _: u32) {
    SEARCHES.with_borrow_mut(|searches| searches.retain(|&(list, ..)| list != answers));
}

/// Stands for `BSPathingSolution::SpliceStart`.
unsafe extern "win64" fn join_ways(_: Address, at: f32, _: Address, _: bool) {
    JOINS_AT.set(Some(at));
}

/// Stands for the function of a controller that takes a way with its request.
pub unsafe extern "win64" fn change_to(_: Address, way: *const Address, request: *const Address) {
    // SAFETY: the game passes both.
    let (way, request) = unsafe { (*way, *request) };
    let journey = read(request);
    let count = if way == 0 { 0 } else { get(way, POINT_COUNT) };
    let number = requests::go_on_with(request, &journey);
    note(Event::ChangesTo(Box::new(journey), count, JOINS_AT.take(), number));
}

/// Stands for the function of who follows a way that says where they will be.
pub unsafe extern "win64" fn after(
    _: Address,
    distance: f32,
    position: *mut [f32; 3],
    direction: *mut [f32; 3],
    _: *mut f32,
) -> bool {
    let Some((place, leads)) = answers::after(&scene(), ways(|ways| ways.current), distance) else { return false };
    // SAFETY: the game passes room for both.
    unsafe {
        position.write(place.to_array());
        direction.write(leads.to_array());
    }
    true
}

pub unsafe extern "win64" fn closest(
    _: Address,
    position: Address,
    mark: *mut f32,
    place: *mut [f32; 3],
    direction: *mut [f32; 3],
) -> bool {
    let found = answers::closest_on_way(&scene(), ways(|ways| ways.current), vector(position));
    let Some((found, leads)) = found else { return false };
    // SAFETY: as above.
    unsafe {
        mark.write(found);
        place.write([0.0; 3]);
        direction.write(leads.to_array());
    }
    true
}

pub unsafe extern "win64" fn follower_way(part: Address, found: *mut Address) {
    // SAFETY: the signatures are the same.
    unsafe { current_solution(super::thing(owner(part)), found) };
}

pub unsafe extern "win64" fn place_on_way(_: Address) -> f32 {
    answers::place_on_way(&scene(), ways(|ways| ways.current))
}

pub unsafe extern "win64" fn way_end(part: Address, end: *mut [f32; 3], radius: *mut f32) -> bool {
    let scene = scene();
    let found = match owner(part) {
        ME => answers::way_end(&scene, ways(|ways| ways.current)),
        _ => None,
    };
    let Some(place) = found else { return false };
    // SAFETY: the game passes room for both.
    unsafe {
        end.write(place.to_array());
        radius.write(1.0);
    }
    true
}

/// To whom a part of a controller belongs.
fn owner(part: Address) -> usize {
    get(part, super::watching::OWNER)
}

/// Stands for `ExtraDataList::GetFollowerExtraData`. Nobody else follows anybody.
unsafe extern "win64" fn others_of(_: Address) -> Address {
    0
}

/// Stands for `TESObjectCELL::SetWarnToLeave`.
unsafe extern "win64" fn stop_to_warn(_: Address, warns: bool) {
    if warns {
        stop(format_args!("others are told to leave"));
    }
    did("stop to warn", &[]);
}

unsafe extern "win64" fn tell_waits(_: Address) {
    deed(Deed::TellWaits(true));
}

unsafe extern "win64" fn tell_goes_on(_: Address) {
    deed(Deed::TellWaits(false));
}

/// Stands for the look whether somebody has to be put beside the player.
unsafe extern "win64" fn catch_up(state: Address, _: Address, leader: Address) {
    const WAY: usize = 0x28;
    if number(leader) == PLAYER {
        did("catch up", &[]);
        if ask_again("catch up", 8) {
            put(state, WAY, 0_usize);
        }
    }
}

/// Stands for the search through all groups that fight against somebody.
unsafe extern "win64" fn protect(_: Address, fights: Address, leader: Address) {
    let leader = number(leader);
    did("protect", &[leader as f32]);
    put(fights, 0x10, scene().is("protect", &[leader as u32], 3));
}

/// Stands for `Pathing::ComputeLowPathDistance`.
unsafe extern "win64" fn rough_distance(_: Address, start: Address, goal: Address, distance: *mut f32) -> bool {
    let found = answers::rough_distance(vector(start), vector(goal));
    // SAFETY: the game passes room for a number.
    unsafe { distance.write(found) };
    found > 0.0
}

unsafe extern "win64" fn no_functions(_: Address) {}

/// Stands for the constructor of what says which doors somebody can open.
unsafe extern "win64" fn new_locks(locks: Address, _: Address, _: bool) -> Address {
    thread_local!(static CLASS: Address = crate::memory::class("locks", &[(0, no_functions as _)]));
    put(locks, 0, CLASS.with(|&it| it));
    put(locks, 8, MANY);
    locks
}

unsafe extern "win64" fn nothing(_: Address) {}

unsafe extern "win64" fn find_words(_: Address, _: u32, _: u32, _: Address, target: Address) -> Address {
    let target = number(target);
    did("find words", &[target as f32]);
    if scene().is("find words", &[target as u32], 4) { object(0x40) } else { 0 }
}

unsafe extern "win64" fn must_end_idle(_: Address) -> bool {
    scene().facts.must_end_idle
}

unsafe extern "win64" fn lead(
    who: Address,
    _: Address,
    _: Address,
    _: Address,
    least: f32,
    most: f32,
    rides: bool,
    _: bool,
) {
    deed(Deed::Lead(key(number(who)), Lead { range: [least, most], rides }));
}

unsafe extern "win64" fn release(_: Address, who: Address) {
    deed(Deed::Release(key(number(who))));
}

unsafe extern "win64" fn no(_: Address, _: Address) -> bool {
    false
}

unsafe extern "win64" fn sees(_: Address, who: Address, _: u32) -> bool {
    answers::sees(&scene(), number(who))
}

unsafe extern "win64" fn had_time(_: Address) -> bool {
    answers::had_time(&scene())
}

unsafe extern "win64" fn warn_by_words() {}

unsafe extern "win64" fn may_warn(_: Address) -> bool {
    answers::may_warn(&scene())
}

unsafe extern "win64" fn warn(_: Address) {
    did("warn", &[]);
}

unsafe extern "win64" fn set_sprinting(_: Address, sprints: bool) {
    deed(Deed::Sprint(sprints));
}

/// Where the game has the action of waving.
const WAVE: usize = 0x1_45a0_51e8;

/// Stands for `BGSAnimationSystemUtils::RunActionOnActor`.
unsafe extern "win64" fn act(_: Address, action: Address, _: bool) -> bool {
    const TARGET: usize = 0x10;
    const ACTION: usize = 0x18;
    if get::<Address>(action, ACTION) != get::<Address>(WAVE, 0) {
        stop(format_args!("somebody does an action that is not known"));
    }
    deed(Deed::Wave(key(number(get(action, TARGET)))));
    true
}

/// Gets how somebody moves, which is a part of them.
pub unsafe extern "win64" fn set_posture(_: Address, posture: u32) {
    /// The postures in the order of their numbers.
    const POSTURES: [Posture; 9] = [
        Posture::Up,
        Posture::WantsToSit,
        Posture::WaitsToSit,
        Posture::Sitting,
        Posture::WantsToStand,
        Posture::WantsToSleep,
        Posture::WaitsToSleep,
        Posture::Sleeping,
        Posture::WantsToWake,
    ];
    deed(Deed::Pose(POSTURES[posture as usize]));
}

unsafe extern "win64" fn sneaks(who: Address) -> bool {
    number(who) == ME && scene().facts.is_sneaking
}

macro_rules! of_people {
    ($($name:ident: $type:ty = ($scene:ident, $number:ident) => $own:expr, $other:expr;)*) => {$(
        unsafe extern "win64" fn $name(who: Address) -> $type {
            let ($scene, $number) = (scene(), number(who));
            let _ = &$scene;
            if $number == ME { $own } else { $other }
        }
    )*};
}
of_people! {
    scale: f32 = (scene, number) => scene.facts.scale, 1.0;
    height: f32 = (scene, number) => 120.0, 120.0;
    path_radius: f32 = (scene, number) => scene.facts.path_radius, answers::room_around(&scene, number);
    swims_only: bool = (scene, number) => scene.facts.is_bound_to_water, false;
    swims: bool = (scene, number) => true, false;
    can_run: bool = (scene, number) => scene.facts.can_run, true;
    avoids_roads: bool = (scene, number) => scene.facts.avoids_roads, false;
    energy: u32 = (scene, number) => scene.facts.energy.into(), 50;
    is_stopping: bool = (scene, number) => scene.facts.is_stopping, false;
    radius: f32 = (scene, number) => scene.facts.body_radius, scene.things[number].radius;
    float_height: f32 = (scene, number) => scene.facts.float_height, 0.0;
    water: f32 = (scene, number) => f32::MIN, f32::MIN;
    is_in_air: bool = (scene, number) => false, false;
    acceleration: f32 = (scene, number) => scene.facts.acceleration, 1.0;
}

unsafe extern "win64" fn location(who: Address) -> Address {
    const POSITION: usize = 0xd0;
    who + POSITION
}

unsafe extern "win64" fn rotation(who: Address, angles: *mut [f32; 3]) {
    // SAFETY: the game passes room for them.
    unsafe { angles.write(scene().things[number(who)].angles.to_array()) };
}

unsafe extern "win64" fn is_indoors(_: Address) -> bool {
    objects_of(scene().space)[1] == 0
}

/// Fills in what the game has somewhere by itself.
pub fn prepare(game: &f4_oracle::game::Game) {
    // SAFETY: the game has a pointer to that action there.
    unsafe { *game.global::<usize>(WAVE) = crate::memory::room(0x80) };
}

/// How somebody moves, as numbers of the game.
pub mod motion {
    use super::{Address, ME, Movement, answers, get, scene};
    use f4_forms::movement::Speeds;

    fn of(movement: Address) -> usize {
        super::number(movement - super::super::MOVEMENT)
    }

    pub unsafe extern "win64" fn angles(movement: Address, angles: *mut [f32; 3]) {
        // SAFETY: the game passes room for them, here and below.
        unsafe { angles.write(scene().things[of(movement)].angles.to_array()) };
    }

    pub unsafe extern "win64" fn speed(movement: Address) -> f32 {
        answers::body(&scene(), of(movement)).motion.speed
    }

    pub unsafe extern "win64" fn turn(_: Address, turn: *mut [f32; 3]) {
        // SAFETY: as above.
        unsafe { turn.write([0.0; 3]) };
    }

    /// Which way they move, seen from the body: ahead.
    pub unsafe extern "win64" fn direction(_: Address, angles: *mut [f32; 3]) {
        // SAFETY: as above.
        unsafe { angles.write([0.0; 3]) };
    }

    pub unsafe extern "win64" fn speeds(movement: Address, speeds: *mut Speeds) -> bool {
        // SAFETY: as above.
        unsafe { speeds.write(answers::body(&scene(), of(movement)).speeds) };
        true
    }

    pub unsafe extern "win64" fn stop_distance(movement: Address, _: f32, distance: *mut f32) {
        let scene = scene();
        // SAFETY: as above.
        unsafe { distance.write(if of(movement) == ME { scene.facts.stop_distance } else { 0.0 }) };
    }

    pub unsafe extern "win64" fn is_sprinting(movement: Address) -> bool {
        get::<u32>(movement, 8) & u32::from(Movement::SPRINTS.bits()) != 0
    }
}

/// What replaces functions of the game.
pub const STAND_INS: StandIns = &[
    (0x1_40da_e910, current_solution as _),
    (0x1_424a_4ab0, look_for as _),
    (0x1_424a_4760, take_answer as _),
    (0x1_4249_ca00, is_valid as _),
    (0x1_4249_d2e0, length as _),
    (0x1_424a_4540, put_back as _),
    (0x1_4000_da30, forget_answers as _),
    (0x1_424a_0280, join_ways as _),
    (0x1_4008_91b0, others_of as _),
    (0x1_403b_55f0, stop_to_warn as _),
    (0x1_4043_5b30, tell_waits as _),
    (0x1_4043_5bf0, tell_goes_on as _),
    (0x1_406d_efc0, catch_up as _),
    (0x1_406d_fc10, protect as _),
    (0x1_4076_b7e0, rough_distance as _),
    (0x1_4077_9cf0, new_locks as _),
    (0x1_4077_9db0, nothing as _),
    (0x1_407f_a8e0, find_words as _),
    (0x1_40d7_1da0, must_end_idle as _),
    (0x1_40d8_1ad0, lead as _),
    (0x1_40e2_17d0, release as _),
    (0x1_40da_6eb0, no as _),
    (0x1_40da_a460, sees as _),
    (0x1_40db_8790, had_time as _),
    (0x1_40e2_aaa0, warn_by_words as _),
    (0x1_40eb_1d30, may_warn as _),
    (0x1_40eb_1d50, warn as _),
    (0x1_40f2_85a0, set_sprinting as _),
    (0x1_40f9_2190, act as _),
    (0x1_4002_43e0, sneaks as _),
    (0x1_403f_8540, scale as _),
    (0x1_40d8_66a0, height as _),
    (0x1_40d8_6500, path_radius as _),
    (0x1_40d7_19a0, swims_only as _),
    (0x1_40d7_19e0, swims as _),
    (0x1_40d7_2600, swims as _),
    (0x1_40d7_2380, can_run as _),
    (0x1_40d7_1b30, avoids_roads as _),
    (0x1_40d7_a580, energy as _),
    (0x1_40da_f820, is_stopping as _),
    (0x1_40d8_64d0, radius as _),
    (0x1_40d8_6820, float_height as _),
    (0x1_4041_0b80, water as _),
    (0x1_40da_8ad0, is_in_air as _),
    (0x1_40d8_7570, acceleration as _),
    (0x1_40d7_04e0, location as _),
    (0x1_40d7_0650, rotation as _),
    (0x1_4040_f230, is_indoors as _),
];
