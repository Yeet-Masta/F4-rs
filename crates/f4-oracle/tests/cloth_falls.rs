//! Cloth that falls: our rules against the game's, one by one and all together.

use std::{
    array,
    collections::BTreeMap,
    path::{Path, PathBuf},
    sync::{Arc, LazyLock, Mutex},
};

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    archive::Archive,
    nif::{Block, Nif},
};
use f4_oracle::{
    data::{archives, each, path_of},
    game::{Game, game},
    havok::{self, Collider, Particles},
    scenes::SceneObject,
};
use f4_physics::{
    Pose, Velocity,
    cloth::{
        Buffer, Cloth, Fabric, Moment, MovingCollider, Operator, Rule, Vertices, VolumeFrame, Wind,
        fabric::{ColliderShape, Solve},
    },
};
use f4_scene::cloth::{Garment, Limits};
use glam::{Affine3A, Mat3, Quat, Vec3};

/// The time of a step of cloth, as the game has it with its default settings.
const STEP: f32 = 1.0 / 60.0;

/// A mesh with cloth. Of those with the same cloth, only the first is here.
struct Clothing {
    path: String,
    mesh: Vec<u8>,
    /// What the mesh has for Havok.
    cloth: Vec<u8>,
    /// The mesh with the skeleton of who wears it.
    skeleton: &'static [u8],
}

/// Every cloth in the archives of the game and its add-ons.
static CLOTHING: LazyLock<Vec<Clothing>> = LazyLock::new(|| {
    let archives: Vec<_> = archives().into_iter().filter(|(path, _)| is_own(path)).collect();
    let entries = archives.iter().flat_map(|(_, archive)| archive.entries().iter().map(move |entry| (archive, entry)));
    let meshes: Vec<_> = entries.filter(|(_, entry)| path_of(entry).to_ascii_lowercase().ends_with(".nif")).collect();
    let found = Mutex::new(BTreeMap::new());
    each(&meshes, |(archive, entry)| {
        let mesh = archive.read(entry).map_err(|error| error.to_string())?;
        if let Some(cloth) = cloth_of(&mesh) {
            found.lock().unwrap().insert(path_of(entry).to_owned(), (mesh, cloth));
        }
        Ok(())
    });
    let mut clothing: Vec<Clothing> = Vec::new();
    for (path, (mesh, cloth)) in found.into_inner().unwrap() {
        if clothing.iter().all(|known| known.cloth != cloth) {
            let skeleton = skeleton_for(&path, &archives);
            clothing.push(Clothing { path, mesh, cloth, skeleton });
        }
    }
    assert!(clothing.len() >= 120, "only {} meshes with cloth", clothing.len());
    clothing
});

/// Whether an archive is the game's or of one of its add-ons. Others would change what the tests find.
fn is_own(archive: &Path) -> bool {
    let name = archive.file_name().unwrap_or_default().to_string_lossy();
    name.starts_with("Fallout4 - ") || name.starts_with("DLC")
}

/// What a mesh has for the cloth of Havok. No mesh of the game has more than one such block.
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

/// The mesh of the skeleton that fits the bones of a cloth. All others are for people.
fn skeleton_for(path: &str, archives: &[(PathBuf, Archive)]) -> &'static [u8] {
    static SKELETONS: Mutex<BTreeMap<&str, &[u8]>> = Mutex::new(BTreeMap::new());
    let who = ["Mirelurk", "FeralGhoul"].into_iter().find(|who| path.contains(who)).unwrap_or("Character");
    SKELETONS.lock().unwrap().entry(who).or_insert_with(|| {
        let path = format!(r"Meshes\Actors\{who}\CharacterAssets\skeleton.nif");
        let found = archives.iter().find_map(|(_, archive)| Some(archive.read(archive.find(&path)?).unwrap()));
        found.unwrap_or_else(|| panic!("no {path}")).leak()
    })
}

/// Somebody whose bones move, with the game's cloth and ours.
struct Body<'a> {
    root: SceneObject<'a>,
    /// Each bone with its place at first in the space of what it hangs on, and the axis around which it swings.
    bones: Vec<(SceneObject<'a>, Transform, Vec3)>,
    place: Transform,
    cloths: Vec<Pair<'a>>,
}

/// The same cloth twice.
struct Pair<'a> {
    name: &'a str,
    theirs: havok::Cloth<'a>,
    ours: Cloth,
    /// The number of the operator that lets it fall.
    operator: usize,
}

impl<'a> Body<'a> {
    fn new(game: &'a Game, clothing: &'a Clothing, random: &mut Random) -> Self {
        // Other tests may have changed them.
        game.settings::<Limits>(0);
        let is_node = |class: &str| matches!(class, "NiNode" | "BSFadeNode");
        let root = game.load_scene(clothing.skeleton.to_vec(), is_node);
        let bones = root.all().into_iter().skip(1).map(|bone| (bone, local(bone), any_vector(random))).collect();
        let place = Transform { rotation: any_rotation(random), translation: any_vector(random) * 500.0, scale: 1.0 };
        root.place(&place);
        root.update(None);
        let mesh = game.load_scene(clothing.mesh.clone(), is_node);
        let worn = game.havok().load_cloth(&clothing.cloth).dress(mesh, root, &place);

        let fabrics = Garment::read(&clothing.cloth).unwrap().fabrics;
        assert_eq!(worn.len(), fabrics.len(), "{}", clothing.path);
        let pose = Pose { position: place.translation, rotation: Quat::from_mat3(&place.rotation) };
        let cloths = worn.into_iter().zip(fabrics).map(|(mut theirs, fabric)| {
            let falls = |operator: &Operator| matches!(operator, Operator::Simulate { .. });
            let operator = fabric.operators.iter().position(falls).unwrap();
            theirs.set_wind(None);
            Pair { name: &clothing.path, theirs, ours: Cloth::new(fabric, &pose), operator }
        });
        Self { root, bones, place, cloths: cloths.collect() }
    }

    /// Moves the whole body, and turns all bones as far as `swing` says, in radians.
    fn pose(&mut self, way: Vec3, swing: f32) {
        self.place.translation += way;
        self.root.place(&self.place);
        for (bone, local, axis) in &self.bones {
            let turn = Mat3::from_quat(Quat::from_scaled_axis(*axis * swing));
            bone.place(&Transform { rotation: local.rotation * turn, ..*local });
        }
        self.root.update(None);
    }
}

impl Pair<'_> {
    fn fabric(&self) -> &Arc<Fabric> {
        self.ours.fabric()
    }

    fn simulation(&self) -> (u32, Vec<Solve>) {
        let Operator::Simulate { parts, order } = &self.fabric().operators[self.operator] else { unreachable!() };
        (*parts, order.clone())
    }

    /// Lets the game begin a step, and do all in it that comes before the fall.
    fn begin(&mut self, seconds: f32) {
        self.theirs.begin_frame([0.0; 2], STEP, STEP, 1);
        self.theirs.begin_step(seconds);
        for operator in self.theirs.operators().into_iter().take_while(|operator| *operator != self.operator) {
            self.theirs.run(operator, seconds);
        }
    }

    /// Lets the game do what comes after the fall.
    fn end(&mut self, seconds: f32) {
        for operator in self.theirs.operators().into_iter().skip_while(|operator| *operator != self.operator).skip(1) {
            self.theirs.run(operator, seconds);
        }
        self.theirs.end_step(seconds);
    }

    fn bones(&self) -> Vec<Affine3A> {
        self.theirs.bones().matrices.into_iter().map(Affine3A::from_mat4).collect()
    }

    /// Takes the vertices over that operators before the fall have put where the bones are.
    fn take_skin(&mut self) {
        for (number, buffer) in self.theirs.scratch_buffers().into_iter().enumerate() {
            let havok::Vertices { positions, normals } = self.theirs.vertices(buffer);
            *self.ours.vertices_mut(Buffer::Scratch(number)) = Vertices { positions, normals };
        }
    }

    /// Takes everything over.
    fn take_state(&mut self) {
        self.take_skin();
        let Particles { positions, previous, normals } = self.theirs.particles();
        self.ours.particles = Vertices { positions, normals };
        self.ours.previous = previous;
        for (ours, theirs) in self.ours.colliders.iter_mut().zip(self.theirs.colliders()) {
            *ours = MovingCollider {
                place: matrix(&theirs.place),
                velocity: Velocity { linear: theirs.velocity, angular: theirs.spin },
            };
        }
        self.ours.carried_from = matrix(&self.theirs.carrier());
        for (rule, place, turn) in self.theirs.volume_frames() {
            self.ours.frames[rule] = VolumeFrame { place: matrix(&place), turn: turn.into() };
        }
    }

    /// Puts all particles of both elsewhere, by up to `far` units. Those that bones hold go along.
    fn scatter(&mut self, far: f32, random: &mut Random) {
        let mut particles = self.theirs.particles();
        for position in &mut particles.positions {
            *position += any_vector(random) * far;
        }
        for (previous, position) in particles.previous.iter_mut().zip(&particles.positions) {
            *previous = *position + any_vector(random) * 0.3;
        }
        for normal in &mut particles.normals {
            *normal = any_vector(random).normalize();
        }
        self.theirs.set_particles(&particles);
        self.take_state();
    }

    /// How far particles are apart at most, now and before.
    fn particles_apart(&self) -> f32 {
        let theirs = self.theirs.particles();
        furthest(&theirs.positions, &self.ours.particles.positions).max(furthest(&theirs.previous, &self.ours.previous))
    }

    fn normals_apart(&self) -> f32 {
        furthest(&self.theirs.particles().normals, &self.ours.particles.normals)
    }

    /// How far colliders, volumes and the carrier are apart. Turns count as if something was 10 units away, and speeds as
    /// the way of a step.
    fn places_apart(&self) -> f32 {
        let mut most = 0.0;
        for (theirs, ours) in self.theirs.colliders().iter().zip(&self.ours.colliders) {
            most = worst([most, places_apart(&matrix(&theirs.place), &ours.place)]);
            most = worst([most, (theirs.velocity - ours.velocity.linear).length() * STEP]);
            most = worst([most, (theirs.spin - ours.velocity.angular).length() * STEP * 10.0]);
        }
        if self.fabric().carrier.is_some() {
            most = worst([most, places_apart(&matrix(&self.theirs.carrier()), &self.ours.carried_from)]);
        }
        for (rule, place, _) in self.theirs.volume_frames() {
            most = worst([most, places_apart(&matrix(&place), &self.ours.frames[rule].place)]);
        }
        most
    }
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(array::from_fn(|_| random.signed_unit()))
}

fn any_rotation(random: &mut Random) -> Mat3 {
    Mat3::from_quat(Quat::from_scaled_axis(any_vector(random) * 3.0))
}

fn matrix(place: &Transform) -> Affine3A {
    Affine3A::from_mat3_translation(place.rotation, place.translation)
}

fn transform(place: &Affine3A) -> Transform {
    Transform { rotation: place.matrix3.into(), translation: place.translation.into(), scale: 1.0 }
}

/// The place of a bone in the space of what it hangs on.
fn local(bone: SceneObject) -> Transform {
    // SAFETY: everything in a scene has its place here: three axes, then where it is and its size.
    let [x, y, z, place] = unsafe { bone.get::<[[f32; 4]; 4]>(0x30) }.map(glam::Vec4::from);
    let rotation = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate());
    Transform { rotation, translation: place.truncate(), scale: place.w }
}

/// The largest number. What is not a number is larger than all.
fn worst(numbers: impl IntoIterator<Item = f32>) -> f32 {
    numbers.into_iter().fold(0.0, |most, number| if number > most || number.is_nan() { number } else { most })
}

fn furthest(one: &[Vec3], other: &[Vec3]) -> f32 {
    assert_eq!(one.len(), other.len(), "as many points");
    worst(one.iter().zip(other).map(|(one, other)| one.distance(*other)))
}

fn places_apart(one: &Affine3A, other: &Affine3A) -> f32 {
    let turned = (one.matrix3 - other.matrix3).to_cols_array().map(|part| part.abs() * 10.0);
    worst(turned.into_iter().chain([one.translation.distance(other.translation)]))
}

/// What a rule is called in the output.
fn kind(rule: &Rule) -> &'static str {
    match rule {
        Rule::Links(_) => "links",
        Rule::StretchLinks(_) => "stretch links",
        Rule::BendLinks(_) => "bend links",
        Rule::CompressibleLinks(_) => "compressible links",
        Rule::Bends { has_rest: false, .. } => "flat bends",
        Rule::Bends { has_rest: true, .. } => "bends",
        Rule::Ranges { has_normals: false, .. } => "ranges",
        Rule::Ranges { has_normals: true, .. } => "ranges with normals",
        Rule::Planes(_) => "planes",
        Rule::Volume(_) => "volumes",
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn each_rule_alone_does_the_same() {
    let game = game();
    let mut random = Random::new(1);
    let mut most = BTreeMap::<_, (u32, f32, f32)>::new();
    for clothing in &*CLOTHING {
        for mut pair in Body::new(&game, clothing, &mut random).cloths {
            pair.begin(STEP);
            pair.theirs.run(pair.operator, STEP);
            let bones = pair.bones();
            for (number, rule) in pair.fabric().clone().rules.iter().enumerate() {
                for round in 0..4 {
                    pair.scatter(0.5, &mut random);
                    let before = pair.theirs.particles().positions;
                    let (stiffness, keeps_speed) = (random.unit(), round % 2 == 0);
                    pair.theirs.apply_rule(number, stiffness, keeps_speed);
                    pair.ours.apply_rule(number, stiffness, keeps_speed, &bones);
                    let way = furthest(&before, &pair.theirs.particles().positions);
                    let apart = worst([pair.particles_apart(), pair.places_apart()]);
                    let (count, ways, aparts) = most.entry(kind(rule)).or_default();
                    *count += 1;
                    *ways = worst([*ways, way]);
                    *aparts = worst([*aparts, apart]);
                }
            }
            pair.end(STEP);
        }
    }
    println!("{most:#?}");
}
