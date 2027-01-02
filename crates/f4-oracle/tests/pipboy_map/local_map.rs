//! The camera of the local map, and what lies over what the player has not seen.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    ffi::c_void,
};

use f4_core::random::Random;
use f4_formats::material::Surface;
use f4_forms::{FormId, Link};
use f4_oracle::{game::Game, numbers::same};
use f4_render::{Features, surface::Look};
use f4_scene::local_map::{Camera, Darkness, Settings, parts_of_cell, picture::is_on_map};
use f4_world::{
    cells::Place,
    seen::{SeenCells, Sight},
};
use glam::{Vec2, Vec3};

use super::original::{call, field, nothing, set_field, with_replaced};

/// So many bytes of 0, which are never freed.
fn zeros(size: usize) -> usize {
    Box::leak(vec![0_u128; size.div_ceil(16)].into_boxed_slice()).as_mut_ptr().expose_provenance()
}

/// The object for the local map, with its camera in it.
struct TheirCamera {
    map: usize,
}

impl TheirCamera {
    const CAMERA: usize = 0x1a0;
    const MAP: usize = 0x1_45a6_7eb0;

    /// Has the game make the map for a player somewhere.
    fn new(game: &Game, player: Vec3, north: f32, is_in_room: bool) -> Self {
        const PLAYER: usize = 0x1_45aa_4388;
        const CELL: usize = 0xb8;
        const PLACE: usize = 0xd0;
        let object = zeros(0x400);
        NOW.set((is_in_room, north));
        // SAFETY: the game has the pointer to the player there, which has these fields.
        let before = unsafe {
            set_field(object, CELL, zeros(0x100));
            set_field(object, PLACE, player.to_array());
            std::mem::replace(&mut *game.global::<usize>(PLAYER), object)
        };
        let theirs = Self { map: call!(game, 0x1_40b8_8c00, (bool) -> usize, false) };
        // SAFETY: as above.
        unsafe { *game.global::<usize>(PLAYER) = before };
        theirs.change(game, Vec3::ZERO, 0.0);
        theirs
    }

    fn change(&self, game: &Game, by: Vec3, zoom: f32) {
        const INPUT: usize = 0x10;
        const ZOOM: usize = 0x1c;
        const STATE: usize = 0x50;
        let camera = self.map + Self::CAMERA;
        // SAFETY: fields of `TESCamera`, and of the camera of the local map.
        let state = unsafe {
            set_field(camera, INPUT, by.to_array());
            set_field(camera, ZOOM, zoom);
            field::<usize>(camera, STATE)
        };
        let mut next = 0_usize;
        call!(game, 0x1_401d_df10, (usize, *mut usize), state, &mut next);
    }

    fn corners(&self, game: &Game) -> [Vec3; 3] {
        let mut corners = [[0.0_f32; 3]; 3];
        let [left, right, lower] = &mut corners;
        // SAFETY: the game has the pointer to the map there.
        unsafe { *game.global::<usize>(Self::MAP) = self.map };
        call!(game, 0x1_40b8_8720, (*mut [f32; 3], *mut [f32; 3], *mut [f32; 3]), left, right, lower);
        // SAFETY: as above.
        unsafe { *game.global::<usize>(Self::MAP) = 0 };
        corners.map(Vec3::from)
    }

    /// The place of the camera, its three axes, and the numbers of what it sees.
    fn view(&self) -> (Vec3, [[f32; 3]; 3], [f32; 6], bool) {
        const NODE: usize = TheirCamera::CAMERA + 0x58;
        /// Where a node is in the world, as rows with four numbers.
        const IN_WORLD: usize = 0x70;
        const FRUSTUM: usize = 0x160;
        // SAFETY: the camera of the game.
        unsafe {
            let camera = field::<usize>(self.map, NODE);
            let rows = field::<[[f32; 4]; 4]>(camera, IN_WORLD);
            let axes = [0, 1, 2].map(|row| [rows[row][0], rows[row][1], rows[row][2]]);
            let place = Vec3::new(rows[3][0], rows[3][1], rows[3][2]);
            (place, axes, field(camera, FRUSTUM), field(camera, FRUSTUM + 0x18))
        }
    }
}

thread_local! {
    /// Whether the player is in a room, and where north is there.
    static NOW: Cell<(bool, f32)> = const { Cell::new((false, 0.0)) };
}

/// The constructor of the map, which only needs its camera here.
unsafe extern "win64" fn make_map(map: usize, _: bool) -> usize {
    type Make = unsafe extern "win64" fn(usize) -> usize;
    // SAFETY: the signature of the constructor of the camera, and the game has made room for the map.
    unsafe { std::mem::transmute::<usize, Make>(0x1_401d_c830)(map + TheirCamera::CAMERA) };
    map
}

unsafe extern "win64" fn is_in_room(_: usize) -> bool {
    NOW.get().0
}

unsafe extern "win64" fn north(_: usize) -> f32 {
    NOW.get().1
}

fn number(random: &mut Random, most: u32) -> f32 {
    (random.below(most * 2) as f32 - most as f32) + random.below(64) as f32 / 64.0
}

/// For turned maps, the game has a shorter way to sine and cosine, which is off by up to a ten-millionth. At places this
/// far away, that is less than this.
const TURNED: f32 = 0.1;

/// Compares numbers bit for bit, or roughly if the map is turned.
fn same_numbers<const N: usize>(ours: [f32; N], theirs: [f32; N], is_turned: bool, what: &str) {
    let is_same = |(ours, theirs): (f32, f32)| same(ours, theirs) || is_turned && (ours - theirs).abs() < TURNED;
    assert!(ours.into_iter().zip(theirs).all(is_same), "{what}: {ours:?}, in the game {theirs:?}");
}

#[test]
#[ignore = "needs the game's executable"]
fn the_camera_sees_the_same() {
    let replaced: [(usize, *const c_void); 4] = [
        (0x1_401d_cde0, make_map as *const c_void),
        (0x1_4040_f230, is_in_room as *const c_void),
        // No world has a map that is moved here.
        (0x1_4040_f290, nothing as *const c_void),
        (0x1_403c_0960, north as *const c_void),
    ];
    let mut random = Random::new(1);
    let mut moved = 0;
    with_replaced(&replaced, |game| {
        for round in 0..3000 {
            let settings = game.settings::<Settings>(round / 3);
            let player = Vec3::from([0; 3].map(|_| number(&mut random, 60_000)));
            let north = if round % 4 == 0 { 0.0 } else { number(&mut random, 4) };
            let is_in_room = round % 2 == 0;
            let mut ours = Camera::new(player, north, is_in_room, &settings);
            let theirs = TheirCamera::new(game, player, north, is_in_room);
            for step in 0..6 {
                if step > 0 {
                    let by = Vec3::from([0; 3].map(|_| number(&mut random, 2000)));
                    let zoom = number(&mut random, 1) * 0.5;
                    let before = ours.place().translation;
                    ours.change(by, zoom);
                    theirs.change(game, by, zoom);
                    moved += usize::from(ours.place().translation != before);
                }
                let what = format!("round {round}, step {step}, {settings:?}");
                let (place, axes, frustum, is_flat) = theirs.view();
                let transform = ours.place();
                same_numbers(transform.translation.into(), place.into(), north != 0.0, &what);
                let our_axes = [transform.rotation.x_axis, transform.rotation.y_axis, transform.rotation.z_axis];
                for (ours, theirs) in our_axes.into_iter().zip(axes) {
                    assert!(ours.abs_diff_eq(theirs.into(), 1e-6), "{what}: {ours}, in the game {theirs:?}");
                }
                let f = ours.frustum();
                let seen = [f.left, f.right, f.top, f.bottom, f.near, f.far];
                same_numbers(seen, frustum, north != 0.0, &what);
                assert_eq!(f.orthographic, is_flat);
                for (ours, theirs) in ours.corners().into_iter().zip(theirs.corners(game)) {
                    same_numbers(ours.into(), theirs.into(), north != 0.0, &what);
                }
            }
        }
    });
    println!("{moved} times somewhere else");
    assert!(moved > 5000);
}

/// What the game makes for the darkness over a cell.
#[derive(Debug, Default)]
struct Made {
    places: Vec<[f32; 3]>,
    colors: Vec<[f32; 4]>,
    triangles: Vec<[u16; 3]>,
}

thread_local! {
    static MADE: RefCell<Vec<Made>> = RefCell::default();
    /// What the player saw, and in which cell the game looks now.
    static SEEN: RefCell<(SeenCells, Option<Place>)> = RefCell::default();
}

/// `BSGraphics::Utility::CreateTriShape`, of whose arguments only the first ones and the colors matter.
unsafe extern "win64" fn make_shape(
    triangles: u32,
    indices: *const [u16; 3],
    corners: u32,
    places: *const [f32; 3],
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    _: usize,
    colors: *const [f32; 4],
) -> usize {
    // SAFETY: the game gives so many of each.
    let made = unsafe {
        Made {
            places: std::slice::from_raw_parts(places, corners as usize).to_vec(),
            colors: std::slice::from_raw_parts(colors, corners as usize).to_vec(),
            triangles: std::slice::from_raw_parts(indices, triangles as usize).to_vec(),
        }
    };
    MADE.with_borrow_mut(|all| all.push(made));
    shape()
}

/// A node whose functions do nothing.
fn shape() -> usize {
    thread_local!(static TABLE: usize = {
        let table = zeros(0x200 * 8);
        for slot in 0..0x200 {
            // SAFETY: the table has as many places.
            unsafe { set_field(table, slot * 8, nothing as *const c_void) };
        }
        table
    });
    let shape = zeros(0x400);
    // SAFETY: an object that only this test has. It begins with its table.
    unsafe { set_field(shape, 0, TABLE.with(|table| *table)) };
    shape
}

/// The constructor of an object with a name, which gets a table.
unsafe extern "win64" fn make_object(object: usize) -> usize {
    // SAFETY: the game gives memory for the object.
    unsafe { set_field(object, 0, field::<usize>(shape(), 0)) };
    object
}

/// The constructor of `BSEffectShaderProperty`, which gets a material too.
unsafe extern "win64" fn make_effect(effect: usize) -> usize {
    const MATERIAL: usize = 0x58;
    // SAFETY: as above.
    unsafe {
        set_field(effect, MATERIAL, zeros(0x200));
        make_object(effect)
    }
}

unsafe extern "win64" fn how_much_is_seen(place: *const [f32; 3]) -> u32 {
    // SAFETY: the game gives a place.
    let [x, y, _] = unsafe { *place };
    SEEN.with_borrow(|(seen, cell)| seen.brightness(cell.expect("a cell"), Vec2::new(x, y)))
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_places_are_dark() {
    const SURROUNDINGS: usize = 0x1_45aa_4288;
    const ROOM: usize = 0x58;
    let replaced: [(usize, *const c_void); 6] = [
        (0x1_41d2_6960, make_shape as *const c_void),
        (0x1_403c_1b20, how_much_is_seen as *const c_void),
        (0x1_427c_aac0, make_effect as *const c_void),
        (0x1_427b_c560, nothing as *const c_void),
        (0x1_41b9_7820, nothing as *const c_void),
        (0x1_41b9_7f10, make_object as *const c_void),
    ];
    let mut random = Random::new(2);
    let (mut bright, mut skipped) = ([0; 5], 0);
    with_replaced(&replaced, |game| {
        let surroundings = zeros(0x100);
        // SAFETY: the game has a pointer there, and nobody else uses it meanwhile.
        let before = unsafe { std::mem::replace(&mut *game.global::<usize>(SURROUNDINGS), surroundings) };
        for round in 0..300 {
            let is_room = round % 3 == 0;
            let square = [0; 2].map(|_| random.below(40) as i16 - 20);
            let place =
                if is_room { Place::Room(Link::new(FormId(1))) } else { Place::Square(Link::new(FormId(2)), square) };
            let middle = Vec2::from(square.map(f32::from)) * 4096.0 + 2048.0;
            let player = (middle + Vec2::from([0; 2].map(|_| number(&mut random, 2000)))).extend(50.0);
            let mut seen = SeenCells::default();
            for _ in 0..random.below(6) {
                let at = player.truncate() + Vec2::from([0; 2].map(|_| number(&mut random, 3000)));
                seen.look(place, at, false, &Sight { radius: 900.0, enough: 300 });
            }
            SEEN.set((seen.clone(), Some(place)));
            let camera = Camera::new(player, 0.0, is_room, &Settings::default());
            let flags = if random.below(10) == 0 { 1 << 13 } else { 1 << random.below(13) };
            let ours = Darkness::over(place, flags, &camera, &seen);

            let (cell, parent) = (zeros(0x200), shape());
            let [least, greatest] = camera.bounds().map(|corner| corner.to_array());
            let builder = zeros(0x40);
            // SAFETY: a cell with its flags and its place, and the object that makes the darkness.
            unsafe {
                set_field(surroundings, ROOM, if is_room { cell } else { 0 });
                set_field(cell, 0x10, flags);
                set_field(cell, 0x40, u16::from(is_room));
                let data = zeros(0x40);
                set_field(data, 0x1c, square.map(|number| f32::from(number) * 4096.0));
                set_field(cell, 0x50, data);
                set_field(builder, 0, parent);
                set_field(builder, 8, if is_room { 32_u16 } else { 16 });
                set_field(builder, 0xc, least);
                set_field(builder, 0x18, greatest);
            }
            assert_eq!(call!(game, 0x1_401d_fa20, (usize, usize) -> u32, builder, cell), 1);
            let made = MADE.take().pop();
            assert_eq!(ours.is_some(), made.is_some(), "{flags:x}");
            let (Some(ours), Some(made)) = (ours, made) else {
                skipped += 1;
                continue;
            };
            assert_eq!(ours.triangles, made.triangles);
            assert_eq!(ours.corners.len(), made.places.len());
            // The game's shape stands at the corner of the cell.
            // SAFETY: the builder keeps the lowest place.
            let origin = unsafe { field::<[f32; 2]>(builder, 0xc) };
            for (ours, (place, color)) in ours.corners.iter().zip(made.places.iter().zip(&made.colors)) {
                let theirs = Vec2::new(place[0], place[1]) + Vec2::from(origin);
                assert!(same(ours.place.x, theirs.x) && same(ours.place.y, theirs.y), "{} {theirs}", ours.place);
                assert_eq!([0.0, 0.0, 0.0, ours.seen], *color);
                bright[(ours.seen * 4.0) as usize] += 1;
            }
        }
        // SAFETY: as above.
        unsafe { *game.global::<usize>(SURROUNDINGS) = before };
    });
    println!("{bright:?} corners, {skipped} cells stay dark");
    assert!(bright.iter().all(|count| *count > 300) && skipped > 10);
}

thread_local! {
    /// The parts of a cell that the game has drawn.
    static DRAWN: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

unsafe extern "win64" fn draw_part(_: usize, part: usize) {
    DRAWN.with_borrow_mut(|drawn| drawn.push(part));
}

unsafe extern "win64" fn parts(cell: usize) -> usize {
    cell
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_parts_of_cells_are_drawn() {
    const PARTS: usize = 0x128;
    const COUNT: usize = 0x132;
    let replaced: [(usize, *const c_void); 2] =
        [(0x1_4281_ade0, draw_part as *const c_void), (0x1_403b_30f0, parts as *const c_void)];
    with_replaced(&replaced, |game| {
        for has_fixed_size in [false, true] {
            let table = Box::leak(vec![nothing as *const c_void; 0x40].into_boxed_slice()).as_ptr();
            let children: Vec<usize> = (0..10).map(|_| zeros(0x200)).collect();
            let (map, cell) = (zeros(0x2b0), zeros(0x200));
            // SAFETY: what the game draws has a table of functions, and the cell has as many parts.
            let drawer = unsafe {
                children.iter().for_each(|child| set_field(*child, 0, table));
                set_field(cell, PARTS, children.as_ptr());
                set_field(cell, COUNT, children.len() as u16);
                let drawer = zeros(0x10);
                set_field(drawer, 0, map);
                set_field(drawer, 8, !has_fixed_size);
                drawer
            };
            call!(game, 0x1_401d_f940, (usize, usize) -> u32, drawer, cell);
            let theirs = DRAWN.take();
            let ours: Vec<_> = parts_of_cell(has_fixed_size).map(|part| children[part as usize]).collect();
            assert_eq!(ours, theirs);
        }
    });
}

thread_local! {
    /// Whether the game has shown something on the map.
    static IS_SHOWN: Cell<bool> = const { Cell::new(false) };
}

unsafe extern "win64" fn show(_: usize, _: usize, _: usize) -> bool {
    IS_SHOWN.set(true);
    true
}

/// For functions that say that there is a shader, or that something consists of triangles.
unsafe extern "win64" fn yes(this: usize) -> usize {
    this
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_things_are_left_out() {
    const RADIUS: usize = 0x12c;
    const FEATURES: usize = 0x30;
    with_replaced(&[(0x1_4282_d000, show as *const c_void)], |game| {
        let table = Box::leak(vec![yes as *const c_void; 0x80].into_boxed_slice()).as_ptr();
        let (mesh, surface) = (zeros(0x200), zeros(0x200));
        let mut look = Look::new(Features::empty(), &Surface::read(b"{}").unwrap());
        for (radius, bit) in
            [0.0, 99.99, 100.0, 100.01, f32::NAN].into_iter().flat_map(|radius| (0..64).map(move |bit| (radius, bit)))
        {
            look.features = Features::from_bits_retain(1 << bit);
            // SAFETY: both have a table of functions, and these fields.
            unsafe {
                set_field(mesh, 0, table);
                set_field(surface, 0, table);
                set_field(mesh, RADIUS, radius);
                set_field(surface, FEATURES, look.features.bits());
            }
            IS_SHOWN.set(false);
            call!(game, 0x1_4282_d770, (usize, usize, usize) -> bool, 0, mesh, surface);
            assert_eq!(is_on_map(&look, radius), IS_SHOWN.get(), "{radius}, {:?}", look.features);
        }
    });
}

thread_local! {
    /// The places where the game has put the cells on the map.
    static ON_MAP: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Stands for the list of cells, which gives a place for a new one.
unsafe extern "win64" fn place_for_cell(_: usize) -> usize {
    let place = zeros(8);
    ON_MAP.with_borrow_mut(|places| places.push(place));
    place
}

thread_local! {
    /// The squares of land that are loaded, with the cells of the game.
    static LOADED: RefCell<HashMap<[i16; 2], usize>> = RefCell::default();
}

/// Stands for `TESWorldSpace::GetCellFromKey`.
unsafe extern "win64" fn cell_at(_: usize, key: u32) -> usize {
    let square = [(key >> 16) as i16, key as i16];
    LOADED.with_borrow(|loaded| loaded.get(&square).copied().unwrap_or(0))
}

#[test]
#[ignore = "needs the game's executable"]
fn the_same_squares_are_on_the_map() {
    const LOADED_ALL: u8 = 8;
    thread_local!(static CURRENT: usize = zeros(0x200));
    unsafe extern "win64" fn current(_: usize) -> usize {
        CURRENT.with(|current| *current)
    }
    let replaced: [(usize, *const c_void); 4] = [
        (0x1_400f_5320, current as *const c_void),
        (0x1_403d_d2e0, place_for_cell as *const c_void),
        (0x1_4000_8880, nothing as *const c_void),
        (0x1_4006_6950, cell_at as *const c_void),
    ];
    let mut random = Random::new(3);
    let mut counts = HashMap::<usize, usize>::new();
    with_replaced(&replaced, |game| {
        for round in 0..400 {
            let settings = Settings { radius: random.below(9000) as f32, ..Settings::default() };
            // Sometimes the edges of the map are those of squares.
            let player = if round % 4 == 0 {
                Vec3::from([0; 3].map(|_| (random.below(16) as f32 - 8.0) * 4096.0 + settings.radius))
            } else {
                Vec3::from([0; 3].map(|_| number(&mut random, 60_000)))
            };
            let camera = Camera::new(player, 0.0, false, &settings);
            let middle = (player.truncate() / 4096.0).floor();
            let mut loaded = HashMap::new();
            for column in -6..=6_i16 {
                for row in -6..=6_i16 {
                    let cell = zeros(0x60);
                    // One of ten is not loaded yet.
                    let state = if random.below(10) == 0 { 7 } else { LOADED_ALL };
                    // SAFETY: a field of the cell.
                    unsafe { set_field(cell, 0x44, state) };
                    if state == LOADED_ALL || random.below(2) == 0 {
                        loaded.insert([middle.x as i16 + column, middle.y as i16 + row], cell);
                    }
                }
            }
            LOADED.set(loaded.clone());
            let [least, greatest] = camera.bounds().map(|corner| corner.to_array());
            call!(game, 0x1_403a_fb80, (*const [f32; 3], *const [f32; 3], usize), &least, &greatest, 0);
            // SAFETY: the game has put a cell there.
            let theirs: Vec<usize> = ON_MAP.take().into_iter().map(|place| unsafe { field(place, 0) }).collect();
            // SAFETY: as above.
            let is_loaded = |cell: &usize| unsafe { field::<u8>(*cell, 0x44) } == LOADED_ALL;
            let ours: Vec<_> = camera.squares().filter_map(|square| loaded.get(&square).copied()).collect();
            let ours: Vec<_> = ours.into_iter().filter(is_loaded).collect();
            assert_eq!(ours, theirs, "{player}, {settings:?}");
            *counts.entry(ours.len()).or_default() += 1;
        }
    });
    println!("{counts:?} squares");
    assert!(counts.len() > 10);
}
