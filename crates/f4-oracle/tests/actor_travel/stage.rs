//! An actor of the game who goes somewhere, and everybody whom its functions ask about it.
//!
//! What the original asks others is answered from one [`Actor`], from which the port gets the same. What it does to
//! others is written down as [`Did`].

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::{life::Flight, movement::body::Nature};
use f4_forms::{Form, Link, navmesh::Place, race::Race};
use f4_oracle::game::Game;
use glam::Vec3;

use super::original::{Address, Choices, MANY_USERS, answer, get, memory, object, part, put, registry, set_functions};

/// Places in an `Actor`.
pub mod place {
    pub const FORM: usize = 0x14;
    pub const KEYWORDS: usize = 0x50;
    pub const ANGLES: usize = 0xc0;
    pub const POSITION: usize = 0xd0;
    pub const CELL: usize = 0xb8;
    pub const STATE: usize = 0x128;
    pub const LIFE: usize = 0x130;
    pub const STANCE: usize = 0x134;
    pub const PROCESS: usize = 0x300;
    pub const MOVER: usize = 0x308;
    pub const CONTROLLER: usize = 0x318;
    pub const FIGHTER: usize = 0x328;
    pub const RACE: usize = 0x418;
    pub const FLAGS: usize = 0x43c;
    /// In `AIProcess`.
    pub const LEVEL: usize = 0xdf;
}

/// Where the game has the address of the player, and the handle.
pub const PLAYER: usize = 0x1_45aa_4388;
pub const PLAYER_HANDLE: usize = 0x1_45aa_4390;

/// The names of parts of a controller, by where the game has them.
pub const SETS_GOAL: usize = 0x1_4659_4830;
pub const KNOWS_PATH: usize = 0x1_4659_4838;
pub const WARPS: usize = 0x1_45ad_3b60;

/// Whom handles and forms stand for.
pub const ME: u32 = 7;
pub const PLAYER_FORM: u32 = 0x14;

/// Somebody whom both sides see.
#[derive(Clone, Debug, Default)]
pub struct Actor {
    pub position: Vec3,
    pub angles: Vec3,
    pub place: Option<Place>,
    pub nature: Nature,
    pub may_swim: bool,
    pub is_large: bool,
    pub opens_doors: bool,
    pub flight: Flight,
    pub width: f32,
    pub radius: f32,
    pub flight_radius: f32,
    pub scale: f32,
    pub height: f32,
    pub float_height: f32,
    pub angle_tolerance: f32,
    pub pace: f32,
    /// In how many seconds they get faster, slower and turned.
    pub seconds: [f32; 3],
    pub movement_heading: f32,
    /// Whether there is an animation for what they do.
    pub plays: bool,
    /// The game's race, by address, and both words of its flags, if it is not made up.
    pub race: Option<(usize, [u32; 2])>,
}

/// What the original does to others.
#[derive(Clone, Debug, PartialEq)]
pub enum Did {
    /// It lets somebody choose among the exits of furniture.
    ChooseExits,
    /// It asks for a path.
    Ask(Box<super::requests::Asked>),
    /// Anything else, by its name and numbers.
    Other(&'static str, Vec<u32>),
}

thread_local! {
    static ACTOR: RefCell<Actor> = RefCell::default();
    static DONE: RefCell<Vec<Did>> = const { RefCell::new(Vec::new()) };
}

pub fn set_actor(actor: &Actor) {
    ACTOR.replace(actor.clone());
    DONE.take();
}

pub fn actor<R>(ask: impl FnOnce(&Actor) -> R) -> R {
    ACTOR.with_borrow(ask)
}

pub fn note(did: Did) {
    DONE.with_borrow_mut(|done| done.push(did));
}

pub fn log(name: &'static str, numbers: impl IntoIterator<Item = u32>) {
    note(Did::Other(name, numbers.into_iter().collect()));
}

pub fn done() -> Vec<Did> {
    DONE.take()
}

/// A cell of the paths, with what [`cell_of`] says in it.
pub fn cell(place: Option<Place>) -> Address {
    let Some(place) = place else { return ptr::null_mut() };
    let cell = object(&[]);
    put(cell, 0x10, cell_of(place));
    cell
}

/// Two numbers for a place: the form, and the square of a world.
pub fn cell_of(place: Place) -> [u32; 2] {
    match place {
        Place::World { world, x, y } => [world.id.0, 1 << 31 | (x as u16 as u32) << 15 | u32::from(y as u16)],
        Place::Cell(cell) => [cell.map_or(0, |cell| cell.id.0), 0],
    }
}

/// The numbers of the cell of a `BSPathingLocation`.
pub fn cell_at(spot: Address) -> Option<[u32; 2]> {
    let cell: Address = get(spot, 0x20);
    (!cell.is_null()).then(|| get(cell, 0x10))
}

/// Writes a `BSPathingLocation` that only says where it is.
pub fn put_place(spot: Address, position: Vec3, place: Option<Place>) {
    put(spot, 0, position.to_array());
    put(spot, 0x10, [0_usize; 2]);
    put(spot, 0x20, cell(place));
    put(spot, 0x28, u16::MAX);
    put(spot, 0x2a, [0_u8; 2]);
}

/// Any room, or any square of a world.
pub fn any_place(choices: &mut Choices) -> Place {
    let id = f4_forms::FormId(1 + choices.0.below(5));
    if choices.one_in(2) {
        Place::Cell(Some(Link::new(id)))
    } else {
        let [x, y] = [0; 2].map(|_: i32| choices.0.below(40) as i16 - 20);
        Place::World { world: Link::new(id), x, y }
    }
}

impl Actor {
    pub fn any(choices: &mut Choices) -> Self {
        let mut flag = |one_in| choices.one_in(one_in);
        let nature = Nature {
            flies: flag(3),
            walks: !flag(4),
            is_fixed: flag(6),
            avoids_roads: flag(3),
            floats: flag(4),
            ..Nature::default()
        };
        let [may_swim, is_large, opens_doors] = [2, 3, 2].map(&mut flag);
        let flight = if flag(2) { Flight::None } else { Flight::from_number(choices.0.below(7) as u8) };
        let mut seconds = || if choices.one_in(6) { 0.0 } else { choices.between(0.1, 3.0) };
        let seconds = [seconds(), seconds(), seconds()];
        Self {
            position: choices.vector(5000.0),
            angles: choices.vector(3.1),
            place: Some(any_place(choices)),
            nature,
            may_swim,
            is_large,
            opens_doors,
            flight,
            width: choices.between(0.0, 200.0),
            radius: if choices.one_in(8) { 0.0 } else { choices.between(1.0, 100.0) },
            flight_radius: choices.between(0.0, 300.0),
            scale: choices.between(0.2, 3.0),
            height: choices.between(20.0, 400.0),
            float_height: if nature.floats { choices.between(0.0, 200.0) } else { 0.0 },
            angle_tolerance: choices.one_of(&[0.0, 0.5, 1.0, 5.0, 90.0]),
            pace: choices.between(0.0, 2.5),
            seconds,
            movement_heading: choices.between(-3.1, 3.1),
            plays: !choices.one_in(3),
            race: None,
        }
    }

    /// Anybody of one of the owner's races.
    pub fn of_race(race: &Form<Race>, address: usize, choices: &mut Choices) -> Self {
        let numbers = &race.data.numbers;
        let [flags, more] = [numbers.flags, numbers.more_flags];
        let nature = Nature::from(numbers);
        Self {
            nature,
            float_height: if nature.floats { choices.between(0.0, 200.0) } else { 0.0 },
            is_large: more >> 11 & 1 != 0,
            opens_doors: flags >> 20 & 1 == 0,
            flight_radius: numbers.flight_radius,
            angle_tolerance: numbers.turn_tolerance,
            seconds: [numbers.acceleration, numbers.deceleration, numbers.turn_acceleration],
            race: Some((address, [flags, more])),
            ..Self::any(choices)
        }
    }

    /// The game's race for it.
    fn race(&self) -> Address {
        if let Some((address, _)) = self.race {
            return ptr::with_exposed_provenance_mut(address);
        }
        let race = memory(0x800);
        let bit = |is_set: bool, place: u32| u32::from(is_set) << place;
        let Nature { flies, walks, is_fixed, avoids_roads, floats, .. } = self.nature;
        let flags =
            bit(flies, 7) | bit(walks, 8) | bit(is_fixed, 9) | bit(avoids_roads, 31) | bit(!self.opens_doors, 20);
        put(race, 0x1a0, flags);
        put(race, 0x1a4, self.seconds[0]);
        put(race, 0x1a8, self.seconds[1]);
        put(race, 0x1cc, self.flight_radius);
        put(race, 0x1d0, self.seconds[2]);
        put(race, 0x1d4, self.angle_tolerance);
        put(race, 0x1d8, bit(floats, 2) | bit(self.is_large, 11));
        race
    }
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn race(me: Address) -> Address {
        get(me, place::RACE)
    }

    pub unsafe extern "win64" fn floats(_: Address) -> bool {
        actor(|actor| actor.nature.floats)
    }

    pub unsafe extern "win64" fn heading(_: Address) -> f32 {
        actor(|actor| actor.angles.z)
    }

    pub unsafe extern "win64" fn may_swim(_: Address) -> bool {
        actor(|actor| actor.may_swim)
    }

    /// `Pathing::MakePathingLocation` for an actor.
    pub unsafe extern "win64" fn spot(_: Address, spot: Address, _: Address) -> Address {
        actor(|actor| put_place(spot, actor.position, actor.place));
        spot
    }

    /// The same for a position in a cell or world. These are already [cells](super::cell) in the tests.
    pub unsafe extern "win64" fn spot_in(
        _: Address,
        spot: Address,
        position: *const [f32; 3],
        cell: Address,
        world: Address,
    ) -> Address {
        // SAFETY: the game passes a position.
        put_place(spot, unsafe { *position }.into(), None);
        put(spot, 0x20, if cell.is_null() { world } else { cell });
        spot
    }

    pub unsafe extern "win64" fn scale(_: Address) -> f32 {
        actor(|actor| actor.scale)
    }

    pub unsafe extern "win64" fn width(_: Address) -> f32 {
        actor(|actor| actor.width)
    }

    pub unsafe extern "win64" fn radius(_: Address) -> f32 {
        actor(|actor| actor.radius)
    }

    pub unsafe extern "win64" fn height(_: Address) -> f32 {
        actor(|actor| actor.height)
    }

    pub unsafe extern "win64" fn float_height(_: Address) -> f32 {
        actor(|actor| actor.float_height)
    }

    pub unsafe extern "win64" fn pace(_: Address, _: bool, _: bool) -> f32 {
        actor(|actor| actor.pace)
    }

    pub unsafe extern "win64" fn mover(me: Address) -> Address {
        get(me, place::MOVER)
    }

    /// Who moves somebody: in the tests, they themselves.
    pub unsafe extern "win64" fn controls(me: Address, controlling: *mut Address) -> bool {
        put(me, 0x28, MANY_USERS);
        // SAFETY: the game passes an empty smart pointer.
        unsafe { controlling.write(me) };
        true
    }

    pub unsafe extern "win64" fn handle(_: Address, handle: Address) -> Address {
        // SAFETY: the game passes a place for a handle.
        unsafe { answer(handle, ME) };
        handle
    }
}

/// How many bytes the game's functions lose at most when they are replaced.
const START: usize = 16;

/// Puts the starts of replaced functions back once a test is over, as others need the originals. Whoever has it also has
/// the game to themselves.
pub struct Restored(Vec<(usize, [u8; START])>);

impl Restored {
    /// Replaces functions of the game for as long as this is there.
    pub fn replace(game: &mut Game, functions: &[(usize, *const c_void)]) -> Self {
        // SAFETY: there is code. The stand-ins take the first arguments of the originals.
        let replace = |&(address, function): &(usize, _)| unsafe {
            let start = (address as *const [u8; START]).read_unaligned();
            game.replace(address, function);
            (address, start)
        };
        Self(functions.iter().map(replace).collect())
    }
}

impl Drop for Restored {
    fn drop(&mut self) {
        for (address, start) in &self.0 {
            // SAFETY: the image is writable, and nothing runs in it.
            unsafe { (*address as *mut [u8; START]).write_unaligned(*start) };
        }
    }
}

/// Lets the game call functions of ours, by their addresses, until the result is dropped.
macro_rules! stand_in {
    ($game:expr, $($address:literal => $function:path,)*) => {
        $crate::stage::Restored::replace(&mut $game, &[$(($address, $function as *const std::ffi::c_void),)*])
    };
}
pub(crate) use stand_in;

/// Cuts off everybody whom the functions ask about somebody's body.
pub fn prepare(game: &mut Game) -> Restored {
    stand_in! { *game,
        0x1_40d7_2600 => answers::may_swim,
        0x1_4076_8570 => answers::spot,
        0x1_4076_8860 => answers::spot_in,
        0x1_403f_8540 => answers::scale,
        0x1_40db_0b80 => answers::width,
        0x1_40d8_64d0 => answers::radius,
        0x1_40d8_66a0 => answers::height,
        0x1_40d8_6820 => answers::float_height,
        0x1_40d8_72f0 => answers::pace,
        0x1_40da_dfb0 => answers::mover,
        0x1_40e0_f810 => answers::controls,
        0x1_40d8_9690 => answers::handle,
        0x1_4041_1410 => answers::handle,
    }
}

/// The original's actor for somebody, with more virtual functions, and with these parts of a controller.
pub fn made(actor: &Actor, more: &[(usize, *const c_void)], parts: &[(usize, Address)]) -> Address {
    set_actor(actor);
    let me = memory(0x1000);
    let usual = [
        (0x2d0 / 8, answers::floats as *const c_void),
        (0x488 / 8, answers::race as *const c_void),
        (0x638 / 8, answers::heading as *const c_void),
    ];
    set_functions(me, 0, &usual.iter().chain(more).copied().collect::<Vec<_>>());
    put(me, place::FORM, ME);
    put(me, 0x28, MANY_USERS);
    put(me, place::ANGLES, actor.angles.to_array());
    put(me, place::POSITION, actor.position.to_array());
    put(me, place::LIFE, (actor.flight as u32) << 14);
    put(me, place::RACE, actor.race());
    let process = memory(0x100);
    for (place, size) in [(0x8, 0x4c0), (0x10, 0x5a0), (0x58, 0x60)] {
        put(process, place, memory(size));
    }
    put(me, place::PROCESS, process);
    let mover = memory(0x10);
    put(mover, 8, me);
    put(me, place::MOVER, mover);
    put(me, place::CONTROLLER, registry(parts));
    me
}

/// Gives a part of somebody a table of functions.
pub fn functions(me: Address, offset: usize, functions: &[(usize, *const c_void)]) {
    set_functions(me, offset, functions);
}

pub fn process(me: Address) -> Address {
    get(me, place::PROCESS)
}

/// What is far or near in the process.
pub fn near_data(me: Address) -> Address {
    part(get(process(me), 0x10), 0)
}
