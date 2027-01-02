//! Procedures of the game with their inputs, and the areas that these stand for.

use std::{cell::RefCell, ffi::c_void};

use f4_ai::packages::{
    places::{Area, Kind, Nearness, Presence, Space, Spot, Surroundings},
    tree::Outcome,
};
use f4_forms::{FormId, Link, cell::Cell, keyword::Keyword, quest::Quest, world::World};
use f4_oracle::game::Game;
use f4_world::ReferenceKey;
use glam::Vec3;

use crate::{
    handle_of, key,
    memory::{Address, class, get, object, put},
    people::Person,
    places,
};

/// Where a context says that a procedure is finished, and that it succeeded.
const IS_FINISHED: usize = 0x10;
const HAS_SUCCEEDED: usize = 0x11;
/// Where the shared part has the time that has passed, the level of the person, and whether the package is done.
const SECONDS: usize = 0x28;
const LEVEL: usize = 0x2c;
const IS_DONE: usize = 0x30;
const INPUTS: usize = 20;

/// The clock of the AI.
const CLOCK: usize = 0x1_45ac_7a08;

thread_local! {
    /// The areas that objects of the game stand for.
    static AREAS: RefCell<Vec<Area>> = const { RefCell::new(Vec::new()) };
    static PEOPLE: RefCell<People> = const { RefCell::new(People(Vec::new())) };
}

/// Where people are, for the areas on both sides.
#[derive(Clone, Debug)]
pub struct People(pub Vec<Person>);

/// Forgets all areas, and has these people around them.
pub fn set_people(people: &[Person]) {
    AREAS.take();
    PEOPLE.set(People(people.to_vec()));
}

pub fn set_clock(game: &Game, now: f32) {
    // SAFETY: the game has its clock there.
    unsafe { *game.global(CLOCK) = now };
}

/// A procedure of the game, with everything that it gets.
pub struct Theirs {
    pub procedure: Address,
    context: Address,
    pub shared: Address,
}

impl Theirs {
    /// `begin` is the function that fills the state.
    pub fn new(actor: Address, state: Address, begin: usize) -> Self {
        let (procedure, context, shared) = (object(0x60), object(0x20), object(0x40));
        put(shared, 0, actor);
        put(context, 0, [shared, state]);
        put(procedure, 0, class(&[(0x48, begin as *const c_void)]));
        put(procedure, 8, object(INPUTS * 8));
        // The inputs are there, and not their numbers.
        put(procedure, 0x20, true);
        Self { procedure, context, shared }
    }

    pub fn set_input(&self, place: usize, input: Address) {
        put(get(self.procedure, 8), place * 8, input);
    }

    pub fn set_flag(&self, place: usize, flag: Option<bool>) {
        self.set_input(
            place,
            flag.map_or(0, |flag| {
                let input = object(0x20);
                put(input, 8, u8::from(flag) << 1);
                input
            }),
        );
    }

    pub fn set_number(&self, place: usize, number: Option<f32>) {
        self.set_input(
            place,
            number.map_or(0, |number| {
                let input = object(0x20);
                put(input, 0x10, number);
                input
            }),
        );
    }

    /// Whom an input stands for: one after the other, of whom some are gone. Nothing if there is no such input.
    pub fn set_target(&self, place: usize, targets: Option<&[Option<ReferenceKey>]>) {
        let input = targets.map_or(0, |targets| {
            let functions = class(&[(0x20, target as _), (0x40, has_more as _), (0x48, go_on as _)]);
            let input = object(0x80);
            put(input, 0, functions);
            put(input, 0x10, targets.len() as u32);
            for (index, &target) in targets.iter().enumerate() {
                put(input, 0x20 + index * 4, crate::handle(target));
            }
            // Lists of inputs have a pointer to a later part of them.
            input + 8
        });
        self.set_input(place, input);
    }

    /// The area that an input stands for. Nothing if it stands for none.
    pub fn set_area(&self, place: usize, area: Option<&Area>) {
        let area = area.map_or(0, build_area);
        self.set_input(place, area);
    }

    /// Calls a function of the procedure that takes something besides its context.
    pub fn call(&self, game: &Game, function: usize, argument: Address) {
        // SAFETY: the signature is that of the original. Those that take less do not look at the last one.
        unsafe {
            game.function::<unsafe extern "win64" fn(Address, Address, Address)>(function)(
                self.procedure,
                self.context,
                argument,
            );
        }
    }

    /// Calls a function of the procedure for a frame, and gives how it went and whether the package is done.
    pub fn go_on(&self, game: &Game, function: usize, seconds: f32, is_near_player: bool) -> (Outcome, bool) {
        put(self.shared, SECONDS, seconds);
        put(self.shared, LEVEL, if is_near_player { 0_u32 } else { 2 });
        put(self.context, IS_FINISHED, [false, false]);
        // SAFETY: the signature is that of the original.
        unsafe { game.function::<unsafe extern "win64" fn(Address, Address)>(function)(self.procedure, self.context) };
        let outcome = match (get(self.context, IS_FINISHED), get(self.context, HAS_SUCCEEDED)) {
            (false, _) => Outcome::Continues,
            (true, true) => Outcome::Succeeded,
            (true, false) => Outcome::Failed,
        };
        (outcome, get(self.shared, IS_DONE))
    }
}

/// An object of the game for an area. What it answers comes from our area, as that was compared before.
pub fn build_area(area: &Area) -> Address {
    let functions = class(&[
        (0x8, copy as _),
        (0x10, place_of_input as _),
        (0x20, distance_squared as _),
        (0x88, is_round as _),
        (0x90, reference as _),
        (0xa0, is_airborne as _),
        (0x18, contains as _),
        (0x28, contains as _),
        (0x30, heading as _),
        (0x38, position as _),
        (0x40, cell as _),
        (0x48, world as _),
        (0x50, outer_radius as _),
        (0x58, radius as _),
        (0x60, can_move as _),
        (0x68, turns_at_end as _),
        (0x70, prefers_soft_path as _),
        (0x78, angle_tolerance as _),
        (0x98, is_valid as _),
    ]);
    let object = object(0x40);
    put(object, 0, functions);
    put(
        object,
        8,
        AREAS.with_borrow_mut(|areas| {
            areas.push(*area);
            areas.len() - 1
        }),
    );
    object
}

fn of<R>(object: Address, answer: impl FnOnce(&mut Area, &People) -> R) -> R {
    let index: usize = get(object, 8);
    AREAS.with_borrow_mut(|areas| PEOPLE.with_borrow(|people| answer(&mut areas[index], people)))
}

/// Gives a copy of an area, which can be the same one here.
unsafe extern "win64" fn copy(area: Address) -> Address {
    area
}

/// The area that an object of the game stands for, or none.
pub fn area_of(object: Address) -> Option<Area> {
    (object != 0).then(|| of(object, |area, _| *area))
}

unsafe extern "win64" fn contains(area: Address, actor: Address) -> bool {
    of(area, |area, people| area.contains(key(handle_of(actor)), people))
}

unsafe extern "win64" fn distance_squared(area: Address, actor: Address) -> f32 {
    of(area, |area, people| area.distance_squared(key(handle_of(actor)), people)).unwrap_or(f32::MAX)
}

unsafe extern "win64" fn is_round(area: Address) -> bool {
    of(area, |area, _| area.is_round())
}

unsafe extern "win64" fn is_airborne(area: Address) -> bool {
    of(area, |area, people| area.is_airborne(people))
}

unsafe extern "win64" fn can_move(area: Address) -> bool {
    of(area, |area, people| area.can_move(people))
}

unsafe extern "win64" fn reference(area: Address, handle: *mut u32) -> *mut u32 {
    // SAFETY: the game passes room for a handle.
    unsafe { handle.write(of(area, |area, _| crate::handle(area.reference()))) };
    handle
}

unsafe extern "win64" fn is_valid(area: Address) -> bool {
    of(area, |area, people| area.is_valid(people))
}

unsafe extern "win64" fn radius(area: Address) -> f32 {
    of(area, |area, people| area.radius(people))
}

unsafe extern "win64" fn heading(area: Address) -> f32 {
    of(area, |area, people| area.heading(people))
}

unsafe extern "win64" fn turns_at_end(area: Address) -> bool {
    of(area, |area, people| area.turns_at_end(people))
}

unsafe extern "win64" fn prefers_soft_path(area: Address) -> bool {
    of(area, |area, _| area.prefers_soft_path())
}

unsafe extern "win64" fn angle_tolerance(area: Address) -> f32 {
    of(area, |area, _| area.angle_tolerance(&Nearness::default()))
}

unsafe extern "win64" fn outer_radius(area: Address) -> f32 {
    of(area, |area, people| area.outer_radius(people))
}

unsafe extern "win64" fn position(area: Address) -> Address {
    let position = of(area, |area, people| area.find_position(people)).unwrap_or_default();
    put(area, 0x10, position.to_array());
    area + 0x10
}

unsafe extern "win64" fn cell(area: Address) -> Address {
    let cell = of(area, |area, people| area.cell(people));
    cell.map_or(0, |cell| {
        let object = object(0x20);
        put(object, 0x10, cell.id.0 as i32);
        object
    })
}

unsafe extern "win64" fn world(area: Address) -> Address {
    of(area, |area, people| area.world(people)).map_or(0, |world| world.id.0 as usize * 2)
}

/// Gives the handle of the current target.
unsafe extern "win64" fn place_of_input(input: Address) -> Address {
    input
}

unsafe extern "win64" fn target(input: Address, handle: *mut u32, _: Address) -> *mut u32 {
    let index: u32 = get(input, 0x14);
    // SAFETY: the game passes room for a handle.
    unsafe { handle.write(get(input, 0x20 + index as usize * 4)) };
    handle
}

unsafe extern "win64" fn has_more(input: Address) -> bool {
    get::<u32>(input, 0x14) + 1 < get(input, 0x10)
}

unsafe extern "win64" fn go_on(input: Address) {
    put(input, 0x14, get::<u32>(input, 0x14) + 1);
}

/// What replaces functions of the game.
pub const STAND_INS: &[(usize, *const c_void)] = &[(0x1_406c_0780, allocate as _)];

/// Stands for `BGSProcedureBase::AllocateLocation`.
unsafe extern "win64" fn allocate(procedure: Address, _: Address, input: u32, area: *mut Address) -> Address {
    let found = get(get(procedure, 8), input as usize * 8);
    // SAFETY: the game passes the place of the area.
    unsafe { area.write(found) };
    found
}

impl People {
    /// What somebody or something is for those who go there.
    pub fn presence_kind(&self, number: u32) -> Kind {
        self.presence(key(number)).map_or(Kind::Object, |presence| presence.kind)
    }
}

impl Surroundings for People {
    /// The forms have the same numbers as the handles.
    fn reference(&self, number: FormId) -> Option<ReferenceKey> {
        let person = self.0.get((number.0 as usize).checked_sub(1)?)?;
        (!person.is_gone).then(|| key(number.0))
    }

    fn id(&self, reference: ReferenceKey) -> Option<FormId> {
        Some(FormId(crate::handle(Some(reference))))
    }

    fn presence(&self, reference: ReferenceKey) -> Option<Presence> {
        let person = self.0.get(crate::handle(Some(reference)) as usize - 1).filter(|person| !person.is_gone)?;
        let space = places::space(person.space);
        Some(Presence {
            position: person.position,
            angle: person.angles,
            scale: 1.0,
            cell: match space {
                Some(Space::Room(cell)) => Some(cell),
                _ => None,
            },
            space,
            is_cell_loaded: true,
            base: None,
            kind: if person.is_thing { Kind::HeadingMarker } else { Kind::Actor },
            shape: None,
            radius: person.radius,
            is_absent: false,
            can_move: true,
            floats: person.floats,
        })
    }

    fn linked(&self, _: ReferenceKey, _: Option<Link<Keyword>>) -> Option<ReferenceKey> {
        None
    }

    fn origin(&self, _: ReferenceKey) -> Option<Spot> {
        None
    }

    fn package_start(&self, _: ReferenceKey) -> Spot {
        Spot { position: Vec3::ZERO, heading: 0.0, space: None }
    }

    fn alias(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn alias_member(&self, _: Link<Quest>, _: u32, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn alias_marker(&self, _: Link<Quest>, _: u32) -> Option<ReferenceKey> {
        None
    }

    fn space(&self, cell: Link<Cell>) -> Option<Space> {
        Some(Space::Room(cell))
    }

    fn entrance(&self, _: Link<Cell>) -> Vec3 {
        Vec3::ZERO
    }

    fn land(&self, world: Link<World>) -> Link<World> {
        world
    }

    fn ground(&self, _: ReferenceKey, _: Vec3, _: f32, _: f32) -> Option<Vec3> {
        None
    }

    fn is_in_trigger(&self, _: ReferenceKey, _: ReferenceKey) -> Option<bool> {
        None
    }
}
