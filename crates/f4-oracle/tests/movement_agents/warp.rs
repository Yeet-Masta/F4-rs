//! People who cannot get through, over many frames: both look for the same paths and put them in the same places.

use std::{cell::RefCell, ffi::c_void, ptr};

use f4_ai::movement::{
    agents::{
        saved::Spot,
        warp::{Failure, Floor, Found, Frame, Searches, Traveler, Warp, WarpSettings},
    },
    avoid::neighbors::{Crowd, Neighbor, Priority},
};
use f4_forms::{FormId, navmesh::Place};
use f4_navigation::{
    Action, Allowance, ClosedDoors, Destination, Footing, Hazard, HazardKind, Moves, Outcome, Path, PathPoint, Request,
    Start, Stop, Walker,
};
use f4_oracle::game::{Game, game};
use f4_world::ActorKey;
use glam::Vec3;

use super::{
    original::{
        Address, Aligned, Choices, MANY_USERS, answer, begin, bits, call, get, is_complete, memory, object, part, put,
        registry, replace, set_functions,
    },
    saves::{Cell, Loading, Saving, any_place, cell_of, prepare as prepare_saves, put_spot, read, write},
};

/// Made-up meshes. What they say depends only on the question, so both get the same answers.
#[derive(Clone, Copy, Debug, Default)]
struct MadeUp {
    seed: u32,
}

impl MadeUp {
    /// A number that is always the same for a position, and looks like any.
    fn roll(&self, position: Vec3, moves: Moves, salt: u32) -> u32 {
        let words = bits(position).into_iter().chain([moves.bits().into(), salt, self.seed]);
        words.fold(0x811c_9dc5_u32, |hash, word| (hash ^ word).wrapping_mul(0x0100_0193).rotate_left(13))
    }

    /// The corners of the triangle that is above or below somebody.
    fn corners(&self, position: Vec3) -> Option<[Vec3; 3]> {
        let roll = self.roll(position, Moves::empty(), 3);
        let away = (roll % 97) as f32;
        (!roll.is_multiple_of(4)).then(|| [Vec3::X * away, Vec3::Y * 31.5, Vec3::Z * -away].map(|way| position + way))
    }
}

impl Floor for MadeUp {
    fn is_on_mesh(&self, position: Vec3, _: Place, moves: Moves) -> bool {
        !self.roll(position, moves, 1).is_multiple_of(3)
    }

    fn height(&self, position: Vec3, place: Place, moves: Moves) -> Option<f32> {
        let roll = self.roll(position, moves, 2);
        (self.is_on_mesh(position, place, moves) && !roll.is_multiple_of(4)).then_some(position.z - (roll % 50) as f32)
    }

    fn middle(&self, position: Vec3, _: Place) -> Option<Vec3> {
        self.corners(position).map(|[a, b, c]| (a + b + c) * 0.333_333)
    }

    fn closest(&self, position: Vec3, _: Place, moves: Moves) -> Option<Vec3> {
        let roll = self.roll(position, moves, 4);
        (!roll.is_multiple_of(4)).then(|| position + Vec3::new((roll % 40) as f32, 0.0, -3.0))
    }
}

/// Everything that the game asks about.
struct Scene {
    floor: MadeUp,
    traveler: Traveler,
    angles: Vec3,
    /// The box around the new place on the screen.
    on_screen: [Vec3; 2],
    /// The ball that the game wants to see there.
    ball: Option<[f32; 4]>,
    /// Where the traveler is, as the game's vector.
    afloat: Aligned,
    /// The requests that the game has made, and where it wants to have the results.
    asked: Vec<(Address, Address)>,
    /// Where somebody was put, and which way they look.
    arrivals: Vec<(Vec3, Cell, Vec3)>,
}

thread_local! {
    static SCENE: RefCell<Option<Scene>> = const { RefCell::new(None) };
}

fn scene<R>(ask: impl FnOnce(&mut Scene) -> R) -> R {
    SCENE.with_borrow_mut(|scene| ask(scene.as_mut().unwrap_or_else(|| std::process::abort())))
}

/// The cell of a `BSPathingLocation`.
fn cell_at(spot: Address) -> Cell {
    let cell: Address = get(spot, 0x20);
    if cell.is_null() { [0; 2] } else { get(cell, 0x10) }
}

mod answers {
    use super::*;

    pub unsafe extern "win64" fn spot(_: Address, place: Address) {
        let Traveler { position, place: cell, .. } = scene(|scene| scene.traveler);
        put_spot(place, 0, &Spot::new(position, cell));
    }

    pub unsafe extern "win64" fn angles(_: Address, place: Address) {
        // SAFETY: a place for a vector.
        unsafe { answer(place, scene(|scene| scene.angles).to_array()) };
    }

    pub unsafe extern "win64" fn radius(_: Address) -> f32 {
        scene(|scene| scene.traveler.radius)
    }

    pub unsafe extern "win64" fn height(_: Address) -> f32 {
        scene(|scene| scene.traveler.height)
    }

    pub unsafe extern "win64" fn moves(_: Address) -> u8 {
        scene(|scene| scene.traveler.moves.bits())
    }

    pub unsafe extern "win64" fn swims(_: Address) -> bool {
        scene(|scene| scene.traveler.swims)
    }

    pub unsafe extern "win64" fn afloat(_: Address) -> *const Aligned {
        scene(|scene| &raw const scene.afloat)
    }

    /// The table of functions of what accepts any triangle, and where others have the moves that count.
    const ANY_HEIGHT: usize = 0x1_42c4_9170;

    fn position(spot: Address) -> Vec3 {
        get::<[f32; 3]>(spot, 0).into()
    }

    /// What a filter asks for: the moves that count, or nothing if it takes every triangle at any height.
    fn filter(filter: Address) -> Option<Moves> {
        if get::<usize>(filter, 0) == ANY_HEIGHT {
            assert_eq!(get::<[f32; 2]>(filter, 8), [0.0, f32::MAX]);
            return None;
        }
        let moves = Moves::from_bits_truncate(get(filter, 0x10));
        let [down, up]: [f32; 2] = get(filter, 8);
        assert_eq!((down, up), (if moves.contains(Moves::FLOAT) { f32::MAX } else { 0.0 }, 64.0));
        Some(moves)
    }

    /// Finds the mesh under a place. The triangle says what was asked: 0 for a place on a mesh, 1 for the next one.
    pub unsafe extern "win64" fn find_mesh(spot: Address, wanted: Address) -> bool {
        let at = position(spot);
        let (floor, place) = scene(|scene| (scene.floor, scene.traveler.place));
        let (is_found, triangle) = match filter(wanted) {
            Some(moves) => (floor.is_on_mesh(at, place, moves), 0_u16),
            None => (floor.corners(at).is_some(), 1),
        };
        put(spot, 0x28, if is_found { triangle } else { u16::MAX });
        is_found
    }

    pub unsafe extern "win64" fn has_mesh(spot: Address) -> bool {
        get::<u16>(spot, 0x28) != u16::MAX
    }

    pub unsafe extern "win64" fn closest(spot: Address, wanted: Address) {
        let (floor, place) = scene(|scene| (scene.floor, scene.traveler.place));
        let moves = filter(wanted).unwrap_or(Moves::empty());
        if let Some(closest) = floor.closest(position(spot), place, moves) {
            put(spot, 0, closest.to_array());
        }
    }

    /// A mesh with one triangle at place 1, which is around a position.
    pub unsafe extern "win64" fn mesh_and_triangle(spot: Address, mesh: *mut Address, triangle: *mut u16) -> bool {
        let Some(corners) = scene(|scene| scene.floor.corners(position(spot))) else { return false };
        let (vertices, triangles, place) = (memory(0x40), memory(0x40), object(&[]));
        corners.iter().enumerate().for_each(|(number, corner)| put(vertices, number * 12, corner.to_array()));
        put(triangles, 24, [0_u16, 1, 2]);
        put(place, 0x10, vertices);
        put(place, 0x28, triangles);
        put(place, 0x38, 2_u32);
        // SAFETY: the game passes an empty smart pointer and a place for a number.
        unsafe {
            mesh.write(place);
            triangle.write(get(spot, 0x28));
        }
        true
    }

    pub unsafe extern "win64" fn info(spot: Address) -> Address {
        spot
    }

    pub unsafe extern "win64" fn mesh_of(_: Address, mesh: *mut Address) -> bool {
        // SAFETY: as above.
        unsafe { mesh.write(object(&[])) };
        true
    }

    /// The height of a triangle, which leaves the place alone if that stands upright.
    pub unsafe extern "win64" fn ground(_: Address, _: u16, at: *const [f32; 3], height: *mut f32) -> bool {
        // SAFETY: the game passes a position and a place for a number.
        unsafe {
            let (floor, traveler) = scene(|scene| (scene.floor, scene.traveler));
            let found = floor.height((*at).into(), traveler.place, traveler.moves);
            if let Some(found) = found {
                height.write(found);
            }
            found.is_some()
        }
    }

    pub unsafe extern "win64" fn camera() -> Address {
        ptr::dangling_mut()
    }

    pub unsafe extern "win64" fn project(
        _: Address,
        ball: *const [f32; 4],
        low: *mut [f32; 3],
        high: *mut [f32; 3],
        _: f32,
    ) {
        // SAFETY: the game passes a ball and places for two vectors.
        unsafe {
            let ball = *ball;
            let [least, most] = scene(|scene| {
                scene.ball = Some(ball);
                scene.on_screen
            });
            low.write(least.to_array());
            high.write(most.to_array());
        }
    }

    pub unsafe extern "win64" fn path_manager() -> Address {
        ptr::dangling_mut()
    }

    pub unsafe extern "win64" fn build(_: Address, request: *const Address, queue: *const Address, _: bool) -> bool {
        // SAFETY: the game passes smart pointers. Both are kept, as the paths can come much later.
        let (request, queue) = unsafe { (*request, *queue) };
        put(request, 8, get::<u32>(request, 8) + 1);
        put(queue, 0, get::<u32>(queue, 0) + 1);
        scene(|scene| scene.asked.push((request, queue)));
        true
    }

    pub unsafe extern "win64" fn arrive(_: Address, spot: Address, angles: *const [f32; 3]) {
        // SAFETY: the game passes a place and a vector.
        let angles = unsafe { *angles };
        scene(|scene| scene.arrivals.push((position(spot), cell_at(spot), angles.into())));
    }

    pub unsafe extern "win64" fn kind_of_halt(_: Address) -> u32 {
        // What the game's own `PathingRequestStopMoving` says.
        // SAFETY: a function without arguments.
        unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn() -> u32>(0x1_4079_8c50)() }
    }

    pub unsafe extern "win64" fn kind_of_path(_: Address) -> u32 {
        1
    }

    pub unsafe extern "win64" fn kind_of_jump(_: Address) -> u32 {
        // SAFETY: as above.
        unsafe { std::mem::transmute::<usize, unsafe extern "win64" fn() -> u32>(0x1_4253_8b10)() }
    }

    pub unsafe extern "win64" fn person(number: u32) -> Address {
        if number == PERSON { scene(|_| ACTOR.with_borrow(|actor| *actor)) } else { ptr::null_mut() }
    }

    pub unsafe extern "win64" fn can_warp(actor: Address) -> bool {
        get(actor, 0x500)
    }
}

/// The number of the person in saves.
const PERSON: u32 = 0x14;

thread_local! {
    static ACTOR: RefCell<Address> = const { RefCell::new(ptr::null_mut()) };
}

fn prepare(game: &mut Game) {
    prepare_saves(game);
    replace! { game,
        0x1_40d7_1b70 => answers::moves,
        0x1_40d7_19e0 => answers::swims,
        0x1_40d7_04e0 => answers::afloat,
        0x1_4248_9ab0 => answers::find_mesh,
        0x1_4248_9a60 => answers::has_mesh,
        0x1_4248_9fb0 => answers::closest,
        0x1_4248_98f0 => answers::mesh_and_triangle,
        0x1_4248_9760 => answers::info,
        0x1_4250_edb0 => answers::mesh_of,
        0x1_424b_3360 => answers::ground,
        0x1_40d3_c6b0 => answers::camera,
        0x1_41ba_d300 => answers::project,
        0x1_4000_e820 => answers::path_manager,
        0x1_424a_4ab0 => answers::build,
        0x1_4015_2c90 => answers::person,
        0x1_40d7_2760 => answers::can_warp,
    }
}

fn any_outcome(choices: &mut Choices) -> Outcome {
    choices.one_of(&[Outcome::Complete, Outcome::Complete, Outcome::Incomplete, Outcome::Nowhere])
}

/// A path between two places, with some corners.
fn any_path(choices: &mut Choices, from: Vec3, to: Vec3, place: Place) -> Path {
    let outcome = any_outcome(choices);
    let count = choices.one_of(&[0, 1, 2, 2, 3, 5]);
    let stretches = choices.one_of(&[0.02, 0.3, 1.0]);
    // Some paths are straight, and end where the search for a place on them just finds one, or just does not.
    let spacing = choices.one_in(2).then(|| {
        let edge = choices.one_of(&[99.0, 101.0, 66.0, 101.0 / 1.5, 49.5, 50.5, 198.0]);
        edge + choices.between(-0.1, 0.1) * choices.one_of(&[1.0, 0.1])
    });
    let points = (0..count).map(|number| {
        let action = choices.one_in(4).then_some(Action::Jump);
        let (position, tangent) = if let Some(spacing) = spacing {
            let tangent = if choices.one_in(3) { Vec3::ZERO } else { Vec3::X * spacing };
            (from + Vec3::X * spacing * number as f32, tangent)
        } else {
            let part = number as f32 / count as f32 * stretches;
            let tangent = if choices.one_in(3) { Vec3::ZERO } else { choices.vector(300.0) };
            (from + (to - from) * part + if number == 0 { Vec3::ZERO } else { choices.vector(40.0) }, tangent)
        };
        PathPoint { footing: Footing::Unknown, position, tangent, is_in_water: false, action, is_not_loaded: false }
    });
    let points: Vec<_> = points.collect();
    let stop = |position| Stop { position, place, mesh: None, triangle: None, is_exact: true, door: None };
    let mut stops = vec![stop(from + choices.vector(9.0)), stop(to)];
    let mut loaded = choices.one_of(&[None, Some([0, 0]), Some([0, 1]), Some([1, 1]), Some([0, 1])]);
    if choices.one_in(6) {
        stops.truncate(1);
        loaded = loaded.map(|_| [0, 0]);
    }
    Path { stops, loaded: loaded.map(|[first, last]| first..=last), points, outcome }
}

/// Makes a `BSPathingSolution` of a path.
fn game_path(game: &Game, path: &Path) -> Address {
    let solution = memory(0x100);
    call!(game, 0x1_4249_c410, (Address) -> Address, solution);
    put(solution, 0, MANY_USERS);
    for (number, stop) in path.stops.iter().enumerate() {
        put_spot(solution, 0x10 + number * 0x38, &Spot::new(stop.position, stop.place));
    }
    put(solution, 0x80, path.stops.len() as u32);
    let loaded = path.loaded.as_ref().map_or([-1, -1], |loaded| [*loaded.start() as i32, *loaded.end() as i32]);
    put(solution, 0x88, loaded);
    const POINT: usize = 0x48;
    let points = memory(path.points.len() * POINT + 16);
    for (number, point) in path.points.iter().enumerate() {
        let at = part(points, number * POINT);
        put(at, 0, point.position.to_array());
        put(at, 0x28, u16::MAX);
        let jumps = point.action == Some(Action::Jump);
        let jump = || object(&[(2, answers::kind_of_jump as *const c_void)]);
        put(at, 0x30, if jumps { jump() } else { ptr::null_mut() });
        put(at, 0x38, point.tangent.to_array());
    }
    put(solution, 0x90, points);
    put(solution, 0x98, path.points.len() as u32);
    put(solution, 0xa0, path.points.len() as u32);
    solution
}

/// What a request has to say, in both programs.
#[derive(Clone, Debug, PartialEq)]
struct Asked {
    start: ([u32; 3], Cell),
    goal: ([u32; 3], Cell),
    radius: f32,
    height_difference: f32,
    tries: u16,
    is_incomplete_allowed: bool,
    hazards: Vec<[u32; 9]>,
    size: [f32; 2],
    doors: u32,
    moves: u8,
}

impl Asked {
    /// Puts hazards that are exactly as far from the goal in a fixed order, as it depends on how the game sorts. All
    /// others have to be in the right one.
    fn settled(mut self) -> Self {
        let goal = Vec3::from(self.goal.0.map(f32::from_bits));
        let distance = |hazard: &[u32; 9]| {
            goal.distance_squared(Vec3::from([hazard[0], hazard[1], hazard[2]].map(f32::from_bits))).to_bits()
        };
        assert!(self.hazards.is_sorted_by_key(distance));
        self.hazards.sort_by_key(|hazard| (distance(hazard), *hazard));
        self
    }
}

/// Where a `BSPathingRequest` has its start and its goal.
const START: usize = 0x10;
const GOAL: usize = 0x58;
/// The flag of a request that lets somebody warp.
const MAY_WARP: u32 = 1 << 10;

fn doors(closed_doors: ClosedDoors) -> u32 {
    match closed_doors {
        ClosedDoors::Avoid => 2,
        ClosedDoors::Open => 1,
        ClosedDoors::IfAllowed => 3,
    }
}

fn hazard_numbers(hazard: &Hazard) -> [u32; 9] {
    let [x, y, z] = bits(hazard.position);
    let kind = match hazard.kind {
        HazardKind::Sphere => 0,
        HazardKind::Line(_) => 1,
        HazardKind::Blocked => 2,
    };
    [x, y, z, 0, 0, 0, hazard.radius.to_bits(), hazard.cost.to_bits(), kind]
}

fn of_ours(request: &Request, walker: &Walker) -> Asked {
    Asked {
        start: (bits(request.start.position), cell_of(request.start.place)),
        goal: (bits(request.goal.position), cell_of(request.goal.place)),
        radius: request.goal.radius,
        height_difference: request.goal.height_difference,
        tries: request.tries,
        is_incomplete_allowed: request.allowance.contains(Allowance::INCOMPLETE),
        hazards: request.hazards.iter().map(hazard_numbers).collect(),
        size: [walker.radius, walker.height],
        doors: doors(walker.closed_doors),
        moves: walker.moves.bits(),
    }
}

fn of_game(request: Address) -> Asked {
    let spot = |offset| (bits(get::<[f32; 3]>(request, offset)), cell_at(part(request, offset)));
    let list: Address = get(request, 0x98);
    let hazards = if list.is_null() {
        Vec::new()
    } else {
        let (items, count): (Address, u32) = (get(list, 0), get(list, 0x10));
        // The end counts only for lines.
        let hazard = |number: usize| {
            let [x, y, z, _, _, _, radius, cost, kind]: [u32; 9] = get(items, number * 0x24);
            let [x, y, z] = bits([x, y, z].map(f32::from_bits));
            [x, y, z, 0, 0, 0, radius, cost, kind]
        };
        (0..count as usize).map(hazard).collect()
    };
    let [tries, flags]: [u16; 2] = get(request, 0xb8);
    let [height_difference, radius]: [f32; 2] = get(request, 0x88);
    Asked {
        start: spot(START),
        goal: spot(GOAL),
        radius,
        height_difference,
        tries,
        is_incomplete_allowed: flags & 1 != 0,
        hazards,
        size: get(request, 0xc0),
        doors: get::<u32>(request, 0xd8) >> 2 & 3,
        moves: get(request, 0xdc),
    }
}

/// A request that will fail, for both.
fn any_request(game: &Game, choices: &mut Choices, traveler: &Traveler) -> (Request, Walker, bool, Address) {
    let heading = None;
    let start = Start { position: traveler.position, place: traveler.place, heading };
    let goal = Destination {
        radius: choices.between(1.0, 90.0),
        ..Destination::new(traveler.position + choices.vector(3000.0), any_place(choices))
    };
    let hazard = Hazard { position: choices.vector(50.0), radius: 9.0, cost: 2.0, kind: HazardKind::Sphere };
    let hazards = if choices.one_in(2) { vec![hazard] } else { Vec::new() };
    let request = Request { hazards, tries: choices.0.below(5) as u16 + 1, ..Request::new(start, goal) };
    let walker = Walker {
        radius: choices.between(10.0, 90.0),
        height: choices.between(50.0, 200.0),
        moves: Moves::from_bits_truncate(choices.0.below(32) as u8),
        closed_doors: choices.one_of(&[ClosedDoors::Avoid, ClosedDoors::Open, ClosedDoors::IfAllowed]),
    };
    let may_warp = !choices.one_in(12);

    let theirs = memory(0x140);
    call!(game, 0x1_4077_b570, (Address) -> Address, theirs);
    put(theirs, 8, MANY_USERS);
    put_spot(theirs, START, &Spot::new(start.position, start.place));
    put_spot(theirs, GOAL, &Spot::new(goal.position, goal.place));
    put(theirs, 0x88, [goal.height_difference, goal.radius]);
    if let [hazard] = request.hazards[..] {
        let (list, items) = (memory(0x20), memory(0x30));
        put(items, 0, hazard_numbers(&hazard));
        put(list, 0, items);
        put(list, 8, 1_u32);
        put(list, 0x10, [1_u32, 0, MANY_USERS]);
        put(theirs, 0x98, list);
    }
    put(theirs, 0xb8, request.tries);
    put(theirs, 0xba, get::<u16>(theirs, 0xba) | 1);
    put(theirs, 0xc0, [walker.radius, walker.height]);
    let locks = if walker.closed_doors == ClosedDoors::IfAllowed { object(&[]) } else { ptr::null_mut() };
    put(theirs, 0xd0, locks);
    put(theirs, 0xd8, doors(walker.closed_doors) << 2 | if may_warp { MAY_WARP } else { 0 });
    put(theirs, 0xdc, walker.moves.bits());
    assert_eq!(of_ours(&request, &walker), of_game(theirs));
    (request, walker, may_warp, theirs)
}

/// Two paths that somebody waits for, and where the game wants to have them.
struct Pending {
    round: u32,
    paths: [Path; 2],
    queues: [Address; 2],
    /// How many frames it still takes until each of them is there.
    frames: [u32; 2],
}

/// `BSActorPathingMessage`.
#[repr(C)]
struct Message {
    /// 0 if the path leads to the goal.
    kind: u32,
    request: Address,
    path: Address,
}

/// One person in both programs.
struct Both<'a> {
    game: &'a Game,
    agent: Address,
    actor: Address,
    warp: Warp,
    pending: Option<Pending>,
}

impl Both<'_> {
    /// The base of the game's agent that hears of paths.
    fn listener(&self) -> Address {
        part(self.agent, 0x20)
    }

    fn compare(&mut self, place: (u32, u32)) {
        // The flags of places depend on meshes, which are made up.
        for spot in [0x28, 0x58] {
            put(self.agent, spot + 0x10, [0_usize; 2]);
            put(self.agent, spot + 0x28, [0xffff_u16, 0]);
        }
        let saving = Saving::new(self.game);
        call!(self.game, 0x1_40f3_db90, (Address, Address), self.agent, saving.stream);
        let bytes = write(|output| self.warp.visit(&mut FormId(PERSON), output));
        assert_eq!(bytes, saving.written(), "{place:?}: {:?}", self.warp);
    }

    /// Lets both load what they have saved, or something like it.
    fn load(&mut self, choices: &mut Choices) {
        let mut bytes = write(|output| self.warp.visit(&mut FormId(PERSON), output));
        let count = bytes.len();
        bytes[count - 8] = choices.0.below(5) as u8;
        let can_warp = !choices.one_in(8);
        put(self.actor, 0x500, can_warp);
        let loading = Loading::new(self.game, &bytes, 68);
        call!(self.game, 0x1_40f3_dc20, (Address, Address), self.agent, loading.stream);
        assert_eq!(loading.place(), bytes.len());
        let mut person = FormId(0);
        read(&bytes, 68, |input| self.warp.load(&mut person, input));
        assert_eq!(person, FormId(PERSON));
        self.warp.is_forbidden = !can_warp;
    }

    /// A path fails.
    fn fail(&mut self, choices: &mut Choices, traveler: &Traveler, crowd: &Crowd, settings: &WarpSettings) -> bool {
        let (request, walker, may_warp, theirs) = any_request(self.game, choices, traveler);
        let path = any_path(choices, traveler.position, request.goal.position, traveler.place);
        let has_path = !choices.one_in(3);
        let their_path = if has_path { game_path(self.game, &path) } else { ptr::null_mut() };
        scene(|scene| scene.asked.clear());
        call!(
            self.game,
            0x1_40f3_d7e0,
            (Address, *const Address, *const Address),
            self.listener(),
            &theirs,
            &their_path
        );
        let failure = Failure { request: &request, walker: &walker, path: has_path.then_some(&path), may_warp };
        let floor = scene(|scene| scene.floor);
        let ours = self.warp.fail(&failure, traveler, crowd, &floor, settings);
        let theirs = scene(|scene| std::mem::take(&mut scene.asked));
        let Some(Searches { round, back, ahead }) = ours else {
            assert!(theirs.is_empty());
            return false;
        };
        let ours = [&back, &ahead].map(|search| of_ours(&search.request, &search.walker));
        let [first, second] = theirs[..] else { panic!("{} requests", theirs.len()) };
        let theirs = [first, second].map(|(request, _)| of_game(request));
        assert_eq!(ours.map(Asked::settled), theirs.map(Asked::settled));
        let to = traveler.position;
        let paths = [
            any_path(choices, back.request.start.position, to, traveler.place),
            any_path(choices, to, ahead.request.goal.position, traveler.place),
        ];
        let frames = [0; 2].map(|_| choices.0.below(4));
        self.pending = Some(Pending { round, paths, queues: [first.1, second.1], frames });
        true
    }

    /// Something happens to both, or nothing. Gives whether searches begin.
    fn happen(&mut self, choices: &mut Choices, traveler: &Traveler, crowd: &Crowd, settings: &WarpSettings) -> bool {
        match choices.0.below(60) {
            0..15 => return self.fail(choices, traveler, crowd, settings),
            kind @ 15..19 => {
                let is_halt = choices.one_in(2);
                let kind_of = if is_halt {
                    answers::kind_of_halt as *const c_void
                } else {
                    answers::kind_of_path as *const c_void
                };
                let request = object(&[(1, kind_of)]);
                if kind == 15 {
                    call!(self.game, 0x1_40f3_dae0, (Address, *const Address), self.listener(), &request);
                    self.warp.end_path(is_halt);
                } else {
                    call!(self.game, 0x1_40f3_da50, (Address, *const Address), self.listener(), &request);
                    self.warp.begin_path(is_halt);
                }
            }
            19 => {
                call!(self.game, 0x1_40f3_db70, (Address), self.listener());
                self.warp.forget_failures();
            }
            20 => {
                let is_urgent = choices.one_in(2);
                call!(self.game, 0x1_40f3_ecc0, (Address, bool), self.listener(), is_urgent);
                self.warp.set_urgent(is_urgent);
            }
            21 if choices.one_in(4) => self.load(choices),
            _ => {}
        }
        false
    }

    /// Goes on for a frame. Gives whether somebody was put elsewhere.
    fn next(&mut self, frame: &Frame<'_>, traveler: &Traveler, settings: &WarpSettings) -> bool {
        scene(|scene| {
            scene.arrivals.clear();
            scene.ball = None;
        });
        put(self.actor, 0x440, if frame.is_talking { 1_u32 << 3 } else { 0 });
        put(self.actor, 0x484, if frame.is_seen { 7_u32 } else { 5 });
        let mut are_both_there = false;
        if let Some(pending) = &mut self.pending {
            for number in 0..2 {
                if pending.frames[number] == 0 {
                    let path = &pending.paths[number];
                    let kind = u32::from(path.outcome != Outcome::Complete);
                    let message = Message { kind, request: ptr::null_mut(), path: game_path(self.game, path) };
                    call!(
                        self.game, 0x1_424a_4540, (Address, *const Message) -> bool, pending.queues[number], &message
                    );
                }
                pending.frames[number] = pending.frames[number].wrapping_sub(1);
            }
            are_both_there = pending.frames.iter().all(|&frames| frames > 9);
        }
        let seconds = frame.seconds;
        call!(
            self.game,
            0x1_40f3_cf00,
            (Address, *const f32, Address),
            part(self.agent, 0x18),
            &seconds,
            ptr::null_mut()
        );
        let pending = if are_both_there { self.pending.take() } else { None };
        let found =
            pending.as_ref().map(|Pending { round, paths: [back, ahead], .. }| Found { round: *round, back, ahead });
        let (floor, on_screen) = scene(|scene| (scene.floor, scene.on_screen));
        let mut ball = None;
        let project = |ours: f4_core::maths::Sphere| {
            ball = Some([ours.center.x, ours.center.y, ours.center.z, ours.radius]);
            on_screen
        };
        let arrival = self.warp.next(&Frame { found, ..*frame }, traveler, project, &floor, settings);
        scene(|scene| {
            assert_eq!(ball, scene.ball);
            let ours = arrival
                .map(|arrival| (arrival.spot.position, arrival.spot.place.map_or([0; 2], cell_of), arrival.angles));
            assert_eq!(ours.as_slice(), scene.arrivals);
        });
        arrival.is_some()
    }
}

/// A crowd in which everybody is somewhere else, for both.
fn any_crowd(game: &Game, choices: &mut Choices, around: Vec3) -> Crowd {
    let neighbors: Vec<_> = (0..choices.0.below(45))
        .map(|_| Neighbor {
            actor: ActorKey::default(),
            position: around + choices.vector(500.0),
            direction: Vec3::Y,
            speed: 0.0,
            radius: choices.between(5.0, 60.0),
            priority: Priority::LOWEST,
        })
        .collect();
    let (manager, items) = (memory(0x50), memory(neighbors.len() * 0x2c + 16));
    call!(game, 0x1_40f2_4d10, (Address) -> Address, manager);
    for (number, neighbor) in neighbors.iter().enumerate() {
        put(items, number * 0x2c, neighbor.position.to_array());
        put(items, number * 0x2c + 0x24, neighbor.radius);
    }
    put(manager, 0x18, items);
    put(manager, 0x28, neighbors.len() as u32);
    Crowd(neighbors)
}

#[test]
#[ignore = "needs the game's executable"]
fn people_warp_in_the_same_way() {
    let mut game = game();
    let (mut searches, mut arrivals, mut stages) = (0, 0, [0; 5]);
    let seeds = if std::env::var_os("F4_ALL_WARPS").is_some() { 20_000 } else { 400 };
    for seed in 0..seeds {
        begin();
        prepare(&mut game);
        let settings: WarpSettings = game.settings(if seed % 6 == 0 { seed } else { 0 });
        let choices = &mut Choices::new(seed);
        let position = choices.vector(9000.0);
        let mut traveler = Traveler {
            position,
            afloat: position,
            place: any_place(choices),
            moves: Moves::from_bits_truncate(choices.0.below(32) as u8),
            swims: choices.one_in(2),
            radius: choices.between(10.0, 90.0),
            height: choices.between(50.0, 300.0),
        };
        SCENE.replace(Some(Scene {
            floor: MadeUp { seed },
            traveler,
            angles: choices.vector(3.0),
            on_screen: [Vec3::ZERO; 2],
            ball: None,
            afloat: position.into(),
            asked: Vec::new(),
            arrivals: Vec::new(),
        }));
        let functions: [(usize, *const c_void); 4] = [
            (2, answers::spot as *const c_void),
            (4, answers::angles as *const c_void),
            (11, answers::radius as *const c_void),
            (14, answers::height as *const c_void),
        ];
        let actor = memory(0x900);
        put(actor, 0x14, PERSON);
        put(actor, 0x1a, 0x41_u8);
        set_functions(actor, 0x128, &functions);
        ACTOR.replace(actor);
        let agent = memory(0xd0);
        call!(game, 0x1_40f3_cb00, (Address) -> Address, agent);
        put(agent, 0x10, object(&functions));
        put(agent, 0x90, actor);
        let target = object(&[(1, answers::arrive as *const c_void)]);
        put(agent, 0xa8, registry(&[(0x1_4659_46a0, target)]));
        let crowd = any_crowd(&game, choices, position);

        let mut both = Both { game: &game, agent, actor, warp: Warp::default(), pending: None };
        both.compare((seed, 0));
        for step in 0..200 {
            if choices.one_in(12) {
                let far = choices.one_of(&[10.0, 60.0]);
                traveler.position += choices.vector(far);
                traveler.afloat = traveler.position + Vec3::Z * choices.one_of(&[0.0, 40.0]);
                scene(|scene| (scene.traveler, scene.afloat) = (traveler, traveler.afloat.into()));
            }
            searches += u32::from(both.happen(choices, &traveler, &crowd, &settings));
            let low = choices.vector(1.5);
            let high = low + choices.vector(1.5).abs();
            scene(|scene| {
                scene.on_screen = if choices.one_in(2) { [low, high] } else { [Vec3::ZERO, Vec3::splat(0.5)] }
            });
            let frame = Frame {
                seconds: if choices.one_in(6) { 1.0 } else { choices.seconds() },
                is_talking: choices.one_in(40),
                is_seen: !choices.one_in(3),
                angles: scene(|scene| scene.angles),
                found: None,
            };
            arrivals += u32::from(both.next(&frame, &traveler, &settings));
            both.compare((seed, step));
            stages[both.warp.stage() as usize] += 1;
        }
        assert!(is_complete(), "{seed}");
    }
    assert!(
        searches > 500 && arrivals > 100 && stages.iter().all(|&count| count > 500),
        "{searches} {arrivals} {stages:?}"
    );
}
