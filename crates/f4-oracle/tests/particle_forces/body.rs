//! Particles of magic on somebody.

use std::{
    ffi::c_void,
    ptr,
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    archive::{Archive, Entry},
    nif::{Block, Nif, shape::TriShape},
};
use f4_oracle::{
    data::{archives, path_of},
    game::{Game, game},
    scenes::SceneObject,
    shading::{Memory, nothing},
};
use f4_scene::{
    mesh::{Part, parts},
    particles::{Body, BodyParticles, BodyPose, ShapePose},
};
use glam::{Mat3, Vec3};

use super::scene::{
    Distance, Hits, STEP, Sample, Tracks, flight, forget_last_share, in_world, is_loadable, is_needed, is_system,
    pairs, prepare, seed, set_camera, set_wind, surroundings, takes_all,
};

/// Meshes that have a skin and the bones for it, and one without bones.
const BODIES: [&str; 4] = [
    r"actors\character\characterassets\malebody.nif",
    r"actors\brahmin\characterassets\brahmin.nif",
    r"actors\radroach\characterassets\radroach.nif",
    r"effects\fxsteamvent01.nif",
];

/// What the game loads of a body.
fn is_of_body(class: &str) -> bool {
    ["NiNode", "BSTriShape", "BSSubIndexTriShape", "BSSkin::Instance", "BSSkin::BoneData"].contains(&class)
}

/// The shapes that particles come from.
fn skin_parts(mesh: &Nif) -> Vec<Part<'_>> {
    parts(mesh).into_iter().filter(|part| !part.shape.triangles.is_empty()).collect()
}

/// Gives a shape of the game what it would otherwise read back from the graphics card: a copy of its corners.
fn add_corners(game: &Game, object: SceneObject, shape: &TriShape) {
    use f4_formats::nif::shape::VertexPart::{Bones, Normal, Position};
    let layout = shape.geometry.layout;
    let at = |part| layout.offset(part).unwrap_or_default() as u32;
    let description = [layout.size() as u32, at(Position), at(Normal), at(Bones)];
    type Copy = unsafe extern "win64" fn(*const u8, *const [u16; 3], u32, u32, *const [u32; 4], bool) -> usize;
    // SAFETY: the signatures of `BSPositionData::CreateFromVertexIndexData`, which reads as many corners and triangles, and
    // of `NiObjectNET::AddExtraData`.
    unsafe {
        let data = game.function::<Copy>(0x1_41ba_a6c0)(
            shape.vertices.as_ptr(),
            shape.triangles.as_ptr(),
            shape.vertex_count.into(),
            shape.triangles.len() as u32 * 3,
            &raw const description,
            shape.geometry.skin.0.is_some(),
        );
        assert_ne!(data, 0, "no copy of the corners");
        game.function::<unsafe extern "win64" fn(usize, usize) -> bool>(0x1_41b9_78c0)(object.address(), data);
    }
}

/// Somebody here and in the game.
struct Somebody<'a> {
    mesh: Nif,
    root: SceneObject<'a>,
    /// The blocks of the nodes, and what the game has of each.
    nodes: Vec<(usize, SceneObject<'a>)>,
}

impl<'a> Somebody<'a> {
    fn new(game: &'a Game, contents: &[u8]) -> Result<Self, String> {
        let mesh = Nif::read(contents).map_err(|error| error.to_string())?;
        let root = game.load_scene(contents.to_vec(), is_of_body);
        let objects = root.all();
        let find = |name: &str| objects.iter().find(|object| object.name() == name).copied();
        for part in skin_parts(&mesh) {
            let object = find(&part.shape.geometry.placed.object.name).ok_or("a shape is missing")?;
            add_corners(game, object, part.shape);
        }
        let nodes = mesh.blocks.iter().enumerate().skip(1).filter_map(|(number, block)| {
            matches!(block, Block::NiNode(_)).then_some(())?;
            Some((number, find(&block.placed()?.object.name)?))
        });
        Ok(Self { nodes: nodes.collect(), root, mesh })
    }

    /// Lets both stand somewhere else and bend all bones.
    fn bend(&mut self, time: f32, scale: f32) -> Arc<BodyPose> {
        let place = Transform { scale, ..flight(time) };
        for (number, object) in &self.nodes {
            let Block::NiNode(node) = &mut self.mesh.blocks[*number] else { continue };
            let transform = &mut node.placed.transform;
            transform.rotation = Mat3::from_rotation_x(0.1 * (time * 3.0 + *number as f32).sin()) * transform.rotation;
            object.place(transform);
        }
        if let Block::NiNode(root) = &mut self.mesh.blocks[0] {
            root.placed.transform = Transform::IDENTITY;
        }
        self.root.place(&place);
        self.root.update(None);
        let shapes = skin_parts(&self.mesh).into_iter().map(|part| ShapePose {
            place: place * part.place.in_mesh(),
            bones: part.bones.iter().map(|&bone| place * bone).collect(),
        });
        Arc::new(BodyPose { root: in_world(self.root), shapes: shapes.collect() })
    }
}

/// The effect in the game: a `BSMagicShaderParticles`.
struct Effect {
    object: Box<Memory>,
}

impl Effect {
    /// Puts the particles in a scene onto somebody.
    fn new(game: &Game, particles: SceneObject, somebody: SceneObject, by_size: bool) -> Self {
        const ROOT: usize = 0x8;
        const BY_SIZE: usize = 0x13;
        let mut object = Memory::new();
        object.set(ROOT, particles.address());
        object.set(BY_SIZE, u8::from(by_size));
        // SAFETY: the signature of `BSMagicShaderParticles::Update3D`, and it has no filter.
        unsafe {
            let attach: unsafe extern "win64" fn(*const Memory, usize) = game.function(0x1_401c_c8c0);
            attach(&raw const *object, somebody.address());
        }
        Self { object }
    }

    fn stop(&self, game: &Game) {
        // SAFETY: the signature of `BSMagicShaderParticles::Stop`.
        unsafe {
            game.function::<unsafe extern "win64" fn(*const Memory)>(0x1_401c_ca40)(ptr::from_ref(&*self.object));
        };
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn particles_come_from_skins_as_in_the_game() {
    const STEPS: u16 = 160;
    const LAST: u16 = 110;
    // Some are in the archives of add-ons again.
    let archives = archives();
    let bodies = BODIES.map(|body| {
        let is_body = |entry: &&Entry| path_of(entry).to_ascii_lowercase().ends_with(body);
        let find =
            |(_, archive): &(_, Archive)| archive.entries().iter().find(is_body).map(|it| archive.read(it).unwrap());
        archives.iter().find_map(find).unwrap_or_else(|| panic!("no {body}"))
    });
    let [systems, particles, strays] = [(); 3].map(|()| AtomicUsize::new(0));
    let sample = Sample { within: r"effects\", one_of: 4, always: &["windswirl"] };
    sample.check("NiPSysMeshEmitter", |mesh, contents| {
        // These wait for somebody.
        let is_for_body =
            |block: &Block| matches!(block, Block::NiPSysMeshEmitter(emitter) if emitter.shapes.is_empty());
        if !mesh.blocks.iter().any(is_for_body) || !is_loadable(mesh) {
            return Ok(());
        }
        for (number, body) in bodies.iter().enumerate() {
            // On large ones, the game looks for the ages of new particles behind the last one.
            let by_size = number != 1;
            let mut game = game();
            // SAFETY: the signatures. The second would read the file with the parts of a body.
            unsafe {
                game.replace(0x1_41cd_5e40, nothing as *const c_void);
                game.replace(0x1_41d2_a2f0, nothing as *const c_void);
            }
            prepare(&game);
            let mut somebody = Somebody::new(&game, body)?;
            let mut pose = somebody.bend(0.0, 1.2);
            let root = game.load_scene(contents.clone(), is_needed);
            let place_root = |pose: &BodyPose| {
                let own = mesh.get(mesh.roots[0]).and_then(Block::placed).map(|it| it.transform).unwrap_or_default();
                root.place(&(Transform { scale: 1.0, ..pose.root } * own));
                root.update(None);
            };
            place_root(&pose);
            let effect = Effect::new(&game, root, somebody.root, by_size);
            let ours_body = Arc::new(Body::new(&skin_parts(&somebody.mesh), pose.root.scale));
            let mut ours = BodyParticles::new(mesh.clone(), &ours_body, &pose, by_size);
            let theirs: Vec<_> = pairs(mesh, root)
                .ok_or("other objects")?
                .into_iter()
                .filter(|&(block, _)| is_system(mesh, block).is_some())
                .collect();
            if ours.systems().len() != theirs.len() {
                return Err(format!("{} systems instead of {}", ours.systems().len(), theirs.len()));
            }
            let mut distances: Vec<_> = theirs.iter().map(|(_, system)| Distance::of(*system)).collect();
            let mut tracks: Vec<_> = theirs.iter().map(|_| Tracks::default()).collect();
            let seed_number = contents.len() as u32;
            seed(&game, seed_number);
            let mut random = Random::new(seed_number);
            for step in 0..STEPS {
                let time = f32::from(step) * STEP;
                if step == LAST {
                    effect.stop(&game);
                    ours.stop();
                }
                pose = somebody.bend(time, 1.2);
                place_root(&pose);
                let view = set_camera(&game, Mat3::from_rotation_x(time), Vec3::ZERO);
                let surroundings = surroundings(time);
                set_wind(&game, surroundings.wind);
                for (distance, (_, system)) in distances.iter_mut().zip(&theirs) {
                    distance.set(surroundings.distance);
                    forget_last_share(*system);
                }
                root.update(Some(time));
                ours.move_to(&pose);
                ours.look_from(&view);
                ours.update(time, &surroundings, &mut random);
                for ((ours, (block, theirs)), tracks) in ours.systems().iter().zip(&theirs).zip(&mut tracks) {
                    let found = tracks.compare(ours, *theirs, Hits::of(mesh, *block));
                    found.map_err(|error| format!("on body {number}, system {block}, step {step}: {error}"))?;
                }
            }
            systems.fetch_add(theirs.len(), Ordering::Relaxed);
            for tracks in tracks {
                particles.fetch_add(tracks.seen.len(), Ordering::Relaxed);
                strays.fetch_add(tracks.strays.len(), Ordering::Relaxed);
            }
        }
        Ok(())
    });
    let [systems, particles, strays] = [systems, particles, strays].map(AtomicUsize::into_inner);
    println!("{systems} systems, {particles} particles, {strays} strays");
    let least = if takes_all() { 90 } else { 12 };
    assert!(systems >= least && particles > 20 * least, "only {systems} systems with {particles} particles");
    assert!(strays <= 1 + particles / 1000, "{strays} of {particles} particles go another way");
}
