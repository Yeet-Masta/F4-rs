//! People on patrol.

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_ai::{
    life::{Flight, Movement},
    packages::{
        places::{Kind, Nearness, Space},
        tree::{
            Outcome, Turn,
            walk::{
                follow::SearchKey,
                order::{Order, Walker, WayKey, Where},
                patrol::{Inputs, Patrol, PatrolSettings, Patroller, Post, Scene, Sentry},
                route::{Posts, Stage},
            },
        },
    },
};
use f4_core::random::Random;
use f4_navigation::{Footing, Path, PathPoint};
use f4_oracle::game::Game;
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::{
    escort::USUAL,
    events::{self, asked, did},
    follow::IS_VALID,
    handle, handle_of, handles, key, made_up_world,
    memory::{Address, class, get, object, put},
    package::{self, People, Theirs},
    people::{self, PROCESS, Person, STATE},
    places,
    route::{self, MADE, Made, User},
    thing, walks_as_us,
    wander::{any_on_way, any_position},
    ways::{self, Us, Ways},
};

/// What replaces functions of the game here.
pub const STAND_INS: &[(usize, *const c_void)] = &[
    (0x1_40d7_1c70, can_take_off as _),
    (0x1_40da_c770, take_off as _),
    (0x1_40da_c8e0, stop_flying as _),
    (0x1_40d8_9c60, can_move as _),
    (0x1_40d7_1a40, is_flier as _),
    (0x1_40d8_12f0, land as _),
    (0x1_40da_f7a0, is_way_valid as _),
    (0x1_40e7_5370, chosen_furniture as _),
    (0x1_40e7_53a0, furniture as _),
    (0x1_406b_f130, factories as _),
    (0x1_4070_98a0, begin_marker as _),
    (0x1_4070_9980, use_marker as _),
    (0x1_406f_fdd0, nothing as _),
    (0x1_406f_fe80, nothing as _),
    (0x1_4070_00e0, go_on_sitting_down as _),
    (0x1_4072_9620, set_kind_of_target as _),
    (0x1_4072_96a0, sit_down as _),
    (0x1_4009_3b50, seconds_of_post as _),
    (0x1_406a_2db0, may_set_out as _),
    (0x1_40e4_5df0, looks_at_something as _),
    (0x1_40d8_72f0, pace as _),
    (0x1_40e3_b410, forget_pause as _),
    (0x1_40e3_5d50, keep_idle as _),
    (0x1_40e2_90b0, seconds_since as _),
    (0x1_40da_eec0, nothing as _),
    (0x1_40d8_5230, warp as _),
    (0x1_4076_acd0, distance_through_doors as _),
    (0x1_40d8_7060, speed as _),
    (0x1_403e_b220, is_same_space as _),
    (0x1_40da_dfb0, mover as _),
    (0x1_4249_11e0, straight_path as _),
    (0x1_40f1_f300, go_straight as _),
    (0x1_4000_da30, drop_queue as _),
    (0x1_40d8_6550, flight_radius as _),
];

/// What the base of a reference has: its type, and bits for furniture.
const BASE: usize = 0xe0;
const BASE_TYPE: usize = 0x1a;
const FURNITURE_BITS: usize = 0x17c;
/// Where a process has its package here, and its actor.
const PACKAGE: usize = 0x20;
const ACTOR: usize = 0x1f8;
const NUMBER: usize = 0x14;
const FLAGS: usize = 0x10;
const EXTRA: usize = 0x100;
/// Where the game has these things.
const X_MARKER: usize = 0x1_459d_6f18;
const SEARCHES: usize = 0x1_45a0_1710;
const NAMES: [usize; 2] = [0x1_45a0_3200, 0x1_45a0_31f8];

thread_local! {
    /// Whether somebody of this test is on patrol now.
    pub static IS_RUNNING: Cell<bool> = const { Cell::new(false) };
    static WORLD: RefCell<State> = RefCell::default();
    /// What the game looks for.
    static REQUESTS: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
}

/// What is true besides what all tests know.
#[derive(Clone, Debug)]
pub struct State {
    pub posts: Vec<Post>,
    can_take_off: bool,
    can_move: bool,
    is_flier: bool,
    flight: Flight,
    is_way_valid: bool,
    /// The furniture that somebody is on, and that they have chosen.
    furniture: [u32; 2],
    looks_at_something: bool,
    has_idles: bool,
    package_has_speed: bool,
    pace: f32,
    speed: f32,
    seconds_since: f32,
}

impl Default for State {
    fn default() -> Self {
        Self {
            posts: Vec::new(),
            can_take_off: false,
            can_move: true,
            is_flier: false,
            flight: Flight::None,
            is_way_valid: true,
            furniture: [0; 2],
            looks_at_something: false,
            has_idles: false,
            package_has_speed: false,
            pace: 1.0,
            speed: 0.0,
            seconds_since: 0.0,
        }
    }
}

fn world<R>(answer: impl FnOnce(&State) -> R) -> R {
    WORLD.with_borrow(answer)
}

macro_rules! answers {
    ($($name:ident -> $type:ty;)*) => {$(
        unsafe extern "win64" fn $name(_: Address) -> $type {
            world(|world| world.$name)
        }
    )*};
}
answers! {
    can_take_off -> bool;
    can_move -> bool;
    pace -> f32;
    speed -> f32;
    seconds_since -> f32;
}

unsafe extern "win64" fn is_way_valid(_: Address) -> bool {
    if crate::travel::IS_RUNNING.get() { crate::travel::is_way_valid() } else { world(|world| world.is_way_valid) }
}

unsafe extern "win64" fn is_flier(_: Address) -> u32 {
    world(|world| world.is_flier.into())
}

unsafe extern "win64" fn looks_at_something(_: Address) -> u32 {
    if crate::travel::IS_RUNNING.get() {
        return crate::travel::looks_at_something().into();
    }
    world(|world| world.looks_at_something.into())
}

unsafe extern "win64" fn nothing(_: Address) {}

unsafe extern "win64" fn take_off(_: Address, how: u32) {
    assert_eq!(how, Flight::Cruising as u32);
    did("take off", []);
}

unsafe extern "win64" fn stop_flying(_: Address, at_once: bool) {
    assert!(at_once);
    did("stop flying", []);
}

unsafe extern "win64" fn land(_: Address, point: Address, _: bool, searches: bool) {
    crate::travel::note_landing(searches);
    did("land", [handle_of(point) as f32]);
}

unsafe extern "win64" fn furniture(_: Address, found: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { found.write(world(|world| world.furniture[0])) };
    found
}

unsafe extern "win64" fn chosen_furniture(_: Address, found: *mut u32) -> *mut u32 {
    // SAFETY: as above.
    unsafe { found.write(world(|world| world.furniture[1])) };
    found
}

/// Stands for the list of all that makes states of procedures. It has those for idle markers and for furniture.
unsafe extern "win64" fn factories() -> Address {
    thread_local!(static FACTORIES: Cell<Address> = const { Cell::new(0) });
    /// The end of the list for a name.
    const END: usize = 0x18;
    FACTORIES.with(|factories| {
        if factories.get() == 0 {
            let keep = |words: usize| Box::leak(vec![0_u64; words].into_boxed_slice()).as_mut_ptr().expose_provenance();
            let (list, entries) = (keep(0x1828 / 8), keep(6));
            for (index, name) in NAMES.into_iter().enumerate() {
                let (factory, functions, state) = (keep(1), keep(3), keep(2));
                let state_functions = keep(8);
                put(state_functions, 8, leave_marker as *const c_void);
                put(state_functions, 0x30, crate::saves::save_part as *const c_void);
                put(state_functions, 0x38, crate::saves::load_part as *const c_void);
                put(state_functions, 0x28, [name_of_marker as *const c_void, name_of_sitting as _][index]);
                put(state, 0, state_functions);
                put(functions, 8, [make_marker as *const c_void, make_sitting as _][index]);
                put(functions, 0x10, nothing as *const c_void);
                put(factory, 0, functions);
                let entry = entries + index * 0x18;
                put(entry, 0, get::<Address>(name, 0));
                put(entry, 8, factory);
                put(entry, 0x10, if index == 0 { entry + 0x18 } else { get(list, END) });
                STATES.with(|states| states[index].set(state));
            }
            put(list, 0xc, 1_u32);
            put(list, 0x1820, entries);
            // The last entry has to have another one behind it, which is no entry.
            put(list, END, 1_usize);
            put(entries, 0x18 + 0x10, 1_usize);
            factories.set(list);
        }
        factories.get()
    })
}

thread_local! {
    static STATES: [Cell<Address>; 2] = const { [Cell::new(0), Cell::new(0)] };
}

unsafe extern "win64" fn make_marker(_: Address) -> Address {
    STATES.with(|states| states[0].get())
}

unsafe extern "win64" fn make_sitting(_: Address) -> Address {
    STATES.with(|states| states[1].get())
}

unsafe extern "win64" fn name_of_marker(_: Address) -> Address {
    NAMES[0]
}

unsafe extern "win64" fn name_of_sitting(_: Address) -> Address {
    NAMES[1]
}

unsafe extern "win64" fn begin_marker(_: Address, marker: *const u32, _: bool) {
    // SAFETY: the game passes a handle.
    did("begin marker", [unsafe { *marker } as f32]);
}

unsafe extern "win64" fn use_marker(_: Address, _: Address) {
    did("use marker", []);
}

unsafe extern "win64" fn leave_marker(_: Address, _: Address) {
    did("leave marker", []);
}

/// Stands for `PackageTarget::SetTargType`, which also looks for old targets.
unsafe extern "win64" fn set_kind_of_target(target: Address, kind: u32) {
    put(target, 0, kind as u8);
}

unsafe extern "win64" fn sit_down(_: Address, furniture: Address) {
    did("sit down", [handle_of(furniture) as f32]);
}

unsafe extern "win64" fn go_on_sitting_down(_: Address, _: Address) {
    did("go on sitting down", []);
}

/// Stands for `ExtraDataList::GetPatrolRefData`.
unsafe extern "win64" fn seconds_of_post(extra: Address) -> Address {
    world(|world| world.posts[extra - 1].seconds).map_or(0, |seconds| {
        let data = object(0x10);
        put(data, 0, seconds);
        data
    })
}

unsafe extern "win64" fn may_set_out(_: Address) -> bool {
    if crate::travel::IS_RUNNING.get() {
        return crate::travel::has_time();
    }
    asked("may set out", []).below(4) != 0
}

unsafe extern "win64" fn forget_pause(_: Address, pause: f32) {
    assert_eq!(pause, 0.0);
    did("forget pause", []);
}

unsafe extern "win64" fn keep_idle(_: Address, picks_new: bool) {
    assert!(!picks_new);
    did("keep idle", []);
}

unsafe extern "win64" fn warp(_: Address, point: Address) {
    did("warp", [handle_of(point) as f32]);
}

fn through_doors(from: Where, to: Where) -> Option<f32> {
    let mut random = asked("doors", [places::numbers(&from), places::numbers(&to)].concat());
    (random.below(3) != 0).then(|| random.between(0.0, 5000.0))
}

unsafe extern "win64" fn distance_through_doors(_: Address, from: Address, to: Address) -> f32 {
    through_doors(places::where_of_game(from), places::where_of_game(to)).unwrap_or(f32::MAX)
}

unsafe extern "win64" fn is_same_space(one: Address, other: Address, _: bool) -> bool {
    people::space(one) == people::space(other)
}

unsafe extern "win64" fn mover(actor: Address) -> Address {
    actor
}

unsafe extern "win64" fn flight_radius(_: Address) -> f32 {
    100.0
}

fn has_straight_path(points: impl IntoIterator<Item = Where>) -> bool {
    asked("straight path", points.into_iter().flat_map(|point| places::numbers(&point))).below(6) != 0
}

/// Stands for `BSPathing::MakeSimplePathFromPoints`.
unsafe extern "win64" fn straight_path(_: Address, points: Address, path: *mut Address) -> bool {
    let (list, count): (Address, u32) = (get(points, 8), get(points, 0x18));
    let is_there = has_straight_path((0..count as usize).map(|index| places::where_of_game(list + index * 0x30)));
    if is_there {
        let way = places::way(&[], 0);
        put(way, 0, 0x1000_u32);
        // SAFETY: the game passes room for a pointer.
        unsafe { path.write(way) };
    }
    is_there
}

/// Stands for `ActorMover::SetStaticPath`, which gives the request that belongs to it.
unsafe extern "win64" fn go_straight(_: Address, _: Address, request: *mut Address) {
    let made = object(0x188);
    put(made, 0, ways::no_functions());
    // SAFETY: the game passes room for a pointer.
    unsafe { request.write(made) };
    ways::keep(made);
}

/// Stands for the destructor of a queue.
unsafe extern "win64" fn drop_queue(_: Address, _: u32) {
    REQUESTS.with_borrow_mut(Vec::clear);
}

/// Notes a request to look for a way.
pub fn prepare(request: Address) {
    did("prepare", ways::numbers(&ways::read(request)));
    put(request, 8, get::<u32>(request, 8) + 0x1000);
    REQUESTS.with_borrow_mut(|all| all.push(request));
}

/// Which of the searches has an answer, and the points of the way, if there is one.
fn answer(count: usize) -> Option<(usize, Option<Vec<PathPoint>>)> {
    let mut random = asked("answer", [count as f32]);
    if count == 0 || random.below(3) == 0 {
        return None;
    }
    let index = random.below(count as u32) as usize;
    if random.below(6) == 0 {
        return Some((index, None));
    }
    let points = (0..random.below(4) + 1)
        .map(|_| PathPoint {
            footing: Footing::Unknown,
            position: any_position(&mut random, 500.0),
            tangent: if random.below(5) == 0 { Vec3::ZERO } else { any_position(&mut random, 300.0) },
            is_in_water: false,
            action: None,
            is_not_loaded: false,
        })
        .collect();
    Some((index, Some(points)))
}

/// Gives the game the answer to one of its searches.
pub fn take_answer(message: Address) -> bool {
    let Some((index, points)) = answer(REQUESTS.with_borrow(Vec::len)) else { return false };
    let request = REQUESTS.with_borrow_mut(|all| all.remove(index));
    put(request, 8, get::<u32>(request, 8) + 1);
    let way = places::way(points.as_deref().unwrap_or_default(), 0);
    put(way, 0, 0x1000_u32);
    put(way, IS_VALID, points.is_some());
    put(message, 8, [request, way]);
    true
}

/// Our side of somebody on patrol.
pub struct Ours<'a> {
    us: &'a mut Us,
    pub people: &'a [Person],
    world: &'a State,
    made: &'a mut Made,
    searches: &'a mut Vec<SearchKey>,
    last_search: &'a mut u32,
    /// What was asked for last and refused.
    refused: &'a mut Option<Order>,
    count: u32,
}

walks_as_us!(Ours<'_>);

/// The number of a way that was refused.
const REFUSED: u32 = 0xffff;

fn place_of(person: &Person) -> Where {
    Where { position: person.position, space: places::space(person.space) }
}

impl Ours<'_> {
    fn own(&self) -> &Person {
        &self.people[self.people.len() - 1]
    }

    fn orders(&mut self, way: WayKey) -> Option<&mut Order> {
        match ways::number(Some(way)) {
            REFUSED => self.refused.as_mut(),
            number => self.us.orders.get_mut(number as usize - 1).map(|(order, _)| order),
        }
    }
}

impl Posts for Ours<'_> {
    fn is_there(&self, point: ReferenceKey) -> bool {
        self.made.is_there(point)
    }

    fn next(&self, point: ReferenceKey) -> Option<ReferenceKey> {
        self.made.next(point)
    }

    fn space(&self, point: ReferenceKey) -> Option<Space> {
        places::space(self.people[handle(Some(point)) as usize - 1].space)
    }

    fn keep(&mut self, point: ReferenceKey) {
        self.made.keep(point);
    }

    fn is_free(&mut self, point: ReferenceKey) -> bool {
        self.made.is_free(point)
    }

    fn take(&mut self, point: ReferenceKey) -> bool {
        self.made.take(point)
    }

    fn give_back(&mut self, point: ReferenceKey) {
        self.made.give_back(point);
    }
}

impl Patroller for Ours<'_> {
    fn sentry(&self) -> Sentry {
        let (person, world) = (self.own(), self.world);
        let [furniture, chosen_furniture] = world.furniture.map(|handle| (handle != 0).then(|| key(handle)));
        Sentry {
            place: place_of(person),
            heading: person.body().motion.direction.z,
            can_move: world.can_move,
            is_on_furniture: person.is_sitting,
            is_busy_with_furniture: person.sitting != 0,
            is_seated: matches!(person.sitting, 2 | 3 | 6 | 7),
            furniture,
            chosen_furniture,
            flight: world.flight,
            is_flier: world.is_flier,
            can_take_off: world.can_take_off,
            has_model: person.has_model,
            is_deleted: person.is_deleted,
            floats: person.floats,
            looks_at_something: world.looks_at_something,
            has_idles: world.has_idles,
            package_has_speed: world.package_has_speed,
        }
    }

    fn post(&self, point: ReferenceKey) -> Option<Post> {
        let index = handle(Some(point)) as usize - 1;
        self.made.0[index].is_there.then(|| self.world.posts[index])
    }

    fn order(&self, way: WayKey) -> Option<Order> {
        match ways::number(Some(way)) {
            REFUSED => *self.refused,
            number => self.us.orders.get(number as usize - 1).map(|&(order, _)| order),
        }
    }

    fn ask(&mut self, order: &Order) -> WayKey {
        self.us.go(order).unwrap_or_else(|| {
            *self.refused = Some(*order);
            ways::key(REFUSED).unwrap()
        })
    }

    fn set_target(&mut self, target: ReferenceKey) {
        did("target", [handle(Some(target)) as f32]);
    }

    fn may_set_out(&mut self) -> bool {
        asked("may set out", []).below(4) != 0
    }

    fn count_search(&mut self) {
        self.count += 1;
    }

    fn set_end_pace(&mut self, way: WayKey, pace: f32) {
        self.orders(way).unwrap().end_pace = pace;
    }

    fn pace(&self) -> f32 {
        self.world.pace
    }

    fn movement_for(&self, distance_squared: f32, radius: f32) -> Movement {
        did("movement for", [distance_squared, radius * radius, radius * radius * 4.0]);
        USUAL.get()
    }

    fn is_way_valid(&self) -> bool {
        self.world.is_way_valid
    }

    fn prepare(&mut self, order: &Order) -> SearchKey {
        did("prepare", ways::numbers(order));
        *self.last_search += 1;
        self.searches.push(SearchKey(*self.last_search));
        SearchKey(*self.last_search)
    }

    fn answer(&mut self) -> Option<(SearchKey, Option<Path>)> {
        let (index, points) = answer(self.searches.len())?;
        Some((self.searches.remove(index), points.map(|points| Path { points, ..Path::default() })))
    }

    fn cancel_searches(&mut self) {
        self.searches.clear();
    }

    fn change_to(&mut self, order: Order, path: Option<Path>) -> WayKey {
        let count = path.map_or(0, |path| path.points.len());
        did("change", ways::numbers(&order).into_iter().chain([count as f32]));
        self.us.add(order)
    }

    fn look_ahead(&mut self) {
        did("look ahead", []);
    }

    fn forget_pause(&mut self) {
        did("forget pause", []);
    }

    fn keep_idle(&mut self) {
        did("keep idle", []);
    }

    fn begin_marker(&mut self, marker: ReferenceKey) {
        did("begin marker", [handle(Some(marker)) as f32]);
    }

    fn use_marker(&mut self) {
        did("use marker", []);
    }

    fn leave_marker(&mut self) {
        did("leave marker", []);
    }

    fn sit_down(&mut self, furniture: ReferenceKey) {
        did("sit down", [handle(Some(furniture)) as f32]);
    }

    fn sit_down_again(&mut self, furniture: ReferenceKey) {
        did("sit down again", [handle(Some(furniture)) as f32]);
    }

    fn go_on_sitting_down(&mut self) {
        did("go on sitting down", []);
    }

    fn take_off(&mut self) {
        did("take off", []);
    }

    fn land_at(&mut self, point: ReferenceKey) {
        did("land", [handle(Some(point)) as f32]);
    }

    fn stop_flying(&mut self) {
        did("stop flying", []);
    }

    fn speed(&self) -> f32 {
        self.world.speed
    }

    fn distance_through_doors(&self, point: ReferenceKey) -> Option<f32> {
        through_doors(place_of(self.own()), place_of(&self.people[handle(Some(point)) as usize - 1]))
    }

    fn warp_to(&mut self, point: ReferenceKey) -> bool {
        did("warp", [handle(Some(point)) as f32]);
        !self.own().is_deleted
    }

    fn go_straight(&mut self, points: &[ReferenceKey]) -> Option<WayKey> {
        let there = points.iter().filter(|&&point| self.made.is_there(point));
        let places = there.map(|&point| place_of(&self.people[handle(Some(point)) as usize - 1]));
        has_straight_path([place_of(self.own())].into_iter().chain(places)).then(|| self.us.add(ways::ORDER))
    }
}

/// The points and the person, who comes last.
fn any_people(made: &Made, random: &mut Random) -> (Vec<Person>, Vec<Post>) {
    let (mut people, mut posts) = (Vec::new(), Vec::new());
    // Some patrols are much smaller than others.
    let size = [60.0, 300.0][random.below(2) as usize];
    // Most are for one kind.
    let usual = random.below(8);
    for point in &made.0 {
        let kind = match if random.below(4) == 0 { random.below(8) } else { usual } {
            0 | 1 => Kind::HeadingMarker,
            2 => Kind::Marker,
            3..=5 => Kind::IdleMarker,
            6 => Kind::Furniture,
            _ => Kind::Object,
        };
        let is_marker = matches!(kind, Kind::HeadingMarker | Kind::Marker | Kind::IdleMarker);
        let person = Person {
            position: any_position(random, size),
            angles: Vec3::Z * random.signed_angle(),
            space: if random.below(12) == 0 { 4 } else { -3 },
            floats: random.below(4) == 0,
            is_gone: !point.is_there,
            ..Person::default()
        };
        posts.push(Post {
            place: place_of(&person),
            heading: person.angles.z,
            kind,
            is_marker,
            is_in_sky: is_marker && random.below(5) == 0,
            floats: person.floats,
            is_special: random.below(3) == 0,
            seconds: [None, None, Some(0.0), Some(-1.0), Some(random.between(0.0, 4.0))][random.below(5) as usize],
        });
        people.push(person);
    }
    people.push(Person { space: -3, floats: random.below(2) == 0, ..Person::default() });
    (people, posts)
}

fn any_inputs(random: &mut Random) -> Inputs {
    let number = |random: &mut Random, most: f32| (random.below(2) == 0).then(|| random.between(0.0, most));
    Inputs {
        radius: number(random, 80.0),
        repeats: random.below(4) != 0,
        starts_near: random.below(3) == 0,
        rides: random.below(2) == 0,
        goes_straight: random.below(10) == 0,
        seconds_at_points: number(random, 3.0).filter(|_| random.below(2) == 0),
    }
}

/// Changes what changes from frame to frame.
fn change(person: &mut Person, world: &mut State, target: u32, random: &mut Random) {
    if let Some(post) = world.posts.get((target as usize).wrapping_sub(1))
        && random.below(2) == 0
    {
        person.position = post.place.position + any_position(random, 90.0);
    }
    person.position += any_position(random, 20.0);
    if random.below(6) == 0 {
        person.position.z += random.between(-300.0, 300.0);
    }
    person.angles.z = random.signed_angle();
    person.direction = random.between(-3.0, 3.0);
    person.speed = [0.0, random.between(0.0, 300.0)][random.below(2) as usize];
    person.is_sitting = random.below(8) == 0;
    person.sitting = if random.below(4) == 0 { random.below(8) } else { 0 };
    person.has_model = random.below(5) != 0;
    person.is_deleted = random.below(40) == 0;
    person.movement = [Movement::WALKS, Movement::RUNS][random.below(2) as usize].bits();
    if random.below(80) == 0 {
        person.space = if person.space == -3 { 4 } else { -3 };
    }
    world.can_move = random.below(20) != 0;
    world.can_take_off = random.below(3) != 0;
    if world.is_flier && random.below(3) == 0 {
        world.flight = Flight::from_number(random.below(7) as u8);
    }
    world.is_way_valid = random.below(8) != 0;
    world.furniture = [(); 2].map(|()| if random.below(3) != 0 { target } else { random.below(3) });
    world.looks_at_something = random.below(6) == 0;
    world.has_idles = random.below(15) == 0;
    world.package_has_speed = random.below(2) == 0;
    world.pace = random.between(0.5, 2.0);
    world.speed = random.between(0.0, 400.0);
    world.seconds_since = if random.below(8) == 0 { 0.0 } else { random.between(0.0, 60.0) };
}

/// Fills in what only this test reads from references.
fn finish(game: &Game, world: &State, number_of_person: u32) {
    let x_marker = object(0x200);
    for (index, post) in world.posts.iter().enumerate() {
        let point = thing(index as u32 + 1);
        if point == 0 {
            continue;
        }
        let base = if post.kind == Kind::Marker { x_marker } else { object(0x200) };
        let is_heading_marker = post.kind == Kind::HeadingMarker;
        let marks = |is_it: bool| if is_it { yes as *const c_void } else { no as _ };
        put(base, 0, class(&[(0xf0, marks(is_heading_marker)), (0x280, marks(post.is_marker))]));
        let kind = match post.kind {
            Kind::IdleMarker => 0x31_u8,
            Kind::Furniture => [0x2a, 0x37][index % 2],
            _ => 0x20,
        };
        put(base, BASE_TYPE, kind);
        put(base, FURNITURE_BITS, u32::from(post.is_special) << 29 | (index as u32 % 2) << 31);
        put(point, BASE, base);
        // Others than markers can have the same bit, but it means something else there.
        put(point, FLAGS, get::<u32>(point, FLAGS) | u32::from(post.is_in_sky || !post.is_marker) << 13);
        put(point, EXTRA, index + 1);
        put(point, NUMBER, people::space(point));
    }
    let person = thing(number_of_person);
    put(person, NUMBER, people::space(person));
    put(person, STATE, get::<u32>(person, STATE) & 0x3fff | (world.flight as u32) << 14);
    let (process, package, idles): (Address, _, _) = (get(person, PROCESS), object(0x80), object(0x20));
    put(process, ACTOR, person);
    put(process, PACKAGE, package);
    put(process, 0x3c, u32::from(world.package_has_speed) << 13);
    put(idles, 9, u8::from(world.has_idles));
    put(package, 0x48, idles);
    // SAFETY: the game has it there.
    unsafe { *game.global(X_MARKER) = x_marker };
}

unsafe extern "win64" fn yes(_: Address) -> bool {
    true
}

unsafe extern "win64" fn no(_: Address) -> bool {
    false
}

/// Compares what both remember.
pub fn compare(ours: &Patrol, ours_made: &Made, refused: Option<&Order>, state: Address, context: &str) {
    let route: Address = get(state, 0x10);
    assert!(events::is_close(ours.radius, get(state, 8)), "{context}: the radius");
    let points: Vec<_> = ours.route.points().iter().map(|&point| handle(Some(point))).collect();
    assert_eq!(points, handles(route, 0x18), "{context}: the points");
    assert_eq!(ours.route.stage as u32, get::<u32>(route, 8), "{context}: the stage");
    assert!(events::is_close(ours.route.seconds_there, get(route, 0xc)), "{context}: the time there");
    MADE.with_borrow(|made| assert_eq!(ours_made, made, "{context}: who has the points"));
    let request = |offset: usize| get::<Address>(state, offset);
    let way = match request(0x48) {
        0 => 0,
        way => Some(ways::number_of_game(way)).filter(|&number| number != 0).unwrap_or(REFUSED),
    };
    assert_eq!(ways::number(ours.way), way, "{context}: the way");
    let same = |order: &Order, request: Address, what: &str| {
        let (ours, theirs) = (ways::numbers(order), ways::numbers(&ways::read(request)));
        let is_same = ours.len() == theirs.len();
        let is_same = is_same && ours.iter().zip(&theirs).all(|(&one, &other)| events::is_close(one, other));
        assert!(is_same, "{context}: {what} {ours:?} {theirs:?}");
    };
    if let Some(order) = refused.filter(|_| way == REFUSED) {
        same(order, request(0x48), "what was refused");
    }
    let ahead = &ours.ahead;
    assert_eq!(ahead.next.is_some(), request(0x50) != 0, "{context}: the next way");
    if let Some(next) = &ahead.next {
        same(&next.order, request(0x50), "the next way");
    }
    let are_there = [ahead.path.is_some(), ahead.arrival.is_some(), ahead.departure.is_some(), ahead.is_searching];
    assert_eq!(are_there, [0x58, 0x60, 0x68, 0x70].map(|at| request(at) != 0), "{context}: what is ahead");
    assert_eq!([ours.uses_marker, ours.sits_down], [0x18, 0x20].map(|at| request(at) != 0), "{context}: the parts");
    let flags = [ours.passes, ours.is_done, ours.takes_off];
    assert_eq!(flags, get::<[bool; 3]>(state, 0x78), "{context}: the flags");
}

/// Somebody on patrol, on both sides.
pub struct Pair {
    seed: u32,
    pub inputs: Inputs,
    /// The points, and then the person.
    pub people: Vec<Person>,
    pub world: State,
    stays_near: bool,
    /// The state of the game, and its player.
    pub state: Address,
    player: Address,
    pub ours: Patrol,
    us: Us,
    pub made: Made,
    searches: Vec<SearchKey>,
    last_search: u32,
    refused: Option<Order>,
}

impl Pair {
    pub fn new(game: &Game, seed: u32, random: &mut Random) -> Self {
        const NEW: usize = 0x1_406f_0150;
        let inputs = any_inputs(random);
        let mut made = route::made_up(random);
        for post in &mut made.0 {
            if random.below(3) != 0 {
                (post.is_there, post.user) = (true, User::Nobody);
            }
        }
        MADE.set(made.clone());
        let (people, posts) = any_people(&made, random);
        let world = State { posts, is_flier: random.below(4) == 0, ..State::default() };
        let (state, player) = (object(0x80), object(0xc00));
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Address)>(NEW)(state) };
        let ours = Patrol { takes_off: world.is_flier && random.below(2) == 0, ..Patrol::default() };
        put(state, 0x7a, ours.takes_off);
        let us = Us { number: people.len() as u32, ..Us::default() };
        let stays_near = random.below(3) != 0;
        let (searches, last_search, refused) = (Vec::new(), 0, None);
        Self { seed, inputs, people, world, stays_near, state, player, ours, us, made, searches, last_search, refused }
    }

    /// The handle of the person.
    pub fn number(&self) -> u32 {
        self.people.len() as u32
    }

    /// Our patrol, and who is on it.
    pub fn ours(&mut self) -> (&mut Patrol, Ours<'_>) {
        let patroller = Ours {
            us: &mut self.us,
            people: &self.people,
            world: &self.world,
            made: &mut self.made,
            searches: &mut self.searches,
            last_search: &mut self.last_search,
            refused: &mut self.refused,
            count: 0,
        };
        (&mut self.ours, patroller)
    }

    /// Makes the world of the game for a frame, and its procedure.
    pub fn theirs(&mut self, game: &Game, first: Option<ReferenceKey>, random: &mut Random) -> Theirs {
        const BEGIN: usize = 0x1_406e_c010;
        let number = self.number();
        let target = handle(self.ours.route.current());
        change(&mut self.people[number as usize - 1], &mut self.world, target, random);
        if random.below(40) == 0 {
            // A point is not in the world any more.
            let gone = random.below(number - 1) + 1;
            if !(gone == target && self.ours.route.stage == Stage::SetsOut) {
                self.people[gone as usize - 1].is_gone = true;
                self.made.0[gone as usize - 1].is_there = false;
                MADE.set(self.made.clone());
            }
        }
        people::build(&self.people);
        package::set_people(&self.people);
        finish(game, &self.world, number);
        WORLD.set(self.world.clone());
        USUAL.set([Movement::WALKS, Movement::RUNS][random.below(2) as usize]);
        people::set_player(game, self.player);

        let theirs = Theirs::new(thing(number), self.state, BEGIN);
        theirs.set_target(0, Some(&[first]));
        let Inputs { radius, repeats, starts_near, rides, goes_straight, seconds_at_points } = self.inputs;
        theirs.set_number(1, radius);
        for (place, flag) in [(2, repeats), (3, starts_near), (4, rides), (5, goes_straight)] {
            theirs.set_flag(place, if random.below(2) == 0 { Some(flag) } else { flag.then_some(true) });
        }
        theirs.set_number(6, seconds_at_points);
        theirs
    }

    /// Lets both patrol for a frame, and compares them. Gives how it went, and what happened.
    fn go_on(&mut self, game: &Game, frame: u32, random: &mut Random) -> (Outcome, Vec<events::Event>) {
        const GO_ON: usize = 0x1_406e_c590;
        /// Where the game has for how long the player sleeps.
        const SLEEPS: usize = 0xb6c;
        /// Whether procedures decide how fast somebody is at the end.
        const CONTROLS_SPEED: usize = 0x33;

        let first = (random.below(20) != 0).then(|| key(1));
        let theirs = self.theirs(game, first, random);
        let player_sleeps = [0, 0, 0, 3 * 3600, 24 * 3600, 24 * 3600 + 1][random.below(6) as usize];
        put(self.player, SLEEPS, player_sleeps);
        let is_near_player = if random.below(10) == 0 { !self.stays_near } else { self.stays_near };
        people::IS_NEAR.set(is_near_player);
        let counter = object(0x40);
        // SAFETY: the game has it there.
        unsafe { *game.global(SEARCHES) = counter };
        if random.below(20) == 0 {
            self.us.send_away(random.below(2) == 0);
        }
        let mut on_way = any_on_way(random, &self.us.ways);
        on_way.has_failed &= random.below(2) == 0;
        self.us.ways.on_way = on_way;
        ways::theirs(|ways: &mut Ways| ways.on_way = on_way);

        let seed = self.seed + frame;
        let context = format!("seed {}, frame {frame}, near {is_near_player}, {on_way:?}", self.seed);
        let seconds = random.between(0.01, 1.2);
        events::begin(seed);
        let (inputs, around) = (self.inputs, People(self.people.clone()));
        let scene = Scene {
            person: key(self.number()),
            inputs: &inputs,
            world: &around,
            seconds,
            seconds_since: self.world.seconds_since,
            player_sleeps,
            is_near_player,
            nearness: &Nearness::default(),
            settings: &PatrolSettings::default(),
        };
        let mut turn = Turn::default();
        let (ours, mut patroller) = self.ours();
        let outcome = ours.go_on(&scene, || first, &mut turn, &mut patroller);
        let count = patroller.count;
        let our_events = events::take();

        events::begin(seed);
        let (their_outcome, _) = theirs.go_on(game, GO_ON, seconds, is_near_player);
        events::compare(&our_events, &events::take(), &context);
        assert_eq!(outcome, their_outcome, "{context}");
        assert_eq!(turn.controls_speed_at_goal, get::<bool>(theirs.shared, CONTROLS_SPEED), "{context}: the speed");
        assert_eq!(count, get::<u32>(counter, 4), "{context}: the searches");
        self.compare(&context);
        (outcome, our_events)
    }

    /// Whether the original would crash in the next frame: it does not look whether the point is there that somebody is
    /// about to set out for.
    fn would_crash(&self) -> bool {
        let is_gone = |point| !self.made.is_there(point);
        self.ours.route.stage == Stage::SetsOut && self.ours.route.current().is_some_and(is_gone)
    }

    /// Ends the patrol on both sides.
    fn stop(&mut self, game: &Game) {
        const CLEAN_UP: usize = 0x1_406f_0450;
        let context = format!("seed {} at the end", self.seed);
        events::begin(self.seed);
        let (ours, mut patroller) = self.ours();
        ours.stop(&mut patroller);
        let our_events = events::take();
        let who = object(0x10);
        put(who, 0, [thing(self.number()), 0]);
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(CLEAN_UP)(self.state, who) };
        events::compare(&our_events, &events::take(), &context);
        self.compare(&context);
    }

    pub fn compare(&self, context: &str) {
        compare(&self.ours, &self.made, self.refused.as_ref(), self.state, context);
    }
}

#[test]
#[ignore = "needs private/kit"]
fn people_patrol_in_the_same_way() {
    let game = made_up_world();
    let mut seen = std::collections::BTreeMap::<String, u32>::new();
    IS_RUNNING.set(true);
    for seed in crate::seeds(4000) {
        crate::memory::forget();
        ways::forget();
        REQUESTS.with_borrow_mut(Vec::clear);
        let mut random = Random::new(seed);
        let mut pair = Pair::new(&game, seed, &mut random);
        for frame in 0..40 {
            let (outcome, events) = pair.go_on(&game, frame, &mut random);
            for event in events {
                *seen.entry(event.what).or_default() += 1;
            }
            if random.below(60) == 0 || (outcome != Outcome::Continues && random.below(3) != 0) {
                pair.stop(&game);
                break;
            }
            if pair.would_crash() {
                break;
            }
        }
    }
    IS_RUNNING.set(false);
    let rare = [
        "prepare",
        "answer",
        "change",
        "begin marker",
        "leave marker",
        "sit down",
        "go on sitting down",
        "warp",
        "doors",
        "straight path",
        "take off",
        "land",
        "stop flying",
        "movement for",
        "forget pause",
    ];
    assert!(rare.iter().all(|&what| seen.get(what).is_some_and(|&count| count > 50)), "{seen:?}");
}
