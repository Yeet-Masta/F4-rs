//! The game's side: objects that it takes for people and things, and functions that answer it from the made-up world.

pub mod areas;
pub mod asking;
pub mod doing;
pub mod inputs;
pub mod looking;
pub mod requests;
pub mod walking;
pub mod watching;

use std::{
    cell::{Cell, RefCell},
    ffi::c_void,
};

use f4_ai::packages::{
    places::{Kind, Space},
    rules::flags::{Behavior, Flags, Manner, Speed},
    tree::guard::suspicion::Bearing,
};
use f4_core::random::Random;
use f4_forms::{FormId, Link};
use f4_oracle::game::Game;

use crate::{
    memory::{Address, MANY, class, get, object, put, room, stop},
    scene::{self, COUNT, FIRST_ID, LAND, ME, PLAYER, ROOM, Scene, scene},
    ways::Ways,
};

/// Where an actor has these things.
pub const EXTRA: usize = 0x100;
const MOVEMENT: usize = 0x128;
const RACE: usize = 0x418;
pub const PROCESS: usize = 0x300;
/// Where a process has what it remembers of the package: the form, what the steps remember, and how it is done.
const PACKAGE_OF_PROCESS: usize = 0x18;
const FORM: usize = 0x8;
const REMEMBERED: usize = 0x10;
const FLAGS: usize = 0x24;
const BEHAVIOR: usize = 0x28;
const SPEED: usize = 0x2b;

const FIRST_HANDLE: u32 = 100;

thread_local! {
    static THINGS: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
    static BASES: RefCell<Vec<Address>> = const { RefCell::new(Vec::new()) };
    static PROCESS_OF_ME: Cell<Address> = const { Cell::new(0) };
    static SPACE: Cell<[Address; 2]> = const { Cell::new([0; 2]) };
    /// The random numbers of the game.
    pub static RANDOM: RefCell<Random> = RefCell::new(Random::new(1));
    pub static WAYS: RefCell<Ways> = RefCell::default();

    static THING_CLASS: Address = class("a thing", asking::OF_THINGS);
    static MOVEMENT_CLASS: Address = class("a movement", asking::OF_MOVEMENT);
    static BASE_CLASS: Address = class("a base", asking::OF_BASES);
}

pub fn ways<R>(action: impl FnOnce(&mut Ways) -> R) -> R {
    WAYS.with_borrow_mut(action)
}

/// Asks something that has another answer each time.
pub fn ask_again(what: &str, one_in: u32) -> bool {
    let scene = scene();
    ways(|ways| ways.ask_again(&scene, what, one_in))
}

/// The handle of a thing.
pub fn handle(number: Option<usize>) -> u32 {
    number.map_or(0, |number| FIRST_HANDLE + number as u32)
}

/// What a handle stands for, if it is not gone.
pub fn by_handle(handle: u32) -> Option<usize> {
    let number = handle.checked_sub(FIRST_HANDLE)? as usize;
    let scene = scene();
    let thing = scene.things.get(number).unwrap_or_else(|| stop(format_args!("nobody has the handle {handle:#x}")));
    (!thing.is_gone).then_some(number)
}

pub fn thing(number: usize) -> Address {
    THINGS.with_borrow(|things| things[number])
}

pub fn base(number: usize) -> Address {
    BASES.with_borrow(|bases| bases[number])
}

pub fn process() -> Address {
    PROCESS_OF_ME.get()
}

/// The place of an object in the list of things.
pub fn number(thing: Address) -> usize {
    THINGS
        .with_borrow(|things| things.iter().position(|&it| it == thing))
        .unwrap_or_else(|| stop(format_args!("the game means something at {thing:x}, which is no thing")))
}

/// The same for the extra data of a thing.
pub fn number_of_extra(extra: Address) -> usize {
    THINGS
        .with_borrow(|things| things.iter().position(|&it| it + EXTRA == extra || get::<Address>(it, EXTRA) == extra))
        .unwrap_or_else(|| stop(format_args!("the game means extra data at {extra:x}, which are of no thing")))
}

/// The cell and the world of a space.
pub fn objects_of(space: Option<Space>) -> [Address; 2] {
    if space.is_some() { SPACE.get() } else { [0; 2] }
}

/// The space that the game means with a cell and a world.
pub fn space_of(cell: Address, world: Address) -> Option<Space> {
    let is_world = world != 0 || cell != 0 && get::<Address>(cell, 0xc8) != 0;
    match (cell, world) {
        (0, 0) => None,
        _ if is_world => Some(Space::World(Link::new(FormId(LAND)))),
        _ => Some(Space::Room(Link::new(FormId(ROOM)))),
    }
}

/// Lets somebody fly so from now on.
fn set_flight(flight: u32) {
    const FLIGHT: u32 = 7 << 14;
    let me = thing(ME);
    put(me, 0x130, get::<u32>(me, 0x130) & !FLIGHT | flight << 14);
}

/// Makes the objects for a made-up world.
pub fn build(scene: &Scene) {
    WAYS.take();
    let race = object(0x400);
    let flags = u32::from(scene.facts.has_wings) << 7 | u32::from(scene.facts.cannot_open_doors) << 20;
    put(race, 0x1a0, flags);
    let (things, bases): (Vec<_>, Vec<_>) = (0..COUNT)
        .map(|number| {
            let (thing, base) = (object(if number == PLAYER { 0x1800 } else { 0x4a0 }), object(0x260));
            put(thing, 0, THING_CLASS.with(|&it| it));
            put(thing, 0x20, THING_CLASS.with(|&it| it));
            put(thing, 0xe0, base);
            put(thing, EXTRA, object(0x80));
            put(thing, RACE, race);
            put(thing, 0x318, watching::controller(number));
            // The others have a package as well, which can be one that the game has made to let them follow.
            let (process, package) = (object(0x200), object(0xd0));
            put(process, 0x20, package);
            put(thing, PROCESS, process);
            put(thing, MOVEMENT, MOVEMENT_CLASS.with(|&it| it));
            put(base, 0, BASE_CLASS.with(|&it| it));
            put(base, 0x14, scene::base(number).0);
            (thing, base)
        })
        .unzip();
    let process = object(0x200);
    put(things[ME], PROCESS, process);
    put(things[ME], 0x2d0, u32::from(scene.facts.turns_to_look) << 22);
    // What somebody has who fights. Whoever does not is told nothing of the positions that they are to hold.
    put(things[ME], 0x328, object(0x200));
    watching::begin();
    walking::begin();
    THINGS.set(things);
    BASES.set(bases);
    PROCESS_OF_ME.set(process);

    let cell = object(0x200);
    put(cell, 8, MANY);
    put(cell, 0x14, ROOM);
    let space = if let Some(Space::World(_)) = scene.space {
        let world = object(0x300);
        put(world, 0x14, LAND);
        put(cell, 0xc8, world);
        [cell, world]
    } else {
        put(cell, 0x40, 1_u16);
        [cell, 0]
    };
    SPACE.set(space);
}

/// Tells the objects of the game what the world is like now.
pub fn update(game: &Game, scene: &Scene) {
    const PLAYERS: [usize; 2] = [0x1_45aa_4388, 0x1_459d_6fd0];
    const PLAYER_HANDLE: usize = 0x1_45aa_4390;
    const CLOCK: usize = 0x1_45ac_7a08;
    const SECONDS_OF_FRAME: usize = 0x1_45b5_b6d0;
    /// Where the game has its table of handles.
    const HANDLES: usize = 0x1_438c_d030;

    // SAFETY: the game has these numbers there, and nothing else uses them now.
    unsafe {
        for player in PLAYERS {
            *game.global(player) = thing(PLAYER);
        }
        *game.global(PLAYER_HANDLE) = handle(Some(PLAYER));
        *game.global(CLOCK) = scene.facts.now;
        *game.global(SECONDS_OF_FRAME) = crate::SECONDS;
    }
    for (number, it) in scene.things.iter().enumerate() {
        let (object, base) = (thing(number), base(number));
        let is_actor = it.kind == Kind::Actor;
        let is_persistent = number != ME || scene.facts.is_persistent;
        let flags = u32::from(is_persistent) << 10 | u32::from(it.is_disabled) << 11 | u32::from(it.is_deleted) << 5;
        put(object, 0x10, flags);
        put(object, 0x14, FIRST_ID + number as u32);
        put(object, 0x1a, if is_actor { 0x41_u8 } else { 0x40 });
        // The number of its handle, and a count of users, which the game leaves as it was.
        if is_actor && number != ME {
            let follows = crate::answers::follows_escort(scene, number);
            put(get(get(object, PROCESS), 0x20), 0x20, u32::from(follows) << 11);
        }
        if is_actor {
            let Bearing { life, knocked_down, is_paralyzed } = crate::answers::bearing(scene, number);
            put(object, 0x130, u32::from(life.number()) << 17 | (knocked_down as u32) << 21);
            put(object, 0x134, (crate::answers::posture(scene, number).interacting() as u32) << 18);
            put(object, 0x2d0, get::<u32>(object, 0x2d0) & !(1 << 31) | u32::from(is_paralyzed) << 31);
        }
        put(object, 0x28, handle(Some(number)) << 11 | 0x200);
        put(object, 0xb8, objects_of(scene.space)[0]);
        put(object, 0xc0, it.angles.to_array());
        put(object, 0xd0, it.position.to_array());
        let entry = HANDLES + 16 * handle(Some(number)) as usize;
        put(entry, 0, if it.is_gone { 0_u32 } else { 1 << 26 });
        put(entry, 8, object + 0x20);
        let kind = match it.kind {
            Kind::Furniture => 0x2a_u8,
            Kind::IdleMarker => 0x31,
            Kind::Actor => 0x2d,
            _ => 0x24,
        };
        put(base, 0x1a, kind);
        if crate::answers::is_sky_marker(scene, number) {
            put(object, 0x10, get::<u32>(object, 0x10) | 1 << 13);
        }
    }
    let (me, facts) = (thing(ME), &scene.facts);
    put(me, 0x130, u32::from(facts.must_run) << 29 | (facts.flight as u32) << 14 | u32::from(facts.movement.bits()));
    let weapon = (facts.weapon as u32) << 1;
    put(me, 0x134, weapon | (facts.posture.interacting() as u32) << 18);
    let switches: u32 = get(me, 0x2d0);
    put(me, 0x2d0, switches & !(1 << 31) | u32::from(facts.is_paralyzed) << 31);
    requests::sync();
    const IS_SCENE_BUSY: usize = 0x1_45aa_4258;
    put(IS_SCENE_BUSY, 0, u32::from(crate::answers::is_busy(scene)));
    put(process(), 0xdf, facts.closeness.map_or(u8::MAX, |closeness| closeness as u8));
}

/// Whether the body of somebody turns to where their head looks.
pub fn turns_to_look() -> bool {
    get::<u32>(thing(ME), 0x2d0) >> 22 & 1 != 0
}

/// Whether somebody escorts the player, and whether their package is complete since the last time.
pub fn take_notes() -> [bool; 2] {
    const ESCORTS: usize = 0xe3;
    const SWITCHES: usize = 0xde;
    const IS_COMPLETE: u8 = 2;
    let switches: u8 = get(process(), SWITCHES);
    put(process(), SWITCHES, switches & !IS_COMPLETE);
    [get(process(), ESCORTS), switches & IS_COMPLETE != 0]
}

/// The package that somebody does in the game.
pub struct Package {
    /// The form.
    form: Address,
    /// What the process remembers of it.
    package: Address,
    visitor: Address,
}

impl Package {
    /// Somebody who begins with a package.
    pub fn new(game: &Game, form: Address) -> Self {
        /// The constructor of `CustomActorPackageData`.
        const REMEMBER: usize = 0x1_40f5_1ee0;
        /// `BGSVisitProceduresProcess`.
        const VISITOR_CLASS: usize = 0x1_42d4_2050;
        let package = process() + PACKAGE_OF_PROCESS;
        let (remembered, visitor) = (room(0x40), object(0x10));
        // SAFETY: the signature is that of the original, and there is so much room.
        unsafe {
            game.function::<unsafe extern "win64" fn(usize, usize) -> usize>(REMEMBER)(remembered, form);
        }
        put(package, 0, [0_u64; 6]);
        put(package, FORM, form);
        put(package, REMEMBERED, remembered);
        put(visitor, 0, VISITOR_CLASS);
        Self { form, package, visitor }
    }

    /// Lets the process have a manner.
    pub fn set_manner(&self, manner: &Manner) {
        put(self.package, FLAGS, manner.flags.bits());
        put(self.package, BEHAVIOR, manner.behavior.bits());
        put(self.package, SPEED, manner.speed.map_or(u8::MAX, |speed| speed as u8));
    }

    pub fn manner(&self) -> Manner {
        Manner {
            flags: Flags::from_bits_retain(get(self.package, FLAGS)),
            behavior: Behavior::from_bits_retain(get(self.package, BEHAVIOR)),
            speed: Speed::from_number(get(self.package, SPEED)),
        }
    }

    /// Does the package for a frame, and says whether it is done, and whether they keep their speed at the goal.
    pub fn go_on(&self, game: &Game, seconds: f32, rechecks: bool, keeps_speed: bool) -> [bool; 2] {
        const VISIT: usize = 0x1_40e2_8af0;
        type Visit = unsafe extern "win64" fn(usize, usize, usize, usize, f32, bool, bool, bool) -> bool;
        put(self.visitor, 8, keeps_speed);
        // SAFETY: the signature is that of the original, and the objects are as it wants them.
        let is_done = unsafe {
            game.function::<Visit>(VISIT)(
                process(),
                thing(ME),
                self.package,
                self.visitor,
                seconds,
                rechecks,
                false,
                false,
            )
        };
        [is_done, get(self.visitor, 8)]
    }

    /// What the steps remember: the first `IProcedureTreeExecState`.
    pub fn state(&self) -> Address {
        get(get(self.package, REMEMBERED), 0x20)
    }

    /// The first step of the package.
    pub fn step(&self) -> Address {
        get(get(self.form, 0x30), 0x20)
    }
}

/// Lets the functions here stand for those of the game, for as long as the process runs.
pub fn prepare(game: &mut Game) {
    /// Tells the game's classes of what packages consist of. The game does it when it starts.
    const REGISTER_CLASSES: usize = 0x1_406b_2eb0;
    /// Where the object is that is there while the game saves and loads.
    const SAVING: usize = 0x1_45a7_35c8;
    // SAFETY: the signature is that of the original, and the game has a pointer to that object there.
    unsafe {
        *game.global::<usize>(SAVING) = room(0x800);
        game.function::<unsafe extern "win64" fn()>(REGISTER_CLASSES)();
    }
    walking::prepare(game);
    for stand_ins in [
        areas::STAND_INS,
        asking::STAND_INS,
        doing::STAND_INS,
        inputs::STAND_INS,
        looking::STAND_INS,
        requests::STAND_INS,
        walking::STAND_INS,
        watching::STAND_INS,
    ] {
        for &(address, function) in stand_ins {
            // SAFETY: all have the signatures of those that they replace.
            unsafe { game.replace(address, function) };
        }
    }
}

/// What replaces functions of the game: their addresses, and the functions here.
pub type StandIns = &'static [(usize, *const c_void)];
