//! The world around somebody who walks, made up for the game and for us.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::movement::{
    agents::warp::{Arrival, Warp},
    controller::{Errand, Guides, Lifts},
};
use f4_core::maths::{AngleOrder, Sphere, rotation::from_angles};
use f4_forms::{Any, FormId, Link, navigation::Navigation, navmesh::Place};
use f4_navigation::{
    Facing, Footing, Gateway, Passage, PathPoint, Presence, Surroundings,
    avoid::{
        doors::{DoorState, Doors},
        others::{Courtesy, Crowd, Neighbor, Standing},
    },
    controller::planning::Vigor,
    follow::{Around, Course, PathAnimations, Sight, facing::Viewer, traveler::Places},
    walk::{
        Ahead, Body,
        choice::{Animations, Candidate, Path},
        correction::Correction,
        transitions::{Purpose, Request},
    },
};
use f4_oracle::game::Game;
use glam::Vec3;

use super::original::{Address, MANY_USERS, answer, get, memory, object, put, set_body, state_with};

/// Everything about somebody that either program asks.
#[derive(Clone, Debug, Default)]
pub struct Town {
    pub body: Body,
    pub size: f4_navigation::avoid::Size,
    pub viewer: Viewer,
    pub current_speed: f32,
    pub vigor: Vigor,
    pub evades: bool,
    pub most: Vec3,
    pub hovers: bool,
    /// How they get ahead, as the game numbers it: 0 on the ground, and 4 in the air.
    pub gait: u32,
    /// Which part of a turn somebody makes who flies.
    pub gain: f32,
    pub people: Vec<Neighbor<FormId>>,
    /// Whether the next search can begin, and what was searched for.
    pub can_search: bool,
    pub searches: u32,
}

/// The number of who walks.
pub const ME: u32 = 7;

/// The only cell.
pub fn here() -> Place {
    Place::Cell(Some(Link::new(FormId(1))))
}

impl Around for Town {
    fn is_on(&self, _: Footing) -> bool {
        true
    }

    fn has_others(&self) -> bool {
        unreachable!("the controller knows the others itself")
    }

    fn seconds_to_others(&self, _: Vec3) -> Option<f32> {
        unreachable!("the controller knows the others itself")
    }

    fn door_distance(&self, _: Link<Any>) -> f32 {
        0.0
    }

    fn door_heading(&self, _: Link<Any>) -> Option<f32> {
        None
    }

    fn look_along(&mut self, _: Vec3, _: Vec3, _: f32) {}

    fn sight(&mut self) -> Sight {
        Sight::Blocked
    }
}

impl Crowd<FormId> for Town {
    fn nearest(&self, position: Vec3, within: f32, most: usize) -> Vec<Neighbor<FormId>> {
        let near = self.people.iter().filter(|other| other.position.distance(position) < within);
        near.take(most).copied().collect()
    }

    fn standing(&self, _: f32) -> Standing {
        Standing { rank: 100, tie: ME }
    }

    fn has_noticed(&self, _: FormId) -> bool {
        true
    }
}

impl Doors for Town {
    fn closest_closed(&self, _: Footing, _: Vec3, _: f32) -> Option<(Link<Any>, Vec3)> {
        None
    }

    fn state(&self, _: Link<Any>) -> DoorState {
        DoorState::Open
    }

    fn angles(&self, _: Link<Any>) -> Option<Vec3> {
        None
    }

    fn other_side(&self, _: Link<Any>) -> Option<Link<Any>> {
        None
    }

    fn passage(&self, _: Link<Any>) -> Passage {
        Passage::Open
    }

    fn ground(&self, _: Vec3) -> Option<f32> {
        None
    }
}

impl Places for Town {
    fn is_close(&self, here: (Vec3, Place), there: (Vec3, Place), distance: f32) -> bool {
        here.0.distance(there.0) < distance
    }

    fn cell_at(&self, _: Vec3, near: Place) -> Option<Place> {
        Some(near)
    }
}

impl Surroundings for Town {
    fn presence(&self, _: Place) -> Presence {
        Presence::Attached
    }

    fn gateway(&self, _: Link<Any>) -> Option<Gateway> {
        None
    }

    fn passage(&self, _: Link<Any>) -> Passage {
        Passage::Open
    }

    fn obstacles(&self, _: Link<Navigation>) -> Vec<Sphere> {
        Vec::new()
    }

    fn water_height(&self, _: Vec3, _: Place) -> f32 {
        f32::MIN
    }
}

impl Guides for Town {
    fn search(&mut self, _: &Errand, _: u32) -> bool {
        self.searches += 1;
        self.can_search
    }

    fn renew(&mut self, _: &mut Errand) -> bool {
        true
    }

    fn accept(&mut self, _: &Errand, _: &Course) {}
}

impl Lifts for Town {
    fn next(&mut self, _: &mut Warp, _: f32, _: Vec3) -> Option<Arrival> {
        None
    }
}

/// Somebody who has no animations, as the game's controller without an actor.
#[derive(Debug)]
pub struct Still;

impl Animations for Still {
    type Animation = u32;

    fn candidates(&mut self, _: &Request) -> Vec<Candidate<u32>> {
        Vec::new()
    }

    fn play(&mut self, _: u32, _: Correction) {
        unreachable!("there are none");
    }

    fn forget(&mut self) {}

    fn is_waiting(&self) -> bool {
        false
    }

    fn is_playing(&self) -> bool {
        false
    }

    fn stop(&mut self, _: f32) {}
}

impl PathAnimations for Still {
    fn along_path(&mut self, _: &Request, _: &Body, _: &dyn Path, _: Ahead, _: f32) -> Option<Candidate<u32>> {
        None
    }

    fn begin(&mut self, _: u32, _: Option<&Correction>) -> bool {
        unreachable!("there are none");
    }

    fn speed_for_steps(&mut self, _: f32, _: f32, _: &[Option<f32>; 4]) -> Option<f32> {
        None
    }

    fn restore(&mut self, _: u32, _: Purpose) -> Option<Candidate<u32>> {
        None
    }
}

thread_local! {
    static TOWN: RefCell<Town> = RefCell::default();
    static CELL: RefCell<usize> = const { RefCell::new(0) };
}

fn town<R>(ask: impl FnOnce(&mut Town) -> R) -> R {
    TOWN.with_borrow_mut(ask)
}

/// Takes out how often the game has searched.
pub fn searches() -> u32 {
    town(|town| town.searches)
}

/// Where the game has the cell.
fn cell() -> Address {
    ptr::with_exposed_provenance_mut(CELL.with_borrow(|cell| *cell))
}

mod answers {
    use super::*;

    macro_rules! values {
        ($($name:ident -> $type:ty: $value:expr;)*) => {$(
            pub unsafe extern "win64" fn $name(_: Address) -> $type {
                let value: fn(&mut Town) -> $type = $value;
                town(value)
            }
        )*};
    }

    values! {
        number -> u32: |_| ME;
        animation_speed -> f32: |town| town.body.animation_speed;
        current_speed -> f32: |town| town.current_speed;
        radius -> f32: |town| town.size.radius;
        width -> f32: |town| town.size.width;
        length -> f32: |town| town.size.length;
        height -> f32: |town| town.size.height;
        path_radius -> f32: |town| town.size.path_radius;
        looking_height -> f32: |town| town.viewer.height;
        gait -> u32: |town| town.gait;
        gain -> f32: |town| town.gain;
        evades -> bool: |town| town.evades;
        filter -> u32: |_| 0;
        can_turn -> bool: |town| town.body.can_turn;
        leans -> bool: |town| town.viewer.leans;
        hovers -> bool: |town| town.hovers;
        no -> bool: |_| false;
        yes -> bool: |_| true;
    }

    pub unsafe extern "win64" fn location(_: Address, place: Address) {
        put(place, 0, town(|town| town.body.position));
        put(place, 0x10, 0_usize);
        put(place, 0x20, cell());
        put(place, 0x28, u16::MAX);
    }

    pub unsafe extern "win64" fn viewer(_: Address, position: Address, angles: Address) {
        let viewer = town(|town| town.viewer);
        // SAFETY: the game passes places for two vectors.
        unsafe {
            answer(position, viewer.position.to_array());
            answer(angles, viewer.angles.to_array());
        }
    }

    pub unsafe extern "win64" fn most(_: Address, place: Address) {
        // SAFETY: the game passes a place for a vector.
        unsafe { answer(place, town(|town| town.most).to_array()) };
    }

    /// Everybody gets slower before they stop, and nobody stops with an animation.
    pub unsafe extern "win64" fn slows(_: Address, _: Address) -> bool {
        true
    }

    pub unsafe extern "win64" fn vigor(_: Address) -> Address {
        let vigor = town(|town| town.vigor);
        parameters([1.0, vigor.acceleration, vigor.deceleration, vigor.turn_acceleration], vigor.turn)
    }

    /// Where `IMovementParameters` of these tests have their numbers.
    const NUMBERS: usize = 0x10;

    unsafe extern "win64" fn parameter<const PLACE: usize>(all: Address) -> f32 {
        get(all, NUMBERS + 4 * PLACE)
    }

    unsafe extern "win64" fn turn(all: Address, place: Address) {
        put(place, 0, get::<[f32; 3]>(all, NUMBERS + 16));
    }

    /// The pace, how quickly somebody gets there and slower again, and the same for turns.
    pub fn parameters(numbers: [f32; 4], fastest_turn: Vec3) -> Address {
        let all = object(&[
            (1, parameter::<0> as *const c_void),
            (2, parameter::<1> as *const c_void),
            (3, parameter::<2> as *const c_void),
            (4, parameter::<3> as *const c_void),
            (5, turn as *const c_void),
        ]);
        put(all, NUMBERS, numbers);
        put(all, NUMBERS + 16, fastest_turn);
        all
    }

    /// `IMovementAvoidanceManager::AvoidanceData`.
    #[repr(C)]
    pub struct GameNeighbor {
        position: [f32; 3],
        direction: [f32; 3],
        standing: [u32; 2],
        who: u32,
        radius: f32,
        speed: f32,
    }

    pub unsafe extern "win64" fn nearest(
        _: Address,
        position: *const Vec3,
        within: f32,
        list: *mut GameNeighbor,
        most: u32,
    ) -> u32 {
        // SAFETY: the game passes a position.
        let near = town(|town| town.nearest(unsafe { position.read() }, within, most as usize));
        for (number, other) in near.iter().enumerate() {
            let &Neighbor { who, position, direction, speed, radius, standing } = other;
            let [position, direction] = [position, direction].map(|vector| vector.to_array());
            let (standing, who) = ([standing.rank, standing.tie], who.0);
            // SAFETY: the list has room for so many.
            unsafe { list.add(number).write(GameNeighbor { position, direction, standing, who, radius, speed }) };
        }
        near.len() as u32
    }

    pub unsafe extern "win64" fn standing(_: Address, _: u32, _: f32, speed: f32, place: *mut [u32; 2]) {
        let Standing { rank, tie } = town(|town| town.standing(speed));
        // SAFETY: the game passes a place for both.
        unsafe { place.write([rank, tie]) };
    }

    pub unsafe extern "win64" fn has_noticed(_: Address, _: u32, _: u32) -> bool {
        true
    }

    pub unsafe extern "win64" fn same_cell(_: Address, _: *const Address) -> bool {
        true
    }

    pub unsafe extern "win64" fn cell_at(_: Address, _: Address, _: Address, place: *mut Address) -> bool {
        // SAFETY: a smart pointer for a cell.
        unsafe { place.write(cell()) };
        true
    }

    pub unsafe extern "win64" fn is_close(
        _: Address,
        here: *const Vec3,
        _: Address,
        there: *const Vec3,
        _: Address,
        distance: f32,
    ) -> bool {
        // SAFETY: two positions.
        unsafe { here.read().distance(there.read()) < distance }
    }

    pub unsafe extern "win64" fn nothing(_: Address) -> usize {
        0
    }

    pub unsafe extern "win64" fn search(_: Address, _: Address, _: Address, _: bool) -> bool {
        town(|town| {
            town.searches += 1;
            town.can_search
        })
    }

    pub unsafe extern "win64" fn is_valid(_: Address) -> bool {
        true
    }

    /// `BSPathing::GetNavMeshZForLocation`, where there is no mesh.
    pub unsafe extern "win64" fn no_ground(_: Address, position: *const Vec3, place: *mut f32) -> bool {
        // SAFETY: the game passes a position and a place for the height.
        unsafe { place.write((*position).z) };
        false
    }

    pub unsafe extern "win64" fn no_sight(_: Address) -> i32 {
        2
    }

    /// `MovementUtils::ComputeRotationFromEulerAngles`, whose sines are a little different. Over many frames, that would
    /// decide whether somebody has got ahead who stands.
    pub unsafe extern "win64" fn rotation(z: f32, x: f32, y: f32, place: Address) {
        let rotation = from_angles(AngleOrder::Zxy, Vec3::new(x, y, z));
        for (row, axis) in [rotation.x_axis, rotation.y_axis, rotation.z_axis].into_iter().enumerate() {
            put(place, 0x10 * row, [axis.x, axis.y, axis.z, 0.0]);
        }
    }

    pub unsafe extern "win64" fn kind_of_cell(_: Address) -> u32 {
        f4_ai::movement::agents::saved::kind("PathingCell")
    }

    /// Writes no world, and then [`here`].
    pub unsafe extern "win64" fn write_cell(_: Address, stream: Address) {
        /// The function of a stream that writes which form is meant.
        const WRITE_FORM: usize = 11;
        let write: unsafe extern "win64" fn(Address, u32) = get(get(stream, 0), 8 * WRITE_FORM);
        // SAFETY: the signature is that of the original.
        [0, 1].into_iter().for_each(|form| unsafe { write(stream, form) });
    }

    /// `IMovementFormIDManager` finds who walks.
    pub unsafe extern "win64" fn object_of(_: Address, _: u32) -> Address {
        object(&[(3, position as *const c_void)])
    }

    unsafe extern "win64" fn position(_: Address, place: Address) {
        // SAFETY: the game passes a place for a vector.
        unsafe { answer(place, town(|town| town.body.position).to_array()) };
    }
}

/// `IMovementState` of who walks.
pub fn state() -> Address {
    use answers as it;
    object(&state_with(&[
        (1, it::number as *const c_void),
        (2, it::location as *const c_void),
        (6, it::animation_speed as *const c_void),
        (7, it::current_speed as *const c_void),
        (11, it::radius as *const c_void),
        (12, it::width as *const c_void),
        (13, it::length as *const c_void),
        (14, it::height as *const c_void),
        (16, it::looking_height as *const c_void),
        (17, it::path_radius as *const c_void),
        (19, it::vigor as *const c_void),
        (20, it::gain as *const c_void),
        (21, it::gait as *const c_void),
        (22, it::evades as *const c_void),
        (23, it::filter as *const c_void),
        (24, it::can_turn as *const c_void),
        (25, it::yes as *const c_void),
        (26, it::viewer as *const c_void),
        (27, it::leans as *const c_void),
        (28, it::slows as *const c_void),
        (29, it::most as *const c_void),
        (32, it::hovers as *const c_void),
    ]))
}

/// What the game must not do itself, as there is no world.
pub const REPLACED: [(usize, *const c_void); 6] = [
    (0x1_424e_9d80, answers::rotation as *const c_void),
    (0x1_424a_4ab0, answers::search as *const c_void),
    (0x1_424c_2a70, answers::is_valid as *const c_void),
    (0x1_4249_0190, answers::no_ground as *const c_void),
    (0x1_4256_9b40, answers::nothing as *const c_void),
    (0x1_4256_9df0, answers::no_sight as *const c_void),
];

/// Lets the game ask about this town from now on.
pub fn show(town: &Town) {
    let searches = searches();
    set_body(&town.body);
    TOWN.replace(Town { searches, ..town.clone() });
}

/// Makes what the game has only once.
pub fn begin(game: &Game) {
    use answers as it;
    TOWN.take();
    let cell = object(&[
        (9, it::yes as *const c_void),
        (11, it::same_cell as *const c_void),
        (7, it::nothing as *const c_void),
        (1, it::kind_of_cell as *const c_void),
        (2, it::write_cell as *const c_void),
    ]);
    CELL.replace(cell.expose_provenance());
    let avoidance = object(&[
        (1, it::nearest as *const c_void),
        (2, it::standing as *const c_void),
        (4, it::has_noticed as *const c_void),
    ]);
    let cells = object(&[(1, it::cell_at as *const c_void), (2, it::is_close as *const c_void)]);
    let pathing = object(&[(1, it::nothing as *const c_void)]);
    let people = object(&[(1, it::object_of as *const c_void), (4, it::no as *const c_void)]);
    let avoided = object(&[(1, it::nothing as *const c_void)]);
    let (bounds, boxes) = (memory(0x40), memory(0x40));
    super::original::call!(game, 0x1_4253_1d60, (Address) -> Address, bounds);
    super::original::call!(game, 0x1_4253_09f0, (Address) -> Address, boxes);
    let all = [
        (0x1_45ad_2fc0, avoidance),
        (0x1_45a0_60e0, cells),
        (0x1_458c_eb18, pathing),
        (0x1_45ad_27f8, people),
        (0x1_459d_75b8, avoided),
        (0x1_45a6_bdb0, bounds),
        (0x1_45a6_bda8, boxes),
    ];
    // SAFETY: the game has pointers to them there.
    all.into_iter().for_each(|(place, thing)| unsafe { *game.global::<Address>(place) = thing });
}

/// A `BSPathingRequest`.
pub fn request(errand: &Errand) -> Address {
    let task = &errand.task;
    let request = object(&[]);
    let all = memory(0x180);
    put(all, 0, get::<Address>(request, 0));
    put(all, 8, MANY_USERS);
    put(all, 0x10, task.start.to_array());
    put(all, 0x30, cell());
    let (target, facing): ([f32; 3], u8) = match task.goal.facing {
        None => ([0.0; 3], 0),
        Some(Facing::Heading(heading)) => ([heading, 0.0, 0.0], 1 << 2),
        Some(Facing::Toward(point)) => (point.into(), 3 << 2),
    };
    put(all, 0x48, target);
    put(all, 0x54, task.facing_tolerance);
    put(all, 0x58, task.goal.position.to_array());
    put(all, 0x78, cell());
    put(all, 0x82, if task.is_open { 2u8 } else { 0 });
    put(all, 0x83, facing | u8::from(task.is_soft));
    put(all, 0x88, [task.goal.height_difference, task.goal.radius, task.end_pace]);
    put(all, 0xba, 1u8);
    put(all, 0xc0, task.radius);
    put(all, 0xdc, 1u8);
    let Courtesy::Usual = errand.others.courtesy else { unreachable!("nobody is rude here") };
    put(all, 0xd8, 12u32);
    put(all, 0x138, [task.manner.corrects_start, task.manner.needs_start, task.manner.skips_end]);
    let numbers = [task.usual.pace, task.usual.acceleration, task.deceleration, errand.turn_acceleration];
    put(all, 0x100, answers::parameters(numbers, errand.turn));
    all
}

/// A `BSPathingSolution`.
pub fn solution(course: &Course) -> Address {
    /// The sizes of a `BSPathingNode` and a `BSVirtualPathingNode`.
    const NODE: usize = 0x48;
    const STOP: usize = 0x38;
    let (points, stops): (&[PathPoint], _) = (&course.path.points, &course.path.stops);
    let solution = memory(0xb0);
    put(solution, 0, MANY_USERS);
    let nodes = memory(NODE * points.len().max(1));
    for (number, point) in points.iter().enumerate() {
        put(nodes, NODE * number, point.position.to_array());
        put(nodes, NODE * number + 0x28, u16::MAX);
        put(nodes, NODE * number + 0x38, point.tangent.to_array());
    }
    let places = memory(STOP * stops.len().max(1));
    for (number, stop) in stops.iter().enumerate() {
        put(places, STOP * number, stop.position.to_array());
        put(places, STOP * number + 0x20, cell());
    }
    put(solution, 8, stops.len() as u32);
    put(solution, 0x10, places);
    put(solution, 0x80, stops.len() as u32);
    let loaded = course.path.loaded.as_ref().map_or([-1, -1], |it| [*it.start() as i32, *it.end() as i32]);
    put(solution, 0x88, loaded);
    put(solution, 0x90, nodes);
    put(solution, 0x98, points.len() as u32);
    put(solution, 0xa0, points.len() as u32);
    put(solution, 0xa8, course.radius.unwrap_or(-1.0));
    put(solution, 0xac, course.path.outcome == f4_navigation::Outcome::Incomplete);
    solution
}
