//! Bodies, clothes and armor as the game has loaded them, beside ours.

use std::{
    ffi::{CString, c_void},
    ops::Range,
    sync::{LazyLock, MutexGuard, Once},
};

use f4_formats::{
    archive::{Archive, Entry},
    nif::{Block, Link, Nif, shape::SegmentedTriShape},
};
use f4_oracle::{
    data::{archives, each, path_of},
    game::{Game, game},
    shading::nothing,
};
use f4_scene::limbs::segments::ShownSegments;

/// The argument that stands for a segment as a whole.
pub const WHOLE: u32 = 0xff;

/// An object of the game by its address.
#[repr(transparent)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Object(pub usize);

/// A shape with segments of a scene that the game has loaded.
#[repr(transparent)]
#[derive(Clone, Copy, Debug)]
pub struct Shape(pub Object);

impl Object {
    /// The field at an offset.
    ///
    /// # Safety
    ///
    /// The object must have one of this type there.
    pub unsafe fn get<T: Copy>(self, offset: usize) -> T {
        // SAFETY: the caller vouches for it.
        unsafe { ((self.0 + offset) as *const T).read_unaligned() }
    }
}

impl Shape {
    /// Its `BSGeometrySegmentData`.
    pub fn data(self) -> Object {
        const DATA: usize = 0x170;
        // SAFETY: shapes with segments have them here.
        unsafe { self.0.get(DATA) }
    }

    /// The triangles that the game draws.
    pub fn ranges(self, game: &Game) -> Vec<Range<usize>> {
        let data = self.data();
        // SAFETY: the signature of `BSGeometrySegmentData::UpdateDrawData`, and the list that it makes: pairs of the
        // first index and the number of triangles.
        unsafe {
            game.function::<unsafe extern "win64" fn(Object)>(0x1_41b9_ddb0)(data);
            let (list, count) = (data.get::<*const [u32; 2]>(0x20), data.get::<u32>(0x28));
            let ranges = (0..count as usize).map(|index| *list.add(index));
            ranges.map(|[start, count]| start as usize / 3..start as usize / 3 + count as usize).collect()
        }
    }

    /// Makes the game hide a part of a segment.
    pub fn hide_part(self, game: &Game, segment: u32, part: u32) {
        type Function = unsafe extern "win64" fn(Object, u32, u32, bool);
        // SAFETY: the signature of `BSGeometrySegmentData::DisableSegment`.
        unsafe { game.function::<Function>(0x1_41b9_d510)(self.data(), segment, part, false) };
    }

    /// Makes the game show everything of it.
    pub fn show_all(self, game: &Game) {
        // SAFETY: the signature of `BSGeometrySegmentData::EnableAllSegments`.
        unsafe { game.function::<unsafe extern "win64" fn(Object)>(0x1_41b9_cd00)(self.data()) };
    }

    /// Whether the game shows a segment or a part of it.
    pub fn is_shown(self, game: &Game, segment: u32, part: u32) -> bool {
        type Function = unsafe extern "win64" fn(Object, u32, u32) -> bool;
        // SAFETY: the signature of `BSGeometrySegmentData::GetSegmentEnabled`.
        unsafe { game.function::<Function>(0x1_41b9_d650)(self.data(), segment, part) }
    }
}

/// Fails if the game draws other triangles of a shape, or has other parts hidden.
pub fn same(game: &Game, ours: &ShownSegments, theirs: Shape) -> Result<(), String> {
    let (ranges, expected) = (ours.ranges(), theirs.ranges(game));
    if ranges != expected {
        return Err(format!("{ranges:?} instead of {expected:?}"));
    }
    for segment in 0..ours.len() {
        for part in 0..ours.slots(segment).len() {
            let is_shown = theirs.is_shown(game, segment as u32, part as u32);
            if ours.is_part_shown(segment, part) != is_shown {
                return Err(format!("part {part} of segment {segment} is shown: {is_shown}"));
            }
        }
    }
    Ok(())
}

/// The game, ready for shapes with segments, and without what it cannot do in a test: files in archives, the graphics
/// card, and bodies of Havok.
pub fn ready() -> MutexGuard<'static, Game> {
    /// Functions whose results nobody uses here.
    const LEFT_OUT: [usize; 21] = [
        // `BSGeometrySegmentSharedData::LoadSSF`
        0x1_41b9_b9d0,
        // Of the limb: the cloth of the body, its collision, its bones, and hanging it into the scene.
        0x1_41da_af90,
        0x1_40dd_df00,
        0x1_401c_1d50,
        0x1_401c_19e0,
        // Of `BSGraphics::Renderer`: making, setting and clearing buffers for the shader that cuts.
        0x1_41d0_b390,
        0x1_41d0_b3b0,
        0x1_41d0_d940,
        0x1_41d0_d980,
        0x1_41d0_db90,
        0x1_41d0_dbb0,
        0x1_41d0_dbd0,
        0x1_41d0_dc20,
        0x1_41d0_dc60,
        0x1_41d0_dca0,
        0x1_41d0_dcc0,
        0x1_41d0_dce0,
        0x1_41d0_e0a0,
        0x1_41d0_e160,
        0x1_41d0_e370,
        0x1_41d1_0f70,
    ];
    static READY: Once = Once::new();
    let mut game = game();
    READY.call_once(|| {
        for address in LEFT_OUT {
            // SAFETY: nobody uses a result, and ours reads no arguments.
            unsafe { game.replace(address, nothing as *const c_void) };
        }
    });
    game
}

/// The game's entry for a name.
pub fn name_in_game(game: &Game, name: &str) -> usize {
    let name = CString::new(name).unwrap();
    let mut entry = 0;
    // SAFETY: the signature of the constructor of `BSFixedString`, which is one pointer.
    unsafe {
        game.function::<unsafe extern "win64" fn(&mut usize, *const i8)>(0x1_41b4_1d40)(&mut entry, name.as_ptr());
    };
    entry
}

/// Shapes as a file has them, each with that of the game.
pub type Pairs<'a> = Vec<(&'a SegmentedTriShape, Shape)>;

/// The shapes with segments of a mesh in the order of the scene, as the file has them and as the game does, and the game
/// itself. Nothing if the game needs classes for it that it does not know in a test.
pub fn load<'a>(mesh: &'a Nif, file: &[u8]) -> Option<(MutexGuard<'static, Game>, Pairs<'a>)> {
    /// What the game can load here.
    const KNOWN: [&str; 2] = ["NiNode", "BSSubIndexTriShape"];
    static REGISTERED: Once = Once::new();

    let ours = shapes(mesh);
    let root = mesh.get(mesh.roots[0])?;
    if ours.is_empty() || !KNOWN.contains(&root.kind()) || root.node().is_none() {
        return None;
    }
    let game = ready();
    REGISTERED.call_once(|| {
        // Loading anything makes the list of classes.
        game.load_scene(file.to_vec(), |class| class == "NiNode");
        // SAFETY: the signature of `NiStream::RegisterLoader`, and the function that makes a `BSSubIndexTriShape`.
        unsafe {
            let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
            register(c"BSSubIndexTriShape".as_ptr(), 0x1_41cd_4e50);
        }
    });
    let scene = game.load_scene(file.to_vec(), |class| KNOWN.contains(&class));
    // The scene does not tell addresses, but each child has that of its parent.
    // SAFETY: everything in a scene has it here.
    let root = scene.all().get(1).map(|child| unsafe { child.get::<Object>(0x28) })?;
    let mut theirs = Vec::new();
    find(&game, root, &mut theirs);
    let (names, expected): (Vec<_>, Vec<_>) =
        (ours.iter().map(|shape| &*shape.shape.geometry.placed.object.name).collect(), scene.all());
    let expected: Vec<_> =
        expected.iter().filter(|object| object.is("BSSubIndexTriShape")).map(|it| it.name()).collect();
    assert!(names.iter().zip(&expected).all(|(a, b)| a.eq_ignore_ascii_case(b)), "{names:?} are {expected:?}");
    assert_eq!(theirs.len(), ours.len(), "other shapes than in the file");
    Some((game, ours.into_iter().zip(theirs).collect()))
}

/// Finds the shapes with segments below an object, from top to bottom.
fn find(game: &Game, object: Object, found: &mut Vec<Shape>) {
    /// `NiObject::IsNode` and `NiObject::IsSubIndexTriShape`, by their numbers among the virtual functions.
    const IS_NODE: usize = 4;
    const IS_SHAPE: usize = 13;
    // SAFETY: an object starts with the address of its functions, and both give an object or nothing.
    let cast = |number: usize| unsafe {
        let function = object.get::<*const usize>(0).add(number).read();
        game.function::<unsafe extern "win64" fn(Object) -> usize>(function)(object)
    };
    if cast(IS_SHAPE) != 0 {
        found.push(Shape(object));
    }
    if cast(IS_NODE) != 0 {
        // SAFETY: a node has a list of its children here, in which some can be missing.
        let (children, count) = unsafe { (object.get::<*const Object>(0x128), object.get::<u16>(0x132)) };
        for index in 0..usize::from(count) {
            // SAFETY: as above.
            let child = unsafe { *children.add(index) };
            if child.0 != 0 {
                find(game, child, found);
            }
        }
    }
}

/// The shapes with segments of a mesh that are in the scene, from top to bottom.
fn shapes(mesh: &Nif) -> Vec<&SegmentedTriShape> {
    fn visit<'a>(mesh: &'a Nif, link: Link, found: &mut Vec<&'a SegmentedTriShape>) {
        let Some(block) = mesh.get(link) else { return };
        if let Block::BSSubIndexTriShape(shape) = block {
            found.push(shape);
        }
        // Other kinds of nodes are left out of the scene, with all that is below them.
        if matches!(block, Block::NiNode(_)) {
            for &child in block.node().iter().flat_map(|node| &node.children) {
                visit(mesh, child, found);
            }
        }
    }
    let mut found = Vec::new();
    for &root in &mesh.roots {
        visit(mesh, root, &mut found);
    }
    found
}

/// Ours for a shape of a file.
pub fn shown(shape: &SegmentedTriShape) -> ShownSegments {
    ShownSegments::new(&shape.segments, shape.shape.triangles.len())
}

/// All archives of the owner.
static ARCHIVES: LazyLock<Vec<Archive>> =
    LazyLock::new(|| archives().into_iter().map(|(_, archive)| archive).collect());

/// Calls `check` with the meshes that can have segments for limbs, and their files.
pub fn each_mesh(check: impl Fn(&Nif, &[u8]) -> Result<(), String> + Sync) {
    each_file(".nif", |file| {
        // Two meshes are of versions that the original does not read either.
        let Ok(mesh) = Nif::read(file) else { return Ok(()) };
        check(&mesh, file)
    });
}

/// Calls `check` with the contents of the files whose path ends like this, if they belong to people or creatures.
pub fn each_file(end: &'static str, check: impl Fn(&[u8]) -> Result<(), String> + Sync) {
    let files: Vec<_> = find_files(end).collect();
    each(&files, |(archive, entry)| {
        let contents = archive.read(entry).map_err(|error| error.to_string())?;
        check(&contents).map_err(|error| format!("{}: {error}", path_of(entry)))
    });
}

/// The files of the archives whose path ends like this, if they belong to people, creatures or what they wear.
pub fn find_files(end: &'static str) -> impl Iterator<Item = (&'static Archive, &'static Entry)> {
    const FOLDERS: [&str; 3] = [r"meshes\actors\", r"meshes\armor\", r"meshes\clothes\"];
    let all = ARCHIVES.iter().flat_map(|archive| archive.entries().iter().map(move |entry| (archive, entry)));
    all.filter(move |(_, entry)| {
        let path = path_of(entry).to_ascii_lowercase();
        path.ends_with(end) && FOLDERS.iter().any(|folder| path.starts_with(folder))
    })
}
