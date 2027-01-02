//! What the operators of cloth do to vertices, particles and bones, compared with the game's own.
//!
//! One test goes through all cloth of the game and its add-ons. Files do not need all code that the original has for the
//! same operators, so the others make operators of their own.

use std::{
    collections::BTreeSet,
    path::Path,
    sync::{Arc, Mutex},
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::nif::{Block, Nif};
use f4_oracle::{
    data::{archives, each, path_of},
    game::{Game, game},
    havok::{self, Particles},
    shading::Memory,
};
use f4_physics::{
    Pose,
    cloth::{
        Buffer, Cloth, Fabric, Operator, Vertices,
        fabric::{BoneOnTriangle, Skin, SkinVertex, Triangle},
    },
};
use f4_scene::cloth::Garment;
use glam::{Affine3A, Mat3A, Mat4, Quat, Vec3, Vec4};

/// How long a step is.
const STEP: f32 = 1.0 / 60.0;

/// How far the end of an axis may be from the game's. That divides by lengths with `rsqrtps`, which is wrong by up to
/// 1.5 / 4096 of the result.
const AXIS_PRECISION: f32 = 4e-4;

/// How far bones on the triangles of files may be from the game's, for each unit that they and the triangles are from
/// the middle of the world. The last number of the matrices in files is not always 1, but between 0.99999976 and
/// 1.0000002. The game multiplies the middle of the triangle by it, and ours does not.
const PLACE_PRECISION: f32 = 3e-7;

/// A mesh with cloth.
struct Clothing {
    path: String,
    mesh: Vec<u8>,
    /// What the mesh has for Havok.
    cloth: Vec<u8>,
}

/// Every different cloth in the archives of the game and its add-ons.
fn clothing() -> Vec<Clothing> {
    let archives: Vec<_> = archives().into_iter().filter(|(path, _)| is_own(path)).collect();
    let meshes: Vec<_> = archives
        .iter()
        .flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)))
        .filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(".nif"))
        .collect();
    let found = Mutex::new(Vec::new());
    each(&meshes, |(archive, entry)| {
        let mesh = archive.read(entry).map_err(|error| error.to_string())?;
        if let Some(cloth) = cloth_of(&mesh) {
            found.lock().unwrap().push(Clothing { path: path_of(entry).to_owned(), mesh, cloth });
        }
        Ok(())
    });
    let mut clothing = found.into_inner().unwrap();
    clothing.sort_by(|one, other| one.path.cmp(&other.path));
    let mut known = BTreeSet::new();
    clothing.retain(|clothing| known.insert(clothing.cloth.clone()));
    clothing
}

/// Whether an archive is the game's or of one of its add-ons. Others would change what the test finds.
fn is_own(archive: &Path) -> bool {
    let name = archive.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with("Fallout4 - ") || name.starts_with("DLC")
}

/// What a mesh has for the cloth of Havok.
fn cloth_of(mesh: &[u8]) -> Option<Vec<u8>> {
    const CLASS: &[u8] = b"BSClothExtraData";
    // The names of all classes of blocks are near the start of the file.
    let start = &mesh[..mesh.len().min(0x1000)];
    if !start.windows(CLASS.len()).any(|found| found == CLASS) {
        return None;
    }
    Nif::read(mesh).unwrap().blocks.into_iter().find_map(|block| match block {
        Block::BSClothExtraData(system) => Some(system.data.to_vec()),
        _ => None,
    })
}

/// A vector whose parts are all between -1 and 1.
fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(std::array::from_fn(|_| random.signed_unit()))
}

fn any_vectors(count: usize, size: f32, random: &mut Random) -> Vec<Vec3> {
    (0..count).map(|_| any_vector(random) * size).collect()
}

fn any_vertices(count: usize, size: f32, random: &mut Random) -> Vertices {
    Vertices { positions: any_vectors(count, size, random), normals: any_vectors(count, 1.0, random) }
}

/// Bones that are turned in any way.
fn any_bones(count: usize, size: f32, random: &mut Random) -> Vec<Affine3A> {
    let bones = any_vectors(count, size, random).into_iter();
    bones.map(|place| Affine3A::from_rotation_translation(any_turn(random), place)).collect()
}

fn any_turn(random: &mut Random) -> Quat {
    Quat::from_scaled_axis(any_vector(random) * 3.0)
}

/// Does what an operator says that needs no time.
fn run(cloth: &mut Cloth, operator: &Operator, bones: &mut [Affine3A]) {
    cloth.run(operator, bones, |_, _, _, _| panic!("no time goes by here"));
}

/// The most that any of these places is away from the middle of the world.
fn furthest(places: &[Vec3]) -> f32 {
    places.iter().map(|place| place.length()).fold(0.0, f32::max)
}

fn check_axes(ours: &Affine3A, theirs: &Affine3A, name: &str) {
    for axis in 0..3 {
        let apart = ours.matrix3.col(axis).distance(theirs.matrix3.col(axis));
        assert!(apart <= AXIS_PRECISION, "axis {axis} of {name}: {apart}");
    }
}

/// Both cloths with the same state.
struct Pair<'a> {
    name: &'a str,
    ours: Cloth,
    our_bones: Vec<Affine3A>,
    theirs: havok::Cloth<'a>,
}

impl Pair<'_> {
    /// Puts all particles, vertices and bones anywhere.
    fn mix(&mut self, size: f32, random: &mut Random) {
        let count = self.ours.previous.len();
        self.ours.particles = any_vertices(count, size, random);
        self.ours.previous = any_vectors(count, size, random);
        let Vertices { positions, normals } = self.ours.particles.clone();
        self.theirs.set_particles(&Particles { positions, normals, previous: self.ours.previous.clone() });
        for (number, buffer) in self.theirs.scratch_buffers().into_iter().enumerate() {
            let vertices = self.ours.vertices_mut(Buffer::Scratch(number));
            *vertices = any_vertices(vertices.positions.len(), size, random);
            let Vertices { positions, normals } = vertices.clone();
            self.theirs.set_vertices(buffer, &havok::Vertices { positions, normals });
        }
        self.our_bones = any_bones(self.our_bones.len(), size, random);
        for (bone, matrix) in self.our_bones.iter().enumerate() {
            self.theirs.set_matrix(bone, Mat4::from(*matrix));
        }
    }

    /// Lets both do the same, and compares all that operators can change.
    fn run(&mut self, number: usize) {
        let fabric = Arc::clone(self.ours.fabric());
        let far = match &fabric.operators[number] {
            Operator::MoveBones { from, .. } => furthest(&self.ours.vertices(*from).positions),
            _ => 0.0,
        };
        run(&mut self.ours, &fabric.operators[number], &mut self.our_bones);
        self.theirs.run(number, STEP);

        let Self { name, ours, .. } = self;
        let Particles { positions, previous, normals } = self.theirs.particles();
        assert_eq!(ours.particles, Vertices { positions, normals }, "particles of {name} after {number}");
        assert_eq!(ours.previous, previous, "where particles of {name} were, after {number}");
        for (scratch, buffer) in self.theirs.scratch_buffers().into_iter().enumerate() {
            let havok::Vertices { positions, normals } = self.theirs.vertices(buffer);
            let same = *ours.vertices(Buffer::Scratch(scratch)) == Vertices { positions, normals };
            assert!(same, "vertices {scratch} of {name} after {number}");
        }
        for (bone, matrix) in self.theirs.bones().matrices.into_iter().enumerate() {
            let (ours, theirs) = (&mut self.our_bones[bone], Affine3A::from_mat4(matrix));
            let apart = ours.translation.distance(theirs.translation);
            let limit = PLACE_PRECISION * (far + theirs.translation.length());
            assert!(apart <= limit, "bone {bone} of {name} after {number}: {apart} away");
            check_axes(ours, &theirs, &format!("bone {bone} of {name} after {number}"));
            *ours = theirs;
        }
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn all_cloth_follows_bones_as_in_the_game() {
    /// How far bones and vertices are from the middle of the world at most, in units. The game moves the middle if
    /// somebody is further away than the last.
    const SIZES: [f32; 4] = [1.0, 50.0, 2_000.0, 30_000.0];

    let clothing = clothing();
    let game = game();
    let mut random = Random::new(1);
    let (mut cloths, mut counts) = (0, [0; 4]);
    for Clothing { path, mesh, cloth } in &clothing {
        let garment = Garment::read(cloth).unwrap();
        let mesh = game.load_scene(mesh.clone(), |class| matches!(class, "NiNode" | "BSFadeNode"));
        let worn = game.havok().load_cloth(cloth).dress(mesh, mesh, &Transform::IDENTITY);
        assert_eq!(worn.len(), garment.fabrics.len(), "{path}");
        for (fabric, theirs) in garment.fabrics.iter().zip(worn) {
            let ours = Cloth::new(Arc::clone(fabric), &Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY });
            let our_bones = vec![Affine3A::IDENTITY; fabric.needs.len()];
            let mut pair = Pair { name: path, ours, our_bones, theirs };
            cloths += 1;
            for state in pair.theirs.bones().states.into_iter().flatten() {
                pair.theirs.set_state(state);
                pair.theirs.begin_frame([0.0; 2], STEP, STEP, 1);
                pair.theirs.begin_step(STEP);
                for size in SIZES {
                    pair.mix(size, &mut random);
                    // Each goes on with what the one before it left behind.
                    for number in pair.theirs.operators() {
                        let kind = match fabric.operators[number] {
                            Operator::Skin(_) => 0,
                            Operator::Copy { .. } => 1,
                            Operator::Hold { .. } => 2,
                            Operator::MoveBones { .. } => 3,
                            Operator::Simulate { .. } => continue,
                        };
                        pair.run(number);
                        counts[kind] += 1;
                    }
                }
                pair.theirs.end_step(STEP);
            }
        }
    }
    println!("{cloths} cloths, {counts:?} times skin, copies, held particles and bones");
    assert!(cloths >= 150, "only {cloths}");
    assert!(counts.iter().all(|&count| count >= 4 * 150), "{counts:?}");
}

/// Vectors in memory as the original has them: with four numbers each, or with three that are not aligned.
struct List {
    numbers: Vec<Vec4>,
    count: usize,
    is_aligned: bool,
}

impl List {
    fn new(vectors: &[Vec3], is_aligned: bool) -> Self {
        let mut numbers: Vec<f32> = if is_aligned {
            vectors.iter().flat_map(|vector| vector.extend(0.0).to_array()).collect()
        } else {
            vectors.iter().flat_map(|vector| vector.to_array()).collect()
        };
        // Some code reads four numbers also if there are three, so there must be something behind the last one.
        numbers.resize((numbers.len() + 1).next_multiple_of(4), 0.0);
        let numbers = numbers.as_chunks().0.iter().map(|&four| Vec4::from_array(four)).collect();
        Self { numbers, count: vectors.len(), is_aligned }
    }

    /// How many numbers each vector takes.
    fn stride(&self) -> usize {
        if self.is_aligned { 4 } else { 3 }
    }

    fn vectors(&self) -> Vec<Vec3> {
        let numbers: Vec<_> = self.numbers.iter().flat_map(Vec4::to_array).collect();
        numbers.chunks(self.stride()).take(self.count).map(Vec3::from_slice).collect()
    }
}

/// A `hclBuffer` with positions and normals.
struct Mesh {
    lists: [List; 2],
    object: Box<Memory>,
}

impl Mesh {
    fn new(vertices: &Vertices, [positions, normals]: [bool; 2]) -> Self {
        let mut lists = [List::new(&vertices.positions, positions), List::new(&vertices.normals, normals)];
        let mut object = Memory::new();
        for (offset, list) in [0x10, 0x38].into_iter().zip(&mut lists) {
            object.set(offset, list.numbers.as_mut_ptr());
            object.set(offset + 0x08, list.count as u32);
            object.set(offset + 0x0c, (list.stride() * size_of::<f32>()) as u8);
            object.set(offset + 0x10, u32::from(list.is_aligned));
        }
        // Its place in the world, and the way back. All buffers of cloth in the game are in the middle.
        object.set(0x80, [Mat4::IDENTITY; 2]);
        Self { lists, object }
    }

    fn vertices(&self) -> Vertices {
        let [positions, normals] = &self.lists;
        Vertices { positions: positions.vectors(), normals: normals.vectors() }
    }
}

/// Puts a `hkArray` into an object.
fn set_list<T>(object: &mut Memory, offset: usize, items: &[T]) {
    object.set(offset, items.as_ptr());
    object.set(offset + 8, items.len() as i32);
}

/// Calls the `executeCpu` of an operator.
///
/// # Safety
///
/// It must be that of the first object, and the others must be what it wants.
unsafe fn execute<const N: usize>(game: &Game, address: usize, objects: [&Memory; N]) {
    let mut arguments = [0; 4];
    arguments.iter_mut().zip(objects).for_each(|(argument, object)| *argument = object.address());
    let [a, b, c, d] = arguments;
    // Operators write a time for each thread, for which Havok has to be there.
    game.havok();
    // SAFETY: the caller vouches for it. Arguments that a function does not have change nothing.
    unsafe { game.function::<unsafe extern "win64" fn(usize, usize, usize, usize)>(address)(a, b, c, d) };
}

/// A cloth with this many particles, and as many vertices in a list.
fn plain(count: usize) -> Cloth {
    let fabric = Fabric { rest: vec![Vec3::ZERO; count], scratch: vec![count], ..Fabric::default() };
    Cloth::new(Arc::new(fabric), &Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY })
}

const SCRATCH: Buffer = Buffer::Scratch(0);
const COUNT: usize = 50;
const BOTH: [bool; 2] = [false, true];

fn matrices(places: impl IntoIterator<Item = Affine3A>) -> Vec<Mat4> {
    places.into_iter().map(Mat4::from).collect()
}

#[test]
#[ignore = "needs the game's executable"]
fn vertices_are_copied_from_any_memory_as_in_the_game() {
    const COPY: usize = 0x1_41e2_7370;
    const GATHER_ALL: usize = 0x1_41e2_5ec0;
    const GATHER_SOME: usize = 0x1_41e2_6920;
    const LENGTH: u32 = 30;

    let game = game();
    let mut random = Random::new(2);
    let mut ours = plain(COUNT);
    for number in 0..3 * 32 {
        let [a, b, c, d, with_normals] = std::array::from_fn(|bit| (number / 3) >> bit & 1 != 0);
        ours.particles = any_vertices(COUNT, 100.0, &mut random);
        *ours.vertices_mut(SCRATCH) = any_vertices(COUNT, 100.0, &mut random);
        let source = Mesh::new(&ours.particles, [a, b]);
        let target = Mesh::new(ours.vertices(SCRATCH), [c, d]);

        let mut operator = Memory::new();
        let vertices: Vec<[u16; 2]> = match number % 3 {
            0 => {
                let [first_in, first_out] = [(); 2].map(|()| random.below(COUNT as u32 - LENGTH + 1));
                operator.set(0x28, [LENGTH, first_in, first_out]);
                operator.set(0x34, with_normals);
                let result = Memory::new();
                // SAFETY: this is an `hclCopyVerticesOperator`, whose function has a place for its result as second
                // argument.
                unsafe { execute(&game, COPY, [&operator, &result, &source.object, &target.object]) };
                (0..LENGTH).map(|step| [(first_in + step) as u16, (first_out + step) as u16]).collect()
            }
            1 => {
                let sources: Vec<_> =
                    (0..COUNT).map(|_| random.integer_between(-10, COUNT as i32 - 1) as i16).collect();
                set_list(&mut operator, 0x20, &sources);
                operator.set(0x38, with_normals);
                operator.set(0x39, true);
                // SAFETY: this is an `hclGatherAllVerticesOperator`.
                unsafe { execute(&game, GATHER_ALL, [&operator, &source.object, &target.object]) };
                let pairs = sources.iter().zip(0_u16..).map(|(&from, to)| Some([u16::try_from(from).ok()?, to]));
                pairs.flatten().collect()
            }
            _ => {
                let pairs: Vec<_> = (0..LENGTH).map(|_| [(); 2].map(|()| random.below(COUNT as u32) as u16)).collect();
                set_list(&mut operator, 0x20, &pairs);
                operator.set(0x38, with_normals);
                // SAFETY: this is an `hclGatherSomeVerticesOperator`.
                unsafe { execute(&game, GATHER_SOME, [&operator, &source.object, &target.object]) };
                pairs
            }
        };
        let copy = Operator::Copy { from: Buffer::Particles, to: SCRATCH, vertices, with_normals };
        run(&mut ours, &copy, &mut []);
        assert_eq!(*ours.vertices(SCRATCH), target.vertices(), "way {number}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn particles_are_held_from_any_memory_as_in_the_game() {
    const MOVE_PARTICLES: usize = 0x1_41eb_1c10;

    let game = game();
    let mut random = Random::new(3);
    let mut ours = plain(COUNT);
    for is_aligned in BOTH {
        ours.particles = any_vertices(COUNT, 100.0, &mut random);
        ours.previous = any_vectors(COUNT, 100.0, &mut random);
        *ours.vertices_mut(SCRATCH) = any_vertices(COUNT, 100.0, &mut random);
        let source = Mesh::new(ours.vertices(SCRATCH), [is_aligned; 2]);
        let mut lists = [&ours.particles.positions, &ours.previous].map(|vectors| List::new(vectors, true));

        let particles: Vec<_> = (0..20).map(|_| [(); 2].map(|()| random.below(COUNT as u32) as u16)).collect();
        let [mut operator, mut simulated, mut data] = [(); 3].map(|()| Memory::new());
        set_list(&mut operator, 0x20, &particles);
        for (offset, list) in [0x18, 0x28].into_iter().zip(&mut lists) {
            simulated.set(offset, list.numbers.as_mut_ptr());
        }
        // How many particles are fixed, which is never 0 in files with such an operator.
        data.set(0x50, 1_i32);
        simulated.set(0x10, data.address());
        // SAFETY: these are an `hclMoveParticlesOperator` and an `hclSimClothInstance`.
        unsafe { execute(&game, MOVE_PARTICLES, [&operator, &simulated, &source.object]) };

        run(&mut ours, &Operator::Hold { from: SCRATCH, particles }, &mut []);
        let theirs = lists.map(|list| list.vectors());
        assert_eq!([ours.particles.positions.clone(), ours.previous.clone()], theirs, "aligned: {is_aligned}");
    }
}

/// How many vertices a block of a skin has.
const BLOCK: usize = 16;

/// The vertices of an `hclObjectSpaceSkinPNOperator`, and the same for ours.
struct Blocks {
    /// The blocks whose vertices hang on four, three, two and one bone.
    blends: [Vec<u16>; 4],
    /// Which list each block is from.
    kinds: Vec<u8>,
    /// The places of a block, then its normals, with 16 bits for each part.
    packed: Vec<[i16; 4]>,
    /// The same as whole numbers.
    unpacked: Vec<Vec4>,
    vertices: Vec<SkinVertex>,
}

impl Blocks {
    /// Any vertices with the numbers in `order`, for a skin with this many bones.
    fn new(order: &[u16], bones: u32, random: &mut Random) -> Self {
        let mut blocks = Self {
            blends: Default::default(),
            kinds: Vec::new(),
            packed: Vec::new(),
            unpacked: Vec::new(),
            vertices: Vec::new(),
        };
        for numbers in order.as_chunks::<BLOCK>().0 {
            let kind = random.below(4);
            let count = 4 - kind as usize;
            let places: [_; 2 * BLOCK] = std::array::from_fn(|_| blocks.place(random));
            let bones: Vec<_> = (0..BLOCK * count).map(|_| random.below(bones) as u16).collect();
            let weights: Vec<_> = (0..BLOCK * count).map(|_| random.below(256) as u8).collect();
            for (place, &vertex) in numbers.iter().enumerate() {
                let mut pairs = [(0, 0.0); 4];
                for (number, pair) in pairs.iter_mut().take(count).enumerate() {
                    let number = place * count + number;
                    // A single bone has no weight in the original, and counts in full.
                    let weight = if count == 1 { 1.0 } else { f32::from(weights[number]) * (1.0 / 255.0) };
                    *pair = (bones[number], weight);
                }
                let [position, normal] = [places[place], places[BLOCK + place]];
                blocks.vertices.push(SkinVertex { vertex, position, normal, weights: pairs });
            }
            let blend = &mut blocks.blends[kind as usize];
            blend.extend(numbers);
            blend.extend(bones);
            if count > 1 {
                blend.extend(weights.as_chunks().0.iter().map(|&pair| u16::from_le_bytes(pair)));
            }
            blocks.kinds.push(kind as u8);
        }
        blocks
    }

    /// Adds any vector to both lists.
    fn place(&mut self, random: &mut Random) -> Vec3 {
        /// The parts are the upper halves of numbers with 32 bits.
        const HALF: f32 = 65536.0;
        let parts: [i16; 3] = std::array::from_fn(|_| random.number() as i16);
        // Only the upper half of the factor is kept, too.
        let factor = (random.between(1.0, 100.0) / i32::MAX as f32).to_bits() >> 16;
        let place = Vec3::from_array(parts.map(|part| f32::from(part) * HALF)) * f32::from_bits(factor << 16);
        let [x, y, z] = parts;
        self.packed.push([x, y, z, factor as i16]);
        self.unpacked.push(place.extend(0.0));
        place
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn any_skin_follows_bones_as_in_the_game() {
    const SKIN: usize = 0x1_41e8_95c0;
    const VERTICES: u16 = 20 * BLOCK as u16;
    const BODY: usize = 60;

    let game = game();
    let mut random = Random::new(4);
    let mut ours = plain(usize::from(VERTICES));
    for number in 0..16 * 4 {
        let [positions, normals, is_packed, is_subset] = std::array::from_fn(|bit| number >> bit & 1 != 0);
        // The original treats bones in groups of 16, and the rest one by one.
        let count = if is_subset { 1 + random.below(50) } else { BODY as u32 };
        let mut bones = any_bones(BODY, 200.0, &mut random);
        let of_body: Vec<_> =
            (0..count as u16).map(|bone| if is_subset { bone * 37 % BODY as u16 } else { bone }).collect();
        let offsets: Vec<_> = any_bones(of_body.len(), 30.0, &mut random);

        let mut order: Vec<_> = (0..VERTICES).collect();
        order.sort_by_cached_key(|_| random.number());
        let blocks = Blocks::new(&order, count, &mut random);
        *ours.vertices_mut(SCRATCH) = any_vertices(order.len(), 1.0, &mut random);
        let target = Mesh::new(ours.vertices(SCRATCH), [positions, normals]);

        let (of_bones, of_offsets) = (matrices(bones.iter().copied()), matrices(offsets.iter().copied()));
        let [mut operator, mut set] = [(); 2].map(|()| Memory::new());
        set_list(&mut set, 0x10, &of_bones);
        set_list(&mut operator, 0x20, &of_offsets);
        if is_subset {
            set_list(&mut operator, 0x30, &of_body);
        }
        for (list, blend) in blocks.blends.iter().enumerate() {
            set_list(&mut operator, 0x48 + list * 0x10, blend);
        }
        set_list(&mut operator, 0x88, &blocks.kinds);
        if is_packed {
            set_list(&mut operator, 0xa0, &blocks.packed);
        } else {
            set_list(&mut operator, 0xb0, &blocks.unpacked);
        }
        // SAFETY: these are an `hclObjectSpaceSkinPNOperator` and an `hclTransformSet`. The first does not look at the
        // lengths of most lists, but takes one block after the other.
        unsafe { execute(&game, SKIN, [&operator, &set, &target.object]) };

        let skin = Skin {
            to: SCRATCH,
            bones: of_body.iter().map(|&bone| bone.into()).zip(offsets).collect(),
            vertices: blocks.vertices,
        };
        run(&mut ours, &Operator::Skin(skin), &mut bones);
        assert_eq!(*ours.vertices(SCRATCH), target.vertices(), "way {number}");
    }
}

#[test]
#[ignore = "needs the game's executable"]
fn bones_follow_any_triangle_as_in_the_game() {
    const MOVE_BONES: usize = 0x1_41eb_c830;
    const BONES: usize = 40;

    let game = game();
    let mut random = Random::new(5);
    for size in [1.0, 50.0, 2_000.0] {
        let any_corners = |random: &mut Random| std::array::from_fn(|_| random.below(COUNT as u32) as u16);
        let mut corners: Vec<[u16; 3]> = (0..30).map(|_| any_corners(&mut random)).collect();
        corners[0] = [0; 3];
        let triangles = corners.iter().map(|&corners| Triangle { corners, is_flipped: false }).collect();
        let fabric = Fabric { rest: vec![Vec3::ZERO; COUNT], triangles, ..Fabric::default() };
        let mut ours = Cloth::new(Arc::new(fabric), &Pose { position: Vec3::ZERO, rotation: Quat::IDENTITY });
        ours.particles = any_vertices(COUNT, size, &mut random);
        // All corners of the first triangle are at the same place, so its bone has no axes.
        ours.particles.positions[0] = Vec3::ZERO;

        // Every second bone hangs on a triangle, the first of them on the one without a size.
        let offsets = any_bones(BONES / 2, 3.0, &mut random).into_iter().enumerate();
        let moved: Vec<_> = offsets
            .map(|(number, offset)| BoneOnTriangle {
                bone: number * 2,
                triangle: if number == 0 { 0 } else { random.below(corners.len() as u32) as usize },
                offset,
            })
            .collect();
        let mut bones = any_bones(BONES, size, &mut random);

        let mut source = Mesh::new(&ours.particles, [true; 2]);
        set_list(&mut source.object, 0x28, &corners);
        let [mut operator, mut set] = [(); 2].map(|()| Memory::new());
        // Both are in bytes.
        let pairs: Vec<_> =
            moved.iter().map(|moved| [moved.bone * 64, moved.triangle * 6].map(|at| at as u16)).collect();
        let offsets = matrices(moved.iter().map(|moved| moved.offset));
        set_list(&mut operator, 0x28, &pairs);
        set_list(&mut operator, 0x38, &offsets);
        let mut theirs = matrices(bones.iter().copied());
        set.set(0x10, theirs.as_mut_ptr());
        // SAFETY: these are an `hclSimpleMeshBoneDeformOperator` and an `hclTransformSet`.
        unsafe { execute(&game, MOVE_BONES, [&operator, &source.object, &set]) };

        run(&mut ours, &Operator::MoveBones { from: Buffer::Particles, bones: moved }, &mut bones);
        for (number, (ours, theirs)) in bones.iter().zip(theirs).enumerate() {
            let theirs = Affine3A::from_mat4(theirs);
            assert_eq!(ours.translation, theirs.translation, "bone {number}, {size}");
            check_axes(ours, &theirs, &format!("bone {number}, {size}"));
        }
        assert_eq!(bones[0].matrix3, Mat3A::ZERO);
    }
}
