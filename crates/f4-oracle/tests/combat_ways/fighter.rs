//! Requests of fighters, and what the game's own builder makes of them.

use std::{
    ffi::c_void,
    sync::{Mutex, Once, PoisonError},
};

use f4_ai::combat::{
    shapes::Solid,
    ways::{Area, Digging, Request},
};
use f4_navigation::{ClosedDoors, Facing, HazardKind, Preference, Start, Walker};
use f4_oracle::{game::Game, records::GameForm};
use glam::Vec3;

use crate::{
    ground::{Ground, LOADED},
    room,
    world::{GameSpot, locks, spot},
};

/// A step of a search, as the game has it: `AStarNode<CombatNavmeshSearchNode, BSFastNavmeshEdgeHandle>`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameStep {
    pub cost: f32,
    pub rest: f32,
    pub mesh: usize,
    pub triangle: u16,
    _a: [u16; 3],
    pub position: [f32; 3],
    _b: u32,
    pub distance: f32,
    pub label: u16,
    pub stage: u8,
    pub flags: u8,
    pub entry_mesh: usize,
    pub entry_triangle: u16,
    _c: [u16; 3],
    pub entry_edge: i32,
    _d: u32,
    pub key: u64,
    pub before: usize,
    pub queue: [usize; 2],
}

const _: () = assert!(size_of::<GameStep>() == 0x68);

/// The steps of a search in the order in which they were made, and the address of each.
pub type GameSteps = Vec<(usize, GameStep)>;

/// The searches since a builder began.
static SEARCHES: Mutex<Vec<GameSteps>> = Mutex::new(Vec::new());

/// Reads the steps of a search in the order in which they were made.
unsafe fn steps(search: usize) -> Vec<(usize, GameStep)> {
    const ON_PAGE: usize = 512;
    let arena = GameForm { address: search + 0x10 };
    let mut steps = Vec::new();
    // SAFETY: the caller has a search. Its arena has the first page, the page that is filled, and the next free place.
    unsafe {
        let (mut page, last, end): (usize, usize, usize) = (arena.get(0), arena.get(0x10), arena.get(0x20));
        while page != 0 {
            for number in 0..ON_PAGE {
                let address = page + number * size_of::<GameStep>();
                if page == last && address == end {
                    return steps;
                }
                steps.push((address, GameForm { address }.get(0)));
            }
            page = GameForm { address: page + ON_PAGE * size_of::<GameStep>() }.get(0);
        }
    }
    steps
}

/// Stands in for `FinishedSearch`, which the builder tells that it is through with a search.
unsafe extern "win64" fn finished_search(_: usize, search: usize) {
    // SAFETY: the game gives a search, or nothing.
    let steps = if search == 0 { Vec::new() } else { unsafe { steps(search) } };
    SEARCHES.lock().unwrap_or_else(PoisonError::into_inner).push(steps);
}

/// Stands in for `BSPathManagerUtils::QIsTaskletThread`. Beside the frame, as here, a builder comes back for what takes the
/// physics a while.
extern "win64" fn is_beside_frame() -> bool {
    true
}

/// The addresses in a `BSTObjectArena` of pointers.
unsafe fn in_arena(arena: &[usize; 8]) -> Vec<usize> {
    const ON_PAGE: usize = 32;
    let count = arena[7] as u32 as usize;
    let mut page = arena[1];
    let mut found = Vec::new();
    while found.len() < count {
        // SAFETY: the game has put so many pointers on pages, and after them each page has the address of the next one.
        unsafe {
            let here = GameForm { address: page };
            found.extend((0..ON_PAGE.min(count - found.len())).map(|number| here.get::<usize>(number * 8)));
            page = here.get(ON_PAGE * 8);
        }
    }
    found
}

/// Stands in for `Pathing::FindPotentialNavmeshesForLocation`, which would ask the cells. Another stand-in gives the same
/// into an arena, and here they come into a list on the heap for short-lived things.
unsafe extern "win64" fn meshes_near(_: usize, spot: *const GameSpot, distance: f32, list: usize) -> bool {
    /// Where the game has its only `BSPathingCellManager`, and the place of this function among its own.
    const CELLS: usize = 0x1_45a0_60e0;
    const NEAR: usize = 3 * 8;
    /// `BSTArray<BSTSmartPointer<BSNavmesh>, BSScrapArrayAllocator>::Add`.
    const ADD: usize = 0x1_4077_4580;
    type Near = unsafe extern "win64" fn(usize, *const GameSpot, f32, *mut [usize; 8]) -> bool;
    // SAFETY: an empty arena has no page, and the address of where the first one comes.
    unsafe {
        let mut arena = [0_usize; 8];
        arena[2] = (&raw mut arena[1]).expose_provenance();
        let cells = GameForm { address: GameForm { address: CELLS }.get(0) };
        let near: Near = std::mem::transmute(GameForm { address: cells.get(0) }.get::<usize>(NEAR));
        let is_any = near(cells.address, spot, distance, &mut arena);
        let add: unsafe extern "win64" fn(usize, *const usize) -> u32 = std::mem::transmute(ADD);
        for mesh in in_arena(&arena) {
            add(list, &mesh);
        }
        is_any
    }
}

/// Stands in for `Pathing::GetAllLoadedNavmeshes`.
unsafe extern "win64" fn all_meshes(_: usize, arena: usize) -> bool {
    /// `BSTObjectArena::Reserve`, which gives room for one more.
    const RESERVE: usize = 0x1_4077_5990;
    for &mesh in LOADED.lock().unwrap_or_else(PoisonError::into_inner).iter() {
        // SAFETY: the signature is that of the original. A mesh counts its users at 8.
        unsafe {
            let reserve: unsafe extern "win64" fn(usize) -> *mut usize = std::mem::transmute(RESERVE);
            reserve(arena).write(mesh);
            *std::ptr::with_exposed_provenance_mut::<u32>(mesh + 8) += 1;
        }
    }
    true
}

/// Gives the game its tables for pairs of shapes.
pub fn prepare_shapes(game: &mut Game) {
    const SHAPES: usize = 0x1_45a5_cf50;
    const MAKE: usize = 0x1_408c_a090;
    // SAFETY: the game runs this once when it starts.
    unsafe {
        if *game.global::<usize>(SHAPES) == 0 {
            game.function::<unsafe extern "win64" fn()>(MAKE)();
        }
    }
}

/// Replaces what asks the world around the meshes, and gives the game the things that it makes when it starts.
pub fn prepare(game: &mut Game) {
    /// Where the game has its only `Pathing`, `BSPathingCellManager` and `StaticAvoidNodeManager`.
    const PATHING: usize = 0x1_458c_d038;
    const CELLS: usize = 0x1_45a0_60e0;
    const THINGS: usize = 0x1_45a5_cd60;
    /// Where `Pathing` has the functions of `BSPathingCellManager`.
    const CELLS_OF_PATHING: usize = 7;
    /// The place of `FindPotentialNavmeshesForLocation` among the functions of `Pathing`.
    const NEAR: usize = 10;
    /// The same for `GetAllLoadedNavmeshes`.
    const ALL: usize = 5;
    static IS_DONE: Once = Once::new();
    IS_DONE.call_once(|| {
        // SAFETY: the signatures are those of the original.
        unsafe {
            crate::beside::prepare(game);
            crate::looking::prepare(game);
            crate::fighting::prepare(game);
            game.replace(0x1_424a_4370, is_beside_frame as *const c_void);
        }
    });
    prepare_shapes(game);
    let mut functions = vec![0_usize; 32];
    functions[NEAR] = meshes_near as *const () as usize;
    functions[ALL] = all_meshes as *const () as usize;
    let mut pathing = vec![0_usize; 32];
    pathing[0] = functions.leak().as_ptr().expose_provenance();
    // SAFETY: the game has pointers to its only objects there, and each begins with its functions.
    unsafe {
        pathing[CELLS_OF_PATHING] = GameForm { address: *game.global::<usize>(CELLS) }.get(0);
        *game.global::<usize>(THINGS) = Box::leak(room(0x80)).as_ptr().expose_provenance();
        *game.global::<usize>(PATHING) = pathing.leak().as_ptr().expose_provenance();
    }
}

/// `BSPathingStart`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameStart {
    spot: GameSpot,
    heading: f32,
    _a: u32,
}

impl GameStart {
    fn new(start: &Start) -> Self {
        let mut spot = spot(start.position, start.place);
        spot.client_flags = u8::from(start.heading.is_some());
        Self { spot, heading: start.heading.unwrap_or(f32::MAX), _a: 0 }
    }
}

/// `BSPathingAvoidNode`s in a list that counts its users. It is never freed.
fn hazards_in_game(request: &Request) -> usize {
    let hazards = &request.path.hazards;
    if hazards.is_empty() {
        return 0;
    }
    let nodes: Vec<[f32; 9]> = (hazards.iter())
        .map(|hazard| {
            let (end, kind) = match hazard.kind {
                HazardKind::Sphere => (Vec3::ZERO, 0),
                HazardKind::Line(end) => (end, 1),
                HazardKind::Blocked => (Vec3::ZERO, 2),
            };
            let (start, kind) = (hazard.position, f32::from_bits(kind));
            [start.x, start.y, start.z, end.x, end.y, end.z, hazard.radius, hazard.cost, kind]
        })
        .collect();
    let count = nodes.len();
    vec![nodes.leak().as_ptr().expose_provenance(), count, count, 1 << 20].leak().as_ptr().expose_provenance()
}

/// The size that any shape has in a list.
pub const SHAPE: usize = 160;
/// The flag of a shape in which somebody likes to be.
pub const IS_PREFERRED: u8 = 0x80;

/// Writes a `GenericShape` for a ball.
pub unsafe fn write_shape(game: &Game, place: *mut u8, area: &Area) {
    /// Where the game has the number of this kind of shape.
    const BALL: usize = 0x1_45a5_cfb4;
    let Solid::Ball(ball) = area.member.shape.solid else { panic!("{area:?}") };
    let flags = u8::from(area.member.is_forbidden) | if area.is_preferred { IS_PREFERRED } else { 0 };
    // SAFETY: the caller has room for a shape there, and the game has made its tables.
    unsafe {
        place.cast::<u16>().write(area.member.id);
        place.add(2).write(*game.global::<u8>(BALL));
        place.add(3).write(flags);
        place.add(4).cast::<[f32; 4]>().write([ball.center.x, ball.center.y, ball.center.z, ball.radius]);
    }
}

/// A `CombatPathingSearchArea`, of balls only.
pub fn areas_in_game(game: &Game, areas: &[Area]) -> usize {
    if areas.is_empty() {
        return 0;
    }
    let shapes = Box::leak(room(SHAPE * areas.len()));
    let mut area_list = room(0x160);
    for (number, area) in areas.iter().enumerate() {
        // SAFETY: there is room for so many shapes.
        unsafe { write_shape(game, shapes.as_mut_ptr().cast::<u8>().add(number * SHAPE), area) };
    }
    let count = areas.len() as u32;
    // SAFETY: the places are those of the original's class: users, capacity, address of the shapes, and their number.
    unsafe {
        let place = area_list.as_mut_ptr().cast::<u8>();
        place.add(8).cast::<u32>().write(1 << 20);
        place.add(0x10).cast::<u32>().write(count);
        place.add(0x18).cast::<usize>().write(shapes.as_ptr().expose_provenance());
        place.add(0x158).cast::<u32>().write(count);
    }
    Box::leak(area_list).as_ptr().expose_provenance()
}

/// Gives a request that is filled the way that somebody is on.
pub unsafe fn take_up(place: *mut u8, old: &GameWay) {
    /// Where a request has the path that it replaces.
    const OLD: usize = 0x160;
    // SAFETY: the caller has such an object.
    unsafe { place.add(OLD).cast::<usize>().write(old.address) };
}

/// Fills the part of a request that all kinds have. The object is there already, and this is where its functions are.
pub unsafe fn fill(game: &Game, place: *mut u8, request: &Request, walker: &Walker) {
    /// The place of `FinishedSearch` among the functions of a request, and how many it has.
    const FINISHED_SEARCH: usize = 12;
    const FUNCTIONS: usize = 18;
    /// The flag of a goal whose position says nothing.
    const IS_NOWHERE: u8 = 2;
    const FLAGS: [(f4_navigation::Allowance, u16); 1] = [(f4_navigation::Allowance::INCOMPLETE, 1)];
    let path = &request.path;
    let goal = &path.goal;
    let mut goal_spot = spot(goal.position, goal.place);
    let target: [f32; 3] = match goal.facing {
        None => [0.0; 3],
        Some(Facing::Heading(heading)) => [heading, 0.0, 0.0],
        Some(Facing::Toward(point)) => point.into(),
    };
    if !request.has_goal {
        goal_spot.flags |= IS_NOWHERE;
    }
    goal_spot.client_flags = match goal.facing {
        None => 0,
        Some(Facing::Heading(_)) => 1 << 2,
        Some(Facing::Toward(_)) => 3 << 2,
    };
    let allowed: u16 = FLAGS.iter().filter(|(flag, _)| path.allowance.contains(*flag)).map(|(_, bit)| bit).sum();
    let avoids: u16 = if path.preference == Preference::Avoid { 1 << 5 } else { 0 };
    let doors: u32 = if walker.closed_doors == ClosedDoors::IfAllowed { 3 << 2 } else { 2 << 2 };
    let starts: Vec<_> = path.other_starts.iter().map(GameStart::new).collect();
    let count = starts.len();
    let flags = u32::from(request.never_straight) << 17
        | u32::from(request.keeps_to_triangles) << 18
        | u32::from(request.looks_at_goal) << 20
        | match request.digging {
            Digging::Never => 0,
            Digging::Gladly => 1 << 30,
            Digging::Again => 2 << 30,
            Digging::InTheGround => 3 << 30,
        };
    // SAFETY: the caller has such an object. The places are those of the original's class.
    unsafe {
        let table: usize = place.cast::<usize>().read();
        let mut functions: Vec<usize> =
            (0..FUNCTIONS).map(|number| GameForm { address: table }.get(number * 8)).collect();
        functions[FINISHED_SEARCH] = finished_search as *const () as usize;
        place.cast::<usize>().write(functions.leak().as_ptr().expose_provenance());
        place.add(8).cast::<u32>().write(1 << 20);
        place.add(0x10).cast::<GameStart>().write(GameStart::new(&path.start));
        place.add(0x48).cast::<[f32; 3]>().write(target);
        place.add(0x58).cast::<GameSpot>().write(goal_spot);
        place.add(0x88).cast::<[f32; 2]>().write([goal.height_difference, goal.radius]);
        place.add(0x90).cast::<f32>().write(if goal.is_halt { 0.0 } else { 1.0 });
        place.add(0x98).cast::<usize>().write(hazards_in_game(request));
        place.add(0xb8).cast::<[u16; 2]>().write([path.tries, allowed | avoids | 1 << 3]);
        place.add(0xc0).cast::<[f32; 2]>().write([walker.radius, walker.height]);
        place.add(0xd0).cast::<usize>().write(if doors == 3 << 2 { locks() } else { 0 });
        place.add(0xd8).cast::<u32>().write(doors);
        place.add(0xdc).write(walker.moves.bits());
        place.add(0x120).cast::<[usize; 3]>().write([starts.leak().as_ptr().expose_provenance(), count, count]);
        *place.add(0x144).cast::<u32>() |= flags;
        place.add(0x148).cast::<[f32; 3]>().write([request.target_height, request.farthest, request.longest]);
        place.add(0x158).cast::<usize>().write(areas_in_game(game, &request.areas.all));
    }
}

/// `BSPathingNode`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GamePoint {
    pub position: [f32; 3],
    _a: u32,
    pub info: usize,
    _b: [usize; 2],
    pub triangle: u16,
    pub flags: [u8; 2],
    _c: u32,
    pub action: usize,
    pub tangent: [f32; 3],
    _d: u32,
}

/// `BSVirtualPathingNode`.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct GameStop {
    pub spot: GameSpot,
    pub action: usize,
}

const _: () = {
    assert!(size_of::<GameStart>() == 0x38);
    assert!(size_of::<GamePoint>() == 0x48);
    assert!(size_of::<GameStop>() == 0x38);
};

/// What a builder of the game leaves.
#[derive(Clone, Debug)]
pub struct GameWay {
    pub is_done: bool,
    pub stops: Vec<GameStop>,
    pub loaded: [i32; 2],
    pub points: Vec<GamePoint>,
    pub radius: f32,
    pub searches: Vec<GameSteps>,
    /// Where the game has it. It is never freed.
    pub address: usize,
}

/// Lets a request make a builder, and that make a way.
pub unsafe fn build(ground: &Ground, request: *mut u8) -> GameWay {
    const CREATE_SOLUTION: usize = 0x1_4249_c410;
    const BUILD: usize = 0x1_411e_37e0;
    /// The place of `CreateBuilder` among the functions of a request.
    const CREATE_BUILDER: usize = 15 * 8;
    /// The state of a builder that waits for somebody else.
    const WAITING: u32 = 3;
    let solution = Box::leak(room(0x100));
    SEARCHES.lock().unwrap_or_else(PoisonError::into_inner).clear();
    crate::beside::forget();
    // SAFETY: the caller has a request. The signatures, sizes and places are those of the original.
    unsafe {
        ground.game.function::<unsafe extern "win64" fn(*mut u128)>(CREATE_SOLUTION)(solution.as_mut_ptr());
        solution.as_mut_ptr().cast::<u32>().write(1 << 20);
        let create = GameForm { address: request.cast::<usize>().read() }.get::<usize>(CREATE_BUILDER);
        let create: unsafe extern "win64" fn(*mut u8, *const *const u128) -> usize = std::mem::transmute(create);
        let builder = create(request, &solution.as_ptr());
        let go_on = ground.game.function::<unsafe extern "win64" fn(usize) -> bool>(BUILD);
        let is_waiting = || GameForm { address: builder }.get::<u32>(0x48) == WAITING;
        let mut is_done = go_on(builder);
        while is_waiting() {
            is_done = go_on(builder);
        }
        // The last search of one that failed is still there.
        let search = GameForm { address: builder }.get::<usize>(0x50);
        if search != 0 {
            finished_search(0, search);
        }
        let destroy: usize = GameForm { address: GameForm { address: builder }.get(0) }.get(0);
        let destroy: unsafe extern "win64" fn(usize, u32) = std::mem::transmute(destroy);
        destroy(builder, 1);
        let solution = GameForm { address: solution.as_ptr().expose_provenance() };
        // The list of stops has room for two in itself.
        let is_inside = solution.get::<u32>(8) >> 31 == 1;
        let stops = if is_inside { solution.address + 0x10 } else { solution.get(0x10) };
        let stops = std::ptr::with_exposed_provenance::<GameStop>(stops);
        GameWay {
            address: solution.address,
            is_done,
            stops: (0..solution.get::<u32>(0x80) as usize).map(|stop| stops.add(stop).read()).collect(),
            loaded: solution.get(0x88),
            points: solution.array(0x90),
            radius: solution.get(0xa8),
            searches: std::mem::take(&mut *SEARCHES.lock().unwrap_or_else(PoisonError::into_inner)),
        }
    }
}
