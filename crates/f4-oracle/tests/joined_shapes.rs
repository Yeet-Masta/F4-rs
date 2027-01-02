//! Joined meshes, compared with the game and with the things that the editor made them from.

use std::{
    cell::RefCell,
    collections::HashMap,
    env,
    ffi::{CStr, c_char, c_void},
    fs, ptr, slice,
    sync::{
        Once,
        atomic::{AtomicUsize, Ordering},
    },
    time::SystemTime,
};

use f4_core::maths::{AngleOrder, Sphere, Transform, rotation};
use f4_formats::{
    nif::{
        Block, Nif,
        shape::{TriShape, VertexLayout, VertexPart},
    },
    plugin::{self, Header, Tag},
};
use f4_forms::{
    Any, Form, FormId, Forms, Link,
    cell::Cell,
    furnishing::{Placement, StaticCollection},
    load_order::{Found, LoadOrder, MAIN, Plugin, Slot},
    placed::PlacedObject,
};
use f4_oracle::{
    data,
    game::{Game, game},
    shading::{Memory, nothing},
};
use f4_platform::files::{Files, in_folder};
use f4_render::batch::{self, Joined};
use f4_scene::{
    cell,
    combined::{
        self, JoinedMesh,
        history::Standing,
        shapes::{self, JoinedPart, SharedFiles},
    },
    mesh,
    model::Appearance,
};
use glam::{Mat3, Quat, Vec3};
use half::f16;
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
        shape.copies.iter().map(|&(place, bound, line)| batch::ShapeCopy {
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

/// A plugin with a single cell, which is a room or a square of land, and something in it that was changed on a day.
fn plugin_with(cell: &[u8], (tag, id, date): ([u8; 4], u32, u16)) -> Vec<u8> {
    let record = |tag: [u8; 4], id: u32, date: u16, data: &[u8]| {
        let head = [data.len() as u32, 0, id, date.into(), CELL_VERSION.into()].map(u32::to_le_bytes);
        [&tag, head.as_flattened(), data].concat()
    };
    let group = |label: u32, kind: u32, contents: &[u8]| {
        let head = [contents.len() as u32 + 24, label, kind, 0, 0].map(u32::to_le_bytes);
        [b"GRUP", head.as_flattened(), contents].concat()
    };
    let contents = group(CELL, 6, &group(CELL, 9, &record(tag, id, date, &[])));
    let cells = [record(*b"CELL", CELL, 0, cell), contents].concat();
    let header = record(*b"TES4", 0, 0, &[b"HEDR\x0c\0".as_slice(), &[0; 12]].concat());
    [header, group(u32::from_le_bytes(*b"CELL"), 0, &group(0, 2, &group(0, 3, &cells)))].concat()
}

const CELL: u32 = 0x800;
const CELL_VERSION: u16 = 131;

proptest! {
    #![proptest_config(ProptestConfig::with_cases(300))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn the_same_changes_make_joined_meshes_useless(
        made in 1_u16..6,
        changed in 0_u16..6,
        is_room in any::<bool>(),
        kind in 0_usize..3,
        in_mesh in prop::collection::btree_set(0x810_u32..0x814, 0..4),
        thing in 0x810_u32..0x814,
        is_of_other_plugin in any::<bool>(),
    ) {
        const KINDS: [[u8; 4]; 3] = [*b"REFR", *b"LAND", *b"NAVM"];
        const NUMBER: usize = 0x14;
        const DAY_OF_MESHES: usize = 0xee;
        const DAY_OF_RECORD: usize = 0x2ac;
        let (tag, thing) = (KINDS[kind], if is_of_other_plugin { thing | 0x0100_0000 } else { thing });
        // The thing of another plugin is in the mesh too, which does not help.
        let in_mesh: Vec<_> = in_mesh.into_iter().chain(is_of_other_plugin.then_some(thing)).collect();
        let pairs = in_mesh.iter().flat_map(|&id| [id, 0xA]);
        let lists: Vec<_> = [1, in_mesh.len() as u32 * 2, 0xA].into_iter().chain(pairs).collect();
        let lists: Vec<u8> = lists.iter().flat_map(|number| number.to_le_bytes()).collect();
        let field = |tag: &[u8; 4], data: &[u8]| [tag, &(data.len() as u16).to_le_bytes()[..], data].concat();
        let fields =
            [field(b"DATA", &[u8::from(is_room)]), field(b"PCMB", &made.to_le_bytes()), field(b"XCRI", &lists)].concat();

        let game = game();
        let cell = game.load_form(Tag(*b"CELL"), CELL_VERSION, &fields);
        let child = game.create_form(Tag(tag)).unwrap();
        let mut plugin = Memory::new();
        plugin.set(DAY_OF_RECORD, changed);
        let plugin = plugin.address();
        let of_plugin = &raw const plugin;
        // SAFETY: forms have their numbers there. The signature is that of the function which `ConstructObject` calls for
        // whatever it has read: it has the address of a pointer to the plugin, and gets the form and its cell.
        let day = unsafe {
            ((cell.address + NUMBER) as *mut u32).write(CELL);
            ((child.address + NUMBER) as *mut u32).write(thing);
            let compare: unsafe extern "win64" fn(*const *const usize, usize, usize) = game.function(0x1_4011_edc0);
            compare(&raw const of_plugin, child.address, cell.address);
            cell.get::<u16>(DAY_OF_MESHES)
        };

        let found = Found { name: "first.esm".into(), written: SystemTime::UNIX_EPOCH, header: Header::default() };
        let mut plugin = LoadOrder::new(vec![found], &[], "*first.esm").unwrap().plugins()[0].clone();
        // It builds on two others, so that it can name things of both.
        plugin.masters = vec![Slot::Normal(0), Slot::Normal(1)];
        let data = plugin_with(&fields, (tag, thing, changed));
        let ours = Standing::of([(&plugin, &data[..])], FormId(CELL)).unwrap();
        prop_assert_eq!(ours == Standing::OutOfDate, day == 0);
    }
}

/// The first plugin of the owner, and the archives with meshes that belong to it.
struct Owned {
    plugin: Plugin,
    data: Vec<u8>,
    forms: Forms,
    files: Files,
    shared: SharedFiles,
}

impl Owned {
    fn load() -> Self {
        let data = fs::read(data::folder().join(MAIN)).unwrap();
        let (header, _) = plugin::read(&data).unwrap();
        let found = Found { name: MAIN.to_owned(), written: SystemTime::UNIX_EPOCH, header };
        let plugin = LoadOrder::new(vec![found], &[], "").unwrap().plugins()[0].clone();
        let mut forms = Forms::default();
        forms.load(&plugin, &data, None).unwrap();
        let mut files = Files::new(data::folder());
        for archive in ["Fallout4 - Meshes.ba2", "Fallout4 - MeshesExtra.ba2"] {
            files.add_archive(archive).unwrap();
        }
        Self { plugin, data, forms, files, shared: SharedFiles::open(&data::folder()).unwrap() }
    }

    /// What a cell has in joined meshes, of which each thing for which `is_there` says no is gone.
    fn usable(&self, cell: &Form<Cell>, is_there: impl Fn(FormId) -> bool) -> Vec<JoinedMesh> {
        let standing = Standing::of([(&self.plugin, &self.data[..])], cell.id).unwrap();
        combined::usable(cell, &standing, slice::from_ref(&self.plugin), is_there)
    }

    /// The triangles of a thing as its own models have them.
    fn pieces(&self, thing: &PlacedObject) -> Vec<Piece> {
        let forms = &self.forms;
        let place = cell::place(thing);
        let collection = thing.base.and_then(|base| forms.static_collections.get(base.id));
        // The editor took apart what stands together.
        let things: Vec<_> = match collection {
            Some(Form { data: StaticCollection { model, objects, .. }, .. }) => {
                let all = objects.iter().flat_map(|(base, places)| places.iter().map(move |place| (base, place)));
                let one = |(&base, inner): (&Link<Any>, &Placement)| {
                    let mut thing = thing.clone();
                    (thing.base, thing.material_swap) = (Some(base), thing.material_swap.or(model.swap));
                    let rotation = rotation::from_angles(AngleOrder::Xyz, inner.angles.into());
                    let inner = Transform { rotation, translation: inner.position.into(), scale: inner.scale };
                    (thing, place * inner)
                };
                all.map(one).collect()
            }
            None => vec![(thing.clone(), place)],
        };
        things.iter().flat_map(|(thing, place)| self.pieces_of_model(thing, place)).collect()
    }

    fn pieces_of_model(&self, thing: &PlacedObject, place: &Transform) -> Vec<Piece> {
        let Some(look) = Appearance::of(thing, &self.forms) else { return Vec::new() };
        let Ok(model) = self.files.read(&in_folder(look.path, r"Meshes\")) else { return Vec::new() };
        let model = Nif::read(&model).unwrap();
        // The game puts the root where the thing is, whatever its file says about its place.
        let root = model.roots.first().and_then(|&root| model.get(root)?.placed());
        let root = root.map_or(Transform::IDENTITY, |root| root.transform).inverse();
        let parts = mesh::parts(&model).into_iter().map(|part| {
            let place = *place * (root * part.place.in_mesh());
            let own = material(&model, part.shape);
            Piece {
                corners: corners(&part.shape.vertices, part.shape.geometry.layout, &place),
                triangles: part.shape.triangles.clone(),
                material: look.material(&own).map_or(own, |new| new.to_lowercase()),
                line: None,
            }
        });
        parts.collect()
    }
}

/// Triangles with the places of their corners in the world.
struct Piece {
    corners: Vec<Corner>,
    triangles: Vec<[u16; 3]>,
    material: String,
    /// The line of a palette that has to be in its colors.
    line: Option<f32>,
}

#[derive(Clone, Copy)]
struct Corner {
    place: Vec3,
    /// White if it has none.
    color: [u8; 3],
}

impl Piece {
    /// Whether the same triangles are at the same places.
    fn is_at(&self, other: &Self) -> bool {
        /// Places far from the middle of the world are only as exact as this.
        const CLOSE: f32 = 0.1;
        self.triangles == other.triangles
            && self.corners.len() == other.corners.len()
            && self.corners.iter().zip(&other.corners).all(|(one, other)| one.place.abs_diff_eq(other.place, CLOSE))
    }

    /// Whether its colors are those of another one with the line of a palette.
    fn has_colors_of(&self, other: &Self) -> bool {
        let line = self.line.unwrap_or(1.0);
        let is_same = |(ours, own): (u8, u8)| (f32::from(ours) - f32::from(own) * line).abs() < 0.75;
        self.corners.iter().zip(&other.corners).all(|(ours, own)| ours.color.into_iter().zip(own.color).all(is_same))
    }
}

fn corners(bytes: &[u8], layout: VertexLayout, place: &Transform) -> Vec<Corner> {
    let color = layout.offset(VertexPart::Color);
    let corner = |corner: &[u8]| {
        let numbers = if layout.has_full_precision() {
            [0, 4, 8].map(|at| f32::from_le_bytes(*corner[at..].first_chunk().unwrap()))
        } else {
            [0, 2, 4].map(|at| f16::from_le_bytes(*corner[at..].first_chunk().unwrap()).to_f32())
        };
        let color = color.map_or([u8::MAX; 3], |at| *corner[at..].first_chunk().unwrap());
        Corner { place: place.point(numbers.into()), color }
    };
    bytes.chunks_exact(layout.size()).map(corner).collect()
}

/// The file of a material without its folders, in small letters.
fn material(file: &Nif, shape: &TriShape) -> String {
    let name = match file.get(shape.geometry.shader) {
        Some(Block::BSLightingShaderProperty(look)) => &look.surface.shader.object.name,
        Some(Block::BSEffectShaderProperty(look)) => &look.shader.object.name,
        _ => return String::new(),
    };
    in_folder(name, MATERIALS)[MATERIALS.len()..].to_lowercase()
}

const MATERIALS: &str = r"Materials\";

/// The copies in a joined mesh, as [`shapes::parts`] has joined them.
fn copies(file: &Nif, shared: &SharedFiles) -> Vec<Piece> {
    let mut pieces = Vec::new();
    for JoinedPart { shape, joined, .. } in shapes::parts(file, shared).unwrap() {
        let combined = shapes::combined_shapes(file, shape).unwrap();
        let mut left = joined.iter().flat_map(|joined| {
            let places = corners(&joined.corners, joined.layout, &joined.place());
            joined.triangles.iter().map(move |triangle| triangle.map(|corner| places[usize::from(corner)]))
        });
        for copies in &combined.shapes.copies {
            let triangles: u32 = copies.triangles.iter().map(|[count, _]| count).sum();
            for copy in &copies.copies {
                let corners: Vec<_> = left.by_ref().take(triangles as usize).flatten().collect();
                let material = material(file, shape);
                let line = has_palette(file, shape).then_some(copy.palette_scale);
                pieces.push(Piece { corners, triangles: Vec::new(), material, line });
            }
        }
        assert!(left.next().is_none(), "more triangles than in the copies");
    }
    pieces
}

/// Whether the colors of a surface are from a palette, or how solid it is.
fn has_palette(file: &Nif, shape: &TriShape) -> bool {
    const PALETTE: u64 = 1 << 4 | 1 << 5;
    let look = file.get(shape.geometry.shader);
    matches!(look, Some(Block::BSLightingShaderProperty(look)) if look.surface.shader.flags & PALETTE != 0)
}

/// The same with a corner of its own for each corner of a triangle.
fn spread(piece: Piece) -> Piece {
    let corners = piece.triangles.as_flattened().iter().map(|&corner| piece.corners[usize::from(corner)]).collect();
    Piece { corners, triangles: Vec::new(), ..piece }
}

/// Samples the cells, or looks at all if `F4_ALL_CELLS` is set.
#[test]
#[ignore = "needs the game's files"]
fn joined_meshes_show_the_things_that_are_in_them() {
    const STEP: usize = 150;
    /// One thing in so many is gone.
    const GONE: u32 = 30;
    let owned = Owned::load();
    let step = if env::var_os("F4_ALL_CELLS").is_some() { 1 } else { STEP };
    let cells = owned.forms.cells.iter().filter(|cell| !cell.data.combined.references.is_empty()).step_by(step);
    let [same, without_thing, without_copy, other_look, left_out, used, other_color, with_line] =
        [(); 8].map(|()| AtomicUsize::new(0));
    let count = |counter: &AtomicUsize, more| _ = counter.fetch_add(more, Ordering::Relaxed);
    data::each(&cells.collect::<Vec<_>>(), |cell| {
        let things = cell::things([(&owned.plugin, &owned.data[..])], cell.id);
        let things: Vec<Form<PlacedObject>> = things.unwrap();
        let things: HashMap<_, _> = things.into_iter().map(|thing| (thing.id, thing)).collect();
        let is_there = |id: FormId| things.contains_key(&id) && !id.0.is_multiple_of(GONE);
        let meshes = owned.usable(cell, is_there);
        count(&left_out, cell.data.combined.meshes.len() - meshes.len());
        count(&used, meshes.len());
        for mesh in meshes {
            if let Some(gone) = mesh.things.iter().find(|&&thing| !is_there(thing)) {
                return Err(format!("{}: it shows {gone:?}, which is gone", mesh.path));
            }
            // A few files are missing, and their things are drawn one by one.
            let Ok(file) = owned.files.read(&mesh.path) else { continue };
            let mut copies = copies(&Nif::read(&file).unwrap(), &owned.shared);
            for piece in mesh.things.iter().flat_map(|thing| owned.pieces(&things[thing].data)).map(spread) {
                let places = copies.iter().enumerate().filter(|(_, copy)| copy.is_at(&piece));
                let found = places.map(|(at, copy)| (copy.material != piece.material, at)).min();
                let Some((has_other_look, at)) = found else {
                    count(&without_copy, 1);
                    continue;
                };
                let copy = copies.swap_remove(at);
                count(&other_color, (!copy.has_colors_of(&piece)).into());
                count(&with_line, copy.line.is_some_and(|line| line != 1.0).into());
                count(&same, 1);
                count(&other_look, has_other_look.into());
            }
            count(&without_thing, copies.len());
        }
        Ok(())
    });
    let [same, without_thing, without_copy, other_look, left_out, used] =
        [same, without_thing, without_copy, other_look, left_out, used].map(AtomicUsize::into_inner);
    let [other_color, with_line] = [other_color, with_line].map(AtomicUsize::into_inner);
    println!("{used} meshes used, {left_out} not: {same} the same, {without_thing} without a thing");
    println!("{without_copy} without a copy, {other_look} with another material");
    println!("{with_line} with a line of a palette, {other_color} with other colors");
    assert!(same >= 5_000 && used >= 200 && left_out >= 50, "{same} in {used} meshes, {left_out} not used");
    // Some models were changed after the meshes were made.
    assert!((without_thing + without_copy) * 200 <= same, "{without_thing} and {without_copy} of {same} are alone");
    assert!(with_line >= 100 && other_color * 200 <= same, "{with_line} have a line, {other_color} other colors");
    assert!(other_look * 50 <= same, "{other_look} of {same} look different");
}
