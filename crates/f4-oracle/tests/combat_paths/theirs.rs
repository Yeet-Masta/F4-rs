//! The game's side of a made-up fight. Its own paths, requests and destinations run. Replaced is what these ask of actors,
//! of whoever moves them, of the search for ways, and of the rest of the fight.

use std::{
    ffi::c_void,
    ptr,
    sync::{Mutex, MutexGuard, PoisonError},
};

use f4_ai::combat::{
    controller::Class,
    events::PathState,
    path::{Ask, Destination, Kind, Pace, RequestState, Rules, Target},
};
use f4_oracle::game::Game;
use glam::Vec3;

use crate::{
    ours::{partners, place_near, progress},
    script::{
        Asked, Asks, Did, FIGHTER, Look, PEOPLE, Person, Route, Script, Shared, TARGET, THING, THINGS, WAYS, bits,
    },
    stage::{Actor, Object},
};

/// So many users that the game never frees it.
const MANY: u32 = 1 << 28;

/// Reads what is at an address of the game's.
pub unsafe fn get<T: Copy>(address: usize) -> T {
    // SAFETY: the caller knows the object.
    unsafe { ptr::with_exposed_provenance::<T>(address).read_unaligned() }
}

/// Writes to an address of the game's.
pub unsafe fn set<T: Copy>(address: usize, value: T) {
    // SAFETY: the caller knows the object.
    unsafe { ptr::with_exposed_provenance_mut::<T>(address).write_unaligned(value) };
}

/// A virtual function of an object.
pub unsafe fn virtual_function<F: Copy>(object: usize, offset: usize) -> F {
    // SAFETY: the caller knows the object and the signature.
    unsafe { std::mem::transmute_copy(&get::<usize>(get::<usize>(object) + offset)) }
}

fn show(vector: [f32; 3]) -> [u32; 3] {
    bits(Vec3::from(vector))
}

/// What the stand-ins know. There is one fight at a time.
pub struct World {
    pub script: Script,
    pub log: Vec<Did>,
    pub actors: Vec<usize>,
    pub spaces: [usize; 2],
    pub cells: [usize; 2],
    pub solutions: Vec<usize>,
    /// The request that somebody goes by, and the way.
    going: [(usize, usize); PEOPLE],
    /// The last request that somebody took.
    sent: usize,
    guides: Vec<(usize, u32)>,
    /// The orders and ways that are in the last save, and the request in it.
    pub saved: Vec<usize>,
    pub saved_request: usize,
}

// SAFETY: one test at a time has the game.
unsafe impl Send for World {}

static WORLD: Mutex<Option<World>> = Mutex::new(None);

fn lock() -> MutexGuard<'static, Option<World>> {
    WORLD.lock().unwrap_or_else(PoisonError::into_inner)
}

pub fn with<R>(act: impl FnOnce(&mut World) -> R) -> R {
    act(lock().as_mut().expect("there is a fight"))
}

impl World {
    fn who(&self, actor: usize) -> usize {
        self.actors.iter().position(|it| *it == actor).unwrap_or_else(|| {
            eprintln!("nobody is at {actor:#x}");
            std::process::abort()
        })
    }

    fn person(&self, actor: usize) -> Person {
        self.script.things[self.who(actor)]
    }
}

mod stand_ins {
    use super::*;

    pub unsafe extern "win64" fn nothing() {}
    pub unsafe extern "win64" fn yes() -> bool {
        true
    }

    macro_rules! numbers {
        ($($name:ident($who:ident) -> $kind:ty = $value:expr;)*) => {
            $(pub unsafe extern "win64" fn $name(actor: usize) -> $kind {
                with(|world| { let $who = world.person(actor); $value })
            })*
        };
    }
    numbers! {
        moves(who) -> u8 = who.moves;
        fly_radius(who) -> f32 = who.fly_radius;
        walk_radius(who) -> f32 = who.walk_radius;
        radius(who) -> f32 = who.radius;
        height(who) -> f32 = who.height;
        float_height(who) -> f32 = who.float_height;
        fights_in_water(who) -> bool = who.fights_in_water;
        acceleration(who) -> f32 = who.quickness[0];
        deceleration(who) -> f32 = who.quickness[1];
        turning(who) -> f32 = who.quickness[2];
        is_on_ceiling(who) -> bool = who.is_on_ceiling;
        aim(who) -> f32 = who.aim;
    }

    const STATE: usize = 0x128;

    pub unsafe extern "win64" fn speed(state: usize) -> f32 {
        with(|world| world.person(state - STATE).speed)
    }
    pub unsafe extern "win64" fn heading(state: usize) -> f32 {
        with(|world| world.person(state - STATE).heading)
    }
    unsafe extern "win64" fn is_sprinting(state: usize) -> bool {
        with(|world| world.person(state - STATE).is_sprinting)
    }
    pub unsafe extern "win64" fn max_speeds(_: usize, speeds: *mut [[f32; 4]; 7]) -> bool {
        // SAFETY: the game gives room for them.
        unsafe { speeds.write_unaligned(with(|world| world.script.speeds)) };
        true
    }
    pub unsafe extern "win64" fn renew(state: usize, request: *const usize) -> bool {
        with(|world| {
            let who = world.who(state - STATE);
            // SAFETY: the game gives a smart pointer to a request. The place where it starts is at 0x10.
            unsafe {
                let request = *request;
                set(request + 0x10, world.script.things[who].place.to_array());
                set(request + 0x3a, 0_u8);
            }
            world.script.works(Asked::CanRenew, who)
        })
    }

    pub unsafe extern "win64" fn mover(actor: usize) -> usize {
        // The first two words of the thing for the actor there are a pointer to it, and its functions.
        with(|world| MOVERS[world.who(actor)].0.as_ptr().expose_provenance())
    }
    fn mover_of(object: usize) -> usize {
        // Each of the interfaces is the mover itself.
        MOVERS.iter().position(|mover| mover.0[1..].as_ptr().expose_provenance() == object).unwrap()
    }
    pub unsafe extern "win64" fn interface(mover: usize, name: *const usize) -> usize {
        let _ = name;
        // All of them are the same object, with another table for each.
        let who = mover_of(mover);
        let name = name.expose_provenance();
        let table = match name {
            0x1_4659_4838 => &STATE_TABLE,
            0x1_4659_4830 => &GOAL_TABLE,
            0x1_4659_48e0 if with(|world| !world.script.follows(who)) => return 0,
            0x1_4659_48e0 => &WAY_TABLE,
            _ => panic!("another interface"),
        };
        INTERFACES.with(|interfaces| {
            let mut interfaces = interfaces.borrow_mut();
            let object = Box::leak(Box::new([table.0.as_ptr().expose_provenance(), who]));
            let address = object.as_ptr().expose_provenance();
            interfaces.push(address);
            address
        })
    }
    thread_local! {
        static INTERFACES: std::cell::RefCell<Vec<usize>> = const { std::cell::RefCell::new(Vec::new()) };
    }

    unsafe fn who_of(interface: usize) -> usize {
        // SAFETY: made in `interface`.
        unsafe { get(interface + 8) }
    }

    unsafe extern "win64" fn current_request(this: usize, request: *mut usize) -> bool {
        // SAFETY: the game gives an empty smart pointer. Requests count their users at 8.
        unsafe {
            let (going, _) = with(|world| world.going[who_of(this)]);
            if going != 0 {
                *ptr::with_exposed_provenance_mut::<u32>(going + 8) += 1;
                *request = going;
            }
            going != 0
        }
    }
    unsafe extern "win64" fn current_path(this: usize, path: *mut usize) -> bool {
        // SAFETY: as above. Ways count their users at the start.
        unsafe {
            let (_, way) = with(|world| world.going[who_of(this)]);
            if way != 0 {
                *ptr::with_exposed_provenance_mut::<u32>(way) += 1;
                *path = way;
            }
            way != 0
        }
    }
    unsafe extern "win64" fn processing(this: usize, request: *const usize) -> i32 {
        // SAFETY: as above.
        unsafe {
            let (who, request) = (who_of(this), *request);
            with(|world| {
                if world.going[who].0 != request || request == 0 {
                    return 0;
                }
                let is_unused = world.script.answer(Asked::IsUnused, who, 2) == 0;
                set(request + 0x3a, if is_unused { 2_u8 } else { 0 });
                progress(&world.script, who)
            })
        }
    }
    unsafe extern "win64" fn follow(this: usize, way: *const usize, request: *const usize) {
        // SAFETY: as above.
        unsafe {
            let (who, way, request) = (who_of(this), *way, *request);
            let did = Did::Follow(who, Box::new(route(request)), way_points(way));
            with(|world| world.log.push(did));
            go(who, request, way);
        }
    }
    unsafe extern "win64" fn distance_left(this: usize, distance: *mut f32) -> bool {
        // SAFETY: as above.
        unsafe {
            let who = who_of(this);
            with(|world| {
                let knows = world.script.answer(Asked::HasDistance, who, 2) == 0;
                if knows {
                    *distance = 77.0 + world.script.frame as f32;
                }
                knows
            })
        }
    }
    unsafe extern "win64" fn mark(_: usize) -> f32 {
        0.25
    }
    unsafe extern "win64" fn points_left(this: usize) -> u32 {
        // SAFETY: as above.
        unsafe {
            let who = who_of(this);
            with(|world| world.script.answer(Asked::PointsLeft, who, 4))
        }
    }

    /// Somebody goes by another request now.
    unsafe fn go(who: usize, request: usize, way: usize) {
        with(|world| {
            // SAFETY: as above. Both stay for good, so that no other one gets their address.
            unsafe {
                *ptr::with_exposed_provenance_mut::<u32>(way) += 1;
                *ptr::with_exposed_provenance_mut::<u32>(request + 8) += 1;
            }
            world.going[who] = (request, way);
        });
    }

    pub unsafe extern "win64" fn set_goal(actor: usize, request: *const usize) -> bool {
        // SAFETY: the game gives a smart pointer.
        unsafe {
            let request = *request;
            let who = with(|world| world.who(actor));
            let did = Did::SetOut(who, Box::new(route(request)));
            let (can, way) = with(|world| {
                world.log.push(did);
                let way = world.solutions[world.script.answer(Asked::Now, who, 5) as usize];
                (world.script.works(Asked::CanSetOut, who), way)
            });
            if can {
                go(who, request, way);
            }
            can
        }
    }
    pub unsafe extern "win64" fn halt(actor: usize, deceleration: f32) {
        with(|world| world.log.push(Did::Halt(world.who(actor), deceleration.to_bits())));
    }
    pub unsafe extern "win64" fn sprint(mover: usize, is_sprinting: bool) {
        with(|world| world.log.push(Did::Sprint(mover_of(mover), is_sprinting)));
    }
    pub unsafe extern "win64" fn is_animated(actor: usize) -> bool {
        with(|world| world.script.answer(Asked::IsAnimated, world.who(actor), 20) != 0)
    }

    /// `BSPathingLocation` for a place in a space.
    unsafe fn write_spot(world: &World, spot: usize, place: [f32; 3], space: Option<usize>) {
        // SAFETY: the caller has room for one.
        unsafe {
            set(spot, [0_usize; 6]);
            set(spot, place);
            set(spot + 0x20, space.map_or(0, |space| world.cells[space]));
        }
    }
    pub unsafe extern "win64" fn spot_of(_: usize, spot: usize, thing: usize) -> usize {
        with(|world| {
            let person = world.person(thing);
            // SAFETY: the game gives room for the answer.
            unsafe { write_spot(world, spot, person.place.to_array(), Some(person.space)) };
            spot
        })
    }
    pub unsafe extern "win64" fn spot_at(_: usize, spot: usize, place: usize) -> usize {
        with(|world| {
            // SAFETY: a `BGSWorldLocation` is a place and a space.
            unsafe {
                let space: usize = get(place + 0x10);
                write_spot(world, spot, get(place), world.spaces.iter().position(|it| *it == space));
            }
            spot
        })
    }
    /// `BSPathingLocation::SetupData`, which looks for the mesh at a place in the same cell as another one.
    pub unsafe extern "win64" fn take_cell(spot: usize, other: usize, _: usize) {
        // SAFETY: both are places.
        unsafe { set(spot + 0x20, get::<usize>(other + 0x20)) };
    }
    pub unsafe extern "win64" fn world_location(thing: usize, place: usize) -> usize {
        with(|world| {
            let person = world.person(thing);
            // SAFETY: the game gives room for the answer.
            unsafe {
                set(place, person.place.to_array());
                set(place + 0x10, world.spaces[person.space]);
            }
            place
        })
    }
    pub unsafe extern "win64" fn space(thing: usize) -> usize {
        with(|world| world.spaces[world.person(thing).space])
    }
    pub unsafe extern "win64" fn later(thing: usize, seconds: f32, place: *mut [f32; 3]) {
        let here = with(|world| world.person(thing).place);
        // SAFETY: the game gives room for the answer.
        unsafe { *place = (here + Vec3::new(seconds * 10.0, 0.0, 0.0)).to_array() };
    }
    pub unsafe extern "win64" fn last_known(_: usize, target: usize, place: usize, _: f32) -> bool {
        with(|world| {
            assert_eq!(world.who(target), TARGET);
            let is_known = world.script.works(Asked::IsKnown, 0);
            if is_known {
                // SAFETY: the game gives room for the answer.
                unsafe {
                    set(place, [world.script.frame as f32 * 9.0, 5.0, 6.0]);
                    set(place + 0x10, world.spaces[0]);
                }
            }
            is_known
        })
    }
    pub unsafe extern "win64" fn told(_: usize, event: *const (usize, usize, u32, u32)) -> bool {
        // SAFETY: `CombatPathStateChangeEvent`.
        let (actor, _, from, to) = unsafe { event.read() };
        with(|world| world.log.push(Did::Told(world.who(actor), state(from), state(to))));
        true
    }
    fn of_controller(controller: usize) -> usize {
        // SAFETY: the fighter that a made-up controller belongs to is in its last word.
        unsafe { get(controller + CONTROLLER_OWNER) }
    }
    pub unsafe extern "win64" fn prepare_path(controller: usize, _: usize) -> bool {
        with(|world| world.script.works(Asked::PreparesPath, of_controller(controller)))
    }
    pub unsafe extern "win64" fn prepare_order(controller: usize, _: usize) -> bool {
        with(|world| world.script.works(Asked::PreparesOrder, of_controller(controller)))
    }
    pub unsafe extern "win64" fn has_mesh(_: usize) -> bool {
        with(|world| world.script.works(Asked::HasMesh, 0))
    }
    pub unsafe extern "win64" fn is_avoided(_: usize, _: usize) -> bool {
        with(|world| !world.script.works(Asked::IsAvoided, 0))
    }
    pub unsafe extern "win64" fn search(_: usize, request: *const usize, _: usize, _: bool) -> bool {
        // SAFETY: the game gives a smart pointer.
        let did = Did::Search(Box::new(unsafe { route(*request) }));
        with(|world| {
            world.log.push(did);
            world.script.can_search()
        })
    }
    pub unsafe extern "win64" fn result(_: usize, message: usize) -> bool {
        with(|world| {
            if world.script.answer(Asked::Result, 1, 3) == 0 {
                return false;
            }
            let way = world.script.way(Asked::Result, 0);
            // SAFETY: a message has its kind, and the way at 0x10. 0 stands for a way that was found.
            unsafe {
                set(message, u32::from(way.is_none()));
                if let Some(way) = way {
                    give_way(world, way, message + 0x10);
                }
            }
            true
        })
    }
    unsafe fn give_way(world: &World, way: usize, place: usize) {
        // SAFETY: the caller has a smart pointer that is empty.
        unsafe {
            let way = world.solutions[way];
            *ptr::with_exposed_provenance_mut::<u32>(way) += 1;
            set(place, way);
        }
    }
    pub unsafe extern "win64" fn search_now(_: usize, request: *const usize, way: *mut usize) -> bool {
        // SAFETY: the game gives smart pointers. Its own empty way is lost.
        let did = Did::SearchNow(Box::new(unsafe { route(*request) }));
        with(|world| {
            world.log.push(did);
            let found = world.script.way(Asked::Now, 9);
            if let Some(found) = found {
                // SAFETY: as above.
                unsafe { give_way(world, found, way.expose_provenance()) };
            }
            found.is_some()
        })
    }

    // Who comes along.

    pub unsafe extern "win64" fn find_partners(_: usize, distance: f32, needs: u32, list: usize) -> bool {
        assert_eq!((distance, needs & 1), (700.0, 1));
        with(|world| {
            let partners = partners(&world.script);
            // SAFETY: an array has the address of its elements, its size at 8, and their number at 0x10. The memory comes
            // from the game, which frees it.
            unsafe {
                let allocate: unsafe extern "win64" fn(usize, usize, u32, bool) -> usize =
                    std::mem::transmute(0x1_41b0_efd0_usize);
                let room = allocate(0x1_438c_c980, 16, 0, false);
                set(list, room);
                set(list + 8, 4_u32);
                set(list + 0x10, partners.len() as u32);
                for (number, partner) in partners.iter().enumerate() {
                    set(room + number * 4, *partner as u32 + 1);
                }
            }
            !partners.is_empty()
        })
    }
    pub unsafe extern "win64" fn may_go(controller: usize, _: usize) -> bool {
        with(|world| world.script.works(Asked::MayGo, of_controller(controller)))
    }
    pub unsafe extern "win64" fn is_near(way: *const usize, spot: usize, distance: f32, place: *mut [f32; 3]) -> bool {
        // SAFETY: the game gives a smart pointer to the way, and the place of who asks.
        let (first, here): ([f32; 3], [f32; 3]) = unsafe { (get(get(*way + 0x90)), get(spot)) };
        let found = with(|world| {
            let who = (0..PEOPLE).find(|who| world.script.things[*who].place.to_array() == here).unwrap();
            place_near(&world.script, who, first.into(), distance)
        });
        if let Some(found) = found {
            // SAFETY: the game gives room for the answer.
            unsafe { *place = found.to_array() };
        }
        found.is_some()
    }
    pub unsafe extern "win64" fn hazard(node: usize, actor: usize, cost: f32) -> usize {
        with(|world| {
            let [x, y, z] = world.person(actor).place.to_array();
            // SAFETY: the game gives room for the answer.
            unsafe { set(node, [x, y, z, 0.0, 0.0, 0.0, 50.0, cost, f32::from_bits(2)]) };
            node
        })
    }
    unsafe fn plain_path(actor: usize, place: [f32; 3], rules: u64) -> usize {
        let kind = Kind {
            walk: f4_ai::combat::path::Walk::default(),
            ask: f4_ai::combat::path::AskKind::Standard,
            destination: f4_ai::combat::path::DestinationKind::Location,
        };
        // SAFETY: the actor is one of ours.
        unsafe {
            let path = create(kind.class()).unwrap();
            let (who, space) = with(|world| (world.who(actor), world.spaces[world.person(actor).space]));
            begin(path, who, rules);
            set(path + 0x48, place);
            set(path + 0x58, space);
            set(path + 0x60, -1.0_f32);
            virtual_function::<unsafe extern "win64" fn(usize, u64)>(path, slot::BUILD_REQUEST)(path, rules);
            // Nobody has it yet.
            set(path + 8, 0_u32);
            path
        }
    }
    pub unsafe extern "win64" fn path_to(actor: usize, place: *const [f32; 3], radius: f32, rules: u64) -> usize {
        assert_eq!(radius, -1.0);
        // SAFETY: the game gives a place.
        unsafe { plain_path(actor, place.read_unaligned(), rules) }
    }
    pub unsafe extern "win64" fn path_behind(actor: usize, leader: usize, distance: f32, rules: u64) -> usize {
        assert!(distance.is_finite());
        let place = with(|world| world.person(leader).place.to_array());
        // SAFETY: as above.
        unsafe { plain_path(actor, place, rules) }
    }
    pub unsafe extern "win64" fn send(partner: usize, request: usize) -> bool {
        with(|world| {
            let who = world.who(partner);
            world.log.push(Did::Send(who));
            let takes = world.script.works(Asked::Sends, who);
            if takes {
                // SAFETY: a request counts its users at 8. This one is the partner.
                unsafe { *ptr::with_exposed_provenance_mut::<u32>(request + 8) += 1 };
                world.sent = request;
            }
            takes
        })
    }
    pub unsafe extern "win64" fn start_request(request: usize) {
        with(|world| world.log.push(Did::Begin));
        // SAFETY: a request.
        unsafe { set_request_state(request, RequestState::Active) };
    }

    macro_rules! guide {
        ($($name:ident = $what:literal;)*) => {
            $(unsafe extern "win64" fn $name(guide: usize, _: usize) {
                with(|world| {
                    let number = world.guides.iter().find(|it| it.0 == guide).unwrap().1;
                    world.log.push(Did::Guide(number, $what));
                });
            })*
        };
    }
    guide! {
        joined = "joined";
        sets_out = "sets out";
        frame = "frame";
        ends = "ends";
        fails = "fails";
        leaves = "leaves";
    }
    unsafe extern "win64" fn guide_class(guide: usize) -> u32 {
        with(|world| world.guides.iter().find(|it| it.0 == guide).unwrap().1)
    }

    /// A table of functions.
    pub struct Table(pub [*const c_void; 32]);
    // SAFETY: these are only addresses of functions.
    unsafe impl Sync for Table {}

    macro_rules! table {
        ($($offset:literal: $function:ident),*) => {{
            let mut table = [nothing as *const c_void; 32];
            $(table[$offset / 8] = $function as *const c_void;)*
            Table(table)
        }};
    }
    static STATE_TABLE: Table = table!(0x8: current_request, 0x10: current_path, 0x40: processing);
    static GOAL_TABLE: Table = table!(0x18: follow);
    static WAY_TABLE: Table = table!(0x18: mark, 0x48: distance_left, 0xa8: points_left);
    static MOVER_TABLE: Table = table!(0x18: interface);
    pub static GUIDE_TABLE: Table =
        table!(0x10: guide_class, 0x28: joined, 0x30: sets_out, 0x38: frame, 0x40: ends, 0x48: fails, 0x50: leaves);
    pub static BODY_TABLE: Table = table!(0x38: speed, 0x50: max_speeds, 0xc8: renew, 0xf8: is_sprinting);

    /// For each actor a pointer to their mover, and that itself: the address of its functions.
    pub struct Mover([usize; 2]);
    pub static MOVERS: std::sync::LazyLock<Vec<Mover>> = std::sync::LazyLock::new(|| {
        let mut movers: Vec<Mover> = (0..THINGS).map(|_| Mover([0; 2])).collect();
        for mover in &mut movers {
            mover.0[1] = MOVER_TABLE.0.as_ptr().expose_provenance();
            mover.0[0] = (&raw const mover.0[1]).expose_provenance();
        }
        movers
    });
}

/// Where a made-up controller has whose it is.
const CONTROLLER_OWNER: usize = 0xf0;

/// The places of virtual functions of a path.
pub mod slot {
    pub const DELETE: usize = 0;
    pub const UPDATE: usize = 0x28;
    pub const QUEUE: usize = 0x30;
    pub const START: usize = 0x38;
    pub const DESTINATION_PART: usize = 0x40;
    pub const END: usize = 0x48;
    pub const DISTANCE: usize = 0x50;
    pub const ALMOST_THERE: usize = 0x58;
    pub const PLACE_AFTER: usize = 0x60;
    pub const SET_SPEED: usize = 0x68;
    pub const SET_PACE: usize = 0x70;
    pub const SET_QUICKNESS: usize = 0x78;
    pub const REQUEST_PART: usize = 0x80;
    pub const REQUEST: usize = 0x88;
    pub const BUILD_REQUEST: usize = 0xa8;
    pub const SEARCH_NOW: usize = 0xd8;
}

/// Functions of all paths that are not virtual.
pub mod function {
    pub const IS_IMPOSSIBLE: usize = 0x1_411d_9090;
    pub const STOP: usize = 0x1_411d_9300;
    pub const PAUSE: usize = 0x1_411d_9570;
    pub const SUSPEND: usize = 0x1_411d_96c0;
    pub const RESUME: usize = 0x1_411d_9780;
    pub const FAIL: usize = 0x1_411d_9840;
    pub const RESTART: usize = 0x1_411d_9940;
    pub const SET_WAY: usize = 0x1_411d_9a10;
    pub const ADD_GUIDE: usize = 0x1_411d_a5e0;
    pub const REMOVE_GUIDE: usize = 0x1_411d_a690;
    pub const RESET_SPEED: usize = 0x1_411d_a9a0;
    pub const PARTNER: usize = 0x1_409b_4350;
    pub const GUIDE: usize = 0x1_411d_a5a0;
    pub const AVOID: usize = 0x1_411d_a540;
    pub const SET_FARTHEST: usize = 0x1_411d_ad30;
    pub const SET_LONGEST: usize = 0x1_411d_ad60;
    pub const SPEED: usize = 0x1_411d_ac30;
    pub const PACE_NUMBER: usize = 0x1_411d_ad10;
    pub const ANIMATED: usize = 0x1_411d_f330;
}

/// The functions of a path from cover to cover, and what takes their place here: those of a path without, as cover is none
/// of our business.
const WITHOUT_COVER: [(usize, usize); 11] = [
    (0x1_408a_b7b0, 0x1_411d_9b70),
    (0x1_408a_b830, 0x1_411d_9e00),
    (0x1_408a_b590, 0x1_411d_8f80),
    (0x1_408a_b620, 0x1_411d_90d0),
    (0x1_408a_b660, 0x1_411d_91a0),
    (0x1_408a_b970, 0x1_411d_a100),
    (0x1_408a_b720, 0x1_411d_a8f0),
    (0x1_408a_b6e0, 0x1_411d_a8c0),
    (0x1_408a_b760, 0x1_411d_a9d0),
    (0x1_408a_ced0, 0x1_411d_99c0),
    (0x1_408a_cd60, 0x1_411d_c340),
];

/// Everything that is replaced.
pub fn replacements() -> Vec<(usize, *const c_void)> {
    use stand_ins::*;
    let mut all: Vec<(usize, *const c_void)> = vec![
        (0x1_40d7_1b70, moves as _),
        (0x1_40d8_6550, fly_radius as _),
        (0x1_40d8_6500, walk_radius as _),
        (0x1_40d8_64d0, radius as _),
        (0x1_40d8_66a0, height as _),
        (0x1_40d8_6820, float_height as _),
        (0x1_40d7_1ad0, fights_in_water as _),
        (0x1_40d8_7570, acceleration as _),
        (0x1_40d8_75a0, deceleration as _),
        (0x1_40d8_75d0, turning as _),
        (0x1_40da_75d0, is_on_ceiling as _),
        (0x1_40db_6ec0, aim as _),
        (0x1_424c_b530, heading as _),
        (0x1_40da_dbf0, mover as _),
        (0x1_40da_e310, set_goal as _),
        (0x1_40da_eda0, halt as _),
        (0x1_40f2_85a0, sprint as _),
        (0x1_40d8_9f00, is_animated as _),
        (0x1_4076_8570, spot_of as _),
        (0x1_4076_8620, spot_of as _),
        (0x1_4076_88e0, spot_at as _),
        (0x1_4040_bcb0, world_location as _),
        (0x1_4040_f1d0, space as _),
        (0x1_410b_2710, later as _),
        (0x1_4102_8950, last_known as _),
        (0x1_411e_0460, told as _),
        (0x1_408a_1b60, prepare_path as _),
        (0x1_408a_1d80, prepare_order as _),
        (0x1_4248_9a60, has_mesh as _),
        (0x1_40f4_da60, is_avoided as _),
        (0x1_424a_4ab0, search as _),
        (0x1_424a_4760, result as _),
        (0x1_4248_c870, search_now as _),
        (0x1_409b_5e40, find_partners as _),
        (0x1_408a_1150, may_go as _),
        (0x1_411f_9300, is_near as _),
        (0x1_411f_9070, hazard as _),
        (0x1_411f_7920, path_to as _),
        (0x1_411f_7a40, path_to as _),
        (0x1_411f_8180, path_behind as _),
        (0x1_409b_4050, send as _),
        (0x1_4088_2b10, start_request as _),
        // What who follows a partner does at the start, and in each frame.
        (0x1_411f_a3d0, nothing as _),
        (0x1_411f_a510, nothing as _),
        // Looks for the mesh at a place.
        (0x1_4248_b3f0, take_cell as _),
        // The path manager of the game begins to search in threads of its own.
        (0x1_424a_4370, yes as _),
    ];
    all.extend(WITHOUT_COVER.map(|(covered, plain)| (covered, ptr::with_exposed_provenance(plain))));
    all
}

/// People and ways in the game's memory.
pub struct Stage {
    actors: Vec<Actor>,
    _parts: Vec<Object>,
    boards: Vec<usize>,
}

const SOLUTION: usize = 0xb0;

/// Makes a way of the game.
unsafe fn solution(game: &Game, way: &f4_navigation::Path, cell: usize) -> usize {
    let solution = Box::leak(Box::new(Object::new(SOLUTION)));
    let address = solution.address();
    // SAFETY: the constructor, and the places of the fields.
    unsafe {
        game.function::<unsafe extern "win64" fn(usize) -> usize>(0x1_4249_c410)(address);
        set(address, MANY);
        for (number, stop) in way.stops.iter().enumerate() {
            let place = address + 0x10 + number * 0x38;
            set(place, [0_usize; 7]);
            set(place, stop.position.to_array());
            set(place + 0x20, cell);
            set(place + 0x2a, 3_u8);
        }
        set(address + 0x80, way.stops.len() as u32);
        set(address + 0x88, [0_i32, 1]);
        let points = Object::new(0x48 * way.points.len());
        for (number, point) in way.points.iter().enumerate() {
            let place = points.address() + number * 0x48;
            set(place, point.position.to_array());
            set(place + 0x20, cell);
            set(place + 0x38, point.tangent.to_array());
        }
        set(address + 0x90, points.address());
        set(address + 0x98, way.points.len() as u32);
        set(address + 0xa0, way.points.len() as u32);
        std::mem::forget(points);
    }
    address
}

/// Where the points of a way are.
pub unsafe fn way_points(solution: usize) -> Vec<[u32; 3]> {
    // SAFETY: the caller has a way.
    unsafe {
        let (points, count): (usize, u32) = (get(solution + 0x90), get(solution + 0xa0));
        (0..count as usize).map(|number| show(get(points + number * 0x48))).collect()
    }
}

impl Stage {
    /// Puts everybody where the script says.
    pub fn new(game: &Game, script: &Script) -> Self {
        /// A pointer to the only `CombatPathManager`, and its constructor.
        const MANAGER: usize = 0x1_45a5_c770;
        const MAKE_MANAGER: usize = 0x1_411d_e880;
        /// `BSSingleton`s that only have to be there.
        const OTHERS: [usize; 3] = [0x1_458c_d038, 0x1_458c_eb18, 0x1_45a5_cd60];
        static ROOM: [u128; 64] = [0; 64];

        let mut parts = Vec::new();
        let mut new = |size: usize| {
            parts.push(Object::new(size));
            parts.last().unwrap().address()
        };
        let mut actors: Vec<Actor> = (0..THINGS).map(|number| Actor::new(game, number as u32 + 1)).collect();
        let mut boards = Vec::new();
        let spaces = [new(0x200), new(0x200)];
        let cells = [new(0x80), new(0x80)];
        // SAFETY: fields of made-up objects, and globals with pointers.
        unsafe {
            cells.iter().for_each(|cell| set(cell + 8, MANY));
            for (number, space) in spaces.iter().enumerate() {
                set(space + 0x14, number as u32 + 1);
                // The kind of form that a world is.
                set(space + 0x1a, 0x4a_u8);
            }
            if get::<usize>(MANAGER) == 0 {
                let manager = Box::leak(Box::new(Object::new(0x80))).address();
                game.function::<unsafe extern "win64" fn(usize) -> usize>(MAKE_MANAGER)(manager);
                set(MANAGER, manager);
            }
            for place in OTHERS {
                set(place, ROOM.as_ptr().expose_provenance());
            }
            for (number, actor) in actors.iter_mut().enumerate() {
                let person = script.things[number];
                let it = &mut actor.actor;
                it.set(0x1a, if number == THING { 0x40_u8 } else { 0x41 });
                it.set(0x128, stand_ins::BODY_TABLE.0.as_ptr());
                it.set(0x130, if person.is_flying { 2_u32 << 14 } else { 0 });
                let race = new(0x200);
                set(race + 0x1a0, if person.opens_doors { 0_u32 } else { 1 << 20 });
                it.set(0x418, race);
                it.set(0x380, TARGET as u32 + 1);
                let (controller, board, state) = (new(0x100), new(0x100), new(0x100));
                set(controller + 0x58, board);
                set(controller + 0x48, state);
                set(controller + CONTROLLER_OWNER, number);
                set(state + 0x22, u8::from(person.sees_target || number != FIGHTER));
                it.set(0x328, if person.is_fighting { controller } else { 0 });
                boards.push(board);
            }
        }
        // SAFETY: the script has two stops for each way.
        let solutions = (0..WAYS).map(|way| unsafe { solution(game, &script.ways[way], cells[0]) }).collect();
        *lock() = Some(World {
            script: script.clone(),
            log: Vec::new(),
            actors: actors.iter().map(Actor::address).collect(),
            spaces,
            cells,
            solutions,
            going: [(0, 0); PEOPLE],
            sent: 0,
            guides: Vec::new(),
            saved: Vec::new(),
            saved_request: 0,
        });
        let mut stage = Self { actors, _parts: parts, boards };
        stage.follow(game, script);
        stage
    }

    /// Lets everybody be where the script has them in this frame.
    pub fn follow(&mut self, game: &Game, script: &Script) {
        for (actor, person) in self.actors.iter_mut().zip(&script.things) {
            actor.place(person.place);
            if !person.is_there {
                actor.vanish(game);
            }
        }
        with(|world| world.script = script.clone());
    }

    /// Whether others can send somebody requests.
    pub fn takes_requests(&self, who: usize) -> bool {
        // SAFETY: the board of a fight has its flags at 0x48. The flag is a global.
        unsafe { get::<u32>(self.boards[who] + 0x48) & get::<u32>(0x1_45a5_c828) == 0 }
    }
}

/// A path of a kind, as the game makes one for a save.
pub unsafe fn create(class: Class) -> Option<usize> {
    // SAFETY: the table of creators, the function that looks for one, and its virtual function that makes an object.
    unsafe {
        let factory: unsafe extern "win64" fn() -> usize = std::mem::transmute(0x1_4087_9650_usize);
        let find: unsafe extern "win64" fn(usize, *const u32) -> usize = std::mem::transmute(0x1_4108_ad60_usize);
        let found = find(factory(), &raw const class.0);
        if found == 0 {
            return None;
        }
        let path = virtual_function::<unsafe extern "win64" fn(usize) -> usize>(found, 8)(found);
        // The one who asked for it has it.
        set(path + 8, 1_u32);
        Some(path)
    }
}

/// Room for an object that the game frees.
pub unsafe fn room(size: usize) -> usize {
    // SAFETY: the allocator of the game, as in `write_array`.
    unsafe {
        let allocate: unsafe extern "win64" fn(usize, usize, u32, bool) -> usize =
            std::mem::transmute(0x1_41b0_efd0_usize);
        allocate(0x1_438c_c980, size, 0, false)
    }
}

/// Says whose path it is, and what applies to it.
pub unsafe fn begin(path: usize, who: usize, rules: u64) {
    // SAFETY: the caller has a path.
    unsafe {
        set(path + 0x10, who as u32 + 1);
        set(path + 0x38, rules as u32 & 0xfff8);
    }
}

/// The handle of somebody, which is 0 for nobody.
pub fn handle(thing: Option<f4_world::ReferenceKey>) -> u32 {
    thing.and_then(|thing| crate::ours::index(slotmap::Key::data(&thing))).map_or(0, |number| number as u32 + 1)
}

/// An array in the game's memory, which frees it.
unsafe fn write_array(list: usize, size: usize, count: usize, mut write: impl FnMut(usize, usize)) {
    // SAFETY: as in `find_partners`.
    unsafe {
        let allocate: unsafe extern "win64" fn(usize, usize, u32, bool) -> usize =
            std::mem::transmute(0x1_41b0_efd0_usize);
        let room = allocate(0x1_438c_c980, size * count.max(1), 0, false);
        set(list, room);
        set(list + 8, count.max(1) as u32);
        set(list + 0x10, count as u32);
        (0..count).for_each(|number| write(number, room + number * size));
    }
}

/// Writes what a path asks for, and where it leads.
pub unsafe fn fill(path: usize, ask: &Ask, destination: &Destination, kind: Kind) {
    let (spaces, cells) = with(|world| (world.spaces, world.cells));
    let space = |place: &f4_ai::combat::state::Place| {
        place.space.map_or(0, |space| spaces[usize::from(space != crate::ours::space(0))])
    };
    // SAFETY: the caller has a path of this kind. The two virtual functions give the part that has a class.
    unsafe {
        let parts = |place: usize, name: String| {
            let Class(class) = Class::named(&name);
            virtual_function::<unsafe extern "win64" fn(usize, u32) -> usize>(path, place)(path, class)
        };
        let request = parts(slot::REQUEST_PART, format!("CombatPathRequest{:?}", kind.ask));
        match ask {
            Ask::AttackFromAir(target) => set(request + 8, handle(*target)),
            Ask::Orbit(radius) => set(request + 8, *radius),
            Ask::Land(landing) => {
                set(request + 8, handle(landing.at));
                set(request + 0xc, landing.heading);
                set(request + 0x10, landing.manner);
                set(request + 0x14, landing.search_radius);
            }
            Ask::ToCheapest(costs) => {
                write_array(request + 8, 4, costs.len(), |number, place| set(place, costs[number]));
            }
            Ask::Hover(goals) => write_array(request + 8, 0x50, goals.len(), |number, place| {
                set(place, [0_usize; 10]);
                set(place, goals[number].position.to_array());
                set(place + 0x20, cells[0]);
            }),
            Ask::Covered | Ask::Fly | Ask::ToAny | Ask::Turn | Ask::Walk | Ask::GoStraight | Ask::LookFor(_) => {}
        }
        let part = parts(slot::DESTINATION_PART, format!("CombatPathDestination{:?}", kind.destination));
        let write_near = |near: &f4_ai::combat::path::Near, place: usize| {
            set(place, near.place.position.to_array());
            set(place + 0x10, space(&near.place));
            set(place + 0x18, near.radius.unwrap_or(-1.0));
        };
        let write_target = |target: &Target| {
            write_near(&target.near, part + 8);
            set(part + 0x28, handle(target.thing));
            set(part + 0x2c, [f32::MIN; 2]);
        };
        match destination {
            Destination::Nowhere => {}
            Destination::Place(near) => write_near(near, part),
            Destination::Places(places) => {
                write_array(part, 0x20, places.len(), |number, place| write_near(&places[number], place));
            }
            Destination::Thing(target) => write_target(target),
            Destination::Things { target, all } => {
                write_target(target);
                write_array(part + 0x38, 8, all.len(), |number, place| {
                    let (thing, radius) = all[number];
                    set(place, (handle(thing), radius.unwrap_or(-1.0)));
                });
            }
            Destination::Person { target, height } => {
                write_target(target);
                set(part + 0x38, *height);
            }
            Destination::Leader { target, height, heading } => {
                write_target(target);
                set(part + 0x38, *height);
                set(part + 0x40, *heading);
            }
        }
    }
}

/// Makes the order, as the creators of paths do.
pub unsafe fn ask(path: usize, pace: Pace, rules: Rules) {
    // SAFETY: the caller has a path.
    unsafe {
        let parameters = rules.bits() | pace as u64;
        virtual_function::<unsafe extern "win64" fn(usize, u64)>(path, slot::BUILD_REQUEST)(path, parameters);
    }
}

/// Calls a virtual function of a path that takes nothing.
pub unsafe fn call(path: usize, place: usize) {
    // SAFETY: the caller has a path.
    unsafe { virtual_function::<unsafe extern "win64" fn(usize)>(path, place)(path) };
}

/// Calls a virtual function of a path that takes numbers.
pub unsafe fn call_with(path: usize, place: usize, numbers: [f32; 2]) {
    // SAFETY: the caller has a path.
    unsafe {
        virtual_function::<unsafe extern "win64" fn(usize, f32, f32)>(path, place)(path, numbers[0], numbers[1]);
    }
}

/// The order of a path, or 0.
pub unsafe fn request(path: usize) -> usize {
    // SAFETY: the caller has a path.
    unsafe { virtual_function::<unsafe extern "win64" fn(usize) -> usize>(path, slot::REQUEST)(path) }
}

pub fn make_guide(number: u32) -> usize {
    let guide = Box::leak(Box::new(Object::new(0x20)));
    guide.set(0, stand_ins::GUIDE_TABLE.0.as_ptr());
    guide.set(8, MANY);
    with(|world| world.guides.push((guide.address(), number)));
    guide.address()
}

unsafe fn set_request_state(request: usize, state: RequestState) {
    // SAFETY: a request has it in the upper bits at 0x10.
    unsafe { set(request + 0x10, get::<u32>(request + 0x10) & 0x1fff_ffff | (state as u32) << 29) };
}

/// Lets the partner do something with the last request.
pub fn answer_request(state: Option<RequestState>) {
    let sent = with(|world| world.sent);
    if sent == 0 {
        return;
    }
    // SAFETY: the partner has it.
    unsafe {
        match state {
            Some(state) => set_request_state(sent, state),
            None => {
                // One more stands for nobody, so that the request stays readable.
                with(|world| world.sent = 0);
                let users: u32 = get(sent + 8);
                if users > 1 {
                    set(sent + 8, users - 1);
                }
            }
        }
    }
}

pub fn last_request() -> Option<u32> {
    let sent = with(|world| world.sent);
    // SAFETY: the partner has it.
    (sent != 0).then(|| unsafe { get::<u32>(sent + 0x10) >> 29 })
}

pub fn state(number: u32) -> PathState {
    use PathState::{Building, Built, Completed, Failed, Following, None, Paused, Queued, Requeuing, Retrying};
    [None, Building, Following, Retrying, Paused, Completed, Failed, Queued, Built, Requeuing][number as usize]
}

/// Reads the part of a request that all ways need.
pub unsafe fn route(request: usize) -> Route {
    let cells = with(|world| world.cells);
    // SAFETY: the caller has a request. The places are those of `BSPathingRequest`.
    unsafe {
        let space = |spot: usize| {
            let cell: usize = get(spot + 0x20);
            cells.iter().position(|it| *it == cell).map_or(0, |space| space + 1)
        };
        let hazards: usize = get(request + 0x98);
        let hazards = (0..if hazards == 0 { 0 } else { get::<u32>(hazards + 0x10) as usize })
            .map(|number| {
                let node: [f32; 9] = get(get::<usize>(hazards) + number * 0x24);
                let [x, y, z] = show([node[0], node[1], node[2]]);
                [x, y, z, node[6].to_bits(), node[7].to_bits()]
            })
            .collect();
        let doors = get::<u32>(request + 0xd8) >> 2 & 3;
        let lock: usize = get(request + 0xd0);
        let ignored: usize = if get::<u32>(request + 0xe0) >> 31 == 1 { request + 0xe8 } else { get(request + 0xe8) };
        let ignores = get::<u32>(request + 0xf8) & 3 == 3;
        let count: u32 = get(request + 0xf0);
        let drive: usize = get(request + 0x100);
        Route {
            start: show(get(request + 0x10)),
            start_space: space(request + 0x10),
            start_heading: (get::<u8>(request + 0x3b) & 1 != 0).then(|| get(request + 0x40)),
            goal: show(get(request + 0x58)),
            goal_space: space(request + 0x58),
            goal_radius: get(request + 0x8c),
            goal_heading: (get::<u8>(request + 0x83) & 4 != 0).then(|| get(request + 0x48)),
            has_goal: get::<u8>(request + 0x82) & 2 == 0,
            hazards,
            is_incomplete: get::<u16>(request + 0xba) & 1 != 0,
            body: get(request + 0xc0),
            moves: get::<u8>(request + 0xdc) & !0x20,
            opens_doors: doors == 3,
            keys: (lock != 0 && doors == 3).then(|| get::<u32>(lock + 0x10) as usize - 1),
            ignores: (ignores && count > 0).then(|| get::<u32>(ignored + 4 * (count as usize - 1)) as usize - 0x101),
            drive: (drive != 0).then(|| get(drive + 0x1c)),
        }
    }
}

unsafe fn asks(request: usize, kind: Kind) -> Asks {
    use f4_ai::combat::path::AskKind;
    // SAFETY: the caller has a request of a path.
    unsafe {
        let has_goals = matches!(kind.ask, AskKind::MultiGoal | AskKind::WeightedMultiGoal);
        let (goals, count): (usize, u32) =
            if has_goals { (get(request + 0x168), get(request + 0x178)) } else { (0, 0) };
        let flags: u32 = get(request + 0x144);
        Asks {
            route: route(request),
            searched: (flags & 3) as u8,
            rules: flags & 0xffff_0000,
            target_height: get(request + 0x148),
            farthest: get(request + 0x14c),
            longest: get(request + 0x150),
            goals: (0..count as usize)
                .map(|number| {
                    let goal = goals + number * 0x40;
                    (show(get(goal)), get(goal + 0x30), get(goal + 0x38))
                })
                .collect(),
            ends_plainly: get(request + 0x13a),
        }
    }
}

/// What is in a path, also in its parts.
pub unsafe fn look(path: usize, kind: Kind) -> Look {
    // SAFETY: the caller has a path of this kind.
    unsafe {
        let request = request(path);
        let shared = kind.walk.is_shared.then(|| {
            let start = path + if kind.walk.is_covered { 0x78 } else { 0x40 };
            let way: usize = get(start);
            let parts: [usize; 3] = get(start + 8);
            let request: usize = get(start + 0x20);
            let (partners, count): (usize, u32) = (get(start + 0x28), get(start + 0x38));
            let part = |part: usize| {
                let plain = Kind {
                    walk: f4_ai::combat::path::Walk::default(),
                    ask: f4_ai::combat::path::AskKind::Standard,
                    destination: f4_ai::combat::path::DestinationKind::Location,
                };
                (part != 0).then(|| look(part, plain))
            };
            Box::new(Shared {
                stage: state(get(start + 0x40)),
                partners: (0..count as usize)
                    .map(|it| (get::<u32>(partners + it * 4) as usize).wrapping_sub(1))
                    .collect(),
                way: (way != 0).then(|| way_points(way)),
                lengths: get(start + 0x50),
                parts: parts.map(part),
                request: (request != 0).then(|| {
                    let partner = get::<u32>(request + 0x20) as usize - 1;
                    (get::<u32>(request + 0x10) >> 29, partner, get(request + 0x28), get::<usize>(request + 0x18) != 0)
                }),
            })
        });
        let mut guides = 0;
        let mut guide: usize = get(path + 0x30);
        while guide != 0 {
            guides += 1;
            guide = get(guide + 0x10);
        }
        let manager: usize = get(0x1_45a5_c770);
        let mut way = 0_usize;
        let find: unsafe extern "win64" fn(usize, usize, *mut usize) -> bool = std::mem::transmute(0x1_411d_ecc0_usize);
        let has_way = find(manager, path, &raw mut way);
        let found = has_way.then(|| way_points(way));
        if way != 0 {
            set(way, get::<u32>(way) - 1);
        }
        let mut spot = [0_usize; 6];
        let end = virtual_function::<unsafe extern "win64" fn(usize, *mut [usize; 6]) -> bool>(path, slot::END)(
            path,
            &raw mut spot,
        );
        let mut distance = 0.0_f32;
        let has_distance = virtual_function::<unsafe extern "win64" fn(usize, *mut f32) -> bool>(path, slot::DISTANCE)(
            path,
            &raw mut distance,
        );
        let mut after = [0.0_f32; 3];
        let has_after = virtual_function::<unsafe extern "win64" fn(usize, f32, *mut [f32; 3]) -> bool>(
            path,
            slot::PLACE_AFTER,
        )(path, 150.0, &raw mut after);
        let is_almost_there =
            virtual_function::<unsafe extern "win64" fn(usize) -> bool>(path, slot::ALMOST_THERE)(path);
        let is_impossible: unsafe extern "win64" fn(usize) -> bool = std::mem::transmute(function::IS_IMPOSSIBLE);
        Look {
            states: [state(get(path + 0x14)), state(get(path + 0x18))],
            pace: get(path + 0x1c),
            guides,
            asks: (request != 0).then(|| asks(request, kind)),
            found,
            end: end
                .then(|| show(get((&raw const spot).expose_provenance())))
                .filter(|end| *end != [f32::MAX.to_bits(); 3]),
            distance: has_distance.then(|| distance.to_bits()),
            after: has_after.then(|| show(after)),
            is_almost_there,
            is_impossible: request != 0 && is_impossible(path),
            target: target(path, kind),
            sharing: shared,
        }
    }
}

unsafe fn target(path: usize, kind: Kind) -> Option<([u32; 3], usize, u32, Option<usize>)> {
    use f4_ai::combat::path::DestinationKind::{Actor, FollowActor, Ref, Refs};
    if !matches!(kind.destination, Actor | FollowActor | Ref | Refs) {
        return None;
    }
    let Class(class) = Class::named(&format!("CombatPathDestination{:?}", kind.destination));
    let spaces = with(|world| world.spaces);
    // SAFETY: the caller has a path of this kind.
    unsafe {
        let part = virtual_function::<unsafe extern "win64" fn(usize, u32) -> usize>(path, slot::DESTINATION_PART)(
            path, class,
        );
        let space: usize = get(part + 0x18);
        let thing: u32 = get(part + 0x28);
        Some((
            show(get(part + 8)),
            spaces.iter().position(|it| *it == space).map_or(0, |space| space + 1),
            get(part + 0x20),
            (thing != 0).then(|| thing as usize - 1),
        ))
    }
}
