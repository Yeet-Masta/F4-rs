//! Joined meshes, compared with the game: the corners that it makes of copies.

use std::{
    cell::RefCell,
    ffi::{CStr, c_char, c_void},
    ptr, slice,
    sync::Once,
};

use f4_core::maths::{Sphere, Transform};
use f4_formats::nif::shape::VertexLayout;
use f4_oracle::{
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_render::batch::{self, Joined};
use glam::{Mat3, Quat, Vec3};
use proptest::prelude::*;

/// A shape with its copies, each with the line of a palette.
#[derive(Clone, Debug)]
struct Shape {
    corners: Vec<u8>,
    triangles: Vec<[u16; 3]>,
    copies: Vec<(Transform, Sphere, f32)>,
}

/// Places, a texture, normals and tangents, and colors if there are any. All have four bytes but places, which have eight,
/// or sixteen if they are wide.
fn layout(has_colors: bool, is_wide: bool) -> VertexLayout {
    const WIDE: u64 = 1 << 54;
    let first = if is_wide { 4 } else { 2 };
    let parts = [1, 3, 4, 5].into_iter().take(if has_colors { 4 } else { 3 });
    let bits = parts.clone().zip(first..).map(|(part, place)| place << (4 + 4 * part) | 1 << (44 + part));
    let size = first + parts.count() as u64;
    VertexLayout { bits: bits.sum::<u64>() | 1 << 44 | size | if is_wide { WIDE } else { 0 } }
}

/// The class of joined meshes that have their triangles themselves.
const CLASS: &CStr = c"BSPackedCombinedGeomDataExtra";

/// The version of files of Fallout 4.
const VERSION: u32 = 130;

/// The joined mesh as a file has it, with its triangles.
fn joined_file(layout: VertexLayout, shapes: &[Shape]) -> Vec<u8> {
    const LEVELS: u32 = 3;
    let size = layout.size();
    let mut block: Vec<u8> = Vec::new();
    let total = |count: &dyn Fn(&Shape) -> usize| {
        shapes.iter().map(|shape| (count(shape) * shape.copies.len()) as u32).sum::<u32>()
    };
    add(&mut block, &[u32::MAX]);
    block.extend(layout.bits.to_le_bytes());
    let corners = total(&|shape| shape.corners.len() / size);
    add(&mut block, &[corners, total(&|shape| shape.triangles.len()), 0, 0, shapes.len() as u32]);
    for Shape { corners, triangles, copies } in shapes {
        let count = (corners.len() / size) as u32;
        let end = triangles.len() as u32 * 3;
        let copies_count = copies.len() as u32;
        add(&mut block, &[count, LEVELS, triangles.len() as u32, 0, 0, end, 0, end, copies_count]);
        for (Transform { rotation, translation, scale }, bound, line) in copies {
            let rotation = rotation.transpose().to_cols_array();
            let place = [translation.x, translation.y, translation.z, *scale];
            let bound = [bound.center.x, bound.center.y, bound.center.z, bound.radius];
            let all = [*line].into_iter().chain(rotation).chain(place).chain(bound);
            all.for_each(|number| block.extend(number.to_le_bytes()));
        }
        block.extend(layout.bits.to_le_bytes());
        block.extend(corners);
        triangles.as_flattened().iter().for_each(|index| block.extend(index.to_le_bytes()));
    }
    file(CLASS, &block)
}

/// A mesh file with a single block.
fn file(class: &CStr, block: &[u8]) -> Vec<u8> {
    let class = class.to_bytes();
    let mut file = b"Gamebryo File Format, Version 20.2.0.7\n".to_vec();
    add(&mut file, &[0x1402_0007]);
    file.push(1);
    add(&mut file, &[12, 1, VERSION]);
    // Who made it, and with what.
    file.extend([1, 0].repeat(4));
    file.extend(1_u16.to_le_bytes());
    add(&mut file, &[class.len() as u32]);
    file.extend(class);
    file.extend(0_u16.to_le_bytes());
    // The size of the block, no names and no groups.
    add(&mut file, &[block.len() as u32, 0, 0, 0]);
    file.extend(block);
    add(&mut file, &[1, 0]);
    file
}

fn add(bytes: &mut Vec<u8>, numbers: &[u32]) {
    numbers.iter().for_each(|number| bytes.extend(number.to_le_bytes()));
}

thread_local! {
    /// What the game gave to the graphics card: what a corner consists of, the corners and the triangles.
    static GIVEN: RefCell<Option<Joined>> = const { RefCell::new(None) };
}

/// Stands for `Renderer::CreateTriShape`.
unsafe extern "win64" fn take_triangles(
    _: usize,
    size: &u32,
    corners: *const u8,
    layout: u64,
    triangles: *const [u16; 3],
    indices: u32,
) -> usize {
    static DATA: [u64; 16] = [0; 16];
    // SAFETY: the game says how much there is.
    let (corners, triangles) = unsafe {
        (slice::from_raw_parts(corners, *size as usize), slice::from_raw_parts(triangles, indices as usize / 3))
    };
    let layout = VertexLayout { bits: layout };
    let (corners, triangles) = (corners.to_vec(), triangles.to_vec());
    GIVEN.set(Some(Joined { layout, corners, triangles, bound: Sphere::default() }));
    ptr::from_ref(&DATA) as usize
}

/// Stands for `BSMeshCombinerUtility::TryScrapAlloc`, as no thread of the test has memory of its own in the game.
unsafe extern "win64" fn allocate(size: u32) -> *mut u128 {
    Box::leak(vec![0_u128; size as usize / 16 + 1].into_boxed_slice()).as_mut_ptr()
}

/// What `BSPackedCombinedGeomDataExtra::BuildTriShapeData` makes of a file, for a surface with these features.
fn joined_by_game(game: &mut Game, mesh: Vec<u8>, wide: VertexLayout, features: u64) -> Joined {
    const CREATE: usize = 0x1_41d0_bc70;
    const ALLOCATE: usize = 0x1_4285_a090;
    const FREE: usize = 0x1_4285_a120;
    const WAIT: usize = 0x1_41d0_97b0;
    const IS_LIGHTING: usize = 0x1_427d_0140;
    static KNOWN: Once = Once::new();
    KNOWN.call_once(|| {
        // The first mesh lets the game set up its list of classes.
        game.load_scene(file(c"NiIntegerExtraData", &[0xff, 0xff, 0xff, 0xff, 0, 0, 0, 0]), |_| true);
        // SAFETY: the signature of the function that tells `NiStream` what makes an object of a class.
        unsafe {
            let register: unsafe extern "win64" fn(*const c_char, usize) = game.function(0x1_41bb_a390);
            register(CLASS.as_ptr(), 0x1_4284_31d0);
        }
    });
    let extra = game.load_scene(mesh, |_| true).address();
    let mut functions = [nothing as *const c_void; 128];
    functions[2] = IS_LIGHTING as *const c_void;
    let mut look = Memory::new();
    look.set(0, functions.as_ptr());
    look.set(0x30, features);
    let mut shape = Memory::new();
    shape.set(0, functions.as_ptr());
    shape.set(0x138, look.address());
    shape.set(0x150, wide.bits);
    let build = |game: &Game| {
        // SAFETY: the signature of `BuildTriShapeData`. The shape has what it reads: its layout and its look. No node
        // collects the spheres.
        unsafe {
            let build: unsafe extern "win64" fn(usize, *const Memory, usize) = game.function(0x1_4284_3460);
            build(extra, &raw const *shape, 0);
        }
    };
    // SAFETY: the stand-ins have the signatures of what they replace.
    unsafe {
        game.replace(WAIT, nothing as *const c_void);
        game.replace(ALLOCATE, allocate as *const c_void);
        game.replace(FREE, nothing as *const c_void);
        game.with_replaced(CREATE, take_triangles as *const c_void, build);
    }
    let [x, y, z] = shape.get(0x60);
    let bound = Sphere { center: Vec3::new(x, y, z), radius: shape.get(0x12c) };
    Joined { bound, ..GIVEN.take().expect("the game gave nothing to the graphics card") }
}

fn places() -> impl Strategy<Value = (Transform, Sphere, f32)> {
    let turn = (-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0, 0.125f32..1.0);
    let bound = (prop::array::uniform3(-4e3f32..4e3), 0.5f32..500.0);
    (turn, prop::array::uniform3(-4e3f32..4e3), 0.25f32..4.0, bound, 0.0f32..=1.0).prop_map(
        |((x, y, z, w), translation, scale, (center, radius), line)| {
            let rotation = Mat3::from_quat(Quat::from_xyzw(x, y, z, w).normalize());
            let bound = Sphere { center: center.into(), radius };
            (Transform { rotation, translation: translation.into(), scale }, bound, line)
        },
    )
}

/// Corners up to 64 from the middle. Directions are not longer than 1, as the original goes on counting at the other end
/// for what does not fit a byte.
fn shape(has_colors: bool) -> impl Strategy<Value = Shape> {
    const MOST: u16 = 0x5400;
    const HALF: u16 = 0x3800;
    let float = |most| (0..most, any::<bool>()).prop_map(|(number, is_negative)| number | u16::from(is_negative) << 15);
    let place = (prop::array::uniform3(float(MOST)), float(HALF));
    let texture = prop::array::uniform4(any::<u8>());
    let directions = prop::array::uniform8(64_u8..=191);
    let color = prop::collection::vec(any::<u8>(), if has_colors { 4 } else { 0 });
    let corner = (place, texture, directions, color).prop_map(|(([x, y, z], part), texture, directions, color)| {
        let place = [x, y, z, part].map(u16::to_le_bytes);
        [place.as_flattened(), &texture, &directions, &color].concat()
    });
    prop::collection::vec(corner, 3..12).prop_flat_map(|corners| {
        let count = corners.len() as u16;
        let triangles = prop::collection::vec(prop::array::uniform3(0..count), 1..8);
        (Just(corners.concat()), triangles, prop::collection::vec(places(), 1..4))
            .prop_map(|(corners, triangles, copies)| Shape { corners, triangles, copies })
    })
}

fn joined(layout: VertexLayout, shapes: &[&Shape], has_palette: bool) -> Joined {
    let copies = shapes.iter().flat_map(|shape| {
        shape.copies.iter().map(|&(place, bound, line)| batch::Copy {
            corners: &shape.corners,
            triangles: &shape.triangles,
            place,
            bound,
            palette_line: has_palette.then_some(line),
        })
    });
    let mut all = batch::join(layout, &copies.collect::<Vec<_>>()).unwrap();
    assert_eq!(all.len(), 1);
    all.remove(0)
}

/// Whether all is the same but for directions and colors, which the game rounds down and we do not.
fn is_nearest(ours: &Joined, original: &Joined) -> bool {
    const DIRECTIONS: usize = 20;
    let size = ours.layout.size();
    let bytes = ours.corners.iter().zip(&original.corners).enumerate();
    let is_close = |(at, (&ours, &original)): (usize, (&u8, &u8))| {
        ours == original || at % size >= DIRECTIONS && ours.checked_sub(original) == Some(1)
    };
    let rest = |joined: &Joined| (joined.layout, joined.triangles.clone(), joined.bound, joined.corners.len());
    rest(ours) == rest(original) && bytes.into_iter().all(is_close)
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(500))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn copies_become_the_same_corners(
        (has_colors, shapes) in any::<bool>().prop_flat_map(|has_colors| {
            (Just(has_colors), prop::collection::vec(shape(has_colors), 1..3))
        }),
        palette in 0_u64..4,
    ) {
        /// The colors, and how solid it is, are from a palette.
        const PALETTE: [u64; 4] = [0, 1 << 4, 1 << 5, 1 << 4 | 1 << 5];
        let game = &mut game();
        let [narrow, wide] = [false, true].map(|is_wide| layout(has_colors, is_wide));
        let original = joined_by_game(game, joined_file(narrow, &shapes), wide, PALETTE[palette as usize]);
        // The game has the shapes in the order of their addresses.
        let forwards: Vec<_> = shapes.iter().collect();
        let backwards: Vec<_> = shapes.iter().rev().collect();
        let ours = [forwards, backwards].map(|shapes| joined(narrow, &shapes, palette != 0));
        prop_assert!(ours.iter().any(|ours| is_nearest(ours, &original)), "{original:?}\n{ours:?}");
    }
}
