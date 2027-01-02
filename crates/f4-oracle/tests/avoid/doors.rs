//! Doors and the ground around them, for both programs.

use std::{cell::RefCell, collections::HashMap, ffi::c_void, ptr};

use f4_forms::{Any, Link, form::FormId, navigation::Navigation};
use f4_navigation::{
    Footing, Passage,
    avoid::doors::{DoorState, Doors},
};
use f4_oracle::game::Game;
use glam::Vec3;

use super::{
    original::{Address, answer, get, object, put},
    tape,
};

/// A door that stands on a mesh.
#[derive(Clone, Copy, Debug)]
pub struct Door {
    pub number: u32,
    pub state: DoorState,
    pub angles: Option<Vec3>,
    pub other_side: Option<u32>,
    pub passage: Passage,
    pub mesh: usize,
    pub position: Vec3,
}

/// All doors that are around, and how high the ground is.
#[derive(Clone, Debug, Default)]
pub struct Yard {
    pub doors: Vec<Door>,
    pub ground: Option<f32>,
}

impl Yard {
    fn door(&self, number: u32) -> &Door {
        self.doors.iter().find(|door| door.number == number).unwrap()
    }

    fn closest_on(&self, mesh: usize, point: Vec3, within: f32) -> Option<&Door> {
        let far = |door: &&Door| (door.position - point).truncate().length();
        let near = self.doors.iter().filter(|door| door.mesh == mesh && far(door) < within);
        near.min_by(|first, second| far(first).total_cmp(&far(second)))
    }
}

pub fn link(number: u32) -> Link<Any> {
    Link::new(FormId(number))
}

/// The number of a mesh, as both programs have it.
pub fn footing(mesh: usize) -> Footing {
    if mesh == 0 { Footing::Unknown } else { Footing::Mesh(Link::<Navigation>::new(FormId(mesh as u32))) }
}

impl Doors for Yard {
    fn closest_closed(&self, footing: Footing, point: Vec3, within: f32) -> Option<(Link<Any>, Vec3)> {
        let Footing::Mesh(mesh) = footing else { panic!("{footing:?}") };
        self.closest_on(mesh.id.0 as usize, point, within).map(|door| (link(door.number), door.position))
    }

    fn state(&self, door: Link<Any>) -> DoorState {
        self.door(door.id.0).state
    }

    fn angles(&self, door: Link<Any>) -> Option<Vec3> {
        self.door(door.id.0).angles
    }

    fn other_side(&self, door: Link<Any>) -> Option<Link<Any>> {
        self.door(door.id.0).other_side.map(link)
    }

    fn passage(&self, door: Link<Any>) -> Passage {
        self.door(door.id.0).passage
    }

    fn ground(&self, _: Vec3) -> Option<f32> {
        self.ground
    }
}

thread_local! {
    static YARD: RefCell<Yard> = RefCell::default();
    /// The game's objects for doors and meshes.
    static DOORS: RefCell<HashMap<u32, usize>> = RefCell::default();
    static MESHES: RefCell<HashMap<usize, usize>> = RefCell::default();
}

/// Forgets the objects of the test before.
pub fn begin() {
    DOORS.take();
    MESHES.take();
}

fn yard<R>(ask: impl FnOnce(&Yard) -> R) -> R {
    YARD.with_borrow(ask)
}

/// Where the objects of both kinds have their number.
const NUMBER: usize = 0x10;

pub fn number_of(door: Address) -> u32 {
    get(door, NUMBER)
}

/// The game's `BSPathingDoor` with a number, which is always the same one. There is none with the number 0.
pub fn object_of(number: u32) -> Address {
    if number == 0 {
        return ptr::null_mut();
    }
    let known = DOORS.with_borrow(|doors| doors.get(&number).copied());
    let place = known.unwrap_or_else(|| {
        let door = object(&[
            (1, answers::kind as *const c_void),
            (3, answers::write as *const c_void),
            (6, answers::is_open as *const c_void),
            (7, answers::is_closed as *const c_void),
            (8, answers::is_opening as *const c_void),
            (9, answers::is_closing as *const c_void),
            (16, answers::other_side as *const c_void),
        ]);
        put(door, NUMBER, number);
        DOORS.with_borrow_mut(|doors| doors.insert(number, door as usize));
        door as usize
    });
    ptr::with_exposed_provenance_mut(place)
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn kind(_: Address) -> u32 {
        tape::KIND
    }

    pub unsafe extern "win64" fn write(door: Address, _: Address) {
        tape::write_door(number_of(door));
    }

    fn is(door: Address, state: DoorState) -> bool {
        yard(|yard| yard.door(number_of(door)).state == state)
    }

    pub unsafe extern "win64" fn is_open(door: Address) -> bool {
        is(door, DoorState::Open)
    }

    pub unsafe extern "win64" fn is_closed(door: Address) -> bool {
        is(door, DoorState::Closed)
    }

    pub unsafe extern "win64" fn is_opening(door: Address) -> bool {
        is(door, DoorState::Opening)
    }

    pub unsafe extern "win64" fn is_closing(door: Address) -> bool {
        is(door, DoorState::Closing)
    }

    pub unsafe extern "win64" fn other_side(door: Address, place: Address) -> bool {
        let other = yard(|yard| yard.door(number_of(door)).other_side);
        // SAFETY: the game passes a place for a door, which is empty.
        other.map(|other| unsafe { answer(place, object_of(other)) }).is_some()
    }

    /// `BSPathing::GetPathingDoorRefrAngle`.
    pub unsafe extern "win64" fn angles(_: Address, door: *const Address, place: Address) -> bool {
        // SAFETY: the game passes a pointer to a door.
        let number = number_of(unsafe { door.read() });
        let angles = yard(|yard| yard.door(number).angles);
        // SAFETY: and a place for the angles.
        angles.map(|angles| unsafe { answer(place, angles.to_array()) }).is_some()
    }

    /// `BSPathingLockData::CanTraverse` for a door that somebody gets to, with what it costs, and for one that is in the
    /// way.
    pub unsafe extern "win64" fn can_open(
        _: Address,
        door: *const Address,
        _: *mut f32,
        last_resort: *mut bool,
    ) -> bool {
        // SAFETY: the game passes a pointer to a door.
        let passage = yard(|yard| yard.door(number_of(unsafe { door.read() })).passage);
        // SAFETY: and a place for a flag.
        unsafe { last_resort.write(passage == Passage::LastResort) };
        passage != Passage::Locked
    }

    pub unsafe extern "win64" fn can_open_ever(_: Address, door: *const Address) -> bool {
        // SAFETY: as above.
        yard(|yard| yard.door(number_of(unsafe { door.read() })).passage != Passage::Locked)
    }

    pub unsafe extern "win64" fn write_locks(_: Address, _: Address) {
        tape::write_locks();
    }
}

/// `BSPathingLockData`, which says which doors somebody can open.
pub fn locks() -> Address {
    object(&[
        (1, answers::kind as *const c_void),
        (2, answers::can_open as *const c_void),
        (4, answers::can_open_ever as *const c_void),
        (5, answers::write_locks as *const c_void),
    ])
}

/// What the game has to ask us about meshes and the ground.
pub const REPLACED: [(usize, *const c_void); 4] = [
    (0x1_4248_9830, mesh_of as *const c_void),
    (0x1_424b_6dd0, closest_closed as *const c_void),
    (0x1_4249_0190, ground as *const c_void),
    (0x1_4248_92e0, set_position as *const c_void),
];

/// `BSPathingLocation::GetNavMesh`.
unsafe extern "win64" fn mesh_of(location: Address, place: Address) -> bool {
    let number = get::<usize>(location, 0x10);
    if number == 0 {
        return false;
    }
    let known = MESHES.with_borrow(|meshes| meshes.get(&number).copied());
    let mesh = known.unwrap_or_else(|| {
        let mesh = object(&[]);
        put(mesh, NUMBER, number);
        MESHES.with_borrow_mut(|meshes| meshes.insert(number, mesh as usize));
        mesh as usize
    });
    put(place, 0, mesh);
    true
}

/// `BSNavmesh::GetClosedDoorClosestToPoint`, which another test compares.
unsafe extern "win64" fn closest_closed(
    mesh: Address,
    point: *const Vec3,
    within: f32,
    door: Address,
    place: Address,
) -> bool {
    // SAFETY: the game passes a position.
    let point = unsafe { point.read() };
    let Some(found) = yard(|yard| yard.closest_on(get(mesh, NUMBER), point, within).copied()) else { return false };
    put(door, 0, object_of(found.number));
    put(place, 0, found.position);
    true
}

/// `BSPathing::GetNavMeshZForLocation`.
unsafe extern "win64" fn ground(_: Address, position: *const Vec3, place: *mut f32) -> bool {
    let ground = yard(|yard| yard.ground);
    // SAFETY: the game passes a position and a place for the height.
    unsafe { place.write(ground.unwrap_or((*position).z)) };
    ground.is_some()
}

/// `BSPathingLocation::SetLocation`.
unsafe extern "win64" fn set_position(location: Address, position: *const Vec3) {
    // SAFETY: the game passes a position.
    put(location, 0, unsafe { position.read() });
}

/// Where the game has its only `BSPathing`.
const PATHING: usize = 0x1_458c_eb18;

/// Lets nothing of another test answer the game any more. It does without.
pub fn hide(game: &Game) {
    // SAFETY: the game has a pointer there.
    unsafe { *game.global::<usize>(PATHING) = 0 };
}

/// Lets the game ask about these doors from now on.
pub fn show(game: &Game, yard: &Yard) {
    YARD.replace(yard.clone());
    let pathing = object(&[(9, answers::angles as *const c_void), (8, super::cubes::door_of as *const c_void)]);
    // SAFETY: the game has a pointer to it there.
    unsafe { *game.global::<Address>(PATHING) = pathing };
}
