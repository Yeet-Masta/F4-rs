//! Companions come along in the same way: through doors, with the player who travels, and into jail.

use std::{cell::RefCell, ffi::c_void, sync::Mutex};

use f4_ai::packages::{
    choose::Content,
    inputs::made::{self, Flight},
    old::{
        along::{
            Ahead, Appearance, Deed, Exit, Meeting, OnWay, Passenger, Straight, flee, get_ready, go_to_jail, leads_to,
            make_peace, pull, step_aside, take_along, who_rechecks,
        },
        followers::{Following, Readiness},
        lists::{FollowerLists, ListedFollower},
        teammates::{Partnership, Teammates},
    },
    rules::kind::Action,
};
use f4_core::random::Random;
use f4_forms::{FormId, Link, package::Package};
use f4_oracle::game::Game;
use glam::{Vec2, Vec3};

use super::{
    going::{CELL, space, space_there, who},
    stage::{
        COUNT, ME, Object, PEOPLE, PLAYER, World, apply, call, chance, id, key, lock, one_of, position, read, room,
        seeds, stage, things, write,
    },
    stubs::{fake, with_stubs},
};

const PROCESS: usize = 0x300;
const FLAGS: usize = 0x2d0;
const TEAMMATE: u32 = 1 << 26;
const PROCESS_LISTS: usize = 0x1_458c_ee98;

/// What is behind a door, and what was asked about it.
#[derive(Clone, Debug)]
struct Doorway {
    /// How long the line of followers is, and how much room the person takes.
    line: f32,
    radius: f32,
    has_way: bool,
    is_near_way: bool,
    /// The place on the way, if it goes on so far.
    ahead: Option<Ahead>,
    has_mesh: bool,
    /// What the first and the second look ahead find.
    straight: [Straight; 2],
    height: Option<f32>,
    asked: RefCell<Vec<[Vec3; 2]>>,
}

static DOORWAY: Mutex<Option<Doorway>> = Mutex::new(None);

fn doorway<R>(question: impl FnOnce(&Doorway) -> R) -> R {
    question(lock(&DOORWAY).as_ref().unwrap())
}

impl Exit for Doorway {
    fn on_way(&self, from: Vec3, distance: f32) -> Option<Ahead> {
        self.asked.borrow_mut().push([from, Vec3::splat(distance)]);
        self.ahead.filter(|_| self.has_way && self.is_near_way)
    }
    fn is_walkable(&self, _: Vec3) -> bool {
        self.has_mesh
    }
    fn straight(&self, from: Vec3, to: Vec3) -> Straight {
        let mut asked = self.asked.borrow_mut();
        let place = asked.iter().filter(|[_, to]| to.x != self.line || to.y != self.line).count();
        asked.push([from, to]);
        self.straight[place]
    }
    fn height(&self, place: Vec3) -> Option<f32> {
        self.asked.borrow_mut().push([place, Vec3::ZERO]);
        self.height
    }
}

/// Where the person and a marker are on their way.
static ON_WAY: Mutex<[Option<(f32, Vec3)>; 2]> = Mutex::new([None; 2]);

/// What happened in the game, by the places of the people.
static DID: Mutex<Vec<(usize, Deed)>> = Mutex::new(Vec::new());
static APPEARED: Mutex<Option<(Appearance, Option<bool>)>> = Mutex::new(None);
static FLED: Mutex<Option<(Flight, Object)>> = Mutex::new(None);

/// Somebody who may come along. What they do changes what is true about them.
#[derive(Clone, Copy, Debug)]
struct Person {
    is_dead: bool,
    is_teammate: bool,
    is_in_fight: bool,
    follows: bool,
    /// Whether they follow only once they chose anew.
    follows_later: bool,
    leads: bool,
    waits: bool,
    /// Whether they still wait after they were told not to.
    is_stubborn: bool,
    is_escorting: bool,
    is_commanded: bool,
    /// Whether they think the most, before and after they appear somewhere else.
    is_close: [bool; 2],
    appeared: bool,
}

static PEOPLE_THERE: Mutex<Vec<Person>> = Mutex::new(Vec::new());

impl Person {
    fn new(random: &mut Random) -> Self {
        let mut one_in = |count| chance(random, count);
        Self {
            is_dead: one_in(8),
            is_teammate: one_in(2),
            is_in_fight: one_in(2),
            follows: one_in(3),
            follows_later: one_in(3),
            leads: one_in(5),
            waits: one_in(5),
            is_stubborn: one_in(3),
            is_escorting: one_in(2),
            is_commanded: one_in(2),
            is_close: [!one_in(3), !one_in(3)],
            appeared: false,
        }
    }

    fn change(&mut self, deed: Deed) {
        match deed {
            Deed::StopFight => self.is_in_fight = false,
            Deed::Choose { .. } => self.follows |= self.follows_later,
            Deed::GoAlong(_) => self.appeared = true,
            Deed::StopWaiting => self.waits &= self.is_stubborn,
            _ => {}
        }
    }
}

struct Ours<'a> {
    place: usize,
    person: Person,
    did: &'a mut Vec<(usize, Deed)>,
}

impl Passenger for Ours<'_> {
    fn is_dead(&self) -> bool {
        self.person.is_dead
    }
    fn is_teammate(&self) -> bool {
        self.person.is_teammate
    }
    fn is_in_fight(&self) -> bool {
        self.person.is_in_fight
    }
    fn follows_player(&self) -> bool {
        self.person.follows
    }
    fn leads_there(&self) -> bool {
        self.person.leads
    }
    fn waits(&self) -> bool {
        self.person.waits
    }
    fn is_escorting(&self) -> bool {
        self.person.is_escorting
    }
    fn is_commanded(&self) -> bool {
        self.person.is_commanded
    }
    fn is_close(&self) -> bool {
        self.person.is_close[usize::from(self.person.appeared)]
    }
    fn act(&mut self, deed: Deed) {
        self.person.change(deed);
        self.did.push((self.place, deed));
    }
}

const MARKER: Object = 0x77;
const MOUNTS: Object = 0x88;
/// Stands for the actor value `WaitingForPlayer`.
const WAITING: Object = 0x99;
const HOUR: f32 = 9.25;

mod instead {
    use super::*;

    fn did(person: Object, deed: Deed) {
        lock(&PEOPLE_THERE)[who(person)].change(deed);
        lock(&DID).push((who(person), deed));
    }
    fn about(person: Object) -> Person {
        lock(&PEOPLE_THERE)[who(person)]
    }
    /// Nobody needs what this does.
    pub extern "win64" fn nothing() -> usize {
        0
    }

    // Doors.
    pub extern "win64" fn line(_: Object) -> f32 {
        doorway(|doorway| doorway.line)
    }
    pub extern "win64" fn radius(_: Object) -> f32 {
        doorway(|doorway| doorway.radius)
    }
    pub extern "win64" fn interface(controller: Object, _: Object) -> Object {
        read(controller, 0x10)
    }
    /// The way. The game holds it, and never lets go of the last time.
    pub extern "win64" fn current_way(ways: Object, way: &mut Object) -> bool {
        *way = read(ways, 8);
        *way != 0
    }
    pub extern "win64" fn place_at(_: Object, location: Object, at: Object, _: Object, _: Object) -> Object {
        write(location, 0, [0_u64; 6]);
        write(location, 0, read::<[f32; 3]>(at, 0));
        location
    }
    pub extern "win64" fn closest(_: Object, location: Object, on_way: Object, along: &mut f32) -> bool {
        let Some(is_near) = lock(&DOORWAY).as_ref().map(|doorway| doorway.is_near_way) else {
            // Somebody asks where a marker is on the way.
            let Some((distance, place)) = lock(&ON_WAY)[usize::from(read::<f32>(location, 8) == 1.0)] else {
                return false;
            };
            *along = distance;
            write(on_way, 0, place.to_array());
            return true;
        };
        let from = Vec3::from_array(read(location, 0));
        doorway(|doorway| doorway.asked.borrow_mut().push([from, Vec3::splat(doorway.line)]));
        *along = 3.0;
        is_near
    }
    pub extern "win64" fn find_point(
        _: Object,
        start: f32,
        distance: f32,
        is_forward: bool,
        _: Object,
        location: Object,
    ) -> bool {
        assert!(is_forward && start == 3.0 && distance == doorway(|doorway| doorway.line));
        match doorway(|doorway| doorway.ahead) {
            None => return false,
            Some(Ahead::Here(place)) => write(location, 0, place.to_array()),
            Some(Ahead::Elsewhere) => write(location, 0, [9.0_f32; 3]),
        }
        true
    }
    pub extern "win64" fn cell(_: Object) -> Object {
        let cell = fake(1, &[(0x58, is_same_space as *const c_void)]);
        let holder = room(1);
        write(holder, 0, cell);
        holder
    }
    extern "win64" fn is_same_space(_: Object, _: Object) -> bool {
        doorway(|doorway| doorway.ahead != Some(Ahead::Elsewhere))
    }
    pub extern "win64" fn has_mesh(_: Object) -> bool {
        doorway(|doorway| doorway.has_mesh)
    }
    pub extern "win64" fn straight(_: Object, from: Object, to: &[f32; 3], end: Object, _: Object) -> bool {
        let (from, to) = (Vec3::from_array(read(from, 0)), Vec3::from_array(*to));
        let (is_free, place) = match doorway(|doorway| doorway.straight(from, to)) {
            Straight::Free(place) => (true, place),
            Straight::Blocked(place) => (false, place),
        };
        write(end, 0, place.to_array());
        is_free
    }
    pub extern "win64" fn height(_: Object, at: &[f32; 3], _: Object, _: Object, height: &mut f32) -> bool {
        let found = doorway(|doorway| doorway.height(Vec3::from_array(*at)));
        found.map(|found| *height = found).is_some()
    }

    // Travelling.
    pub extern "win64" fn is_dead(person: Object, _: bool) -> bool {
        about(person).is_dead
    }
    pub extern "win64" fn is_in_fight(person: Object) -> bool {
        about(person).is_in_fight
    }
    pub extern "win64" fn stop_fight(person: Object) {
        did(person, Deed::StopFight);
    }
    pub extern "win64" fn end_interruption(person: Object, _: bool) {
        did(person, Deed::EndInterruption);
    }
    pub extern "win64" fn choose(person: Object, at_once: bool, resets: bool) {
        assert!(!resets);
        did(person, Deed::Choose { at_once });
    }
    pub extern "win64" fn follows(person: Object, leader: Object) -> bool {
        assert_eq!(who(leader), PLAYER);
        about(person).follows
    }
    pub extern "win64" fn leads(person: Object, marker: Object) -> bool {
        assert_eq!(marker, MARKER);
        about(person).leads
    }
    pub extern "win64" fn is_escorting(person: Object) -> bool {
        about(person).is_escorting
    }
    pub extern "win64" fn values() -> Object {
        let values = room(0x60);
        write(values, 0x278, WAITING);
        values
    }
    pub extern "win64" fn value(owner: Object, info: Object) -> f32 {
        assert_eq!(info, WAITING);
        if about(owner - 0x58).waits { 1.0 } else { 0.0 }
    }
    pub extern "win64" fn set_value(owner: Object, info: Object, value: f32) {
        assert_eq!((info, value), (WAITING, 0.0));
        did(owner - 0x58, Deed::StopWaiting);
    }
    pub extern "win64" fn leave_way(person: Object) {
        did(person, Deed::LeaveWay);
    }
    pub extern "win64" fn level(person: Object) -> i32 {
        let about = about(person);
        if about.is_close[usize::from(about.appeared)] { 0 } else { 2 }
    }
    pub extern "win64" fn go_along(person: Object, marker: Object, spaced: bool, seen: bool, _: bool) {
        assert!(!spaced && !seen);
        did(person, Deed::GoAlong(if marker == MOUNTS { Meeting::Mounts } else { Meeting::Player }));
    }
    pub extern "win64" fn find_safe_place(person: Object, _: bool) {
        did(person, Deed::FindSafePlace);
    }

    // All at once.
    /// Everybody who follows the player, in turn.
    pub extern "win64" fn company(lists: Object, leader: Object, company: Object) {
        assert_eq!((lists, who(leader)), (0x55, PLAYER));
        let data = room(COUNT);
        let mut count = 0;
        for place in (0..PEOPLE).filter(|&place| place != PLAYER) {
            write(data, count * 4, things().handles[place]);
            count += 1;
        }
        write(company, 0, data);
        write(company, 0x10, count as u32);
    }
    pub extern "win64" fn halt(person: Object, seconds: f32) {
        assert_eq!(seconds, 1.0);
        did(person, Deed::Halt);
    }
    pub extern "win64" fn hour(_: Object) -> f32 {
        HOUR
    }
    pub extern "win64" fn think_last(process: Object, hour: f32, is_now: bool) {
        assert!(is_now && hour == HOUR - 1.0);
        did(read(process, 0), Deed::ThinkSoon);
    }
    pub extern "win64" fn check_package(process: Object, person: Object, now: bool) {
        assert!(now && read::<Object>(process, 0) == person);
        did(person, Deed::Choose { at_once: true });
    }
    pub extern "win64" fn follows_closely(player: Object, person: Object) -> bool {
        assert_eq!(who(player), PLAYER);
        about(person).follows
    }
    pub extern "win64" fn settle_alarm(_: Object, person: Object, without_alarm: bool) {
        assert!(!without_alarm);
        did(person, Deed::SettleAlarm);
    }

    // Jail.
    pub extern "win64" fn teleport(door: Object) -> Object {
        read(door, 0x70)
    }
    pub extern "win64" fn teleport_cell(teleport: Object) -> Object {
        read(teleport, 0x28)
    }
    #[expect(clippy::too_many_arguments, reason = "the original has so many")]
    pub extern "win64" fn appear(
        _: Object,
        position: &[f32; 3],
        heading: f32,
        pitch: f32,
        cell: Object,
        _: Object,
        _: bool,
        begins_anew: bool,
        _: bool,
    ) {
        assert!(pitch == 0.0 && !begins_anew);
        let space = Some(space_there(cell));
        *lock(&APPEARED) = Some((Appearance { position: Vec3::from_array(*position), heading, space }, None));
    }
    pub extern "win64" fn set_waiting(_: Object, waits: bool) {
        lock(&APPEARED).as_mut().unwrap().1 = Some(waits);
    }

    // Fleeing.
    pub extern "win64" fn new_package(kind: i32) -> Object {
        assert_eq!(kind, 0x12);
        // The speed that a new package has in the game.
        let package = room(0x20);
        write(package, 0x26, 2_u8);
        package
    }
    pub extern "win64" fn set_kind(package: Object, kind: i32) {
        write(package, 0x24, kind as i8);
    }
    pub extern "win64" fn steps(package: Object) -> Object {
        package
    }
    #[expect(clippy::too_many_arguments, reason = "the original has so many")]
    pub extern "win64" fn fill(
        _: Object,
        from: Object,
        distance: f32,
        goal_radius: f32,
        avoided_radius: f32,
        is_quiet: bool,
        faces_danger: bool,
    ) {
        let flight = Flight { from: id(who(from)), distance, goal_radius, avoided_radius, is_quiet, faces_danger };
        *lock(&FLED) = Some((flight, 0));
    }
    pub extern "win64" fn put(_: Object, package: Object, is_made: bool, interrupts: bool, other: bool) {
        assert!(is_made && interrupts && !other);
        lock(&FLED).as_mut().unwrap().1 = package;
    }
}

/// Lets everybody have a made-up class. Afterwards they are what they were.
fn with_classes(game: &mut Game, stubs: &[(usize, *const c_void)], action: impl FnOnce(&Game)) {
    use instead as it;
    const CHANGED: [usize; 4] = [0, 0x58, PROCESS, 0x318];
    with_stubs(game, stubs, |game| {
        let class: Object = read(
            fake(
                1,
                &[
                    (0x600, it::is_dead as *const c_void),
                    (0x7d0, it::put as *const c_void),
                    (0x7f0, it::is_in_fight as *const c_void),
                    (0x800, it::stop_fight as *const c_void),
                ],
            ),
            0,
        );
        let values: Object =
            read(fake(1, &[(8, it::value as *const c_void), (0x48, it::set_value as *const c_void)]), 0);
        let people = &things().objects[..PEOPLE];
        let old: Vec<[Object; 4]> = people.iter().map(|&person| CHANGED.map(|at| read(person, at))).collect();
        for &person in people {
            write(person, 0, class);
            write(person, 0x58, values);
        }
        let lists: Object = read(PROCESS_LISTS, 0);
        write(PROCESS_LISTS, 0, 0x55_usize);
        action(game);
        write(PROCESS_LISTS, 0, lists);
        for (&person, old) in people.iter().zip(old) {
            CHANGED.into_iter().zip(old).for_each(|(at, value)| write(person, at, value));
            write(person, FLAGS, 0_u32);
        }
    });
}

/// What moves somebody, with the way that they have.
fn controller(has_way: bool) -> Object {
    let ways = fake(2, &[(0x10, instead::current_way as *const c_void)]);
    let way = room(2);
    write(way, 0, 2_u32);
    write(ways, 8, if has_way { way } else { 0 });
    let controller = fake(4, &[(0x18, instead::interface as *const c_void)]);
    write(controller, 8, 1_u32);
    write(controller, 0x10, ways);
    controller
}

#[test]
#[ignore = "needs the game's executable"]
fn people_step_aside_for_their_company() {
    const STEP_ASIDE: usize = 0x1_40d8_5f40;
    const STATE: usize = 0x128;
    use instead as it;
    let stubs = [
        (0x1_40d8_5d90, it::line as *const c_void),
        (0x1_4076_8860, it::place_at as *const c_void),
        (0x1_4249_e3b0, it::closest as *const c_void),
        (0x1_4249_eed0, it::find_point as *const c_void),
        (0x1_4248_9a50, it::cell as *const c_void),
        (0x1_40d7_1b70, it::nothing as *const c_void),
        (0x1_4248_9ab0, it::has_mesh as *const c_void),
        (0x1_4248_9a60, it::has_mesh as *const c_void),
        (0x1_4248_de30, it::straight as *const c_void),
        (0x1_4076_b890, it::height as *const c_void),
    ];
    let mut counts = [0_usize; 6];
    with_classes(&mut stage(), &stubs, |game| {
        let person = things().objects[ME];
        let state: Object = read(person, STATE);
        write(person, STATE, read::<Object>(fake(1, &[(0x58, it::radius as *const c_void)]), 0));
        for seed in seeds(20_000) {
            let mut random = Random::new(seed);
            let door = position(&mut random);
            let radius = one_of(&mut random, &[20.0, 32.0, 90.0]);
            // A wall can also be close, or exactly as far away as they are wide.
            let mut look = |is_first: bool| {
                let near = if is_first { one_of(&mut random, &[1.0, 1.0, 4.0]) } else { 4.0 };
                let end = door + Vec3::new(random.between(-radius, radius), radius * 0.5, 0.0) * near;
                let end = if chance(&mut random, 12) { door + Vec3::X * radius } else { end };
                if chance(&mut random, 2) { Straight::Blocked(end) } else { Straight::Free(end) }
            };
            let straight = [look(true), look(false)];
            let here = Ahead::Here(position(&mut random));
            let ours = Doorway {
                line: one_of(&mut random, &[0.0, -20.0, 62.5, 180.0, 900.0]),
                radius,
                has_way: chance(&mut random, 2),
                is_near_way: !chance(&mut random, 4),
                ahead: (!chance(&mut random, 3)).then(|| if chance(&mut random, 4) { Ahead::Elsewhere } else { here }),
                has_mesh: !chance(&mut random, 6),
                straight,
                height: (!chance(&mut random, 3)).then(|| random.between(-90.0, 90.0)),
                asked: RefCell::default(),
            };
            let heading = random.between(-7.0, 7.0);
            let has_controller = ours.has_way || chance(&mut random, 2);
            write(person, 0x318, if has_controller { controller(ours.has_way) } else { 0 });
            *lock(&DOORWAY) = Some(ours.clone());
            let mut place = door.to_array();
            call!(
                game,
                STEP_ASIDE,
                fn(Object, Object, Object, f32, &mut [f32; 3]) -> bool,
                person,
                read(person, CELL),
                0,
                heading,
                &mut place
            );
            let theirs = lock(&DOORWAY).take().unwrap();
            let found = step_aside(door, heading, radius, ours.line, &ours);
            assert_eq!(found.to_array().map(f32::to_bits), place.map(f32::to_bits), "seed {seed}: {ours:?}");
            let looks = |doorway: &Doorway| {
                let asked = doorway.asked.borrow_mut();
                // The game does not ask about the way of somebody without one.
                let skipped = usize::from(!ours.has_way && asked.first().is_some_and(|[_, to]| to.x == ours.line));
                asked[skipped..].iter().map(|asked| asked.map(|at| at.to_array().map(f32::to_bits))).collect::<Vec<_>>()
            };
            assert_eq!(looks(&ours), looks(&theirs), "seed {seed}: {ours:?}");
            let asked = ours.asked.borrow_mut();
            let is_on_way = ours.has_way && ours.is_near_way && ours.ahead.is_some();
            let cases = [
                found == door,
                is_on_way && found != door,
                is_on_way && ours.ahead == Some(Ahead::Elsewhere) && ours.line > 0.0,
                !is_on_way && asked.len() == 3 && asked[2][1] != Vec3::ZERO,
                asked.len() == 4,
                !is_on_way && asked.len() == 3 && asked[2][1] == Vec3::ZERO,
            ];
            counts.iter_mut().zip(cases).for_each(|(count, is_case)| *count += usize::from(is_case));
        }
        write(person, STATE, state);
    });
    assert!(counts.iter().all(|&count| count > 200), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_lead_the_player_to_the_same_places() {
    const LEADS: usize = 0x1_40db_7be0;
    use instead as it;
    extern "win64" fn here(_: Object, location: Object, _: Object) -> Object {
        write(location, 0, [0_u64; 6]);
        location
    }
    /// Where the marker is, in which the third number tells it from the person.
    static MARKER_AT: Mutex<Vec2> = Mutex::new(Vec2::ZERO);
    extern "win64" fn there(_: Object, location: Object, _: Object) -> Object {
        write(location, 0, [0_u64; 6]);
        write(location, 0, lock(&MARKER_AT).extend(1.0).to_array());
        location
    }
    let stubs = [
        (0x1_40da_7080, it::is_escorting as *const c_void),
        (0x1_4076_8570, here as *const c_void),
        (0x1_4076_8620, there as *const c_void),
        (0x1_4249_e3b0, it::closest as *const c_void),
    ];
    let (mut led, mut others) = (0, 0);
    with_classes(&mut stage(), &stubs, |game| {
        *lock(&DOORWAY) = None;
        for seed in seeds(20_000) {
            let mut random = Random::new(seed);
            let mut person = Person::new(&mut random);
            person.is_escorting = !chance(&mut random, 8);
            *lock(&PEOPLE_THERE) = vec![person];
            let has_way = !chance(&mut random, 8);
            let marker = position(&mut random).truncate();
            *lock(&MARKER_AT) = marker;
            let mut offset = || one_of(&mut random, &[0.0, 4999.0, -4999.0, 5000.5, -5000.5, 300.0, -300.0]);
            let closest = marker + Vec2::new(offset(), offset());
            let mut along = || one_of(&mut random, &[0.0, 1.0, 2.5, 7.0]);
            let (at, goal) = (along(), along());
            let (knows_person, knows_marker) = (!chance(&mut random, 8), !chance(&mut random, 8));
            *lock(&ON_WAY) =
                [knows_person.then_some((at, Vec3::ZERO)), knows_marker.then_some((goal, closest.extend(0.0)))];
            write(things().objects[ME], 0x318, controller(has_way));
            let theirs = call!(game, LEADS, fn(Object, Object) -> bool, things().objects[ME], MARKER);
            let way = (has_way && knows_person && knows_marker).then_some(OnWay { person: at, marker: goal, closest });
            let ours = person.is_escorting && way.is_some_and(|way| leads_to(marker, way));
            assert_eq!(ours, theirs, "seed {seed}: {way:?} {marker}");
            if ours { led += 1 } else { others += 1 }
        }
    });
    assert!(led > 1000 && others > 1000, "{led} {others}");
}

/// Everybody is there, and has a mind that knows whose it is.
fn everybody(random: &mut Random) -> Vec<Person> {
    let mut world = World::new(random);
    world.things.iter_mut().for_each(|thing| thing.is_gone = false);
    apply(&world);
    let people: Vec<_> = (0..PEOPLE).map(|_| Person::new(random)).collect();
    for (place, person) in people.iter().enumerate() {
        let object = things().objects[place];
        write(object, FLAGS, if person.is_teammate { TEAMMATE } else { 0 });
        write(object, 0x43e, u8::from(person.is_commanded));
        write(object, PROCESS, {
            let process = room(0x40);
            write(process, 0, object);
            process
        });
    }
    *lock(&PEOPLE_THERE) = people.clone();
    lock(&DID).clear();
    people
}

#[test]
#[ignore = "needs the game's executable"]
fn people_travel_with_the_player() {
    const MOVE_ALL: usize = 0x1_40f0_9e60;
    use instead as it;
    let stubs = [
        (0x1_40d8_92e0, it::end_interruption as *const c_void),
        (0x1_40d7_f980, it::choose as *const c_void),
        (0x1_40da_6f10, it::follows as *const c_void),
        (0x1_40db_7be0, it::leads as *const c_void),
        (0x1_4006_b1f0, it::values as *const c_void),
        (0x1_40da_7080, it::is_escorting as *const c_void),
        (0x1_40da_eec0, it::leave_way as *const c_void),
        (0x1_40d7_3dd0, it::level as *const c_void),
        (0x1_40d8_5230, it::go_along as *const c_void),
        (0x1_40d9_9110, it::find_safe_place as *const c_void),
    ];
    let mut seen = Vec::new();
    with_classes(&mut stage(), &stubs, |game| {
        for seed in seeds(5_000) {
            let mut random = Random::new(seed);
            let people = everybody(&mut random);
            // All four lists of the game, one after the other. Some have nobody.
            let lists = room(0x20);
            let mut order = Vec::new();
            let mut places: Vec<usize> = (0..PEOPLE).filter(|&place| place != PLAYER).collect();
            for list in 0..4 {
                let count = if list == 3 { places.len() } else { random.below(places.len() as u32 + 1) as usize };
                let array = room(4);
                let handles = room(COUNT);
                for (at, place) in places.drain(..count).enumerate() {
                    write(handles, at * 4, things().handles[place]);
                    order.push(place);
                }
                write(array, 0, handles);
                write(array, 0x10, count as u32);
                write(lists, 0xa0 + list * 8, if count == 0 && chance(&mut random, 2) { 0 } else { array });
            }
            let (uses_mounts, has_mounts) = (chance(&mut random, 2), chance(&mut random, 2));
            let mounts = if has_mounts { MOUNTS } else { 0 };
            call!(game, MOVE_ALL, fn(Object, Object, bool, Object), lists, MARKER, uses_mounts, mounts);
            let mut did = Vec::new();
            for place in order {
                take_along(&mut Ours { place, person: people[place], did: &mut did }, uses_mounts && has_mounts);
            }
            assert_eq!(did, *lock(&DID), "seed {seed}: {people:?}");
            for (_, deed) in did {
                if !seen.contains(&deed) {
                    seen.push(deed);
                }
            }
        }
    });
    assert_eq!(seen.len(), 9, "{seen:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn everybody_is_told_the_same_at_once() {
    const PULL: usize = 0x1_4033_dbb0;
    const RECHECK: usize = 0x1_40eb_1a20;
    const GET_READY: usize = 0x1_40f0_a200;
    const MAKE_PEACE: usize = 0x1_40f0_95a0;
    const ADD: usize = 0x1_40da_6e40;
    const FORGET_FOLLOWERS: usize = 0x1_4008_91c0;
    use instead as it;
    let mut game = stage();
    let no_change: usize = read(read(things().objects[0], 0), super::lists::ADD_CHANGE);
    let stubs = [
        (no_change, it::nothing as *const c_void),
        (0x1_40f0_b9b0, it::company as *const c_void),
        (0x1_41b1_0fd0, it::nothing as *const c_void),
        (0x1_41b1_0d00, it::nothing as *const c_void),
        (0x1_41b1_11f0, it::nothing as *const c_void),
        (0x1_41b1_0fc0, it::nothing as *const c_void),
        (0x1_41b1_1250, it::nothing as *const c_void),
        (0x1_40da_eda0, it::halt as *const c_void),
        (0x1_40d1_dae0, it::hour as *const c_void),
        (0x1_40e2_91d0, it::think_last as *const c_void),
        (0x1_40e2_8f80, it::check_package as *const c_void),
        (0x1_40ea_2270, it::follows_closely as *const c_void),
        (0x1_40d7_f980, it::choose as *const c_void),
        (0x1_40f0_94e0, it::settle_alarm as *const c_void),
    ];
    // Lists of the game need what it really does with memory.
    let (for_lists, for_company): (Vec<_>, Vec<_>) =
        stubs.into_iter().partition(|(address, _)| *address >> 16 != 0x1_41b1);
    let mut counts = [0_usize; 4];
    for (stubs, is_company) in [([for_lists.clone(), for_company].concat(), true), (for_lists, false)] {
        with_classes(&mut game, &stubs, |game| {
            let player = things().objects[PLAYER];
            for seed in seeds(3_000) {
                let mut random = Random::new(seed);
                let people = everybody(&mut random);
                let has_mind: Vec<_> = (0..PEOPLE).map(|_| !chance(&mut random, 4)).collect();
                for (place, _) in has_mind.iter().enumerate().filter(|(_, has_mind)| !**has_mind) {
                    write(things().objects[place], PROCESS, 0_usize);
                }
                if is_company {
                    call!(game, PULL, fn());
                    let company = (0..PEOPLE).filter(|&place| place != PLAYER);
                    let ours: Vec<_> = company
                        .flat_map(|place| {
                            pull(people[place].is_in_fight, has_mind[place]).map(move |deed| (place, deed))
                        })
                        .collect();
                    assert_eq!(ours, *lock(&DID), "seed {seed}");
                    counts[0] += ours.len();
                    continue;
                }
                // Some follow the player, in any order.
                let mut lists = FollowerLists::default();
                call!(game, FORGET_FOLLOWERS, fn(Object) -> bool, read::<Object>(player, 0x100));
                for _ in 0..random.below(5) {
                    let place = random.below(PEOPLE as u32) as usize;
                    call!(game, ADD, fn(Object, Object, f32), player, things().objects[place], 1.0);
                    lists.add(key(PLAYER), ListedFollower { person: key(place), distance: 1.0 }, key(PLAYER));
                }
                call!(game, RECHECK, fn(Object), player);
                let place_of = |person| things().keys.iter().position(|&known| known == person).unwrap();
                let ours: Vec<_> = who_rechecks(&lists, key(PLAYER), |person| has_mind[place_of(person)])
                    .map(|person| (place_of(person), Deed::Choose { at_once: true }))
                    .collect();
                assert_eq!(ours, *lock(&DID), "seed {seed}");
                counts[1] += ours.len();

                // The same people are close to the player.
                lock(&DID).clear();
                *lock(&PEOPLE_THERE) = people.clone();
                let process_lists = room(0x10);
                let handles = room(COUNT);
                (0..PEOPLE).for_each(|place| write(handles, place * 4, things().handles[place]));
                write(process_lists, 0x40, handles);
                write(process_lists, 0x50, PEOPLE as u32);
                call!(game, GET_READY, fn(Object), process_lists);
                let readiness = Readiness { is_able: true, is_waiting: false };
                let ours: Vec<_> = (0..PEOPLE)
                    .filter_map(|place| {
                        let leader = people[place].follows.then(|| key(PLAYER));
                        let following = Following { leader, ..Following::default() };
                        Some((place, get_ready(&following, readiness, key(PLAYER))?))
                    })
                    .collect();
                assert_eq!(ours, *lock(&DID), "seed {seed}");
                counts[2] += ours.len();

                lock(&DID).clear();
                call!(game, MAKE_PEACE, fn(Object), process_lists);
                let mut teammates = Teammates::default();
                for (place, person) in people.iter().enumerate() {
                    teammates
                        .load(key(place), Partnership { is_teammate: person.is_teammate, ..Partnership::default() });
                }
                let ours: Vec<_> = make_peace((0..PEOPLE).map(key), &teammates)
                    .map(|(person, deed)| (place_of(person), deed))
                    .collect();
                assert_eq!(ours, *lock(&DID), "seed {seed}");
                counts[3] += ours.len();
            }
            call!(game, FORGET_FOLLOWERS, fn(Object) -> bool, read::<Object>(player, 0x100));
        });
    }
    assert!(counts.iter().all(|&count| count > 3000), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn companions_wait_in_jail() {
    const GO_TO_JAIL: usize = 0x1_40d9_ee60;
    const PACKAGE: usize = 0x20;
    use instead as it;
    let stubs = [
        (0x1_4047_fc20, it::teleport as *const c_void),
        (0x1_400d_ffb0, it::teleport_cell as *const c_void),
        (0x1_400e_00d0, it::nothing as *const c_void),
        (0x1_40d7_7c50, it::appear as *const c_void),
        (0x1_4071_7950, it::set_waiting as *const c_void),
    ];
    let mut counts = [0_usize; 4];
    with_classes(&mut stage(), &stubs, |game| {
        for seed in seeds(3_000) {
            let mut random = Random::new(seed);
            everybody(&mut random);
            let person = things().objects[ME];
            let (has_other_side, leads_on) = (!chance(&mut random, 4), !chance(&mut random, 4));
            let (has_package, waits) = (chance(&mut random, 2), chance(&mut random, 2));
            let place = random.below(2) as usize;
            let inside = Appearance {
                position: position(&mut random),
                heading: random.between(-3.0, 3.0),
                space: Some(space(place)),
            };
            let (marker, outer) = (room(0x10), room(8));
            let other_side = things().objects[PEOPLE];
            write(marker, 0x70, outer);
            write(outer, 8, if has_other_side { things().handles[PEOPLE] } else { 0 });
            let inner = room(8);
            write(inner, 0xc, inside.position.to_array());
            write(inner, 0x18, [0.5, 0.25, inside.heading]);
            let cell = room(8);
            write(cell, 0x14, 0x910 + place as u32);
            write(inner, 0x28, cell);
            let old: Object = read(other_side, 0x70);
            write(other_side, 0x70, if leads_on { inner } else { 0 });
            write(read(person, PROCESS), PACKAGE, if has_package { room(0x20) } else { 0 });
            *lock(&APPEARED) = None;
            call!(game, GO_TO_JAIL, fn(Object, Object, bool), person, marker, waits);
            write(other_side, 0x70, old);
            let ours = go_to_jail((has_other_side && leads_on).then_some(inside), has_package, waits);
            assert_eq!(ours, *lock(&APPEARED), "seed {seed}");
            counts[match ours {
                None => 0,
                Some((_, None)) => 1,
                Some((_, Some(waits))) => 2 + usize::from(waits),
            }] += 1;
        }
    });
    assert!(counts.iter().all(|&count| count > 300), "{counts:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn people_who_stay_away_flee_with_the_same_package() {
    const FLEE: usize = 0x1_40d9_5a50;
    use instead as it;
    let stubs = [
        (0x1_4071_7660, it::new_package as *const c_void),
        (0x1_4071_8190, it::set_kind as *const c_void),
        (0x1_4071_a080, it::steps as *const c_void),
        (0x1_4072_18e0, it::nothing as *const c_void),
        (0x1_4072_1a80, it::fill as *const c_void),
    ];
    with_classes(&mut stage(), &stubs, |game| {
        for seed in seeds(3_000) {
            let mut random = Random::new(seed);
            everybody(&mut random);
            let person = things().objects[ME];
            let danger = random.below(PEOPLE as u32) as usize;
            let flight = Flight {
                from: id(danger),
                distance: random.between(0.0, 900.0),
                goal_radius: random.between(0.0, 900.0),
                avoided_radius: random.between(0.0, 900.0),
                is_quiet: chance(&mut random, 2),
                faces_danger: chance(&mut random, 2),
            };
            let mut before = Package::default();
            before.flags = random.below(u32::MAX);
            before.speed = random.below(4) as u8;
            before.combat_style = (!chance(&mut random, 3)).then_some(Link::new(FormId(0x88)));
            before.quest = (!chance(&mut random, 3)).then_some(Link::new(FormId(0x99)));
            let current = (!chance(&mut random, 4)).then_some(&before);
            if chance(&mut random, 8) && current.is_none() {
                write(person, PROCESS, 0_usize);
            } else {
                let package = room(0x20);
                write(package, 0x20, before.flags);
                write(package, 0x26, before.speed);
                write(package, 0x68, before.combat_style.map_or(0, |style| style.id.0 as usize));
                write(package, 0x70, before.quest.map_or(0, |quest| quest.id.0 as usize));
                write(read(person, PROCESS), 0x20, if current.is_some() { package } else { 0 });
            }
            call!(
                game,
                FLEE,
                fn(Object, Object, f32, f32, f32, bool, bool),
                person,
                things().objects[danger],
                flight.distance,
                flight.goal_radius,
                flight.avoided_radius,
                flight.is_quiet,
                flight.faces_danger
            );
            let (given, theirs) = lock(&FLED).take().unwrap();
            assert_eq!(given, flight, "seed {seed}");
            let ours = flee(FormId(0xff00_0001), &flight, current);
            assert_eq!(ours.content, Content::Steps(made::flee(&flight)));
            assert_eq!(read::<u32>(theirs, 0xc0), ours.action.number() as u32);
            assert_eq!(ours.action, Action::CustomFlee);
            let package = &ours.package;
            let about = (read::<u32>(theirs, 0x20), read::<i8>(theirs, 0x24), read::<u8>(theirs, 0x26));
            assert_eq!(about, (package.flags, package.kind, package.speed), "seed {seed}: {before:?}");
            let links = (read::<usize>(theirs, 0x68), read::<usize>(theirs, 0x70));
            let of = |id: Option<FormId>| id.map_or(0, |id| id.0 as usize);
            let ours = (of(package.combat_style.map(|link| link.id)), of(package.quest.map(|link| link.id)));
            assert_eq!(links, ours, "seed {seed}");
        }
    });
}
