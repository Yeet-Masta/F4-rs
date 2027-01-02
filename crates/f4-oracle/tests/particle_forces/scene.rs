//! Particle systems of the game and ours, side by side.

use std::{
    collections::{HashMap, HashSet},
    env,
    ffi::CStr,
    ptr,
    sync::{Mutex, Once, OnceLock},
};

use f4_core::maths::Transform;
use f4_formats::nif::{Block, Link, Nif};
use f4_oracle::{
    data::{archives, check_archived, each, path_of},
    game::Game,
    scenes::SceneObject,
    shading::Memory,
};
use f4_render::View;
use f4_scene::particles::{Particle, Surroundings, System};
use glam::{Mat3, Mat4, Vec3, Vec4};

/// Classes that the game has to know before it loads meshes, each with what makes an object of it.
const LOADERS: [(&CStr, usize); 11] = [
    (c"BSMasterParticleSystem", 0x1_41cf_9fe0),
    (c"BSPSysMultiTargetEmitterCtlr", 0x1_41ce_53a0),
    (c"BSPSysInheritVelocityModifier", 0x1_41c5_ca10),
    (c"BSPSysRecycleBoundModifier", 0x1_41c7_edc0),
    (c"BSParentVelocityModifier", 0x1_41cf_c080),
    (c"BSBlastNode", 0x1_41cc_0440),
    (c"BSDamageStage", 0x1_41cc_08a0),
    (c"BSLeafAnimNode", 0x1_427d_39b0),
    (c"BSTreeNode", 0x1_427d_41d0),
    (c"BSSubIndexTriShape", 0x1_41cd_4e50),
    (c"BSMeshLODTriShape", 0x1_428b_d030),
];

/// Whether the game loads the blocks of a class here: what particles go by, and what moves it.
pub fn is_needed(class: &str) -> bool {
    const OTHERS: [&str; 30] = [
        "NiNode",
        "NiSwitchNode",
        "NiBillboardNode",
        "BSValueNode",
        "BSOrderedNode",
        "BSMultiBoundNode",
        "NiParticleSystem",
        "BSWindModifier",
        "BSTriShape",
        "BSPositionData",
        "NiFloatInterpolator",
        "NiFloatData",
        "NiBoolInterpolator",
        "NiBoolTimelineInterpolator",
        "NiBoolData",
        "NiTransformInterpolator",
        "NiTransformData",
        "NiPathInterpolator",
        "NiPosData",
        "NiPoint3Interpolator",
        "NiBlendFloatInterpolator",
        "NiBlendBoolInterpolator",
        "NiBlendPoint3Interpolator",
        "NiControllerManager",
        "NiControllerSequence",
        "NiDefaultAVObjectPalette",
        "NiMultiTargetTransformController",
        "NiTransformController",
        "NiVisController",
        "NiBlendTransformInterpolator",
    ];
    let is_loaded_as = |(name, _): &(&CStr, usize)| name.to_bytes() == class.as_bytes();
    class.starts_with("NiPSys")
        || class.starts_with("BSPSys")
        || OTHERS.contains(&class)
        || LOADERS.iter().any(is_loaded_as)
}

/// Whether the game can load the particles of a mesh, and finds all controllers that matter.
pub fn is_loadable(mesh: &Nif) -> bool {
    let is_known = |block: &Block| is_needed(block.kind()) || block.modifier().is_none();
    let breaks_chain = |block: &Block| {
        let next = block.controller().and_then(|controller| mesh.get(controller.next));
        !is_needed(block.kind()) && next.is_some_and(|next| is_needed(next.kind()))
    };
    let root = mesh.roots.first().and_then(|&root| mesh.get(root));
    root.is_some_and(|root| is_needed(root.kind()))
        && mesh.blocks.iter().all(|block| is_known(block) && !breaks_chain(block))
}

/// Which meshes a test looks at. It is all of them if `F4_ALL_MESHES` is set.
pub struct Sample {
    /// A part of the path that nearly all have that matter.
    pub within: &'static str,
    /// It takes one of so many.
    pub one_of: u32,
    /// Parts of paths of rare ones, which it always takes.
    pub always: &'static [&'static str],
}

impl Sample {
    fn has(&self, path: &str) -> bool {
        let path = path.to_ascii_lowercase();
        let sum = path.bytes().fold(0_u32, |sum, byte| sum.wrapping_mul(31).wrapping_add(byte.into()));
        let is_taken = sum.is_multiple_of(self.one_of) && path.contains(self.within)
            || self.always.iter().any(|name| path.contains(name));
        path.ends_with(".nif") && (is_taken || takes_all())
    }

    /// Calls `check` with each mesh that has blocks of a class.
    pub fn check(&self, class: &str, check: impl Fn(&Nif, Vec<u8>) -> Result<(), String> + Sync) {
        let archives = archives();
        let entries =
            archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
        let sample: Vec<_> = entries.filter(|(_, entry)| self.has(path_of(entry))).collect();
        let look_at = |contents: Vec<u8>| {
            if !contents.windows(class.len()).any(|bytes| bytes == class.as_bytes()) {
                return Ok(());
            }
            let mesh = Nif::read(&contents).map_err(|error| error.to_string())?;
            check(&mesh, contents)
        };
        each(&sample, |(archive, entry)| {
            let contents = archive.read(entry).map_err(|error| error.to_string());
            contents.and_then(look_at).map_err(|error| format!("{}: {error}", path_of(entry)))
        });
    }
}

/// Whether tests look at all meshes, which takes some minutes in debug.
pub fn takes_all() -> bool {
    env::var_os("F4_ALL_MESHES").is_some()
}

/// A mesh of which [`is_plain`] leaves only a node.
pub fn plain_mesh() -> &'static [u8] {
    static MESH: OnceLock<Vec<u8>> = OnceLock::new();
    MESH.get_or_init(|| {
        let found = Mutex::new(None);
        check_archived("fxsteamvent01.nif", |_, contents| {
            found.lock().unwrap().get_or_insert(contents);
            Ok(())
        });
        found.into_inner().unwrap().expect("the steam of a vent")
    })
}

/// Whether a class is a node and nothing else.
pub fn is_plain(class: &str) -> bool {
    class == "NiNode"
}

/// Gets the game ready for all classes in [`is_needed`].
pub fn prepare(game: &Game) {
    static READY: Once = Once::new();
    READY.call_once(|| {
        // This prepares the list of classes.
        game.load_scene(plain_mesh().to_vec(), is_plain);
        // SAFETY: the signature of `NiStream::RegisterLoader`, and the addresses of what makes an object of each class.
        unsafe {
            let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
            for (class, create) in LOADERS {
                register(class.as_ptr(), create);
            }
        }
    });
}

/// The camera that the game and ours look through.
pub fn set_camera(game: &Game, rotation: Mat3, place: Vec3) -> View {
    /// The number of `BSShaderResourceManager::GetCameraVectors` among its functions.
    const GET_DIRECTIONS: usize = 51;
    const DIRECTIONS: usize = 0x1_428e_19c0;
    let (right, up, forward) = (rotation.x_axis, rotation.y_axis, rotation.z_axis);
    let mut camera = Memory::new();
    for (at, vector) in [(0x70, forward), (0x80, up), (0x90, right), (0xa0, place)] {
        camera.set(at, vector.extend(0.0));
    }
    // SAFETY: these are the main camera and the manager of the game's resources, which [`prepare`] has set up. It has a
    // list of 64 functions, and its copy stays.
    unsafe {
        game.global::<usize>(0x1_4672_1fc8).write(Box::leak(camera).address());
        let manager = game.global::<*const *const [usize; 64]>(0x1_45c0_8f08);
        let mut functions = **manager.read();
        if functions[GET_DIRECTIONS] != DIRECTIONS {
            functions[GET_DIRECTIONS] = DIRECTIONS;
            let functions: &'static _ = Box::leak(Box::new(ptr::from_ref(Box::leak(Box::new(functions)))));
            manager.write(functions);
        }
    }
    let view = Mat4::from_cols(right.extend(0.0), up.extend(0.0), forward.extend(0.0), Vec4::W).transpose();
    View { view, projection: Mat4::IDENTITY, position: place, depths: [1.0, 1000.0] }
}

/// Sets the wind of the game, which takes a hundredth of its speed.
pub fn set_wind(game: &Game, wind: Vec3) {
    // SAFETY: the signature of `BSWindModifier::SetWind`.
    unsafe {
        let set_wind: unsafe extern "win64" fn(f32, f32) = game.function(0x1_41cb_bb10);
        set_wind(wind.length() / 100.0, wind.y.atan2(wind.x));
    }
}

/// Lets random numbers of the game begin anew.
pub fn seed(game: &Game, seed: u32) {
    // SAFETY: the signature of `BSRandom::Init`.
    unsafe { game.function::<unsafe extern "win64" fn(u32)>(0x1_41b1_2b10)(seed) };
}

/// Something in a scene of the game, and the number of its block.
pub type Pair<'a> = (usize, SceneObject<'a>);

/// The time from one step to the next.
pub const STEP: f32 = 0.031;

/// What is in the scene, in the order in which the game updates it, or nothing if the game has it in another way.
pub fn pairs<'a>(mesh: &Nif, root: SceneObject<'a>) -> Option<Vec<Pair<'a>>> {
    fn blocks(mesh: &Nif, number: usize, all: &mut Vec<usize>) {
        all.push(number);
        for child in mesh.blocks[number].node().iter().flat_map(|node| &node.children) {
            if let Some(child) = child.0.filter(|&child| is_needed(mesh.blocks[child].kind())) {
                blocks(mesh, child, all);
            }
        }
    }
    let mut numbers = Vec::new();
    blocks(mesh, mesh.roots[0].0?, &mut numbers);
    let objects = root.all();
    let is_same = |(&number, object): (&usize, &SceneObject)| {
        let name = mesh.blocks[number].placed().map(|placed| placed.object.name);
        name.is_some_and(|name| name.eq_ignore_ascii_case(&object.name()))
    };
    (numbers.len() == objects.len() && numbers.iter().zip(&objects).all(is_same))
        .then(|| numbers.into_iter().zip(objects).collect())
}

/// Where something is in the world, after the game has updated it.
pub fn in_world(object: SceneObject) -> Transform {
    const WORLD: usize = 0x70;
    // SAFETY: everything in a scene has its place in the world here.
    let [x, y, z, place] = unsafe { object.get::<[Vec4; 4]>(WORLD) };
    let rotation = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate());
    Transform { rotation, translation: place.truncate(), scale: place.w }
}

/// What tells a system of the game how far the camera is.
pub struct Distance(&'static mut Memory);

impl Distance {
    pub fn of(system: SceneObject) -> Self {
        const SHADER: usize = 0x138;
        const NODE: usize = 0x48;
        let (shader, node): (&mut Memory, &mut Memory) = (Box::leak(Memory::new()), Box::leak(Memory::new()));
        shader.set(NODE, node.address());
        // SAFETY: a `NiParticleSystem` has its shader here, and it has none yet, as the meshes are loaded without.
        unsafe { system.set(SHADER, shader.address()) };
        Self(node)
    }

    pub fn set(&mut self, distance: f32) {
        const PART_OF_7200: usize = 0x1b8;
        self.0.set(PART_OF_7200, distance / 7200.0);
    }
}

/// Lets the game forget that the number of particles had another factor in its last turn, which is a mistake that we do
/// not have.
pub fn forget_last_share(system: SceneObject) {
    const SHARE: usize = 0x188;
    const LAST_SHARE: usize = 0x18c;
    // SAFETY: a `NiParticleSystem` has both numbers.
    unsafe { system.set(LAST_SHARE, system.get::<f32>(SHARE)) };
}

/// Particles as numbers: position and radius, speed and size, color, axis and angle, and then frame, age and life span.
type Numbers = [Vec4; 5];

fn numbers(particle: &Particle) -> Numbers {
    [
        particle.position.extend(particle.radius),
        particle.velocity.extend(particle.size),
        particle.color,
        particle.axis.extend(particle.angle),
        Vec4::new(particle.frame.into(), particle.age, particle.life_span, 0.0),
    ]
}

/// The particles of a system of the game.
fn original(system: SceneObject) -> Vec<Numbers> {
    /// An item of a list of the system, if there is one for this.
    unsafe fn item<T: Copy + Default>(data: SceneObject, list: usize, index: usize) -> T {
        // SAFETY: the caller vouches for it.
        unsafe {
            let list = data.get::<*const T>(list);
            if list.is_null() { T::default() } else { list.add(index).read_unaligned() }
        }
    }
    // SAFETY: these are the fields of `NiParticleSystem` and its `NiPSysData`, which has a list for each of these, or
    // none, with as many items.
    unsafe {
        let data = system.at(0x160);
        let particle = |index| {
            let [speed_x, speed_y, speed_z, age, life_span, ..]: [f32; 8] = item(data, 0x90, index);
            [
                item::<Vec3>(data, 0x38, index).extend(item(data, 0x48, index)),
                Vec4::new(speed_x, speed_y, speed_z, item(data, 0x50, index)),
                item::<Vec4>(data, 0x40, index),
                item::<Vec3>(data, 0x60, index).extend(item(data, 0x58, index)),
                Vec4::new(item::<u8>(data, 0x70, index).into(), age, life_span, 0.0),
            ]
        };
        (0..usize::from(data.get::<u16>(0x14))).map(particle).collect()
    }
}

/// How many particles a system of the game has.
pub fn count_of(system: SceneObject) -> usize {
    original(system).len()
}

/// What the particles of a system can hit, as the last bit of a number can decide there where they go on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hits {
    Nothing,
    /// A plane that pulls them from both sides.
    Plane,
    Rectangles,
    /// Rectangles that take away what hits them.
    Ends,
    /// The original lets particles fly into a ball and turns them on the far side, which is fixed here. The test of
    /// particles that stand still compares them.
    Balls,
}

impl Hits {
    pub fn of(mesh: &Nif, system: usize) -> Self {
        let Block::NiParticleSystem(block) = &mesh.blocks[system] else { return Self::Nothing };
        const PLANE: u32 = 2;
        let is_plane = |&link: &Link| {
            let block = mesh.get(link);
            matches!(block, Some(Block::NiPSysBombModifier(pull)) if pull.symmetry == PLANE && pull.speed < 0.0)
        };
        let mut hits = if block.modifiers.iter().any(is_plane) { Self::Plane } else { Self::Nothing };
        let mut next = block.modifiers.iter().find_map(|&link| match mesh.get(link)? {
            Block::NiPSysColliderManager(manager) => Some(manager.collider),
            _ => None,
        });
        while let Some(block) = next.and_then(|link| mesh.get(link)) {
            next = match block {
                Block::NiPSysSphericalCollider(_) => return Self::Balls,
                Block::NiPSysPlanarCollider(rectangle) => Some(rectangle.collider.next),
                _ => None,
            };
            hits = match block {
                Block::NiPSysPlanarCollider(rectangle) if rectangle.collider.remove => Self::Ends,
                _ if hits == Self::Ends => Self::Ends,
                _ => Self::Rectangles,
            };
        }
        hits
    }
}

/// The particles of a system that were looked at, by how old they get. That is different for nearly all of them.
#[derive(Default)]
pub struct Tracks {
    /// The highest speed of each.
    pub seen: HashMap<u32, f32>,
    /// Those that went another way at some time. Where particles hit the edge of something or swirl, the last bit of a
    /// number decides.
    pub strays: HashSet<u32>,
    /// Whether there are not as many any more, where that can be. If there are as many as there can be then, only one of
    /// both makes new ones, and all random numbers after that are others.
    pub has_parted: bool,
}

impl Tracks {
    /// Compares our particles with those of the game, which have to be as many, in the same order. Gives how many there
    /// are.
    pub fn compare(&mut self, ours: &System, theirs: SceneObject, hits: Hits) -> Result<usize, String> {
        let found: Vec<_> = ours.particles().iter().map(numbers).collect();
        let expected = original(theirs);
        let id = |numbers: &Numbers| numbers[4].z.to_bits();
        if hits == Hits::Ends {
            // If one goes, the last one takes its place and is not looked at, so that it flies a part of a step less or
            // more. That can happen to each a few times, and it still has the same speed then.
            const FEW: f32 = 4.0;
            let by_id: HashMap<_, _> = found.iter().map(|found| (id(found), found)).collect();
            self.strays.extend(expected.iter().map(id).filter(|id| !by_id.contains_key(id)));
            for expected in &expected {
                if let Some(found) = by_id.get(&id(expected)) {
                    self.look_at(found, expected, FEW * STEP);
                }
            }
        } else if found.len() != expected.len() {
            return Err(format!("{} instead of {} particles", found.len(), expected.len()));
        } else if hits != Hits::Balls {
            found.iter().zip(&expected).for_each(|(found, expected)| self.look_at(found, expected, 0.0));
        }
        let most = 1 + self.seen.len() / if matches!(hits, Hits::Nothing | Hits::Balls) { 40 } else { 10 };
        if self.strays.len() > most {
            let example = found.iter().zip(&expected).find(|(_, expected)| self.strays.contains(&id(expected)));
            return Err(format!("{} of {} go another way, such as {example:?}", self.strays.len(), self.seen.len()));
        }
        self.has_parted = found.len() != expected.len();
        Ok(expected.len())
    }

    /// Notes whether a particle is somewhere else. It may be as far away as it flies in `gap` seconds.
    fn look_at(&mut self, found: &Numbers, expected: &Numbers, gap: f32) {
        /// How much they may differ, and by which part. The game has faster but less exact roots and sines. What that
        /// makes of a high speed is still there when the particle has slowed down.
        const TOLERANCE: (f32, f32) = (0.02, 0.005);
        let [position, velocity, color, axis, life] = *expected;
        let id = life.z.to_bits();
        let top_speed = self.seen.entry(id).or_default();
        *top_speed = top_speed.max(velocity.length());
        let sizes = [position.length(), *top_speed, color.length(), axis.length(), life.length()];
        let gaps = [velocity.length() * gap, 0.0, 0.0, 0.0, 0.0];
        let is_far = (0..sizes.len())
            .any(|part| found[part].distance(expected[part]) > TOLERANCE.0 + TOLERANCE.1 * sizes[part] + gaps[part]);
        if is_far {
            self.strays.insert(id);
        }
    }
}

/// A system of ours and the same one of the game.
pub struct Both<'a> {
    /// The number of its block.
    pub block: usize,
    pub ours: System,
    pub theirs: SceneObject<'a>,
    pub distance: Distance,
    pub tracks: Tracks,
}

/// The place of a thing that flies around.
pub fn flight(time: f32) -> Transform {
    let translation =
        Vec3::new(1000.0 + 200.0 * time, -2000.0 + 150.0 * (time * 1.3).sin(), 300.0 + 40.0 * time * time);
    Transform { rotation: Mat3::from_rotation_z(0.7 + 0.5 * time), translation, scale: 1.5 }
}

/// The wind and how far the camera is at a time.
pub fn surroundings(time: f32) -> Surroundings {
    let wind = Vec3::new(f32::cos(0.5), f32::sin(0.5), 0.0) * 40.0;
    Surroundings { wind, distance: 1000.0 * time }
}

/// The numbers of the blocks that are particle systems.
pub fn is_system(mesh: &Nif, block: usize) -> Option<Link> {
    matches!(mesh.blocks[block], Block::NiParticleSystem(_)).then_some(Link(Some(block)))
}
