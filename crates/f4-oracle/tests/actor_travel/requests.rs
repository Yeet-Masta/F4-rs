//! Requests for paths, field by field.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::{
    life::{Flight, Interacting},
    movement::{
        controller::{Errand, Terms},
        speed::pace::Quickness,
        travel::{
            flight::{Journey, Maneuver},
            goer::{self, Goal, Goer, Keys, Rider, SearchSettings, Stopping},
        },
    },
};
use f4_forms::{FormId, race::RaceNumbers};
use f4_navigation::{Allowance, ClosedDoors, Facing, PathSettings, Preference, avoid::others::Courtesy};
use f4_oracle::game::{Game, game};
use glam::Vec3;

use super::{
    loaded::loaded,
    original::{Address, Choices, MANY_USERS, answer, begin, bits, call, get, is_complete, memory, object, part, put},
    stage::{
        self, Actor, Did, KNOWS_PATH, ME, PLAYER, PLAYER_FORM, PLAYER_HANDLE, Restored, SETS_GOAL, any_place, cell,
        cell_at, cell_of, made, note, place, process, stand_in,
    },
};

/// A `BSPathingRequest`, with its floats as bits.
#[derive(Clone, Debug, PartialEq)]
pub struct Asked {
    pub kind: Kind,
    pub start: ([u32; 3], Option<[u32; 2]>),
    /// The heading at the start, if it counts, and whether they are already moving.
    pub start_heading: Option<u32>,
    pub goal: ([u32; 3], Option<[u32; 2]>),
    /// What they look at, and how: 0 is not at all, 1 a heading, and 3 a point.
    pub target: [u32; 3],
    pub target_kind: u8,
    /// Whether the goal is only a direction, and how its radius counts: 0 is the edge, 1 a soft one, 2 no matter.
    pub goal_flags: [u8; 2],
    /// Tolerance of the angle, difference of height, radius, pace at the goal.
    pub goal_numbers: [u32; 4],
    pub area: [u32; 4],
    pub road_factor: u32,
    pub tries: u16,
    pub search_flags: u16,
    /// Radius, height, height of floating.
    pub body: [u32; 3],
    /// Who opens doors, and whether doors that are a last resort cost more.
    pub keys: Option<(u32, bool)>,
    pub flags: u32,
    pub moves: u8,
    pub courtesy: (u32, Vec<u32>),
    /// Turning around each axis, pace, getting faster, slower, and turned.
    pub parameters: Option<[u32; 7]>,
    pub animations: [bool; 3],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Way,
    Halt,
    Fly,
    TakeOff,
    /// A request that has no kind of its own.
    Any,
}

/// What tells kinds of requests from each other: the functions that say the kind.
const KINDS: [(Kind, usize); 5] = [
    (Kind::Way, 0x1_4077_b640),
    (Kind::Halt, 0x1_4079_8c50),
    (Kind::Fly, 0x1_4079_26c0),
    (Kind::TakeOff, 0x1_4079_6180),
    (Kind::Any, 0x1_424c_2270),
];

/// The numbers that these functions give.
pub struct Kinds([(Kind, u32); 5]);

impl Kinds {
    pub fn new(game: &Game) -> Self {
        // SAFETY: these functions take nothing and give a number.
        Self(
            KINDS.map(|(kind, address)| unsafe {
                (kind, game.function::<unsafe extern "win64" fn() -> u32>(address)())
            }),
        )
    }
}

/// Reads a request of the game.
pub fn read(game: &Game, request: Address) -> Asked {
    read_with(&Kinds::new(game), request)
}

pub fn read_with(kinds: &Kinds, request: Address) -> Asked {
    // SAFETY: a table of functions, of which the second gives the kind.
    let number = unsafe {
        let functions: *const unsafe extern "win64" fn(Address) -> u32 = get(request, 0);
        (*functions.add(1))(request)
    };
    let kind = kinds.0.iter().find(|(_, other)| *other == number);
    let (start_flags, goal_flags) = (get::<u8>(request, 0x3b), get::<u8>(request, 0x83));
    let spot = |offset| (bits(Vec3::from(get::<[f32; 3]>(request, offset))), cell_at(part(request, offset)));
    let count = get::<u32>(request, 0xf0) as usize;
    let list = if get::<u32>(request, 0xe0) >> 31 == 1 { part(request, 0xe8) } else { get(request, 0xe8) };
    let keys: Address = get(request, 0xd0);
    let parameters: Address = get(request, 0x100);
    Asked {
        kind: kind.map_or(Kind::Way, |(kind, _)| *kind),
        start: spot(0x10),
        start_heading: (start_flags & 1 != 0).then(|| get(request, 0x40)),
        goal: spot(0x58),
        target: get(request, 0x48),
        target_kind: goal_flags >> 2 & 3,
        goal_flags: [get::<u8>(request, 0x82) & 2, goal_flags & 3],
        goal_numbers: [get(request, 0x54), get(request, 0x88), get(request, 0x8c), get(request, 0x90)],
        area: get(request, 0xa0),
        road_factor: get(request, 0xb0),
        tries: get(request, 0xb8),
        search_flags: get(request, 0xba),
        body: get(request, 0xc0),
        keys: (!keys.is_null()).then(|| (get(keys, 0x10), get(keys, 0x40))),
        flags: get(request, 0xd8),
        moves: get(request, 0xdc),
        courtesy: (get::<u32>(request, 0xf8) & 3, (0..count).map(|number| get(list, number * 4)).collect()),
        parameters: (!parameters.is_null()).then(|| get(parameters, 0x10)),
        animations: get(request, 0x138),
    }
}

/// What our request would be in the game.
pub fn theirs(errand: &Errand, maneuver: Option<&Maneuver>, keys: Option<Keys>) -> Asked {
    let Errand { search, task, others, turn, turn_acceleration, terms } = errand;
    let (request, walker) = (&search.request, &search.walker);
    let goal = &request.goal;
    assert_eq!(task.goal, *goal);
    assert_eq!((task.start, task.radius), (request.start.position, walker.radius));
    assert_eq!(others.pace, Some(task.usual.pace));
    let bit = |is_set: bool, place: u32| u32::from(is_set) << place;
    let allowance = [
        (Allowance::INCOMPLETE, 0),
        (Allowance::GAPS, 1),
        (Allowance::MIDDLES, 2),
        (Allowance::LOADED, 8),
        (Allowance::MOVE_GOAL, 10),
    ];
    let allowance: u32 = allowance.iter().map(|&(flag, place)| bit(request.allowance.contains(flag), place)).sum();
    let settings = PathSettings::default();
    let (road_factor, roads) = match request.preference {
        Preference::Seek => (settings.preferred_in_line, 1 << 3),
        Preference::Avoid => (settings.avoided, 1 << 5),
    };
    let flies = if maneuver.is_some() { 1 << 6 | 1 << 9 } else { 0 };
    let doors = match walker.closed_doors {
        ClosedDoors::Open => 1,
        ClosedDoors::Avoid => 2,
        ClosedDoors::IfAllowed => 3,
    };
    let (target, target_kind) = match goal.facing {
        None => ([0; 3], 0),
        Some(Facing::Heading(heading)) => ([heading.to_bits(), 0, 0], 1),
        Some(Facing::Toward(point)) => (bits(point), 3),
    };
    let quickness = [task.usual.pace, task.usual.acceleration, task.deceleration, *turn_acceleration];
    let parameters: Vec<_> = turn.to_array().into_iter().chain(quickness).map(f32::to_bits).collect();
    let area = request.area.map_or([f32::MAX; 4], |area| area.center.extend(area.radius).to_array());
    let is_halt = terms.contains(Terms::IS_HALT);
    let manner = task.manner;
    Asked {
        kind: match maneuver {
            None if is_halt => Kind::Halt,
            None => Kind::Way,
            Some(Maneuver::TakeOff { .. }) => Kind::TakeOff,
            Some(_) => Kind::Fly,
        },
        start: (bits(request.start.position), Some(cell_of(request.start.place))),
        start_heading: request.start.heading.map(f32::to_bits),
        goal: (bits(goal.position), Some(cell_of(goal.place))),
        target,
        target_kind,
        goal_flags: [if task.is_open { 2 } else { 0 }, if is_halt { 2 } else { u8::from(task.is_soft) }],
        goal_numbers: [task.facing_tolerance, goal.height_difference, goal.radius, task.end_pace].map(f32::to_bits),
        area: area.map(f32::to_bits),
        road_factor: road_factor.to_bits(),
        tries: request.tries,
        search_flags: (allowance | roads | flies) as u16,
        body: [walker.radius, walker.height, task.float_height.unwrap_or(0.0)].map(f32::to_bits),
        keys: keys.map(|keys| match keys {
            Keys::Own => (ME, true),
            Keys::OfPlayer => (PLAYER_FORM, false),
        }),
        flags: 1
            | doors << 2
            | bit(terms.contains(Terms::STAYS_AS_IT_IS), 9)
            | bit(terms.contains(Terms::MAY_WARP), 10),
        moves: walker.moves.bits(),
        courtesy: match &others.courtesy {
            Courtesy::Usual => (0, Vec::new()),
            Courtesy::None => (1, Vec::new()),
            Courtesy::Also(list) => (2, list.iter().map(|form| form.0).collect()),
            Courtesy::Except(list) => (3, list.iter().map(|form| form.0).collect()),
        },
        parameters: parameters.try_into().ok(),
        animations: [manner.corrects_start, manner.needs_start, manner.skips_end],
    }
}

/// What else the original asks for a request.
#[derive(Clone, Debug, Default)]
pub struct Company {
    pub rider: Rider,
    pub is_ridden: bool,
    pub follows_player: bool,
    pub avoids_player: bool,
    pub has_furniture: bool,
    pub interacting: Interacting,
    pub attention: u8,
    /// What they are on already, and whether they still go it. Whether it has failed and whether it is done.
    pub now: Address,
    pub is_on_way: bool,
    pub has_failed: bool,
    pub is_done: bool,
    pub wants_to_move: bool,
    pub accepts: bool,
}

// SAFETY: the address is only used by the thread that has made the object.
thread_local! {
    pub static COMPANY: RefCell<Option<Company>> = const { RefCell::new(None) };
}

pub fn company<R>(ask: impl FnOnce(&Company) -> R) -> R {
    COMPANY.with_borrow(|company| ask(company.as_ref().unwrap_or_else(|| std::process::abort())))
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn rider(_: Address, rider: *mut Address) -> bool {
        let Rider::Known(form) = company(|company| company.rider) else { return false };
        let other = object(&[]);
        put(other, place::FORM, form.0);
        put(other, 0x28, MANY_USERS);
        // SAFETY: the game passes an empty smart pointer.
        unsafe { rider.write(other) };
        true
    }

    pub unsafe extern "win64" fn follows(_: Address, _: Address) -> bool {
        company(|company| company.follows_player)
    }

    pub unsafe extern "win64" fn furniture(_: Address, handle: Address) -> Address {
        // SAFETY: the game passes a place for a handle.
        unsafe { answer(handle, u32::from(company(|company| company.has_furniture))) };
        handle
    }

    pub unsafe extern "win64" fn exits(_: Address, _: Address, _: bool) {
        note(Did::ChooseExits);
    }

    pub unsafe extern "win64" fn keys(keys: Address, handle: *const u32, respects: bool) -> Address {
        let keys_like = object(&[]);
        put(keys, 0, get::<Address>(keys_like, 0));
        put(keys, 8, MANY_USERS);
        // SAFETY: the game passes a handle.
        put(keys, 0x10, unsafe { *handle });
        put(keys, 0x40, respects);
        keys
    }

    /// `IMovementSetGoal::SetGoal`.
    pub unsafe extern "win64" fn set_goal(_: Address, request: *const Address) -> bool {
        REQUESTS.with_borrow_mut(|requests| {
            // SAFETY: the game passes a smart pointer. The request is kept, so that the test can read it.
            let request = unsafe { *request };
            put(request, 8, get::<u32>(request, 8) + 1);
            requests.push(request);
        });
        company(|company| company.accepts)
    }

    /// `IMovementQueryPathingState::GetCurrentRequest`.
    pub unsafe extern "win64" fn current(_: Address, request: *mut Address) -> bool {
        let now = company(|company| company.now);
        // SAFETY: the game passes an empty smart pointer.
        unsafe { request.write(now) };
        !now.is_null()
    }

    /// Whether the request is done: 0 if not, and 1 if so.
    pub unsafe extern "win64" fn is_done(_: Address, _: Address) -> u32 {
        company(|company| company.is_done).into()
    }

    pub unsafe extern "win64" fn has_failed(_: Address, _: Address) -> u32 {
        company(|company| company.has_failed).into()
    }

    pub unsafe extern "win64" fn is_on_way(_: Address) -> bool {
        company(|company| company.is_on_way)
    }

    pub unsafe extern "win64" fn wants_to_move(_: Address) -> bool {
        company(|company| company.wants_to_move)
    }

    pub unsafe extern "win64" fn listen(_: Address, _: Address) -> u32 {
        LISTENER
    }

    pub unsafe extern "win64" fn world_of(thing: Address) -> Address {
        get(thing, 0x1f8)
    }

    pub unsafe extern "win64" fn here(_: Address, spot: Address) {
        stage::actor(|actor| stage::put_place(spot, actor.position, actor.place));
    }

    pub unsafe extern "win64" fn way(_: Address) -> f32 {
        stage::actor(|actor| actor.movement_heading)
    }
}

/// The number that who waits for a path gets.
const LISTENER: u32 = 99;

thread_local! {
    /// The requests that the game has handed over.
    pub static REQUESTS: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
}

pub fn prepare(game: &mut Game) -> [Restored; 2] {
    let body = stage::prepare(game);
    let company = stand_in! { *game,
        0x1_40e0_f3d0 => answers::rider,
        0x1_40ea_2270 => answers::follows,
        0x1_40e7_53a0 => answers::furniture,
        0x1_40f2_1f20 => answers::exits,
        0x1_4077_9cf0 => answers::keys,
        0x1_424c_bac0 => answers::wants_to_move,
        0x1_4253_2b80 => answers::listen,
        0x1_4040_f290 => answers::world_of,
        0x1_424c_b530 => answers::way,
    };
    // This stays when a test forgets its objects.
    let player: Address = vec![0_u128; 0x100].leak().as_mut_ptr().cast();
    put(player, place::FORM, PLAYER_FORM);
    // SAFETY: the game has a pointer and a handle there.
    unsafe {
        *game.global::<Address>(PLAYER) = player;
        *game.global::<u32>(PLAYER_HANDLE) = PLAYER_FORM;
    }
    [body, company]
}

/// The game's controller of somebody, which only takes requests and says how far they are.
pub fn parts() -> [(usize, Address); 2] {
    let goals = object(&[(1, answers::set_goal as *const c_void)]);
    let paths = object(&[
        (1, answers::current as *const c_void),
        (3, answers::is_done as *const c_void),
        (4, answers::has_failed as *const c_void),
        (11, answers::is_on_way as *const c_void),
    ]);
    [(SETS_GOAL, goals), (KNOWS_PATH, paths)]
}

/// Who goes, as the port wants to have them.
pub fn ours(actor: &Actor, company: &Company) -> Goer {
    let nature = actor.nature;
    let [acceleration, deceleration, turn_acceleration] = actor.seconds;
    let race = RaceNumbers { acceleration, deceleration, turn_acceleration, ..RaceNumbers::default() };
    Goer {
        position: actor.position,
        place: actor.place.unwrap(),
        nature,
        moves: goer::moves(nature, actor.may_swim, actor.is_large),
        flight: actor.flight,
        path_radius: goer::path_radius(actor.width),
        flight_radius: actor.scale * actor.flight_radius,
        height: actor.height,
        float_height: actor.float_height,
        angle_tolerance: Some(actor.angle_tolerance),
        opens_doors: actor.opens_doors,
        pace: actor.pace,
        quickness: Quickness::of(Some(&race)),
        rider: if company.is_ridden { company.rider } else { Rider::None },
        ignored_player: (!company.avoids_player).then_some(FormId(PLAYER_FORM)),
        follows_player: company.follows_player,
        exits: Vec::new(),
        tries: SearchSettings::default().tries as u16,
    }
}

/// Somebody, both for the game and for us.
struct Both<'g> {
    game: &'g Game,
    actor: Actor,
    company: Company,
    goer: Goer,
    me: Address,
}

impl<'g> Both<'g> {
    fn any(game: &'g Game, choices: &mut Choices) -> Self {
        let actor = Actor::any(choices);
        Self::new(game, actor, choices)
    }

    fn new(game: &'g Game, actor: Actor, choices: &mut Choices) -> Self {
        begin();
        REQUESTS.take();
        let mut flag = |one_in| choices.one_in(one_in);
        let [is_ridden, follows_player, ignores_player, has_furniture, is_on_way, has_failed, is_done, wants_to_move] =
            [3, 3, 3, 2, 2, 3, 2, 2].map(&mut flag);
        let company = Company {
            rider: if flag(3) { Rider::Unknown } else { Rider::Known(FormId(40 + choices.0.below(3))) },
            is_ridden,
            follows_player,
            avoids_player: !ignores_player,
            has_furniture,
            interacting: Interacting::from_number(choices.0.below(4) as u8),
            attention: choices.0.below(3) as u8,
            now: ptr::null_mut(),
            is_on_way,
            has_failed,
            is_done,
            wants_to_move,
            accepts: !choices.one_in(4),
        };
        let me = made(&actor, &[], &parts());
        put(me, place::STANCE, (company.interacting as u32) << 18);
        put(me, place::FLAGS, u32::from(is_ridden) << 1);
        put(process(me), place::LEVEL, company.attention);
        put(get::<Address>(process(me), 8), 0x4ba, company.avoids_player);
        COMPANY.replace(Some(company.clone()));
        let goer = ours(&actor, &company);
        Self { game, actor, company, goer, me }
    }

    /// Lets the game have a request already, which is the last one that it has made.
    fn keep(&mut self) -> Address {
        let request = REQUESTS.take().pop().expect("the game has asked for something");
        self.company.now = request;
        COMPANY.replace(Some(self.company.clone()));
        stage::done();
        // The smart pointers of the game must not free it.
        put(request, 8, MANY_USERS);
        request
    }

    fn mover(&self) -> Address {
        get(self.me, place::MOVER)
    }

    /// What the game has asked for, and whether it has looked for exits.
    fn asked(&self) -> Option<(Asked, bool)> {
        assert!(is_complete());
        let chose = stage::done().contains(&Did::ChooseExits);
        REQUESTS.with_borrow(|requests| requests.last().map(|request| (read(self.game, *request), chose)))
    }

    fn check(&self, errand: &Errand, maneuver: Option<&Maneuver>) {
        let (asked, chose_exit) = self.asked().expect("the game asks for a path");
        assert_eq!(theirs(errand, maneuver, Some(self.goer.keys())), asked, "{:?}", self.company);
        let Company { has_furniture, interacting, attention, .. } = self.company;
        let leaves_by_exit = goer::leaves_by_exit(has_furniture, interacting, self.actor.flight, attention == 0);
        assert_eq!(chose_exit, leaves_by_exit);
    }

    /// Lets the game go to a goal.
    fn go(&self, goal: &Goal) -> bool {
        let place = cell(Some(goal.place));
        let radius = goal.radius.unwrap_or(-1.0);
        let at = goal.position.to_array();
        let Some(heading) = goal.heading else {
            return call!(self.game, 0x1_40f1_ee00,
                (Address, *const [f32; 3], Address, Address, f32, Address) -> bool,
                self.mover(), &at, place, ptr::null_mut(), radius, ptr::null_mut());
        };
        call!(self.game, 0x1_40f1_f0d0,
            (Address, *const [f32; 3], Address, Address, f32, f32, f32, Address) -> bool,
            self.mover(), &at, place, ptr::null_mut(), heading, radius,
            goal.tolerance.unwrap_or(f32::MIN_POSITIVE), ptr::null_mut())
    }
}

pub fn any_goal(choices: &mut Choices) -> Goal {
    let heading = choices.one_in(2).then(|| choices.between(-7.0, 7.0));
    Goal {
        position: choices.vector(9000.0),
        place: any_place(choices),
        radius: choices.one_in(2).then(|| choices.between(-10.0, 500.0)),
        heading,
        tolerance: heading.filter(|_| choices.one_in(2)).map(|_| choices.between(0.0, 1.0)),
    }
}

/// Somebody whom nobody rides and who follows nobody.
pub fn any_goer(actor: &Actor) -> Goer {
    ours(actor, &Company { avoids_player: true, ..Company::default() })
}

/// Anything that somebody asks for, who looks anywhere at the goal.
pub fn any_errand(choices: &mut Choices, actor: &Actor) -> Errand {
    let goer = any_goer(actor);
    let mut errand = goer.errand(&any_goal(choices), Vec::new());
    if choices.one_in(3) {
        let goal = &mut errand.search.request.goal;
        let to = if choices.one_in(6) { Vec3::ZERO } else { choices.vector(900.0) };
        goal.facing = Some(Facing::Toward(goal.position + to));
        errand.task.goal = *goal;
    }
    errand
}

#[test]
#[ignore = "needs the game"]
fn people_ask_for_the_same_ways() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(1);
    for _ in 0..20_000 {
        let both = Both::any(&game, &mut choices);
        let goal = any_goal(&mut choices);
        let accepted = both.go(&goal);
        assert_eq!(accepted, both.company.accepts);
        let mut journey = Journey::to(&both.goer, &goal);
        if goal.heading.is_some() {
            // The original has no way through the air that ends in a heading.
            journey.maneuver = None;
        }
        both.check(&journey.errand, journey.maneuver.as_ref());
    }
}

#[test]
#[ignore = "needs the game"]
fn people_of_all_races_ask_for_the_same_ways() {
    let (loaded, mut game) = (loaded(), game());
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(7);
    let mut count = 0;
    for race in loaded.forms.races.iter() {
        for _ in 0..40 {
            let actor = Actor::of_race(race, loaded.address(race.id), &mut choices);
            let both = Both::new(&game, actor, &mut choices);
            let goal = any_goal(&mut choices);
            both.go(&goal);
            let mut journey = Journey::to(&both.goer, &goal);
            if goal.heading.is_some() {
                journey.maneuver = None;
            }
            both.check(&journey.errand, journey.maneuver.as_ref());
            // The state of somebody says the same about them, for whoever avoids them.
            let state = both.me.wrapping_byte_add(place::STATE);
            let radius = call!(game, 0x1_40dc_3530, (Address) -> f32, state);
            assert_eq!(both.goer.path_radius.to_bits(), radius.to_bits());
        }
        count += 1;
    }
    assert!(count > 100, "only {count} races");
}

#[test]
#[ignore = "needs the game"]
fn people_stop_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(2);
    let mut counts = [0; 2];
    for _ in 0..20_000 {
        let mut both = Both::any(&game, &mut choices);
        let braking = choices.between(0.0, 4.0);
        let stop = |both: &Both<'_>| call!(game, 0x1_40f1_f460, (Address, f32), both.mover(), braking);
        let halt = both.goer.halt(braking);
        let way = both.goer.errand(&any_goal(&mut choices), Vec::new());
        let now = match choices.0.below(3) {
            0 => None,
            1 => {
                both.go(&any_goal(&mut choices));
                both.keep();
                Some(&way)
            }
            _ => {
                both.company.wants_to_move = true;
                COMPANY.replace(Some(both.company.clone()));
                stop(&both);
                both.keep();
                Some(&halt)
            }
        };
        stop(&both);
        let Company { is_on_way, wants_to_move, .. } = both.company;
        let has_to = goer::has_to_brake(now, is_on_way, wants_to_move);
        counts[usize::from(has_to)] += 1;
        let asked = both.asked().map(|(asked, _)| asked);
        assert_eq!(asked, has_to.then(|| theirs(&halt, None, None)), "{:?}", (both.company, now.map(|now| now.terms)));
    }
    assert!(counts.iter().all(|count| *count > 1000), "{counts:?}");
}

#[test]
#[ignore = "needs the game"]
fn people_ask_to_take_off_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(3);
    for _ in 0..10_000 {
        let mut both = Both::any(&game, &mut choices);
        let journey = Journey::take_off(&both.goer);
        let take_off = |both: &Both<'_>| call!(game, 0x1_40da_c560, (Address), both.me);
        let now = if choices.one_in(2) {
            None
        } else if choices.one_in(2) {
            both.go(&Goal::new(Vec3::ONE, both.goer.place));
            both.keep();
            Some(Journey::to(&both.goer, &Goal::new(Vec3::ONE, both.goer.place)))
        } else {
            take_off(&both);
            both.keep();
            Some(journey.clone())
        };
        let wants = now.as_ref().is_some_and(|now| now.is_take_off(both.company.has_failed));
        assert_eq!(call!(game, 0x1_40da_c6c0, (Address) -> bool, both.me), wants);
        take_off(&both);
        if wants {
            assert_eq!(both.asked(), None);
        } else {
            both.check(&journey.errand, journey.maneuver.as_ref());
        }
    }
}

#[test]
#[ignore = "needs the game"]
fn people_go_as_slowly_for_scripts() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(4);
    for _ in 0..10_000 {
        let both = Both::any(&game, &mut choices);
        let pace = choices.one_of(&[-1.0, 0.0, 1.0, 1.1, 0.3, 0.7]);
        let goal = Goal::new(choices.vector(9000.0), any_place(&mut choices));
        let thing = memory(0x200);
        put(thing, place::POSITION, goal.position.to_array());
        put(thing, place::CELL, cell(Some(goal.place)));
        let listener = call!(game, 0x1_40db_2480, (Address, Address, f32) -> u32, both.me, thing, pace);
        let errand = both.goer.errand_at(&goal, pace);
        let waits = errand.is_some() && both.company.accepts;
        assert_eq!(listener, if waits { LISTENER } else { u32::MAX });
        match errand {
            Some(errand) => both.check(&errand, None),
            None => assert_eq!(both.asked(), None),
        }
    }
}

#[test]
#[ignore = "needs the game"]
fn people_ask_again_in_the_same_way() {
    let mut game = game();
    let _restored = prepare(&mut game);
    let mut choices = Choices::new(5);
    for _ in 0..10_000 {
        let mut both = Both::any(&game, &mut choices);
        let goal = any_goal(&mut choices);
        both.go(&goal);
        let before = both.keep();
        let errand = both.goer.errand(&goal, Vec::new());
        let maneuver =
            (both.goer.flight != Flight::None && both.goer.flight != Flight::Perching && goal.heading.is_none())
                .then_some(Maneuver::Cruise);
        // They have moved since then.
        let (position, place) = (choices.vector(5000.0), any_place(&mut choices));
        (both.actor.position, both.actor.place) = (position, Some(place));
        stage::set_actor(&both.actor);

        let only_if_busy = choices.one_in(2);
        call!(game, 0x1_40dc_5130, (Address, bool), both.me, only_if_busy);
        let is_asked = !(only_if_busy && both.company.is_done);
        let asked = both.asked().map(|(asked, _)| asked);
        let anew = goer::anew(&errand, position, place);
        let keys = Some(both.goer.keys());
        assert_eq!(asked, is_asked.then(|| theirs(&anew, maneuver.as_ref(), keys)));

        // The same request, brought up to date.
        let state = object(&[(2, answers::here as *const c_void)]);
        let mut renewed = errand;
        goer::renew(&mut renewed, position, place, both.actor.movement_heading);
        // The function at the end is an empty one of all requests.
        call!(game, 0x1_40dc_3990, (Address, *const Address) -> bool, state, &before);
        assert_eq!(read(&game, before), theirs(&renewed, maneuver.as_ref(), keys));
        assert!(is_complete());
    }
}

#[test]
#[ignore = "needs the game"]
fn people_stop_at_the_same_time() {
    thread_local!(static MOUNT: RefCell<Option<Flight>> = const { RefCell::new(None) });
    unsafe extern "win64" fn mount(_: Address, mount: *mut Address) -> bool {
        let Some(flight) = MOUNT.with_borrow(|mount| *mount) else { return false };
        let other = memory(0x1000);
        put(other, 0x28, MANY_USERS);
        put(other, place::LIFE, (flight as u32) << 14);
        // SAFETY: the game passes an empty smart pointer.
        unsafe { mount.write(other) };
        true
    }
    unsafe extern "win64" fn brake(_: Address, braking: f32) {
        stage::log("brake", [braking.to_bits()]);
    }
    unsafe extern "win64" fn forget(_: Address) {
        stage::log("forget", []);
    }
    unsafe extern "win64" fn sprint(_: Address, _: Address, wants: bool) {
        stage::log("sprint", [wants.into()]);
    }

    let mut game = game();
    let _body = stage::prepare(&mut game);
    let _movers = stand_in! { game,
        0x1_40e0_f2c0 => mount,
        0x1_40f1_f460 => brake,
        0x1_40f1_f820 => forget,
        0x1_4081_d3d0 => sprint,
    };
    let mut choices = Choices::new(6);
    for _ in 0..2_000 {
        begin();
        let actor = Actor::any(&mut choices);
        let me = made(&actor, &[], &[]);
        let is_somewhere = !choices.one_in(3);
        put(me, place::CELL, if is_somewhere { memory(0x100) } else { ptr::null_mut() });
        let ridden = choices.one_in(2).then(|| Flight::from_number(choices.0.below(7) as u8));
        MOUNT.replace(ridden);
        let braking = choices.between(0.0, 4.0);
        call!(game, 0x1_40da_eda0, (Address, f32), me, braking);
        let sprint = Did::Other("sprint", vec![0]);
        let stop = match Stopping::of(is_somewhere, actor.flight, ridden) {
            Stopping::Brakes => Some(Did::Other("brake", vec![braking.to_bits()])),
            Stopping::ForgetsPath => Some(Did::Other("forget", Vec::new())),
            Stopping::FliesOn => None,
        };
        assert_eq!(stage::done(), stop.into_iter().chain([sprint]).collect::<Vec<_>>());
        assert!(is_complete());
    }
}
