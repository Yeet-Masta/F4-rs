//! The game's own side of debris, with stand-ins for Nvidia's library that remember what they were asked for.

use std::{
    collections::HashMap,
    ffi::{CStr, CString, c_char, c_int, c_void},
    mem, ptr, slice,
    sync::{Mutex, MutexGuard, Once, PoisonError},
};

use f4_core::{maths::Plane, random::Random};
use f4_gameplay::debris::Preferences;
use f4_oracle::{
    game::{Game, text},
    shading::Memory,
};
use glam::{Quat, Vec3, Vec4};

/// What the library was asked for, and what it answers.
#[derive(Default)]
pub struct Library {
    /// The numbers of `FlexParams`, in their order.
    pub parameters: Vec<f32>,
    /// How many balls and neighbors a solver was made for.
    pub size: [i32; 2],
    /// The solids of the last step.
    pub solids: Vec<Given>,
    /// Triangles by the numbers of their meshes.
    pub meshes: HashMap<usize, Vec<[Vec3; 3]>>,
    /// The lengths of the steps.
    pub steps: Vec<f32>,
    /// The explosions of the last step.
    pub fields: Vec<Field>,
    /// Where each step puts pieces: a fixed place for each, moved by the number of steps.
    pub moves_pieces: bool,
    /// The pieces that the library was given for the last step.
    pub count: usize,
    /// The form that was made last: corners, triangles, and the distance between balls.
    pub form: Option<(Vec<Vec3>, Vec<[i32; 3]>, f32)>,
    /// The lines of `nvdebris.txt`, from the last to the first.
    pub lines: Vec<String>,
    /// The pieces that the list asked for: the model, its size and how far apart its balls are.
    pub loaded: Vec<(String, f32, f32)>,
    /// What is in the way of the next rays, from the last to the first.
    pub answers: Vec<Option<(f32, Vec3)>>,
    /// The rays: from, to, filter and layers.
    pub rays: Vec<(Vec3, Vec3, u32, u64)>,
    /// The corners and triangles of the shapes of a mesh, and which of them the game takes next.
    pub shapes: Vec<(Vec<u8>, Vec<[u16; 3]>)>,
    pub next_shape: usize,
    /// The name of the last picture.
    pub picture: Option<String>,
    /// The projectile of a shot, and where it begins and points to.
    pub projectile: usize,
    pub aim: (Vec3, [f32; 2]),
    /// How far along the last ray something was.
    fraction: f32,
    /// The world of physics.
    pub world: usize,
    /// The numbers of its bodies that are triggers.
    pub triggers: Vec<u32>,
}

/// A solid as the library gets it.
#[derive(Clone, Debug)]
pub struct Given {
    pub form: Solid,
    pub position: Vec3,
    pub rotation: Quat,
    pub last: (Vec3, Quat),
    pub bounds: [Vec3; 2],
}

#[derive(Clone, Debug)]
pub enum Solid {
    Ball(f32),
    /// The radius and the half length.
    Capsule(f32, f32),
    Planes(Vec<Plane>),
    /// The number of a mesh, and its size.
    Mesh(usize, f32),
}

/// A `FlexExtForceField`.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Field {
    pub position: [f32; 3],
    pub radius: f32,
    pub strengths: [f32; 2],
    pub bias: [f32; 3],
    pub mode: i32,
    pub is_linear: bool,
}

/// A `DebrisTemplate`.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Design {
    pub path: *const c_char,
    /// A `FlexExtAsset`.
    pub asset: *const Asset,
    pub scale: f32,
    pub frequency: f32,
    pub speed: f32,
    pub spread: f32,
    pub lifetime: f32,
}

#[repr(C)]
pub struct Asset {
    pub balls: *const Vec4,
    pub count: i32,
    unused: [u8; 0x24],
    shape_indices: *const i32,
    shape_index_count: i32,
    also_unused: [u8; 0x14],
    centers: *const [f32; 3],
}

/// A `Simulation::Instance`.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
pub struct Instance {
    pub rotation: [f32; 4],
    pub position: [f32; 3],
    pub group: i32,
    pub first_ball: i32,
    pub still_frames: i32,
    pub lifetime: f32,
    node: usize,
    pub design: *const Design,
}

const _: () = assert!(size_of::<Instance>() == 0x40 && size_of::<Design>() == 0x28 && size_of::<Field>() == 0x2c);

static LIBRARY: Mutex<Option<Library>> = Mutex::new(None);

/// What the stand-ins share with the test. The test may not hold it while the game runs.
pub fn library() -> impl std::ops::DerefMut<Target = Library> {
    struct Guard(MutexGuard<'static, Option<Library>>);
    impl std::ops::Deref for Guard {
        type Target = Library;
        fn deref(&self) -> &Library {
            self.0.as_ref().unwrap()
        }
    }
    impl std::ops::DerefMut for Guard {
        fn deref_mut(&mut self) -> &mut Library {
            self.0.as_mut().unwrap()
        }
    }
    let mut guard = LIBRARY.lock().unwrap_or_else(PoisonError::into_inner);
    guard.get_or_insert_default();
    Guard(guard)
}

/// Memory of a solver: places, velocities, groups and numbers of the balls that move.
struct Balls {
    places: Vec<Vec4>,
    velocities: Vec<[f32; 3]>,
    groups: Vec<i32>,
    moving: Vec<i32>,
}

unsafe extern "win64" fn nothing() -> usize {
    0
}
unsafe extern "win64" fn allocate(size: i32) -> *mut u128 {
    Box::leak(vec![0u128; size as usize / 16 + 1].into_boxed_slice()).as_mut_ptr()
}
unsafe extern "win64" fn create_solver(balls: i32, _: i32, neighbors: u8) -> usize {
    library().size = [balls, neighbors.into()];
    1
}
unsafe extern "win64" fn create_container(_: usize, balls: i32) -> *mut Balls {
    let count = balls as usize;
    Box::leak(Box::new(Balls {
        places: vec![Vec4::ZERO; count],
        velocities: vec![[0.0; 3]; count],
        groups: vec![0; count],
        moving: vec![0; count],
    }))
}
unsafe extern "win64" fn particle_data(
    balls: *mut Balls,
    places: *mut *mut Vec4,
    velocities: *mut *mut [f32; 3],
    groups: *mut *mut i32,
    _: usize,
    moving: *mut *mut i32,
) {
    // SAFETY: the game gives places for the four addresses, and the container that it got from us.
    unsafe {
        let balls = &mut *balls;
        *places = balls.places.as_mut_ptr();
        *velocities = balls.velocities.as_mut_ptr();
        *groups = balls.groups.as_mut_ptr();
        *moving = balls.moving.as_mut_ptr();
    }
}
unsafe extern "win64" fn set_parameters(_: usize, parameters: *const f32) {
    const COUNT: usize = 81;
    // SAFETY: `FlexParams` has so many numbers of four bytes.
    library().parameters = unsafe { slice::from_raw_parts(parameters, COUNT) }.to_vec();
}
unsafe extern "win64" fn create_mesh() -> usize {
    let mut library = library();
    let number = library.meshes.len() + 1;
    library.meshes.insert(number, Vec::new());
    number
}
unsafe extern "win64" fn update_mesh(
    mesh: usize,
    points: *const [f32; 3],
    corners: *const [i32; 3],
    point_count: i32,
    triangle_count: i32,
) {
    // SAFETY: the game gives lists of these lengths.
    let (points, corners) = unsafe {
        (slice::from_raw_parts(points, point_count as usize), slice::from_raw_parts(corners, triangle_count as usize))
    };
    let triangles = corners.iter().map(|it| it.map(|corner| Vec3::from_array(points[corner as usize]))).collect();
    library().meshes.insert(mesh, triangles);
}
unsafe extern "win64" fn set_shapes(
    _: usize,
    geometry: *const [u32; 4],
    geometry_count: i32,
    lowest: *const Vec4,
    highest: *const Vec4,
    offsets: *const i32,
    positions: *const Vec4,
    rotations: *const [f32; 4],
    last_positions: *const Vec4,
    last_rotations: *const [f32; 4],
    flags: *const i32,
    count: i32,
) {
    let count = count as usize;
    if count == 0 {
        library().solids.clear();
        return;
    }
    // SAFETY: the game gives lists of these lengths.
    unsafe {
        let geometry = slice::from_raw_parts(geometry, geometry_count as usize);
        let offsets = slice::from_raw_parts(offsets, count);
        let given = (0..count).map(|index| {
            let first = offsets[index] as usize;
            let real = |place: usize| f32::from_bits(geometry[first][place]);
            let form = match *flags.add(index) & 7 {
                0 => Solid::Ball(real(0)),
                1 => Solid::Capsule(real(0), real(1)),
                2 => {
                    let end = offsets.get(index + 1).map_or(geometry.len(), |&next| next as usize);
                    let planes = geometry[first..end].iter().map(|plane| {
                        let [x, y, z, w] = plane.map(f32::from_bits);
                        Plane { normal: Vec3::new(x, y, z), distance: -w }
                    });
                    Solid::Planes(planes.collect())
                }
                3 => Solid::Mesh(usize::from(geometry[first][1] as u16) << 32 | geometry[first][0] as usize, real(2)),
                other => panic!("unknown form {other}"),
            };
            let turn = |rotations: *const [f32; 4]| Quat::from_array(*rotations.add(index));
            let place = |positions: *const Vec4| (*positions.add(index)).truncate();
            Given {
                form,
                position: place(positions),
                rotation: turn(rotations),
                last: (place(last_positions), turn(last_rotations)),
                bounds: [place(lowest), place(highest)],
            }
        });
        let given = given.collect();
        library().solids = given;
    }
}
unsafe extern "win64" fn set_rigids(
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    count: i32,
) {
    library().count = count as usize;
}
unsafe extern "win64" fn set_fields(_: usize, fields: *const Field, count: i32) {
    if count == 0 {
        library().fields.clear();
        return;
    }
    // SAFETY: the game gives a list of this length.
    library().fields = unsafe { slice::from_raw_parts(fields, count as usize) }.to_vec();
}
unsafe extern "win64" fn update(_: usize, seconds: f32) {
    library().steps.push(seconds);
}
unsafe extern "win64" fn rigid_transforms(_: usize, rotations: *mut [f32; 4], positions: *mut [f32; 3]) {
    let library = library();
    if library.moves_pieces {
        for index in 0..library.count {
            let (place, turn) = place_after(index, library.steps.len());
            // SAFETY: the game has room for all pieces.
            unsafe {
                *positions.add(index) = place.to_array();
                *rotations.add(index) = turn.to_array();
            }
        }
    }
}
/// Where a stand-in for the solver puts a piece after some steps.
pub fn place_after(index: usize, steps: usize) -> (Vec3, Quat) {
    let (index, steps) = (index as f32, steps as f32);
    (Vec3::new(index * 10.0, steps * 3.0, steps * steps), Quat::from_rotation_z(0.05 * steps + index))
}
unsafe extern "win64" fn create_form(
    points: *const [f32; 3],
    point_count: i32,
    corners: *const [i32; 3],
    corner_count: i32,
    spacing: f32,
) -> usize {
    // SAFETY: the game gives lists of these lengths.
    let (points, corners) = unsafe {
        (slice::from_raw_parts(points, point_count as usize), slice::from_raw_parts(corners, corner_count as usize / 3))
    };
    let points = points.iter().map(|&point| Vec3::from_array(point)).collect();
    library().form = Some((points, corners.to_vec(), spacing));
    1
}

unsafe extern "win64" fn open_file() -> usize {
    1
}
unsafe extern "win64" fn at_end() -> i32 {
    i32::from(library().lines.is_empty())
}
unsafe extern "win64" fn read_line(to: *mut u8, room: i32) -> usize {
    let Some(line) = library().lines.pop() else { return 0 };
    assert!(line.len() < room as usize);
    let line = CString::new(line).unwrap();
    let bytes = line.as_bytes_with_nul();
    // SAFETY: just checked that there is room.
    unsafe { to.copy_from(bytes.as_ptr(), bytes.len()) };
    1
}
/// Stands for `sscanf`, for up to eight values. The game gives fewer for some lines, and the others are not used.
unsafe extern "win64" fn scan(
    line: *const c_char,
    format: *const c_char,
    a: *mut c_void,
    b: *mut c_void,
    c: *mut c_void,
    d: *mut c_void,
    e: *mut c_void,
    f: *mut c_void,
    g: *mut c_void,
    h: *mut c_void,
) -> c_int {
    // SAFETY: the format says which of them are used.
    unsafe { libc::sscanf(line, format, a, b, c, d, e, f, g, h) }
}

/// Stands for `NVFlex::LoadDebris`. The form has as many balls as its path is long.
unsafe extern "win64" fn load_debris(path: *const u8, scale: f32, spacing: f32) -> *mut Design {
    // SAFETY: the game gives a path.
    let path = unsafe { text(path) };
    library().loaded.push((path.clone(), scale, spacing));
    let balls: Vec<_> = (0..path.len()).map(|index| ball(index).extend(1.0)).collect();
    let path = CString::new(path).unwrap();
    Box::leak(Box::new(Design {
        path: path.into_raw(),
        asset: asset(balls),
        scale,
        frequency: 0.0,
        speed: 0.0,
        spread: 0.0,
        lifetime: 0.0,
    }))
}

/// A ball of the forms that [`load_debris`] makes.
pub fn ball(index: usize) -> Vec3 {
    Vec3::new(index as f32, (index % 3) as f32, 1.0)
}

fn asset(balls: Vec<Vec4>) -> *const Asset {
    let indices: Vec<i32> = (0..balls.len() as i32).collect();
    let count = balls.len() as i32;
    Box::leak(Box::new(Asset {
        balls: balls.leak().as_ptr(),
        count,
        unused: [0; 0x24],
        shape_indices: indices.leak().as_ptr(),
        shape_index_count: count,
        also_unused: [0; 0x14],
        centers: Box::leak(Box::new([0.0; 3])),
    }))
}

/// Stands for `NVFlex::getHavokWorld`.
unsafe extern "win64" fn world() -> usize {
    library().world
}
/// Stands for `bhkNPCollisionObject::Getbhk`. What it returns is only asked whether it is a trigger.
unsafe extern "win64" fn collision_object(body: *const u8) -> usize {
    const NUMBER: usize = 0x60;
    // SAFETY: a `hknpBody` has its number here.
    let number = unsafe { *body.add(NUMBER).cast::<u32>() };
    usize::from(library().triggers.contains(&number))
}
unsafe extern "win64" fn is_trigger(_: usize) -> bool {
    true
}
/// Stands for the constructor of `bhkPickData`.
unsafe extern "win64" fn take_picture(file: *const c_char, _: u32, _: u32) {
    // SAFETY: the game gives a text that ends with a zero.
    library().picture = Some(unsafe { CStr::from_ptr(file) }.to_str().unwrap().to_owned());
}

unsafe extern "win64" fn start_ray(pick: *mut u8, filter: u32, from: *const [f32; 3], to: *const [f32; 3]) -> *mut u8 {
    const SIZE: usize = 0xe0;
    // SAFETY: the object has this size, and the points are there.
    unsafe {
        pick.write_bytes(0, SIZE);
        library().rays.push((Vec3::from_array(*from), Vec3::from_array(*to), filter, 0));
    }
    pick
}
/// Stands for `bhkWorld::PickObject`, which answers what the test wants.
unsafe extern "win64" fn cast_ray(_: usize, pick: *mut u8) -> bool {
    const NORMAL: usize = 0x70;
    const LAYERS: usize = 0xc8;
    let mut library = library();
    // SAFETY: the object has these fields.
    unsafe {
        library.rays.last_mut().unwrap().3 = *pick.add(LAYERS).cast::<u64>();
        let Some((fraction, normal)) = library.answers.pop().flatten() else { return false };
        library.fraction = fraction;
        *pick.add(NORMAL).cast::<Vec4>() = normal.extend(0.0);
    }
    true
}
unsafe extern "win64" fn fraction() -> f32 {
    library().fraction
}

/// Stands for `GetTriShapeDataAccess`, with the corners and triangles that the graphics card would have.
unsafe extern "win64" fn mesh_data(_: usize, _: bool) -> *mut [usize; 7] {
    /// Of a `TriShapeDataAccess`.
    const CORNERS: usize = 5;
    const TRIANGLES: usize = 6;
    let mut library = library();
    let shape = library.next_shape;
    library.next_shape += 1;
    let (corners, triangles) = &library.shapes[shape];
    let mut access = [0; 7];
    access[CORNERS] = corners.as_ptr() as usize;
    access[TRIANGLES] = triangles.as_ptr() as usize;
    Box::leak(Box::new(access))
}

/// Stands for `Actor::GetCurrentAmmo` and the like, which our shot does not need.
unsafe extern "win64" fn class_of(name: *const c_char) -> *const c_char {
    name
}
unsafe extern "win64" fn projectile() -> *const Memory {
    library().projectile as *const Memory
}
/// Stands for the constructor of `ProjectileLaunchData`.
unsafe extern "win64" fn start_launch(launch: *mut u8) {
    const SIZE: usize = 0xa0;
    // SAFETY: the object is not smaller.
    unsafe { launch.write_bytes(0, SIZE) };
}
/// Stands for `Projectile::SetOriginAndDirection`.
unsafe extern "win64" fn aim(launch: *mut u8) -> bool {
    const PLACE: usize = 0;
    const HEADING: usize = 0x4c;
    const PITCH: usize = 0x50;
    let (place, [heading, pitch]) = library().aim;
    // SAFETY: a `ProjectileLaunchData` has these fields.
    unsafe {
        *launch.add(PLACE).cast::<Vec3>() = place;
        *launch.add(HEADING).cast::<f32>() = heading;
        *launch.add(PITCH).cast::<f32>() = pitch;
    }
    true
}

/// Addresses in the game.
pub mod at {
    /// A flag of each thread: that it uses worlds without locks.
    pub const NEEDS_NO_LOCKS: usize = 0x1539;
    /// The value of `iQuality:NVFlex`.
    pub const QUALITY: usize = 0x1_436d_e3e8;
    pub const IS_ON: usize = 0x1_436d_e368;
    pub const IS_SHOWN: usize = 0x1_436d_e290;
    pub const IS_OFF_ANYWAY: usize = 0x1_458e_11dd;
    pub const SIMULATIONS: usize = 0x1_458e_1238;
    pub const PLAYER: usize = 0x1_45aa_4388;
    pub const HITS: usize = 0x1_458e_1250;
    pub const EXPLOSIONS: usize = 0x1_458e_1268;
    pub const SHOTS: usize = 0x1_458e_1280;
}

/// A list of the game, a `BSTArray`.
#[repr(C)]
struct List<T> {
    items: *mut T,
    capacity: u32,
    count: u32,
}

/// The game's debris, on a fresh simulation.
pub struct Original<'a> {
    pub game: &'a mut Game,
    simulation: Box<Memory>,
    /// Keeps the address that the game has.
    _first: Box<usize>,
    player: Box<Memory>,
}

/// The address of an imported function: the first of each library, and then its place in the list of imports.
fn import(library: usize, place: usize) -> usize {
    library + place * size_of::<usize>()
}

fn prepare(game: &mut Game) {
    const SOLVER: usize = 0x1_42c1_84c0;
    const EXTRA: usize = 0x1_42c1_8488;
    let solver: [(usize, *const c_void); 9] = [
        (0, create_solver as _),
        (2, update as _),
        (3, set_parameters as _),
        (6, create_mesh as _),
        (11, allocate as _),
        (14, set_shapes as _),
        (15, set_rigids as _),
        (16, rigid_transforms as _),
        (24, update_mesh as _),
    ];
    let extra: [(usize, *const c_void); 4] =
        [(1, create_container as _), (2, set_fields as _), (3, particle_data as _), (4, create_form as _)];
    // Files, and the marks that timers leave for Nvidia's tools.
    let files: [(usize, *const c_void); 8] = [
        (0x1_42c1_85a8, nothing as _),
        (0x1_42c1_85b0, nothing as _),
        (0x1_42c1_7980, nothing as _),
        (0x1_42c1_7990, at_end as _),
        (0x1_42c1_79b0, open_file as _),
        (0x1_42c1_79e0, scan as _),
        (0x1_42c1_8000, read_line as _),
        (0x1_42c1_8008, nothing as _),
    ];
    let slots = (0..28).map(|place| (import(SOLVER, place), nothing as *const c_void));
    let slots = slots.chain((0..6).map(|place| (import(EXTRA, place), nothing as *const c_void)));
    let slots = slots.chain(solver.map(|(place, function)| (import(SOLVER, place), function)));
    let slots = slots.chain(extra.map(|(place, function)| (import(EXTRA, place), function))).chain(files);
    for (slot, function) in slots {
        // SAFETY: the table of imports has the address of a function there, and the stand-in takes its arguments.
        unsafe { *game.global(slot) = function };
    }
    let replaced: [(usize, *const c_void); 16] = [
        (0x1_41d2_c2a0, mesh_data as _),
        (0x1_41d0_dec0, nothing as _),
        (0x1_40d7_53c0, class_of as _),
        (0x1_40db_4ea0, nothing as _),
        (0x1_4034_c870, projectile as _),
        (0x1_4012_41c0, start_launch as _),
        (0x1_40fc_ada0, aim as _),
        (0x1_41d7_f270, collision_object as _),
        (0x1_41d8_0870, is_trigger as _),
        (0x1_4027_4b10, world as _),
        (0x1_4025_f660, load_debris as _),
        (0x1_40d5_6710, take_picture as _),
        (0x1_40ae_1e90, nothing as _), // the message that there is one
        (0x1_4010_5f20, start_ray as _),
        (0x1_41d7_0640, cast_ray as _),
        (0x1_41d7_2ff0, fraction as _),
    ];
    for (address, function) in replaced {
        // SAFETY: the signatures of the functions. No test of this program needs the originals.
        unsafe { game.replace(address, function) };
    }
}

impl<'a> Original<'a> {
    /// Starts anew, with the settings that the game has now.
    pub fn new(game: &'a mut Game) -> Self {
        static READY: Once = Once::new();
        READY.call_once(|| {
            // This remembers the usual values of all settings, before one of them is changed.
            // SAFETY: the value of a setting, which the test has chosen already.
            let quality = unsafe { *game.global::<i32>(at::QUALITY) };
            game.settings::<Preferences>(0);
            // SAFETY: as above.
            unsafe { *game.global(at::QUALITY) = quality };
            prepare(game);
        });
        // SAFETY: a flag of the thread, as every test has one of its own, and three of the program.
        unsafe {
            *game.thread_local::<bool>(at::NEEDS_NO_LOCKS) = true;
            *game.global(at::IS_ON) = true;
            *game.global(at::IS_SHOWN) = false;
            *game.global(at::IS_OFF_ANYWAY) = false;
        }
        *library() = Library::default();
        let mut simulation = Memory::new();
        // SAFETY: the signature of the constructor of `Simulation`, which is smaller than its place.
        unsafe { game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4026_b220)(&raw mut *simulation) };
        let first = Box::new(simulation.address());
        let player = Memory::new();
        // SAFETY: the list of simulations, and the pointer to the player.
        unsafe {
            *game.global::<List<usize>>(at::SIMULATIONS) =
                List { items: (&raw const *first).cast_mut(), capacity: 1, count: 1 };
            *game.global(at::PLAYER) = player.address();
            for events in [at::HITS, at::EXPLOSIONS, at::SHOTS] {
                // The count comes after the capacity and four bytes that nothing uses.
                *game.global::<u32>(events + 0x10) = 0;
            }
        }
        Self { game, simulation, _first: first, player }
    }

    pub fn place_player(&mut self, place: Vec3) {
        self.player.set(0x700, place);
    }

    /// Lets the game read a list of debris.
    pub fn read_list(&mut self, lines: &str) {
        let mut reversed: Vec<_> = lines.split_inclusive('\n').map(str::to_owned).collect();
        reversed.reverse();
        library().lines = reversed;
        // SAFETY: the lists of pieces, explosions and creatures, and the signature of `NVFlex::InitDebris`.
        unsafe {
            for list in [0x1_458e_10f8, 0x1_458e_1110, 0x1_458e_1128] {
                *self.game.global::<u32>(list) = 0;
            }
            self.game.function::<unsafe extern "win64" fn()>(0x1_4025_e360)();
        }
    }

    /// The pieces of a kind, by its number.
    pub fn designs(&self, kind: usize) -> Vec<Design> {
        // SAFETY: a list of lists of addresses, each 0x18 bytes.
        unsafe {
            let lists: *const [usize; 3] = *self.game.global(0x1_458e_10e8);
            let [items, _, count] = *lists.add(kind);
            let count = count as u32 as usize;
            let items = items as *const *const Design;
            (0..count).map(|index| **items.add(index)).collect()
        }
    }

    /// The objects that a list of the game refers to, as numbers of four bytes.
    pub fn listed<const N: usize>(&self, list: usize) -> Vec<[u32; N]> {
        // SAFETY: the list has addresses of objects with at least so many numbers.
        unsafe {
            let items = *self.game.global::<*const *const [u32; N]>(list);
            let count = *self.game.global::<u32>(list + 0x10) as usize;
            (0..count).map(|index| **items.add(index)).collect()
        }
    }

    /// The number that the game has for a name of a kind.
    pub fn kind_named(&self, name: &str) -> i32 {
        let name = CString::new(name).unwrap();
        // SAFETY: the signature of `NVFlex_StringToDebrisType`.
        unsafe { self.game.function::<unsafe extern "win64" fn(*const c_char) -> i32>(0x1_4025_dfc0)(name.as_ptr()) }
    }

    /// What the game takes for the kind of something that was hit.
    pub fn kind_of_hit(&self, [effect, material, thing]: [&str; 3]) -> i32 {
        let [effect, thing] = [effect, thing].map(|text| CString::new(text).unwrap());
        let material = self.name(material);
        // SAFETY: the signature of `CalculateBaseDebrisType`.
        unsafe {
            let kind: unsafe extern "win64" fn(*const c_char, *const usize, *const c_char) -> i32 =
                self.game.function(0x1_4025_e6c0);
            kind(effect.as_ptr(), &raw const material, thing.as_ptr())
        }
    }

    /// A `BSFixedString`, which is never freed.
    /// The name of the picture that `TestScreenShot` takes of a hit, if it does.
    pub fn picture_of_hit(&self, [effect, material, thing]: [&str; 3]) -> Option<String> {
        let [effect, thing] = [effect, thing].map(|text| CString::new(text).unwrap());
        let material = self.name(material);
        library().picture = None;
        // SAFETY: its signature.
        unsafe {
            let test: unsafe extern "win64" fn(*const c_char, *const usize, *const c_char, bool) =
                self.game.function(0x1_4026_8b90);
            test(effect.as_ptr(), &raw const material, thing.as_ptr(), true);
        }
        let name = library().picture.take()?;
        // A `long` has 32 bits on Windows. What prints it here takes 64, of which the game leaves the upper ones as they are.
        let (start, seconds) = name.strip_suffix(".png").unwrap().rsplit_once('_').unwrap();
        let seconds = seconds.trim_start().parse::<u64>().unwrap() & u64::from(u32::MAX);
        Some(format!("{start}_{seconds:6}.png"))
    }

    fn name(&self, name: &str) -> usize {
        let name = CString::new(name).unwrap();
        let mut place = 0;
        // SAFETY: the signature of its constructor.
        unsafe {
            let create: unsafe extern "win64" fn(*mut usize, *const c_char) = self.game.function(0x1_41b4_1d40);
            create(&raw mut place, name.as_ptr());
        }
        place
    }

    /// Something hits a surface, by `SpawnDebrisFromImpact`.
    pub fn hit(&mut self, names: [&str; 3], force: f32, mark: f32, place: Vec3, normal: Vec3) {
        // The game keeps the addresses of two of the texts until the end of the frame.
        let [effect, thing] = [names[0], names[2]].map(|text| CString::new(text).unwrap().into_raw());
        let material = self.name(names[1]);
        // SAFETY: its signature.
        unsafe {
            type Spawn = unsafe extern "win64" fn(
                usize,
                *const c_char,
                f32,
                f32,
                *const c_char,
                *const usize,
                *const Vec3,
                *const Vec3,
            );
            let spawn: Spawn = self.game.function(0x1_4026_8430);
            spawn(0, thing, force, mark, effect, &raw const material, &raw const place, &raw const normal);
        }
    }

    /// Something explodes, by `SpawnExplosion`. `form` is the number of the explosion.
    pub fn explode(&mut self, weapon: Option<&str>, form: u32, place: Vec3, radius: f32, force: f32, bias: f32) {
        unsafe extern "win64" fn name(names: *const [usize; 2]) -> usize {
            // SAFETY: the object below.
            unsafe { (*names)[1] }
        }
        const NAMES: usize = 0x68;
        let mut functions = [0_usize; 16];
        functions[8] = name as *const () as usize;
        let functions: &'static _ = Box::leak(Box::new(functions));
        let weapon = weapon.map(|name| {
            let mut weapon = Memory::new();
            weapon.set(NAMES, ptr::from_ref(functions));
            weapon.set(NAMES + 8, CString::new(name).unwrap().into_raw());
            weapon
        });
        let mut explosion = Memory::new();
        explosion.set(0x14, form);
        explosion.set(0x11c, force);
        let mut weapon = [weapon.as_ref().map_or(0, |weapon| weapon.address()), 0];
        // SAFETY: its signature. The weapon is passed by its place.
        unsafe {
            type Spawn = unsafe extern "win64" fn(usize, *const Memory, *mut [usize; 2], *const Vec3, f32, f32, f32);
            let spawn: Spawn = self.game.function(0x1_4026_8950);
            spawn(0, &raw const *explosion, &raw mut weapon, &raw const place, radius, bias, 0.0);
        }
    }

    /// Somebody of a class fires, by `SpawnDebrisFromCreature`. Angles are as the game has them: the heading, and how far
    /// down it points.
    pub fn shoot(&mut self, class: &str, number: u32, speed: f32, place: Vec3, [heading, down]: [f32; 2]) {
        const NUMBER: usize = 0x14;
        const SPEED: usize = 0xc8;
        let mut projectile = Memory::new();
        projectile.set(NUMBER, number);
        projectile.set(SPEED, speed);
        {
            let mut library = library();
            library.projectile = projectile.address();
            library.aim = (place, [heading, down]);
        }
        // The stand-in for the name of the class takes the actor itself for it.
        let mut actor = Memory::new();
        let class = CString::new(class).unwrap();
        for (index, letter) in class.as_bytes_with_nul().iter().enumerate() {
            actor.set(index, *letter);
        }
        let actor: &'static Memory = Box::leak(actor);
        let weapon = [0_usize; 2];
        // SAFETY: its signature.
        unsafe {
            let spawn: unsafe extern "win64" fn(*const [usize; 2], *const Memory, u32) =
                self.game.function(0x1_4026_8680);
            spawn(&raw const weapon, actor, 0);
        }
    }

    /// Makes the pieces of everything that happened.
    pub fn add_all(&mut self) {
        // SAFETY: the signatures of `ProcessDebrisEvents`, `ProcessExplosionEvents` and `ProcessCreatureEvents`.
        unsafe {
            for process in [0x1_4026_8d50, 0x1_4026_90d0, 0x1_4026_92f0] {
                self.game.function::<unsafe extern "win64" fn()>(process)();
            }
        }
    }

    /// Lets the simulation step, by `Simulation::step`.
    pub fn step(&mut self, seconds: f32, is_new_pace: bool) {
        // SAFETY: its signature.
        unsafe {
            let step: unsafe extern "win64" fn(*mut Memory, f32, bool) = self.game.function(0x1_4026_c370);
            step(&raw mut *self.simulation, seconds, is_new_pace);
        }
    }

    /// Puts the pieces where the library would have them, and lets the game take away what has to go.
    pub fn update(&mut self, seconds: f32, places: &[(Vec3, Quat)]) {
        let rotations: Vec<_> = places.iter().map(|(_, rotation)| rotation.to_array()).collect();
        let positions: Vec<_> = places.iter().map(|(place, _)| place.to_array()).collect();
        let (first_rotation, first_position): (usize, usize) = (self.simulation.get(0x258), self.simulation.get(0x270));
        self.simulation.set(0x258, rotations.as_ptr());
        self.simulation.set(0x270, positions.as_ptr());
        // SAFETY: the signature of `Simulation::updateInstances`. It only reads the two lists.
        unsafe {
            let update: unsafe extern "win64" fn(*mut Memory, f32) = self.game.function(0x1_4026_ca90);
            update(&raw mut *self.simulation, seconds);
        }
        self.simulation.set(0x258, first_rotation);
        self.simulation.set(0x270, first_position);
    }

    /// Begins a frame, by `BeginFrame`, and returns how long it counts as.
    pub fn begin(&mut self, seconds: f32) -> f32 {
        // SAFETY: its signature, and a number that it sets. There is no world, so that it does not wake its thread.
        unsafe {
            self.game.function::<unsafe extern "win64" fn(f32)>(0x1_4026_80c0)(seconds);
            *self.game.global(0x1_458e_11d0)
        }
    }

    /// Where pieces are shown after a step.
    pub fn shown(&self) -> Vec<(Vec3, Quat)> {
        let count = self.simulation.get::<u32>(0x280) as usize;
        let (rotations, positions): (*const [f32; 4], *const [f32; 3]) =
            (self.simulation.get(0x258), self.simulation.get(0x270));
        // SAFETY: two lists with this many items.
        (0..count)
            .map(|index| unsafe { (Vec3::from_array(*positions.add(index)), Quat::from_array(*rotations.add(index))) })
            .collect()
    }

    /// The pieces that there are.
    pub fn instances(&self) -> Vec<Instance> {
        let count = self.simulation.get::<u32>(0x330) as usize;
        let items = self.simulation.get::<*const Instance>(0x320);
        // SAFETY: a list with this many items.
        if count == 0 { Vec::new() } else { unsafe { slice::from_raw_parts(items, count) }.to_vec() }
    }

    /// How many balls they have.
    pub fn balls(&self) -> usize {
        self.simulation.get::<i32>(0x360) as usize
    }

    /// The places and velocities of the balls of a piece.
    pub fn balls_of(&self, piece: &Instance) -> Vec<(Vec3, Vec3)> {
        // SAFETY: the lists that the container gave, with the balls of the piece.
        unsafe {
            let (places, velocities): (*const Vec4, *const [f32; 3]) =
                (self.simulation.get(0x340), self.simulation.get(0x350));
            let first = piece.first_ball as usize;
            let count = (*(*piece.design).asset).count as usize;
            (first..first + count)
                .map(|ball| ((*places.add(ball)).truncate(), Vec3::from_array(*velocities.add(ball))))
                .collect()
        }
    }

    /// The box that the game looks for bodies in.
    pub fn set_bounds(&mut self, min: Vec3, max: Vec3) {
        // SAFETY: the two corners, which the constructor has made room for.
        unsafe {
            *self.simulation.get::<*mut Vec3>(0x738) = min;
            *self.simulation.get::<*mut Vec3>(0x740) = max;
        }
    }

    /// Lets the game collect the solids in the box, by `updateCollisionGeometryCache`, with the numbers of their bodies.
    pub fn collect_solids(&mut self) -> Vec<(u32, Vec<Given>)> {
        /// A `CollisionObjectInfo`.
        #[derive(Clone, Copy)]
        #[repr(C)]
        struct Known {
            geometries: u32,
            solids: u32,
            first_geometry: u32,
            first_solid: u32,
            index: u32,
            body: u32,
            flags: u32,
        }
        const KNOWN: usize = 0x580;

        // SAFETY: its signature.
        unsafe {
            let collect: unsafe extern "win64" fn(*mut Memory, f32) = self.game.function(0x1_4026_c720);
            collect(&raw mut *self.simulation, 0.0);
        }
        let solids = mem::take(&mut library().solids);
        let count = self.simulation.get::<u32>(KNOWN + 0x10) as usize;
        let known = self.simulation.get::<*const Known>(KNOWN);
        (0..count)
            .map(|index| {
                // SAFETY: a list with this many items.
                let Known { solids: count, first_solid, body, .. } = unsafe { *known.add(index) };
                (body, solids[first_solid as usize..][..count as usize].to_vec())
            })
            .collect()
    }

    /// Lets the game make the form of a mesh, by `ConvertMeshToFlexAsset`: its corners, its triangles, and how far apart the
    /// balls should be.
    pub fn form(&mut self, root: usize, scale: f32, spacing: f32) -> Option<(Vec<Vec3>, Vec<[i32; 3]>, f32)> {
        // SAFETY: its signature.
        unsafe {
            let make: unsafe extern "win64" fn(usize, f32, f32, *const c_char) = self.game.function(0x1_4025_f0f0);
            make(root, scale, spacing, c"".as_ptr());
        }
        library().form.take()
    }

    /// Lets the game turn ground into triangles, by `convertCompressedHeightFieldShape`. Each row of `heights` has `width`
    /// numbers, which become `height * steps[1]`. `steps` is how far apart neighbors are, in meters.
    pub fn ground(&mut self, width: usize, heights: &mut [u16], steps: [f32; 3]) -> Vec<[Vec3; 3]> {
        unsafe extern "win64" fn bounds(_: usize, _: usize, bounds: *mut [Vec4; 2]) {
            // SAFETY: a place for a box.
            unsafe { *bounds = [Vec4::ZERO; 2] };
        }
        const BOUNDS: usize = 6;
        const STEPS: usize = 0x90;
        const SIZE: usize = 0xa0;
        const HEIGHTS: usize = 0xf0;
        const SCALE: usize = 0x118;
        const CACHE: usize = 0x580;
        /// The lists of the cache in the order in which the function takes them, by their places.
        const LISTS: [usize; 9] = [0xd8, 0x120, 0x138, 0x150, 0x168, 0x180, 0x198, 0x108, 0xf0];

        let mut functions = [nothing as *const () as usize; 32];
        functions[BOUNDS] = bounds as *const () as usize;
        let mut shape = Memory::new();
        shape.set(0, functions.as_ptr());
        shape.set(STEPS, Vec4::new(steps[0], steps[1], steps[2], 0.0));
        shape.set(SIZE, [(heights.len() / width - 1) as i32, (width - 1) as i32]);
        shape.set(HEIGHTS, heights.as_mut_ptr());
        shape.set(SCALE, 1.0_f32);
        let place = [Vec4::X, Vec4::Y, Vec4::Z, Vec4::W];
        let mut known = [0_u32; 8];
        let cache = self.simulation.address() + CACHE;
        let lists = LISTS.map(|list| cache + list);
        library().meshes.clear();
        // SAFETY: its signature. All lists are empty, as nothing was collected yet.
        unsafe {
            type Convert = unsafe extern "win64" fn(
                usize,
                *const Memory,
                *const [Vec4; 4],
                f32,
                f32,
                bool,
                *mut [u32; 8],
                usize,
                usize,
                usize,
                usize,
                usize,
                usize,
                usize,
                usize,
                usize,
            );
            let convert: Convert = self.game.function(0x1_4027_4b50);
            let [a, b, c, d, e, f, g, h, i] = lists;
            convert(
                cache,
                &raw const *shape,
                &raw const place,
                1.0,
                3.5,
                false,
                &raw mut known,
                a,
                b,
                c,
                d,
                e,
                f,
                g,
                h,
                i,
            );
        }
        // The cache keeps the shape by its address.
        Box::leak(shape);
        library().meshes.values().next().cloned().unwrap_or_default()
    }

    /// Random numbers that are the same as the game's next ones.
    pub fn random(&self, seed: u32) -> Random {
        self.game.random(seed)
    }
}
