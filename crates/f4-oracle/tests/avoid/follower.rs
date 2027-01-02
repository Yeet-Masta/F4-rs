//! Who follows a path, as the helpers ask about it. The path is made up, and straight where it does not matter.

use std::{cell::RefCell, ffi::c_void};

use f4_navigation::{
    Action, Footing, PathPoint,
    walk::choice::{Path, PathPlace, TurnInPlace},
};
use glam::Vec3;

use super::{
    original::{Address, Choices, MANY_USERS, answer, get, memory, object, put},
    people::{self, CELL},
};

/// A straight path, and what comes on it.
#[derive(Clone, Debug, Default)]
pub struct Street {
    pub from: Vec3,
    pub to: Vec3,
    /// How far along it somebody is.
    pub walked: f32,
    pub is_walked: bool,
    pub stop: Option<(Vec3, f32)>,
    /// How fast somebody really gets ahead, and where they should be.
    pub current_speed: f32,
    pub wanted: Vec3,
    /// For how long somebody is blocked.
    pub blocked: f32,
    /// How far the request for a path is.
    pub request_state: u32,
    /// The points ahead, with their distance and the number of their mesh.
    pub ahead: Vec<(PathPoint, f32, usize)>,
}

impl Street {
    fn way(&self) -> Vec3 {
        (self.to - self.from).normalize_or_zero()
    }
}

impl Path for Street {
    fn direction(&self) -> Option<Vec3> {
        None
    }

    fn after(&self, distance: f32) -> Option<PathPlace> {
        let along = self.walked + distance;
        let position = self.from + self.way() * along;
        (along <= (self.to - self.from).length()).then(|| PathPlace { position, direction: self.way() * 3.0 })
    }

    fn closest(&self, position: Vec3) -> Option<(PathPlace, f32)> {
        let along = (position - self.from).dot(self.way()).clamp(0.0, (self.to - self.from).length());
        // Far away, there is no answer.
        let place = PathPlace { position: self.from + self.way() * along, direction: self.way() };
        (place.position.distance(position) < 900.0).then_some((place, along))
    }

    fn turn_in_place(&self) -> Option<TurnInPlace> {
        None
    }

    fn direction_after(&self, _: f32) -> Option<Vec3> {
        None
    }
}

thread_local! {
    static STREET: RefCell<Street> = RefCell::default();
}

/// Answers for this path from now on.
pub fn show(street: &Street) {
    STREET.replace(street.clone());
}

fn street<R>(ask: impl FnOnce(&Street) -> R) -> R {
    STREET.with_borrow(ask)
}

/// What the game gets for the `MovementMessage` of a point.
const JUMP: u32 = 0x5001;
const DOOR: u32 = 0x5002;

/// The functions that say which kind of message is which.
pub const REPLACED: [(usize, *const c_void); 2] =
    [(0x1_4253_8b10, jump as *const c_void), (0x1_424c_b060, leads_through_door as *const c_void)];

unsafe extern "win64" fn jump() -> u32 {
    JUMP
}

/// `BSPathingNode::IsTeleportDoorNode`.
unsafe extern "win64" fn leads_through_door(node: Address) -> bool {
    let action = get::<Address>(node, 0x30);
    !action.is_null() && get::<u32>(action, 0x18) == DOOR
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn is_walked(_: Address) -> bool {
        street(|street| street.is_walked)
    }

    pub unsafe extern "win64" fn after(
        _: Address,
        distance: f32,
        place: Address,
        direction: Address,
        _: *const f32,
    ) -> bool {
        let Some(there) = street(|street| street.after(distance)) else { return false };
        // SAFETY: the game passes places for vectors, here and below.
        unsafe {
            answer(place, there.position.to_array());
            answer(direction, there.direction.to_array());
        }
        true
    }

    pub unsafe extern "win64" fn closest(
        _: Address,
        position: *const Vec3,
        distance: *mut f32,
        place: Address,
        direction: Address,
    ) -> bool {
        // SAFETY: the game passes a position.
        let Some((there, along)) = street(|street| street.closest(unsafe { position.read() })) else { return false };
        // SAFETY: as above.
        unsafe {
            distance.write(along);
            answer(place, there.position.to_array());
            answer(direction, there.direction.to_array());
        }
        true
    }

    pub unsafe extern "win64" fn to_stop(_: Address, distance: *mut f32) -> bool {
        // SAFETY: as above.
        street(|street| street.stop.map(|stop| unsafe { distance.write(stop.1) })).is_some()
    }

    pub unsafe extern "win64" fn stop(_: Address, place: Address, distance: *mut f32) -> bool {
        let Some((position, left)) = street(|street| street.stop) else { return false };
        // SAFETY: as above.
        unsafe {
            answer(place, position.to_array());
            distance.write(left);
        }
        true
    }

    /// Shows the points that are ahead to a visitor, until that says that it is enough.
    pub unsafe extern "win64" fn each_ahead(_: Address, visitor: Address) {
        type Visit = unsafe extern "win64" fn(Address, Address, f32, f32) -> u32;
        /// The second function of a visitor.
        const VISIT: usize = 8;
        const CONTINUE: u32 = 1;
        let visit = get::<Visit>(get::<Address>(visitor, 0), VISIT);
        for (point, distance, mesh) in street(|street| street.ahead.clone()) {
            let node = node(&point, mesh);
            // SAFETY: the signature is that of the original.
            if unsafe { visit(visitor, node, 0.0, distance) } != CONTINUE {
                break;
            }
        }
    }

    pub unsafe extern "win64" fn speed(_: Address) -> f32 {
        street(|street| street.current_speed)
    }

    pub unsafe extern "win64" fn wanted(_: Address, place: Address) {
        // SAFETY: as above.
        unsafe { answer(place, street(|street| street.wanted).to_array()) };
    }

    pub unsafe extern "win64" fn blocked(_: Address) -> f32 {
        street(|street| street.blocked)
    }

    pub unsafe extern "win64" fn request_state(_: Address) -> u32 {
        street(|street| street.request_state)
    }

    pub unsafe extern "win64" fn kind_of_message(message: Address) -> u32 {
        get(message, 0x18)
    }
}

/// A `BSPathingNode`. In the place of its mesh it has the number of that.
fn node(point: &PathPoint, mesh: usize) -> Address {
    let node = memory(0x48);
    put(node, 0, point.position.to_array());
    put(node, 0x10, mesh);
    put(node, CELL, people::cell());
    put(node, 0x38, point.tangent.to_array());
    if let Some(action) = point.action {
        let message = object(&[(2, answers::kind_of_message as *const c_void)]);
        let (kind, door) = match action {
            Action::Jump => (JUMP, 0),
            Action::Door(door) => (DOOR, door.id.0),
        };
        put(message, 0x10, super::doors::object_of(door));
        put(message, 0x18, kind);
        put(node, 0x30, message);
    }
    node
}

/// `IMovementQueryPathFollowing`.
pub fn path() -> Address {
    object(&[
        (5, answers::is_walked as *const c_void),
        (14, answers::after as *const c_void),
        (16, answers::closest as *const c_void),
        (18, answers::to_stop as *const c_void),
        (19, answers::stop as *const c_void),
        (25, answers::each_ahead as *const c_void),
    ])
}

/// `IMovementQueryDeltas`.
pub fn movement() -> Address {
    object(&[(1, answers::speed as *const c_void), (4, answers::wanted as *const c_void)])
}

/// `IMovementPlannerSetArbitration`.
pub fn planner() -> Address {
    object(&[(6, answers::blocked as *const c_void)])
}

/// `IMovementQueryPathingState`.
pub fn path_state() -> Address {
    object(&[(7, answers::request_state as *const c_void)])
}

/// A point of a path.
pub fn point(position: Vec3, tangent: Vec3) -> PathPoint {
    let footing = Footing::Unknown;
    PathPoint { footing, position, tangent, is_in_water: false, action: None, is_not_loaded: false }
}

/// A path with curves, as the builder makes them. It begins at a position.
pub fn any_points(choices: &mut Choices, start: Vec3) -> Vec<PathPoint> {
    let count = choices.0.below(6) + 2;
    let (mut position, mut heading) = (start, choices.between(-3.0, 3.0));
    let mut points = Vec::new();
    for _ in 0..count {
        let length = choices.between(30.0, 300.0);
        points.push(point(position, Vec3::new(heading.sin(), heading.cos(), 0.0) * length * choices.between(0.3, 1.5)));
        heading += if choices.one_in(3) { 0.0 } else { choices.between(-1.5, 1.5) };
        position += Vec3::new(heading.sin(), heading.cos(), choices.between(-0.1, 0.1)) * length;
    }
    points
}

/// A `BSPathingSolution` with these points, and without stops.
pub fn solution(points: &[PathPoint]) -> Address {
    /// The size of a `BSPathingNode`.
    const NODE: usize = 0x48;
    let solution = memory(0xb0);
    put(solution, 0, MANY_USERS);
    let nodes = memory(NODE * points.len().max(1));
    for (number, point) in points.iter().enumerate() {
        put(nodes, NODE * number, point.position.to_array());
        put(nodes, NODE * number + 0x28, u16::MAX);
        put(nodes, NODE * number + 0x38, point.tangent.to_array());
    }
    put(solution, 0x90, nodes);
    put(solution, 0x98, points.len() as u32);
    put(solution, 0xa0, points.len() as u32);
    solution
}
