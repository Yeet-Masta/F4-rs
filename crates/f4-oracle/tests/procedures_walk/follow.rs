//! People who follow others.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_ai::{
    life::Movement,
    packages::{
        places::Area,
        tree::{
            Outcome, Turn,
            walk::{
                follow::{
                    Companion, Ends, Follow, FollowSettings, Follower, InWater, Inputs, Leader, LeadingPerson, Next,
                    Scene, SearchKey, distance,
                },
                order::{Order, WayKey, Where},
                warp::Patience,
            },
        },
    },
};
use f4_core::random::Random;
use f4_forms::movement::Speeds;
use f4_navigation::{Footing, Path, PathPoint, follow::track::Mark};
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::{
    HOLDERS, escort,
    events::{self, asked, did},
    handle, handle_of, key, made_up_world,
    memory::{Address, get, object, put},
    package::{self, People, Theirs},
    patrol,
    people::{self, Person},
    places, thing, walks_as_us,
    wander::{any_area, any_on_way, any_position},
    ways::{self, Us, Ways},
};

/// What replaces functions of the game here.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_40e2_a2a0, set_target as _),
    (0x1_40e2_a2f0, set_leader as _),
    (0x1_40e3_6080, remember as _),
    (0x1_40d5_ea30, join as _),
    (0x1_406d_fc10, protect as _),
    (0x1_40e4_5250, look_at as _),
    (0x1_40da_a340, detect as _),
    (0x1_40da_a460, sees as _),
    (0x1_4040_f6f0, distance_squared as _),
    (0x1_40da_6eb0, leads as _),
    (0x1_4008_91b0, others_of as _),
    (0x1_403b_55f0, stop_to_warn as _),
    (0x1_40db_8790, had_time as _),
    (0x1_406d_efc0, catch_up as _),
    (0x1_40e2_2fe0, set_gait as _),
    (0x1_40f2_85a0, set_sprinting as _),
    (0x1_40eb_1d30, may_warn as _),
    (0x1_407f_a8e0, find_words as _),
    (0x1_40e3_b300, no as _),
    (0x1_40e2_aaa0, warn as _),
    (0x1_40eb_1d50, no_warning_for_now as _),
    (0x1_41b1_2de0, integer as _),
    (0x1_424a_4ab0, prepare as _),
    (0x1_424a_4760, take_answer as _),
    (0x1_4249_ca00, is_valid as _),
    (0x1_424a_0280, join_ways as _),
];

/// Where a way has a flag here that says whether it leads anywhere.
pub const IS_VALID: usize = 0xac;

thread_local! {
    /// The time for warnings has come, and whether a way was tried for long enough.
    static FLAGS: Cell<[bool; 2]> = const { Cell::new([false; 2]) };
    /// The points of the way that is made ready.
    static NEXT: RefCell<Vec<PathPoint>> = const { RefCell::new(Vec::new()) };
    /// The request for that.
    static PREPARED: Cell<Address> = const { Cell::new(0) };
}

fn yes_or_no(what: &str, numbers: impl IntoIterator<Item = f32>, one_in: u32) -> bool {
    asked(what, numbers).below(one_in) != 0
}

/// How the closest place on a way is answered: its mark and its direction.
fn closest_place(position: Vec3, count: usize) -> Option<(Mark, Vec3)> {
    let mut random = asked("closest", position.to_array());
    let mark = if random.below(3) == 0 { count as f32 - 1.0 } else { random.between(0.0, count as f32 - 1.0) };
    let direction = any_position(&mut random, 1.0).normalize();
    (random.below(5) != 0).then_some((mark, direction))
}

fn place_after(distance: f32) -> (Vec3, Vec3) {
    let mut random = asked("after", [distance]);
    let position = any_position(&mut random, 500.0);
    (position, if random.below(4) == 0 { Vec3::ZERO } else { any_position(&mut random, 50.0) })
}

unsafe extern "win64" fn set_target(_: Address, _: Address, target: *const u32) {
    // SAFETY: the game passes a handle.
    did("target", [unsafe { *target } as f32]);
}

/// Two of the three procedures note their leader twice when they begin. Ours does not, as it makes no difference.
unsafe extern "win64" fn set_leader(_: Address, leader: *const u32) {
    // SAFETY: as above.
    let leader = unsafe { *leader };
    if leader != 0 && !events::was("leader") {
        did("leader", [leader as f32]);
    } else if leader == 0 && IS_STOPPING.get() {
        did("no leader", []);
    }
}

unsafe extern "win64" fn remember(_: Address, position: Address) {
    did("remember", places::vector(position).to_array());
}

unsafe extern "win64" fn join(_: Address, leader: *const u32, _: *const u32, distance: f32) {
    // SAFETY: as above.
    did("join", [unsafe { *leader } as f32, distance]);
}

/// Stands for the search through all groups that fight against somebody.
unsafe extern "win64" fn protect(_: Address, fights: Address, leader: Address) {
    put(fights, 0x10, !yes_or_no("protect", [handle_of(leader) as f32], 3));
}

/// Stands for `AIProcess::SetActionHeadTrackTarget`.
unsafe extern "win64" fn look_at(_: Address, _: Address, target: Address) {
    did("look at", [handle_of(target) as f32]);
}

/// Stands for `Actor::RequestDetectionState`.
unsafe extern "win64" fn detect(_: Address, target: Address, _: u32) -> Address {
    let Some(sees) = detection(handle_of(target)) else { return 0 };
    let state = object(0x60);
    put(state, 0x50, if sees { !0_u32 } else { !4 });
    state
}

fn detection(target: u32) -> Option<bool> {
    [None, Some(true), Some(false)][asked("detect", [target as f32]).below(3) as usize]
}

unsafe extern "win64" fn sees(_: Address, target: Address, _: u32) -> bool {
    yes_or_no("sees", [handle_of(target) as f32], 3)
}

unsafe extern "win64" fn distance_squared(one: Address, other: Address, _: bool, _: bool, _: bool) -> f32 {
    if other == 0 {
        return f32::MAX;
    }
    distance_between(&people::get_person(one), &people::get_person(other)).unwrap_or(f32::MAX)
}

fn distance_between(one: &Person, other: &Person) -> Option<f32> {
    (one.space == other.space).then(|| one.position.distance_squared(other.position))
}

unsafe extern "win64" fn leads(leader: Address, _: Address) -> bool {
    people::get_person(leader).leads
}

/// Stands for `ExtraDataList::GetFollowerExtraData`. Only the leader has any.
unsafe extern "win64" fn others_of(extra: Address) -> Address {
    if handle_of(extra) != LEADER {
        return 0;
    }
    OTHERS.with_borrow(|others| {
        let (data, list) = (object(0x30), object(others.len() * 8 + 8));
        for (index, &(other, wanted)) in others.iter().enumerate() {
            put(list, index * 8, other);
            put(list, index * 8 + 4, wanted);
        }
        put(data, 0x18, list);
        put(data, 0x28, others.len() as u32);
        data
    })
}

/// Stands for `TESObjectCELL::SetWarnToLeave`.
unsafe extern "win64" fn stop_to_warn(_: Address, warns: bool) {
    assert!(!warns);
    did("stop to warn", []);
}

unsafe extern "win64" fn had_time(_: Address) -> bool {
    FLAGS.get()[1]
}

/// Stands for the look whether somebody has to be put beside the player, if it is the player. That is another test.
unsafe extern "win64" fn catch_up(state: Address, _: Address, leader: Address) {
    if handle_of(leader) == LEADER && IS_PLAYER.get() && !yes_or_no("catch up", [], 8) {
        put(state, 0x28, 0_usize);
    }
}

unsafe extern "win64" fn set_gait(state: Address, movement: u16) {
    did("gait", [f32::from(movement)]);
    let all: u32 = get(state, 8);
    put(state, 8, all & !0x3fff | u32::from(movement));
}

unsafe extern "win64" fn set_sprinting(_: Address, sprints: bool) {
    did("sprint", [f32::from(sprints)]);
}

unsafe extern "win64" fn may_warn(_: Address) -> bool {
    FLAGS.get()[0]
}

unsafe extern "win64" fn find_words(_: Address, _: u32, _: u32, _: Address, target: Address) -> Address {
    if yes_or_no("find words", [handle_of(target) as f32], 4) { object(0x40) } else { 0 }
}

unsafe extern "win64" fn no(_: Address) -> bool {
    false
}

unsafe extern "win64" fn no_warning_for_now(_: Address) {
    did("warn", []);
}

unsafe extern "win64" fn warn() {}

unsafe extern "win64" fn integer(least: i32, most: i32) -> i32 {
    ways::RANDOM.with_borrow_mut(|random| random.integer_between(least, most))
}

/// Stands for `BSPathManager::BuildPath`.
unsafe extern "win64" fn prepare(_: Address, request: *const Address, _: Address, _: bool) -> bool {
    // SAFETY: the game passes a request.
    let request = unsafe { *request };
    if escort::IS_MEASURING.get() {
        escort::measure(request);
        return true;
    }
    if patrol::IS_RUNNING.get() {
        patrol::prepare(request);
        return true;
    }
    did("prepare", ways::numbers(&ways::read(request)));
    PREPARED.set(request);
    true
}

/// Whether there is an answer to a search, and the way, if there is one.
fn answer() -> Option<bool> {
    [None, Some(true), Some(true), Some(false)][asked("answer", []).below(4) as usize]
}

/// Stands for `BSActorPathingMessageQueue::TryPop`.
unsafe extern "win64" fn take_answer(_: Address, message: Address) -> bool {
    if escort::IS_MEASURING.get() {
        return escort::take_measured(message);
    }
    if patrol::IS_RUNNING.get() {
        return patrol::take_answer(message);
    }
    let Some(is_valid) = answer() else { return false };
    let request = PREPARED.get();
    put(request, 8, get::<u32>(request, 8) + 1);
    let way = NEXT.with_borrow(|points| places::way(points, 0));
    put(way, 0, 0x1000_u32);
    put(way, IS_VALID, is_valid);
    put(message, 8, [request, way]);
    true
}

unsafe extern "win64" fn is_valid(way: Address) -> bool {
    get(way, IS_VALID)
}

/// Stands for `BSPathingSolution::SpliceStart`.
unsafe extern "win64" fn join_ways(_: Address, at: f32, _: Address, _: bool) {
    did("join ways", [at]);
}

/// Stands for the function of who follows a way that says where they will be.
pub unsafe extern "win64" fn after(
    _: Address,
    distance: f32,
    position: *mut [f32; 3],
    direction: *mut [f32; 3],
    _: *mut f32,
) -> bool {
    let (place, leads) = place_after(distance);
    // SAFETY: the game passes room for both.
    unsafe {
        position.write(place.to_array());
        direction.write(leads.to_array());
    }
    true
}

pub unsafe extern "win64" fn closest(
    part: Address,
    position: Address,
    mark: *mut f32,
    place: *mut [f32; 3],
    direction: *mut [f32; 3],
) -> bool {
    let way = people::get_person(people::owner(part)).way;
    let count: u32 = get(way, 0xa0);
    let Some((found, leads)) = closest_place(places::vector(position), count as usize) else { return false };
    // SAFETY: as above.
    unsafe {
        mark.write(found);
        place.write([0.0; 3]);
        direction.write(leads.to_array());
    }
    true
}

const FOLLOWER: u32 = 1;
const LEADER: u32 = 2;

thread_local! {
    static IS_PLAYER: Cell<bool> = const { Cell::new(false) };
    /// The handles of all who follow the leader, and how far they want to be from them.
    static OTHERS: RefCell<Vec<(u32, f32)>> = const { RefCell::new(Vec::new()) };
    /// Whether they are told to stop.
    pub static IS_STOPPING: Cell<bool> = const { Cell::new(false) };
}

/// Our side of somebody who follows.
pub struct Ours<'a> {
    pub us: &'a mut Us,
    pub people: &'a [Person],
    pub points: &'a [PathPoint],
    pub next: &'a [PathPoint],
    pub gait: Movement,
}

walks_as_us!(Ours<'_>);

impl Ours<'_> {
    fn person(&self, key: ReferenceKey) -> Option<&Person> {
        self.people.get((handle(Some(key)) as usize).wrapping_sub(1))
    }

    fn own(&self) -> &Person {
        &self.people[0]
    }

    fn behind_others(&self) -> f32 {
        let leader = &self.people[LEADER as usize - 1];
        if leader.is_thing {
            return 0.0;
        }
        let other = |&(other, wanted): &(u32, f32)| {
            let person = self.person(key(other)).filter(|person| !person.is_gone)?;
            let distance_squared = person.position.distance_squared(leader.position);
            Some(distance::Other { person: key(other), distance_squared, wanted, radius: person.radius })
        };
        let others = OTHERS.with_borrow(|others| others.iter().filter_map(other).collect());
        distance::behind_others(others, key(FOLLOWER), &FollowSettings::default())
    }
}

fn place_of(person: &Person) -> Where {
    Where { position: person.position, space: places::space(person.space) }
}

fn movement_of(person: &Person) -> Movement {
    Movement::from_bits_retain(person.movement)
}

impl Companion for Ours<'_> {
    fn leader(&self, leader: ReferenceKey) -> Option<Leader> {
        let person = self.person(leader)?;
        Some(Leader {
            place: place_of(person),
            room: person.room,
            distance_squared: distance_between(self.own(), person),
            is_disabled: person.is_disabled,
            is_deleted: person.is_deleted,
            is_carried: person.is_carried,
            is_dead: person.is_dead,
            is_unwelcome: person.cell_is_private && person.space == self.own().space,
            person: (!person.is_thing).then(|| LeadingPerson {
                mover: leader,
                body: person.body(),
                is_moving: person.is_moving,
                movement: movement_of(person),
                sneaks: person.sneaks,
                scale: person.scale,
                rides: false,
                height: person.height,
                is_player: IS_PLAYER.get(),
                is_sprinting: person.is_sprinting,
                is_swimming: movement_of(person).contains(Movement::SWIMS),
                is_under_water: person.is_under_water,
                water: person.water,
                leads_follower: person.leads,
                way_end: person.way_end,
            }),
        })
    }

    fn follower(&self) -> Follower {
        let person = self.own();
        Follower {
            place: place_of(person),
            body: person.body(),
            room: person.room,
            path_radius: person.path_radius,
            scale: person.scale,
            is_on_furniture: person.is_sitting,
            is_moving: person.is_moving,
            is_stopping: person.is_stopping,
            movement: self.gait,
            can_run: person.can_run,
            acceleration: person.acceleration,
            stop_distance: person.stop_distance,
            water: if person.swims_only {
                InWater::Always
            } else if person.swims {
                InWater::Sometimes
            } else {
                InWater::Never
            },
            behind_others: self.behind_others(),
        }
    }

    fn order_mut(&mut self) -> Option<&mut Order> {
        self.us.current().map(|(order, _)| order)
    }

    fn had_time(&self) -> bool {
        FLAGS.get()[1]
    }

    fn set_leader(&mut self, leader: Option<ReferenceKey>) {
        match leader {
            Some(leader) => did("leader", [handle(Some(leader)) as f32]),
            None => did("no leader", []),
        }
    }

    fn set_target(&mut self, target: ReferenceKey) {
        did("target", [handle(Some(target)) as f32]);
    }

    fn remember(&mut self, position: Vec3) {
        did("remember", position.to_array());
    }

    fn join(&mut self, leader: ReferenceKey, distance: f32) {
        did("join", [handle(Some(leader)) as f32, distance]);
    }

    fn protect(&mut self, leader: ReferenceKey) -> bool {
        !yes_or_no("protect", [handle(Some(leader)) as f32], 3)
    }

    fn look_at(&mut self, target: ReferenceKey) {
        did("look at", [handle(Some(target)) as f32]);
    }

    fn detects(&mut self, target: ReferenceKey) -> Option<bool> {
        detection(handle(Some(target)))
    }

    fn sees(&mut self, target: ReferenceKey) -> bool {
        yes_or_no("sees", [handle(Some(target)) as f32], 3)
    }

    fn prepare(&mut self, order: &Order) -> SearchKey {
        did("prepare", ways::numbers(order));
        SearchKey(0)
    }

    fn prepared(&mut self, _: SearchKey) -> Option<Option<Path>> {
        answer().map(|is_valid| is_valid.then(|| Path { points: self.next.to_vec(), ..Path::default() }))
    }

    fn change_to(&mut self, next: Next) -> WayKey {
        if let Some(mark) = next.joins_at {
            did("join ways", [mark]);
        }
        let count = next.path.map_or(0, |path| path.points.len());
        did("change", ways::numbers(&next.order).into_iter().chain([count as f32]));
        self.us.add(next.order)
    }

    fn closest_on_way(&self, position: Vec3) -> Option<(Mark, Vec3)> {
        closest_place(position, self.points.len())
    }

    fn place_on_way(&self) -> Mark {
        self.own().way_place
    }

    fn way_left(&self) -> Option<f32> {
        let left = self.own().way_left;
        (left >= 0.0).then_some(left)
    }

    fn way_end(&self) -> Option<Vec3> {
        self.own().way_end
    }

    fn way_pace(&self) -> f32 {
        let current = self.us.orders.get((self.us.ways.current as usize).wrapping_sub(1));
        current.and_then(|&(_, pace)| pace).unwrap_or(0.0)
    }

    fn points(&self) -> &[PathPoint] {
        self.points
    }

    fn after(&self, distance: f32) -> Option<(Vec3, Vec3)> {
        Some(place_after(distance))
    }

    fn set_pace(&mut self, pace: f32) {
        if let Some((_, current)) = self.us.current() {
            *current = Some(pace);
        }
    }

    fn set_sprinting(&mut self, sprints: bool) {
        did("sprint", [f32::from(sprints)]);
    }

    fn set_gait(&mut self, gait: Movement) {
        did("gait", [f32::from(gait.bits())]);
        self.gait = gait;
    }

    fn may_warn(&self) -> bool {
        FLAGS.get()[0]
    }

    fn finds_warning(&mut self, leader: ReferenceKey) -> bool {
        yes_or_no("find words", [handle(Some(leader)) as f32], 4)
    }

    fn warn(&mut self) {
        did("warn", []);
    }

    fn stop_to_warn(&mut self) {
        did("stop to warn", []);
    }

    fn catch_up(&mut self, _: &mut Patience) -> bool {
        !yes_or_no("catch up", [], 8)
    }
}

fn any_speeds(random: &mut Random) -> Speeds {
    let mut speeds = Speeds::default();
    for (axis, speeds) in speeds.iter_mut().enumerate() {
        let most = if axis < 4 { 600.0 } else { 8.0 };
        speeds.fill_with(|| random.between(1.0, most));
        speeds.sort_by(f32::total_cmp);
    }
    speeds
}

/// What stays as it is for somebody.
fn any_person(random: &mut Random) -> Person {
    let swims_only = random.below(15) == 0;
    Person {
        speeds: any_speeds(random),
        can_run: random.below(5) != 0,
        scale: random.between(0.8, 1.3),
        height: random.between(60.0, 140.0),
        room: random.between(10.0, 60.0),
        path_radius: random.between(10.0, 60.0),
        acceleration: random.between(0.1, 2.0),
        swims: swims_only || random.below(8) != 0,
        swims_only,
        space: -3,
        ..Person::default()
    }
}

/// Changes what changes from frame to frame.
fn change(person: &mut Person, random: &mut Random) {
    person.position += any_position(random, 120.0);
    person.angles.z = random.signed_angle();
    person.direction = if random.below(2) == 0 { 0.0 } else { random.between(-3.0, 3.0) };
    person.turn.z = if random.below(3) == 0 { 0.0 } else { random.between(-2.0, 2.0) };
    if random.below(3) == 0 {
        person.speed = [0.0, 0.0, 100.0, random.between(0.0, 600.0)][random.below(4) as usize];
    }
    person.is_moving = if random.below(4) == 0 { random.below(2) == 0 } else { person.speed > 0.0 };
    person.is_stopping = random.below(5) == 0;
    person.is_sprinting = random.below(5) == 0;
    person.sneaks = random.below(5) == 0;
    person.stop_distance = random.between(0.0, 200.0);
    person.water = (random.below(2) == 0).then(|| person.position.z + random.between(-50.0, 190.0));
    person.is_under_water = random.below(9) == 0;
    let swims = if random.below(9) == 0 { Movement::SWIMS.bits() } else { 0 };
    person.movement = swims | if random.below(2) == 0 { Movement::WALKS.bits() } else { Movement::RUNS.bits() };
}

/// Changes everybody: the follower, the leader, and the others who follow that one.
fn change_all(people: &mut [Person; 5], leader_walks_freely: bool, random: &mut Random) {
    for person in &mut *people {
        change(person, random);
        person.radius = random.between(10.0, 60.0);
    }
    let [follower, leader, others @ ..] = people;
    for other in others {
        other.is_gone = random.below(6) == 0;
    }
    OTHERS.set(any_others(random));
    if random.below(4) == 0 {
        follower.position = leader.position + any_position(random, 250.0);
    }
    leader.space = if random.below(40) == 0 { 5 } else { -3 };
    leader.is_dead = random.below(200) == 0;
    leader.is_disabled = random.below(200) == 0;
    leader.is_deleted = random.below(200) == 0;
    leader.is_carried = random.below(2) == 0;
    leader.way_end = (!leader_walks_freely).then(|| any_position(random, 500.0));
    follower.is_sitting = random.below(40) == 0;
    follower.way_left = if random.below(5) == 0 { -1.0 } else { random.between(0.0, 900.0) };
}

fn any_points(random: &mut Random) -> Vec<PathPoint> {
    (0..random.below(5) + 2)
        .map(|_| PathPoint {
            footing: Footing::Unknown,
            position: any_position(random, 500.0),
            tangent: if random.below(4) == 0 { Vec3::ZERO } else { any_position(random, 300.0) },
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        })
        .collect()
}

/// Who follows the leader as well.
fn any_others(random: &mut Random) -> Vec<(u32, f32)> {
    // Some want the same.
    let mut others: Vec<_> = (0..random.below(5))
        .map(|index| {
            (if index == 0 { FOLLOWER } else { LEADER + index }, [50.0, 128.0, 300.0][random.below(3) as usize])
        })
        .collect();
    if others.is_empty() {
        return others;
    }
    let first = random.below(others.len() as u32) as usize;
    others.rotate_left(first);
    others.truncate(random.below(2) as usize + others.len() - 1);
    others
}

/// Whom the package is about.
fn any_targets(random: &mut Random) -> Option<Vec<Option<ReferenceKey>>> {
    match random.below(12) {
        0 => None,
        1 => Some(vec![None]),
        2 => Some(vec![None, Some(key(LEADER))]),
        _ => Some(vec![Some(key(LEADER))]),
    }
}

/// The three procedures: how they begin, how they go on, and where they have their inputs.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Kind {
    Follow,
    FollowTo,
    Pursue,
}

impl Kind {
    fn functions(self) -> [usize; 2] {
        match self {
            Self::Follow => [0x1_406d_a600, 0x1_406d_a820],
            Self::FollowTo => [0x1_406d_ac60, 0x1_406d_ae30],
            Self::Pursue => [0x1_406f_22e0, 0x1_406f_2500],
        }
    }

    fn any_inputs(self, random: &mut Random) -> Inputs {
        let flag = |random: &mut Random| random.below(2) == 0;
        let distance = |random: &mut Random| (random.below(2) == 0).then(|| random.between(0.0, 500.0));
        let area = |random: &mut Random| (random.below(3) == 0).then(|| any_area(random, -3, 500.0));
        match self {
            Self::Pursue => Inputs::pursuit(flag(random), area(random), area(random)),
            Self::Follow | Self::FollowTo => Inputs {
                range: [distance(random), distance(random)],
                accompanies: random.below(3) != 0,
                needs_sight: flag(random),
                rides: flag(random),
                protects: self == Self::FollowTo && flag(random),
                ends: Ends { follower_at: area(random).filter(|_| self == Self::FollowTo), ..Ends::default() },
                ..Inputs::default()
            },
        }
    }

    fn give_inputs(self, theirs: &Theirs, inputs: &Inputs, targets: Option<&[Option<ReferenceKey>]>) {
        theirs.set_target(0, targets);
        let Ends { follower_at, leader_at, leader_leaves } = &inputs.ends;
        if self == Self::Pursue {
            theirs.set_area(1, leader_leaves.as_ref());
            theirs.set_area(2, leader_at.as_ref());
            theirs.set_flag(3, Some(inputs.warns));
            return;
        }
        let first = if self == Self::FollowTo {
            theirs.set_area(1, follower_at.as_ref());
            put(theirs.procedure, 0x38, inputs.protects);
            2
        } else {
            1
        };
        theirs.set_number(first, inputs.range[0]);
        theirs.set_number(first + 1, inputs.range[1]);
        theirs.set_flag(first + 2, Some(inputs.accompanies));
        theirs.set_flag(first + 3, inputs.rides.then_some(true));
        theirs.set_flag(first + 4, Some(inputs.needs_sight));
    }
}

/// Compares what both remember.
pub fn compare(ours: &Follow, us: &Us, state: Address, context: &str) {
    let number = |offset: usize| get::<f32>(state, offset);
    assert_eq!(handle(ours.leader), get::<u32>(state, 8), "{context}: the leader");
    let way: Address = get(state, 0x28);
    assert_eq!(ways::number(ours.way), ways::number_of_game(way), "{context}: the way");
    assert!(events::is_close(ours.range[0], number(0x5c)), "{context}: the least distance");
    assert!(events::is_close(ours.range[1], number(0x60)), "{context}: the greatest distance");
    assert!(events::is_close(ours.seconds_unseen, number(0x58)), "{context}: the time without sight");
    assert!(events::is_close(ours.delay.unwrap_or(f32::MAX), number(0x64)), "{context}: the delay");
    let Inputs { needs_sight, accompanies, until_seen, warns, protects, .. } = ours.inputs;
    let flags = [needs_sight, accompanies, until_seen, warns, protects, ours.is_leader_free];
    assert_eq!(flags, get::<[bool; 6]>(state, 0x68), "{context}: the flags");
    let [request, path]: [Address; 2] = get(state, 0x38);
    assert_eq!(ours.next.is_some(), request != 0, "{context}: the next way");
    if let Some(next) = &ours.next {
        assert_eq!(next.path.is_some(), path != 0, "{context}: the next way is there");
        let (ours, theirs) = (ways::numbers(&next.order), ways::numbers(&ways::read(request)));
        assert!(
            ours.len() == theirs.len() && ours.iter().zip(&theirs).all(|(&one, &other)| events::is_close(one, other)),
            "{context}: {ours:?} {theirs:?}"
        );
        assert!(events::is_close(next.joins_at.unwrap_or(f32::MIN), number(0x54)), "{context}: where it begins");
    }
    // What is asked for the way that they are on, whoever wanted that.
    let request = ways::request(us.ways.current);
    if let Some((order, pace)) = us.orders.get((us.ways.current as usize).wrapping_sub(1)) {
        assert!(events::is_close(order.end_pace, get(request, ways::END_PACE)), "{context}: the pace at the end");
        assert_eq!(order.goes_on, get::<bool>(request, ways::GOES_ON), "{context}: whether they go on");
        assert!(events::is_close(pace.unwrap_or(-1.0), ways::pace(request).unwrap_or(-1.0)), "{context}: the pace");
    }
}

/// Ends it on both sides.
fn stop(game: &f4_oracle::game::Game, ours: Follow, us: &mut Us, people: &[Person], state: Address, context: &str) {
    const CLEAN_UP: usize = 0x1_406d_b2b0;
    IS_STOPPING.set(true);
    events::begin(1);
    ours.stop(&mut Ours { us, people, points: &[], next: &[], gait: Movement::default() });
    let our_events = events::take();
    let who = object(0x10);
    put(who, 0, [thing(FOLLOWER), 0]);
    // SAFETY: the signature is that of the original.
    unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(CLEAN_UP)(state, who) };
    events::compare(&our_events, &events::take(), &format!("{context} at the end"));
    IS_STOPPING.set(false);
}

#[test]
#[ignore = "needs private/kit"]
fn people_follow_in_the_same_way() {
    const NEW: usize = 0x1_406d_b130;
    let game = made_up_world();
    crate::warp::prepare(&game);
    let settings = FollowSettings::default();
    let mut seen = std::collections::BTreeMap::<String, u32>::new();
    for seed in crate::seeds(4000) {
        crate::memory::forget();
        ways::forget();
        let mut random = Random::new(seed);
        let random = &mut random;
        let kind = [Kind::Follow, Kind::FollowTo, Kind::Pursue, Kind::Pursue][random.below(4) as usize];
        let inputs = kind.any_inputs(random);
        let mut people = [(); 5].map(|()| any_person(random));
        people[1].is_thing = random.below(15) == 0;
        people[1].leads = random.below(5) != 0;
        let is_player = !people[1].is_thing && random.below(2) == 0;
        IS_PLAYER.set(is_player);
        let is_private = random.below(4) != 0;
        let leader_walks_freely = random.below(3) != 0;
        let state = object(0x70);
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(NEW)(state) };
        // Some are about to give up.
        let seconds_unseen = if random.below(3) == 0 { random.between(25.0, 30.0) } else { 0.0 };
        put(state, 0x58, seconds_unseen);
        let (mut us, mut ours) = (Us::default(), Follow { seconds_unseen, ..Follow::default() });
        let mut points = any_points(random);
        for frame in 0..30 {
            let context = format!("{kind:?}, seed {seed}, frame {frame}");
            change_all(&mut people, leader_walks_freely, random);
            people.iter_mut().for_each(|person| person.cell_is_private = is_private);
            let follower = &mut people[0];
            if random.below(5) == 0 {
                points = any_points(random);
            }
            follower.way_place = random.between(0.0, points.len() as f32 - 1.0);
            // The way ends at its last point.
            follower.way_end = Some(points[points.len() - 1].position);
            follower.way = places::way(&points, 0);
            people::build(&people);
            package::set_people(&people);
            people::set_player(&game, if is_player { thing(LEADER) } else { object(0x4c0) });
            put(thing(FOLLOWER), HOLDERS, 0x100_u32);

            let theirs = Theirs::new(thing(FOLLOWER), state, kind.functions()[0]);
            for (offset, area) in [
                (0x10, &ours.inputs.ends.follower_at),
                (0x18, &ours.inputs.ends.leader_at),
                (0x20, &ours.inputs.ends.leader_leaves),
            ] {
                // What was there is from the frame before.
                put(state, offset, area.as_ref().map_or(0, |area: &Area| package::build_area(area)));
            }
            let targets = any_targets(random);
            kind.give_inputs(&theirs, &inputs, targets.as_deref());

            if random.below(25) == 0 {
                us.send_away(false);
            }
            let on_way = any_on_way(random, &us.ways);
            us.ways.on_way = on_way;
            ways::theirs(|ways: &mut Ways| ways.on_way = on_way);
            FLAGS.set([random.below(4) != 0; 2]);
            let next = any_points(random);
            NEXT.set(next.clone());
            let (seconds, is_near_player) = (random.between(0.01, 1.5), random.below(8) != 0);
            people::IS_NEAR.set(is_near_player);

            let gait = movement_of(&people[0]);
            events::begin(seed + frame);
            let world = People(people.to_vec());
            let scene = Scene { person: key(FOLLOWER), world: &world, seconds, is_near_player, settings: &settings };
            let mut companion = Ours { us: &mut us, people: &people, points: &points, next: &next, gait };
            let (mut turn, mut our_random) = (Turn::default(), Random::new(seed + frame));
            let outcome = ours.go_on(&scene, || targets.clone(), &inputs, &mut turn, &mut companion, &mut our_random);
            let our_events = events::take();
            for event in &our_events {
                *seen.entry(event.what.clone()).or_default() += 1;
            }

            events::begin(seed + frame);
            ways::RANDOM.set(Random::new(seed + frame));
            let their_outcome = theirs.go_on(&game, kind.functions()[1], seconds, is_near_player);
            events::compare(&our_events, &events::take(), &format!("{context}, {on_way:?} {:?}", ours.next));
            assert_eq!((outcome, turn.is_done), their_outcome, "{context}");
            compare(&ours, &us, state, &context);
            if outcome != Outcome::Continues || random.below(300) == 0 {
                stop(&game, ours, &mut us, &people, state, &context);
                break;
            }
        }
    }
    let rare = ["change", "join ways", "warn", "prepare", "closest", "after", "protect", "sprint"];
    assert!(rare.iter().all(|&what| seen.get(what).is_some_and(|&count| count > 10)), "{seen:?}");
}
