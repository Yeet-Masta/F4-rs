//! People travel where the player sees them, and near the player: the same deeds in the same order, over many frames.

use std::{collections::BTreeMap, ffi::c_void, sync::Mutex};

use f4_ai::{
    life::{Flight, Movement, Weapon},
    packages::{
        old::{
            deeds::Deed,
            going::{Goer, MeshPlace, Move},
            travel::{
                Destination, Errand, Goal, GoalKind, Itinerary, Manner, Memory, Seat, Seated, TravelDeed, Traveler,
                Voyager, nearby::NearbyManner,
            },
        },
        rules::{
            flags::Speed,
            kind::{Action, Kind},
        },
        tree::walk::order::{OnWay, Where},
    },
};
use f4_core::random::Random;
use f4_forms::FormId;
use f4_oracle::game::Game;
use f4_world::ReferenceKey;
use glam::Vec3;

use super::{
    going::{
        self, CELL, Did, Mind, POSITION, Scene, act, apply_bodies, did, go, instead::new_flight, place_of, request,
        space, space_there, theirs, who, with_minds,
    },
    stage::{
        COUNT, ME, Object, PEOPLE, PLAYER, World, apply, call, chance, key, lock, one_of, read, room, seeds, stage,
        things, write,
    },
    stubs::{answer, fake, reset, stub, stubs, with_stubs},
};

const IS_THERE: usize = 0x1_5000_0250;
const IS_THERE_SECOND: usize = 0x1_5000_0258;
const POSTURE: usize = 0x1_5000_0120;
const HEADING: usize = 0xc8;
const BASE: usize = 0xe0;
const MARKER: Object = 0x1_459d_6f18;

/// Where the middle part of a mind has these things.
mod middle {
    pub const LAST_SEEN: usize = 0xe8;
    pub const BESIDE_MOUNT: usize = 0xd0;
    pub const ENTRY: usize = 0xdc;
    pub const FURNITURE: usize = 0x3a4;
    pub const HEADING: usize = 0x418;
    pub const IDLE_TIMER: usize = 0x420;
    pub const PLACE: usize = 0x478;
    pub const WORKED: usize = 0x494;
    pub const HAS_DISARMED: usize = 0x49c;
}
const CHOOSE_TIMER: usize = 0x378;
const FOUND: usize = 0xc0;

/// What only who travels is asked.
#[derive(Clone, Debug)]
struct Trip {
    me: Traveler,
    package: Itinerary,
    destinations: [Destination; 2],
    kinds: [GoalKind; COUNT],
    has_model: [bool; COUNT],
    /// Whether the places on furniture are taken, by their number.
    taken: [bool; 4],
    /// The place on furniture that they find, if there is one.
    entry: Option<(u32, Vec3, f32)>,
    walks_to: bool,
    followers: Vec<usize>,
    is_landing: bool,
    /// Whether they are not lost any more once they have no way.
    forgets_failure: bool,
}

static TRIP: Mutex<Option<Trip>> = Mutex::new(None);
/// The mind of the person, for stand-ins that change it.
static MIND: Mutex<[Object; 2]> = Mutex::new([0; 2]);

fn trip<R>(question: impl FnOnce(&Trip) -> R) -> R {
    question(lock(&TRIP).as_ref().unwrap())
}

fn travel(deed: TravelDeed) {
    did(Did::Travel(deed));
}

/// Our traveler: what goes on is in the scene, and the rest in the trip.
struct Ours {
    scene: Scene,
    trip: Trip,
}

impl Goer for Ours {
    fn act(&mut self, deed: Deed) {
        self.scene.act(deed);
    }
    fn go(&mut self, deed: Move) {
        self.scene.go(deed);
    }
    fn on_way(&self) -> OnWay {
        self.scene.on_way()
    }
    fn is_moving(&self) -> bool {
        self.scene.is_moving()
    }
    fn sees(&mut self, person: ReferenceKey) -> bool {
        self.scene.sees(person)
    }
    fn place_of_mesh(&self, mesh: FormId) -> Option<MeshPlace> {
        self.scene.place_of_mesh(mesh)
    }
    fn is_at(&self, place: Vec3, radius: f32) -> bool {
        self.scene.is_at(place, radius)
    }
}

impl Voyager for Ours {
    fn travel(&mut self, deed: TravelDeed) {
        if deed == TravelDeed::DropWay {
            drop_way(&mut self.scene, self.trip.forgets_failure);
        }
        self.scene.did.push(Did::Travel(deed));
    }
    fn find_entry(&mut self, seat: &mut Seat) -> bool {
        let Some((marker, entry, heading)) = self.trip.entry else { return false };
        (seat.marker, seat.entry, seat.heading) = (Some(marker), entry, heading);
        true
    }
    fn furniture(&self, furniture: ReferenceKey) -> Goal {
        goal(place_of(furniture), &self.trip)
    }
    fn is_taken(&self, _: ReferenceKey, marker: Option<u32>) -> bool {
        marker.is_some_and(|marker| self.trip.taken[marker as usize])
    }
    fn walks_to(&self, _: ReferenceKey) -> bool {
        self.trip.walks_to
    }
    fn followers_of_player(&self) -> Vec<ReferenceKey> {
        self.trip.followers.iter().copied().map(key).collect()
    }
    fn is_landing(&self) -> bool {
        self.trip.is_landing
    }
}

fn drop_way(scene: &mut Scene, forgets_failure: bool) {
    scene.way.walks = false;
    scene.way.has_failed &= !forgets_failure;
}

fn goal(place: usize, trip: &Trip) -> Goal {
    let object = things().objects[place];
    Goal {
        key: key(place),
        place: Where {
            position: Vec3::from_array(read(object, POSITION)),
            space: Some(space_there(read(object, CELL))),
        },
        heading: read(object, HEADING),
        kind: trip.kinds[place],
        has_model: trip.has_model[place],
    }
}

mod instead {
    use super::*;

    fn kind(object: Object) -> GoalKind {
        trip(|trip| trip.kinds[who(object)])
    }
    pub extern "win64" fn is_furniture(object: Object) -> bool {
        kind(object) == GoalKind::Furniture
    }
    pub extern "win64" fn is_sky(object: Object) -> bool {
        kind(object) == GoalKind::SkyMarker
    }
    pub extern "win64" fn is_crash(object: Object) -> bool {
        kind(object) == GoalKind::CrashMarker
    }
    pub extern "win64" fn is_down(object: Object, for_good: bool) -> bool {
        assert!(!for_good);
        kind(object) == GoalKind::Mount { is_down: true }
    }
    pub extern "win64" fn model(object: Object) -> Object {
        usize::from(trip(|trip| trip.has_model[who(object)]))
    }
    pub extern "win64" fn is_heading_marker(base: Object) -> bool {
        read::<usize>(base, 0x30) == 1
    }
    pub extern "win64" fn take_target(_: Object, _: Object, handle: &u32) {
        act(Deed::TakeTarget(things().key_of_handle(*handle).unwrap()));
    }
    fn coordinates(second: bool, place: &mut [f32; 3]) -> Object {
        *place = trip(|trip| trip.destinations[usize::from(second)].place.position.to_array());
        std::ptr::from_mut(place).expose_provenance()
    }
    pub extern "win64" fn first_position(_: Object, place: &mut [f32; 3], _: Object) -> Object {
        coordinates(false, place)
    }
    pub extern "win64" fn second_position(_: Object, place: &mut [f32; 3], _: Object) -> Object {
        coordinates(true, place)
    }
    pub extern "win64" fn distance_to(object: Object, place: &[f32; 3]) -> f32 {
        Vec3::from_array(read(object, POSITION)).distance_squared(Vec3::from_array(*place))
    }
    pub extern "win64" fn distance_between(one: Object, other: Object) -> f32 {
        distance_to(one, &read(other, POSITION))
    }
    fn cell(second: bool) -> Object {
        let space = trip(|trip| trip.destinations[usize::from(second)].place.space);
        let all = things().objects.iter().map(|&object| read::<Object>(object, CELL));
        space.map_or(0, |space| all.into_iter().find(|&cell| space_there(cell) == space).unwrap())
    }
    pub extern "win64" fn first_cell(_: Object, _: Object) -> Object {
        cell(false)
    }
    pub extern "win64" fn second_cell(_: Object, _: Object) -> Object {
        cell(true)
    }
    pub extern "win64" fn radius(_: Object, _: Object, second: bool) -> f32 {
        trip(|trip| trip.destinations[usize::from(second)].radius)
    }
    pub extern "win64" fn reference_of(place: Object) -> Object {
        read(place, 8)
    }
    pub extern "win64" fn is_taken(_: Object, marker: u32, without_reservations: bool) -> bool {
        assert!(without_reservations);
        marker != u32::MAX && trip(|trip| trip.taken[marker as usize])
    }
    pub extern "win64" fn leave_seat(_: Object, _: Object, state: i32) {
        assert_eq!(state, 9);
        let [_, middle] = *lock(&MIND);
        write(middle, middle::FURNITURE, 0_u32);
        write(middle, middle::PLACE, u32::MAX);
        travel(TravelDeed::LeaveSeat);
    }
    pub extern "win64" fn find_entry(_: Object, _: Object, _: bool) -> bool {
        let Some((marker, entry, heading)) = trip(|trip| trip.entry) else { return false };
        let [_, middle] = *lock(&MIND);
        write(middle, middle::PLACE, marker);
        write(middle, middle::ENTRY, entry.to_array());
        write(middle, middle::HEADING, heading);
        true
    }
    pub extern "win64" fn walks_to(_: Object) -> bool {
        trip(|trip| trip.walks_to)
    }
    pub extern "win64" fn draw(_: Object, draws: bool) {
        assert!(!draws);
        act(Deed::LowerWeapon);
    }
    /// Somebody is put somewhere. They look there first or afterwards.
    pub extern "win64" fn set_position(_: Object, position: &[f32; 3], _: bool) {
        let position = Vec3::from_array(*position);
        let last = theirs(|scene| scene.did.pop());
        if let Some(Did::Travel(TravelDeed::LookTo(heading))) = last {
            return travel(TravelDeed::Stand { position, heading });
        }
        last.into_iter().for_each(did);
        travel(TravelDeed::Stand { position, heading: f32::INFINITY });
    }
    pub extern "win64" fn set_heading(_: Object, heading: f32) {
        let last = theirs(|scene| scene.did.pop());
        if let Some(Did::Travel(TravelDeed::Stand { position, heading: f32::INFINITY })) = last {
            return travel(TravelDeed::Stand { position, heading });
        }
        last.into_iter().for_each(did);
        travel(TravelDeed::LookTo(heading));
    }
    pub extern "win64" fn pass_through(_: Object, _: Object) {
        travel(TravelDeed::PassThrough);
    }
    pub extern "win64" fn heading(person: Object) -> f32 {
        read(person, HEADING)
    }
    pub extern "win64" fn first_heading(_: Object, angle: &mut [f32; 3]) -> Object {
        *angle = [0.0, 0.0, trip(|trip| trip.me.first_heading)];
        std::ptr::from_mut(angle).expose_provenance()
    }
    pub extern "win64" fn followers(_: Object) -> Object {
        let handles: Vec<u32> = trip(|trip| trip.followers.iter().map(|&it| things().handles[it]).collect());
        if handles.is_empty() {
            return 0;
        }
        let (list, data) = (room(8), room(handles.len()));
        handles.iter().enumerate().for_each(|(at, &handle)| write(data, at * 8, handle));
        write(list, 0x18, data);
        write(list, 0x28, handles.len() as u32);
        list
    }
    pub extern "win64" fn ignore(request: Object, number: u32) {
        let count: usize = read(request, request::IGNORED_COUNT);
        if count == 0 {
            write(request, request::IGNORED, room(COUNT));
        }
        write(read(request, request::IGNORED), count * 4, number);
        write(request, request::IGNORED_COUNT, count + 1);
    }
    pub extern "win64" fn controller(_: Object) -> Object {
        let planner = fake(1, &[(8, face as *const c_void), (0x10, face_nothing as *const c_void)]);
        *lock(&PLANNER) = planner;
        let controller = fake(1, &[(0x18, planner_of as *const c_void)]);
        let holder = room(1);
        write(holder, 0, controller);
        holder
    }
    static PLANNER: Mutex<Object> = Mutex::new(0);
    extern "win64" fn planner_of(_: Object, _: Object) -> Object {
        *lock(&PLANNER)
    }
    extern "win64" fn face(_: Object, target: Object) {
        let tolerances: [f32; 2] = read(target, 0x14);
        assert!(read::<u32>(target, 0) == 3 && tolerances[0] == tolerances[1]);
        travel(TravelDeed::Face(Some((Vec3::from_array(read(target, 4)), tolerances[0]))));
    }
    extern "win64" fn face_nothing(_: Object, target: Object) {
        assert_eq!(read::<u32>(target, 0), 0);
        travel(TravelDeed::Face(None));
    }
    pub extern "win64" fn lead(_: Object, is_led: bool) {
        travel(TravelDeed::Lead(is_led));
    }
    pub extern "win64" fn take_seat(_: Object, _: Object, handle: &u32) {
        let [_, middle] = *lock(&MIND);
        write(middle, middle::FURNITURE, *handle);
        travel(TravelDeed::TakeSeat(things().key_of_handle(*handle).unwrap()));
    }
    pub extern "win64" fn sit(_: Object, _: Object) {
        travel(TravelDeed::Sit);
    }
    pub extern "win64" fn drop_way(_: Object) {
        travel(TravelDeed::DropWay);
        let forgets = trip(|trip| trip.forgets_failure);
        theirs(|scene| super::drop_way(scene, forgets));
    }
    pub extern "win64" fn turn(_: Object, heading: f32, tolerance: f32) -> bool {
        let tolerance = (tolerance != f32::MIN_POSITIVE).then_some(tolerance);
        travel(TravelDeed::Turn { heading, tolerance });
        true
    }
    pub extern "win64" fn remember_day() {
        act(Deed::RememberDay);
    }
    pub extern "win64" fn disarm() {
        travel(TravelDeed::Disarm);
    }
    pub extern "win64" fn skip_to(_: Object, step: i32) {
        const IN_BED: i32 = 1;
        // Behind all steps there is one that says that they are done.
        let last = ACTION.step_list().len() as i32;
        assert_ne!(last, IN_BED);
        // Who settles in a bed says so afterwards.
        if step != IN_BED {
            assert_eq!(step, last);
            travel(TravelDeed::SkipToEnd);
        }
    }
    /// Who settles at once goes through two postures. The second one says what it is.
    pub extern "win64" fn set_posture(_: Object, _: Object, posture: i32) {
        match posture {
            1 | 5 => {}
            3 => travel(TravelDeed::SettleAtOnce { sleeps: false }),
            7 => travel(TravelDeed::SettleAtOnce { sleeps: true }),
            other => panic!("nobody settles with {other}"),
        }
    }
    extern "win64" fn landing_kind() -> u32 {
        9
    }
    extern "win64" fn other_kind() -> u32 {
        8
    }
    pub extern "win64" fn landing() -> u32 {
        landing_kind()
    }
    pub extern "win64" fn current_request(_: Object, request: &mut Object) -> bool {
        let kind = if trip(|trip| trip.is_landing) { landing_kind } else { other_kind };
        *request = fake(8, &[(8, kind as *const c_void)]);
        write(*request, 8, 0x1000_u32);
        true
    }
    pub extern "win64" fn movement_for(_: Object, speed: u8) -> u16 {
        let speed = Speed::from_number(speed).unwrap();
        trip(|trip| trip.me.movement).with_speed(speed).bits()
    }
    pub extern "win64" fn set_movement(_: Object, movement: u16) {
        travel(TravelDeed::SetMovement(Movement::from_bits_retain(movement)));
    }
    pub extern "win64" fn go_near(_: Object, _: Object, place: &[f32; 3], cell: Object, _: Object) -> bool {
        go(Move::GoNear(Where { position: Vec3::from_array(*place), space: Some(space_there(cell)) }));
        theirs(|scene| {
            scene.set_out();
            scene.finds_ways
        })
    }
    /// The person that somebody goes to, if it is one.
    pub extern "win64" fn as_person(object: Object) -> Object {
        if who(object) < PEOPLE { object } else { 0 }
    }
}

/// What the package of these tests has people do. Its last step is not the one where somebody reached a bed.
const ACTION: Action = Action::AcquireAny;

fn travel_stubs() -> Vec<(usize, *const c_void)> {
    use instead as it;
    let simple = stubs! {
        0x1_40e2_a710 0x1_40e2_adf0 0x1_4071_aa30 0x1_4072_6610 0x1_4071_7ee0 0x1_40e7_2bb0 0x1_40d8_a610 0x1_40d7_1a40
        0x1_4071_a150 0x1_4071_ac90 0x1_40d8_e180 0x1_4071_7cc0 0x1_40d1_dac0 0x1_40e6_7610 0x1_404d_d1d0 0x1_40d7_9b00
        0x1_40e7_2d30 0x1_4071_8fc0 0x1_40d8_75d0 0x1_40d8_75a0 0x1_40d8_7570 0x1_40e8_a4a0 0x1_40e9_9520 0x1_4047_bec0
        0x1_40e7_00a0 0x1_40e7_03c0
    };
    let special = [
        (0x1_4047_c9a0, it::is_furniture as *const c_void),
        (0x1_4048_6970, it::is_sky as *const c_void),
        (0x1_403f_73d0, it::is_crash as *const c_void),
        (0x1_40e2_a2a0, it::take_target as *const c_void),
        (0x1_4071_a5e0, it::first_position as *const c_void),
        (0x1_4071_b0e0, it::second_position as *const c_void),
        (0x1_4040_f5b0, it::distance_to as *const c_void),
        (0x1_4040_f6f0, it::distance_between as *const c_void),
        (0x1_4071_a3c0, it::first_cell as *const c_void),
        (0x1_4071_aed0, it::second_cell as *const c_void),
        (0x1_4071_e690, it::radius as *const c_void),
        (0x1_4072_6700, it::reference_of as *const c_void),
        (0x1_4047_bc70, it::is_taken as *const c_void),
        (0x1_40e6_fbc0, it::leave_seat as *const c_void),
        (0x1_40e7_5840, it::find_entry as *const c_void),
        (0x1_4031_5340, it::walks_to as *const c_void),
        (0x1_40d7_20c0, it::set_heading as *const c_void),
        (0x1_40e6_8820, it::pass_through as *const c_void),
        (0x1_4008_91b0, it::followers as *const c_void),
        (0x1_424c_28f0, it::ignore as *const c_void),
        (0x1_4002_3350, going::instead::parameters_kind as *const c_void),
        (0x1_40da_dbf0, it::controller as *const c_void),
        (0x1_40eb_1dc0, it::lead as *const c_void),
        (0x1_40e7_7e90, it::take_seat as *const c_void),
        (0x1_40e7_3370, it::sit as *const c_void),
        (0x1_40da_eec0, it::drop_way as *const c_void),
        (0x1_40da_ea10, it::turn as *const c_void),
        (0x1_40da_6e10, it::remember_day as *const c_void),
        (0x1_40e1_c650, it::disarm as *const c_void),
        (0x1_40e2_a770, it::skip_to as *const c_void),
        (0x1_40e7_49c0, it::set_posture as *const c_void),
        (0x1_4079_5140, it::landing as *const c_void),
        (0x1_4079_4f40, going::instead::new_landing as *const c_void),
        (0x1_4079_2510, new_flight as *const c_void),
        (0x1_40da_e8e0, it::current_request as *const c_void),
        (0x1_40e2_2e60, it::movement_for as *const c_void),
        (0x1_40e2_2fe0, it::set_movement as *const c_void),
        (0x1_40e2_d190, it::go_near as *const c_void),
        (0x1_4293_6c62, it::as_person as *const c_void),
    ];
    going::stubs().into_iter().chain(simple.iter().copied()).chain(special).collect()
}

/// A package, with all that travelling asks of it.
fn any_package(random: &mut Random) -> Itinerary {
    let kinds = [
        Kind::Travel,
        Kind::Travel,
        Kind::Follow,
        Kind::Eat,
        Kind::Sleep,
        Kind::Wander,
        Kind::Sandbox,
        Kind::Dialogue,
        Kind::InGameDialogue,
        Kind::Alarm,
        Kind::Mount,
    ];
    let kind = one_of(random, &kinds);
    Itinerary {
        kind,
        has_target: chance(random, 2),
        has_place: !chance(random, 6),
        is_own_place: chance(random, 4),
        is_first_place: chance(random, 3),
        must_complete: chance(random, 3),
        keeps_speed: chance(random, 3),
        is_daily: chance(random, 3),
        has_hours: chance(random, 3),
        follows_to_place: kind == Kind::Follow && chance(random, 2),
        speed: chance(random, 4).then(|| one_of(random, &[Speed::Walk, Speed::Jog, Speed::Run, Speed::FastWalk])),
        is_alarm: kind == Kind::Alarm,
        disarms: chance(random, 3),
    }
}

fn speed_number(speed: Speed) -> u8 {
    (0..4).find(|&number| Speed::from_number(number) == Some(speed)).unwrap()
}

/// Kinds of things, by their places. People come first.
fn any_kinds(random: &mut Random) -> [GoalKind; COUNT] {
    let things = [
        GoalKind::Thing,
        GoalKind::Furniture,
        GoalKind::Furniture,
        GoalKind::Furniture,
        GoalKind::Marker,
        GoalKind::HeadingMarker,
        GoalKind::IdleMarker,
        GoalKind::SkyMarker,
        GoalKind::CrashMarker,
    ];
    std::array::from_fn(|place| {
        if place >= PEOPLE {
            one_of(random, &things)
        } else if chance(random, 2) {
            GoalKind::Mount { is_down: chance(random, 5) }
        } else {
            GoalKind::Person
        }
    })
}

fn any_traveler(random: &mut Random, place: usize, world: &World, movement: u16) -> Traveler {
    let thing = &world.things[place];
    let seated = one_of(random, &[Seated::No, Seated::No, Seated::No, Seated::Changing, Seated::Sits, Seated::Sleeps]);
    Traveler {
        key: key(place),
        place: Where { position: thing.position, space: Some(space(thing.room)) },
        heading: read(things().objects[place], HEADING),
        first_heading: random.between(-3.0, 3.0),
        movement: Movement::from_bits_retain(movement & 0xf3f),
        is_player: place == PLAYER,
        is_led: chance(random, 2),
        can_fly: chance(random, 4),
        flight: if chance(random, 3) { Flight::from_number(random.below(7) as u8) } else { Flight::None },
        seated,
        is_on_furniture: chance(random, 4),
        weapon: if chance(random, 4) { Weapon::from_number(random.below(6) as u8) } else { Weapon::Away },
        command: chance(random, 4).then(|| one_of(random, &[Errand::Ride, Errand::Other])),
        has_food: chance(random, 2),
        is_turned: chance(random, 4),
        is_interrupted: chance(random, 4),
        is_idle_done: chance(random, 40),
    }
}

fn any_destination(random: &mut Random, trip: &Trip, me: usize, has_place: bool) -> Destination {
    let place = one_of(random, &[2, 3, 4, 6, 7, 6, 7, 7]);
    let goal = (has_place && place != me && !chance(random, 5)).then(|| goal(place, trip));
    let near = trip.me.place.position + Vec3::new(random.between(-300.0, 300.0), 20.0, 0.0);
    let position = goal.map_or(near, |goal| goal.place.position);
    let space = goal.map_or(trip.me.place.space, |goal| goal.place.space);
    Destination {
        place: Where { position, space },
        is_indoors: true,
        radius: one_of(random, &[15.0, 64.0, 200.0]),
        is_there: chance(random, 3),
        goal,
    }
}

/// What the game has in the place of things of these kinds.
struct Bases {
    plain: Object,
    heading: Object,
    idle: Object,
    marker: Object,
}

impl Bases {
    fn new() -> Self {
        const KIND: usize = 0x1a;
        const IDLE_MARKER: u8 = 0x31;
        let base = || fake(0x10, &[(0xf0, instead::is_heading_marker as *const c_void)]);
        let (plain, heading, idle) = (base(), base(), base());
        write(heading, 0x30, 1_usize);
        write(idle, KIND, IDLE_MARKER);
        Self { plain, heading, idle, marker: base() }
    }

    fn of(&self, kind: GoalKind) -> Object {
        match kind {
            GoalKind::HeadingMarker => self.heading,
            GoalKind::IdleMarker => self.idle,
            GoalKind::Marker => self.marker,
            _ => self.plain,
        }
    }
}

/// Gives the game a package, and all else that is so.
fn say(random: &mut Random, mind: Mind, package: Object, bases: &Bases, trip: &Trip, memory: &Memory) {
    let Trip { me, package: plan, destinations: [first, second], .. } = trip;
    let object = things().objects[place_of(me.key)];
    let bit = |is_so: bool, at: u32| u32::from(is_so) << at;
    write(package, 0x20, bit(plan.must_complete, 1) | bit(plan.keeps_speed, 2));
    write(package, 0x24, plan.kind.number());
    write(package, 0xc0, ACTION.number());
    write(package, 0x40, if plan.has_target { room(4) } else { 0 });
    write(package, 0x58, u32::from(plan.has_hours) * 4);
    let follow = room(4);
    write(follow, 8, if plan.follows_to_place { follow } else { 0 });
    write(package, 0x30, follow);
    let place = |destination: &Destination| {
        let place = room(2);
        write(place, 8, destination.goal.map_or(0, |goal| things().objects[place_of(goal.key)]));
        place
    };
    write(package, 0x38, if plan.has_place { place(first) } else { 0 });
    let own = bit(plan.disarms, 21) | bit(plan.speed.is_some(), 13);
    write(mind.process, 0x20, package);
    write(mind.process, 0x3c, own);
    // The faster of the two counts.
    let speed = plan.speed.map_or(0, speed_number);
    let lower = random.below(u32::from(speed) + 1) as u8;
    let speeds = if chance(random, 2) { [speed, lower] } else { [lower, speed] };
    write(mind.process, 0x18 + 0x2b, speeds[0]);
    write(mind.high, 0x55c, if me.command == Some(Errand::Ride) { 11_u32 } else { 3 });
    write(mind.high, 0x589, me.is_turned);
    write(mind.high, CHOOSE_TIMER, 1.0_f32);
    write(mind.middle, middle::IDLE_TIMER, 1.0_f32);
    write(mind.middle, 0x68, if me.is_interrupted { package } else { 0 });
    let flight = u32::from(me.flight as u8) << 14;
    write(object, 0x130, read::<u32>(object, 0x130) & !(7 << 14) | flight);
    write(object, 0x134, u32::from(me.weapon as u8) << 1);
    write(object, 0x300, mind.process);
    write(things().objects[PLAYER], 0xdfe, if me.is_led { 2_u8 } else { 0 });
    for (place, &object) in things().objects.iter().enumerate() {
        write(object, BASE, bases.of(trip.kinds[place]));
        if place < PEOPLE {
            write(object, 0x43c, bit(matches!(trip.kinds[place], GoalKind::Mount { .. }), 1));
        }
    }
    say_memory(mind, memory);
    answer(0x1_40e2_a710, package);
    answer(0x1_40e2_adf0, me.is_idle_done.into());
    answer(0x1_4071_aa30, if plan.is_own_place { object } else { 0x77 });
    answer(0x1_4072_6610, if plan.is_first_place { 3 } else { one_of(random, &[0, 1, 2, 4, 6]) });
    answer(0x1_4071_7ee0, place(second));
    answer(0x1_40e7_2bb0, usize::from(me.is_interrupted));
    answer(0x1_40d8_a610, me.command.is_some().into());
    answer(0x1_40d7_1a40, me.can_fly.into());
    answer(0x1_40d8_e180, me.has_food.into());
    answer(0x1_4071_7cc0, plan.is_daily.into());
    answer(0x1_40d7_9b00, me.is_on_furniture.into());
    answer(0x1_40e7_2d30, mind.process + 0x18);
    answer(0x1_4071_8fc0, speeds[1].into());
    answer(IS_THERE, first.is_there.into());
    answer(IS_THERE_SECOND, second.is_there.into());
    answer(
        POSTURE,
        match me.seated {
            Seated::No => 0,
            Seated::Changing => one_of(random, &[1, 2, 4, 5, 6, 8]),
            Seated::Sits => 3,
            Seated::Sleeps => 7,
        },
    );
}

fn handle(reference: Option<ReferenceKey>) -> u32 {
    reference.map_or(0, |reference| things().handles[place_of(reference)])
}

fn say_memory(mind: Mind, memory: &Memory) {
    let seat = &memory.seat;
    write(mind.process, FOUND, handle(memory.found));
    write(mind.middle, middle::FURNITURE, handle(seat.furniture));
    write(mind.middle, middle::PLACE, seat.marker.unwrap_or(u32::MAX));
    write(mind.middle, middle::ENTRY, seat.entry.to_array());
    write(mind.middle, middle::HEADING, seat.heading);
    write(mind.middle, middle::BESIDE_MOUNT, seat.beside_mount.to_array());
    write(mind.middle, middle::LAST_SEEN, memory.last_seen.to_array());
    write(mind.middle, middle::HAS_DISARMED, memory.has_disarmed);
    write(mind.middle, middle::WORKED, u16::from(memory.seat_worked));
}

/// What the game remembers.
fn memory_there(mind: Mind) -> Memory {
    let reference = |handle: u32| things().key_of_handle(handle);
    let marker: u32 = read(mind.middle, middle::PLACE);
    Memory {
        seat: Seat {
            furniture: reference(read(mind.middle, middle::FURNITURE)),
            marker: (marker != u32::MAX).then_some(marker),
            entry: Vec3::from_array(read(mind.middle, middle::ENTRY)),
            heading: read(mind.middle, middle::HEADING),
            beside_mount: Vec3::from_array(read(mind.middle, middle::BESIDE_MOUNT)),
        },
        found: reference(read(mind.process, FOUND)),
        last_seen: Vec3::from_array(read(mind.middle, middle::LAST_SEEN)),
        has_disarmed: read(mind.middle, middle::HAS_DISARMED),
        seat_worked: read::<u16>(mind.middle, middle::WORKED) != 0,
    }
}

/// What changed in the mind only, and when ours says so: it is at the same place in the order if it is there as often.
fn without_timers(mut did: Vec<Did>) -> (Vec<Did>, [bool; 2]) {
    let timers = [TravelDeed::ChooseSoon, TravelDeed::RestartIdling].map(Did::Travel);
    let found = timers.each_ref().map(|timer| did.contains(timer));
    did.retain(|deed| !timers.contains(deed));
    (did, found)
}

/// The game does not say where a way leads that leads nowhere.
fn without_nowhere(did: &mut [Did]) {
    for deed in did {
        let goal = match deed {
            Did::Go(Move::Go(way)) => {
                let is_nowhere = is_nowhere(&way.order.goal);
                way.order.radius = if is_nowhere { 0.0 } else { way.order.radius };
                &mut way.order.goal
            }
            Did::Go(Move::GoNear(goal)) => goal,
            _ => continue,
        };
        if is_nowhere(goal) {
            *goal = Where { position: Vec3::ZERO, space: None };
        }
    }
}

fn is_nowhere(goal: &Where) -> bool {
    goal.space.is_none() || goal.space == Some(space_there(0))
}

/// A point that the player looks to was found with sines of another library.
fn is_same(one: &Did, other: &Did) -> bool {
    match (one, other) {
        (Did::Travel(TravelDeed::Face(Some((one, _)))), Did::Travel(TravelDeed::Face(Some((other, _))))) => {
            one.distance(*other) < 0.001
        }
        _ => one == other,
    }
}

/// Goes through many frames of many travelers, and lets both sides do what `frame` says.
fn with_travelers(
    mut frame: impl FnMut(&Game, Mind, &mut Random, Object, [Option<Goal>; 1], &mut Memory, &mut Ours) -> String,
) -> BTreeMap<String, usize> {
    let mut counts = BTreeMap::new();
    let mut game = stage();
    with_stubs(&mut game, &travel_stubs(), |game| {
        with_minds(game, |game, mind| {
            let package = fake(
                0x20,
                &[(0x250, stub::<IS_THERE> as *const c_void), (0x258, stub::<IS_THERE_SECOND> as *const c_void)],
            );
            let state: Object = read(fake(1, &[(0x120, stub::<POSTURE> as *const c_void)]), 0);
            let class = class_of_travelers();
            let bases = Bases::new();
            write(MARKER, 0, bases.marker);
            let old: Vec<[Object; 2]> =
                things().objects.iter().map(|&object| [read(object, 0), read(object, 0x128)]).collect();
            for (place, &object) in things().objects.iter().enumerate() {
                write(object, 0, class);
                if place < PEOPLE {
                    write(object, 0x128, state);
                }
            }
            *lock(&MIND) = [mind.process, mind.middle];
            for seed in seeds(1500) {
                let mut random = Random::new(seed);
                let random = &mut random;
                let mut world = World::new(random);
                let mut memory = Memory::default();
                memory.seat.beside_mount = world.things[ME].position;
                let place = if chance(random, 4) { PLAYER } else { ME };
                for step in 0..20 {
                    world.change(random);
                    for thing in &mut world.things {
                        (thing.is_gone, thing.is_deleted, thing.is_disabled) = (false, false, false);
                    }
                    apply(&world);
                    reset();
                    for &object in &things().objects {
                        write(object, HEADING, random.between(-3.0, 3.0));
                    }
                    let positions = std::array::from_fn(|place| world.things[place].position);
                    let scene = Scene::new(random, positions);
                    let entry = world.things[place].position + Vec3::X * one_of(random, &[0.0, 24.0, 26.0, 700.0]);
                    let mut trip = Trip {
                        me: any_traveler(random, place, &world, scene.bodies[place].movement),
                        package: any_package(random),
                        destinations: [Destination {
                            place: Where { position: Vec3::ZERO, space: None },
                            is_indoors: true,
                            radius: 0.0,
                            is_there: false,
                            goal: None,
                        }; 2],
                        kinds: any_kinds(random),
                        has_model: std::array::from_fn(|_| chance(random, 2)),
                        taken: std::array::from_fn(|_| chance(random, 3)),
                        entry: (!chance(random, 4)).then(|| {
                            let entry = if chance(random, 8) { Vec3::ZERO } else { entry };
                            (random.below(4), entry, random.between(-3.0, 3.0))
                        }),
                        walks_to: chance(random, 2),
                        followers: (2..PEOPLE).filter(|_| chance(random, 3)).collect(),
                        is_landing: chance(random, 4),
                        forgets_failure: chance(random, 2),
                    };
                    let has_place = trip.package.has_place;
                    let second = any_destination(random, &trip, place, true);
                    let first = any_destination(random, &trip, place, has_place);
                    trip.destinations = [first, second];
                    let somewhere = !chance(random, 12);
                    if !somewhere {
                        trip.destinations.iter_mut().for_each(|destination| destination.place.space = None);
                    }
                    if chance(random, 3) {
                        // They know of furniture, and mostly of that to which they go.
                        let goal = first.goal.map(|goal| goal.key);
                        memory.seat.furniture = if chance(random, 4) { Some(key(6)) } else { goal };
                        memory.seat.marker = chance(random, 2).then(|| random.below(4));
                    }
                    if chance(random, 3) {
                        memory.found = chance(random, 2).then(|| key(one_of(random, &[2, 3, 6, 7])));
                    }
                    if chance(random, 6) {
                        (memory.has_disarmed, memory.seat_worked) = (false, chance(random, 2));
                    }
                    let found = memory.found.map(|found| goal(place_of(found), &trip));
                    // The original cannot be asked about who flies to no marker at all.
                    let goal = [first.goal, second.goal].map(|goal| goal.or(found.filter(|_| !trip.me.is_interrupted)));
                    if goal.contains(&None) && (trip.me.can_fly || trip.me.flight != Flight::None) {
                        (trip.me.can_fly, trip.me.flight) = (false, Flight::None);
                    }
                    say(random, mind, package, &bases, &trip, &memory);
                    apply_bodies(&scene);
                    *lock(&TRIP) = Some(trip.clone());
                    *lock(&going::THEIRS) = Some(scene.clone());
                    let mut ours = Ours { scene: scene.clone(), trip: trip.clone() };
                    let what = frame(game, mind, random, package, [found], &mut memory, &mut ours);
                    let mut their_deeds = theirs(|scene| std::mem::take(&mut scene.did));
                    without_nowhere(&mut their_deeds);
                    without_nowhere(&mut ours.scene.did);
                    let (our_deeds, our_timers) = without_timers(ours.scene.did);
                    let their_timers = [read::<f32>(mind.high, CHOOSE_TIMER), read(mind.middle, middle::IDLE_TIMER)];
                    let is_equal = our_deeds.len() == their_deeds.len()
                        && our_deeds.iter().zip(&their_deeds).all(|(one, other)| is_same(one, other));
                    let about = format!("seed {seed}, {step}: {what}\n{trip:?}\n{:?}", scene.way);
                    assert!(is_equal, "ours {our_deeds:?}\n\ntheirs {their_deeds:?}\n\n{about}");
                    assert_eq!(our_timers, their_timers.map(|timer| timer == 0.0), "{about}");
                    assert_eq!(memory, memory_there(mind), "{about}");
                    for deed in &our_deeds {
                        let text = format!("{deed:?}");
                        let name = text.split(['(', ')', ' ', ',', '{']).take(2).collect::<Vec<_>>().join(" ");
                        *counts.entry(name).or_default() += 1;
                    }
                }
            }
            for (place, (&object, [class, state])) in things().objects.iter().zip(old).enumerate() {
                write(object, 0, class);
                if place < PEOPLE {
                    write(object, 0x128, state);
                }
            }
        });
    });
    counts
}

/// The class of everybody and everything here.
fn class_of_travelers() -> Object {
    use instead as it;
    let functions = [
        (0x460, it::model as *const c_void),
        (0x458, it::model as *const c_void),
        (0x600, it::is_down as *const c_void),
        (0x7c8, going::instead::get_up as *const c_void),
        (0x648, it::draw as *const c_void),
        (0x650, it::set_position as *const c_void),
        (0x638, it::heading as *const c_void),
        (0x348, it::first_heading as *const c_void),
    ];
    read(fake(1, &functions), 0)
}

#[test]
#[ignore = "needs the game's executable"]
fn people_travel_the_same_in_sight() {
    const TRAVEL: usize = 0x1_40e5_2110;
    let counts = with_travelers(|game, mind, random, _, [found], memory, ours| {
        let manner = Manner {
            is_new: chance(random, 2),
            ends: chance(random, 2),
            movement: chance(random, 3).then(|| Movement::from_bits_retain(one_of(random, &[0x41, 0x81]))),
            to_second: chance(random, 4),
        };
        let movement = manner.movement.map_or(-1, |movement| i32::from(movement.bits()));
        let Trip { me, package, destinations, .. } = ours.trip.clone();
        let object = things().objects[place_of(me.key)];
        call!(
            game,
            TRAVEL,
            fn(Object, Object, bool, bool, i32, bool),
            mind.process,
            object,
            manner.is_new,
            manner.ends,
            movement,
            manner.to_second
        );
        me.travel(&package, destinations, found, manner, memory, ours);
        format!("{manner:?}")
    });
    println!("{counts:#?}");
    assert!(counts.len() >= 20 && counts.values().all(|&count| count > 30), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_travel_the_same_nearby() {
    const TRAVEL: usize = 0x1_40e7_f820;
    let counts = with_travelers(|game, mind, random, _, [found], memory, ours| {
        let manner = NearbyManner {
            is_new: chance(random, 2),
            ends: chance(random, 2),
            movement: Movement::from_bits_retain(one_of(random, &[0x41, 0x81])),
            player_rests: chance(random, 3),
        };
        answer(0x1_40e9_9520, manner.player_rests.into());
        let Trip { me, package, destinations: [first, _], .. } = ours.trip.clone();
        let object = things().objects[place_of(me.key)];
        call!(
            game,
            TRAVEL,
            fn(Object, Object, bool, bool, i32),
            mind.process,
            object,
            manner.is_new,
            manner.ends,
            i32::from(manner.movement.bits())
        );
        me.travel_nearby(&package, &first, found, manner, memory, ours);
        format!("{manner:?}")
    });
    println!("{counts:#?}");
    assert!(counts.len() >= 11 && counts.values().all(|&count| count > 30), "{counts:?}");
}
