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
    cloth::{Buffer, Cloth, Fabric, Moment, MovingCollider, Operator, Rule, Vertices, VolumeFrame, Wind},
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
            // The game does this in each frame, and only then adapts rules to the parts of a step.
            theirs.set_slowdown(1.0);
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

    /// Lets a first step go by, without its end, and gives the particles after it. Only then there is memory for all that
    /// a step needs.
    fn fall_once(&mut self) -> Particles {
        self.begin(STEP);
        self.theirs.run(self.operator, STEP);
        self.take_state();
        self.theirs.particles()
    }

    /// Lets both fall, between [`Self::begin`] and [`Self::end`].
    fn fall(&mut self, seconds: f32, winds: &[Wind]) {
        self.ours.step(&mut self.bones(), seconds, |operator, cloth, bones| {
            // The game has done all others for both.
            if let Operator::Simulate { parts, order } = operator {
                cloth.fall(&Moment { bones, seconds, winds }, *parts, order);
            }
        });
        self.theirs.run(self.operator, seconds);
    }

    /// Lets this wind blow at the game's cloth, which must be as fast as ours is.
    fn set_wind(&mut self, wind: Option<Wind>) {
        let wanted = wind.map(|wind| (wind.direction, wind.speeds, wind.frequency, wind.time));
        let theirs = self.theirs.set_wind(wanted);
        if let Some(ours) = wind.map(|wind| wind.velocity()) {
            assert!(theirs.distance(ours) <= theirs.length() * 1e-4, "{ours} and not {theirs}");
        }
    }

    /// Takes over what operators before the fall have put where the bones are: vertices, and particles that bones hold.
    fn take_skin(&mut self) {
        let positions = self.theirs.particles().positions;
        for (number, particle) in self.ours.fabric().clone().particles.iter().enumerate() {
            if particle.mass == 0.0 {
                self.ours.particles.positions[number] = positions[number];
            }
        }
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

    /// Puts all particles of both up to `far` units away from where they were in `around`, with any speed and normal.
    fn scatter(&mut self, around: &Particles, far: f32, random: &mut Random) {
        let mut particles = around.clone();
        for position in &mut particles.positions {
            *position += any_vector(random) * far;
        }
        for (previous, position) in particles.previous.iter_mut().zip(&particles.positions) {
            *previous = *position + any_vector(random) * 0.3;
        }
        // What bones hold never has any speed when particles fall.
        for (number, particle) in self.fabric().particles.iter().enumerate() {
            if particle.mass == 0.0 {
                particles.previous[number] = particles.positions[number];
            }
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

    /// How far normals are apart once both have calculated them from the same places.
    fn normals_apart(&mut self) -> f32 {
        self.theirs.face_triangles(self.operator);
        self.take_state();
        self.ours.particles.normals.fill(Vec3::ZERO);
        self.ours.face_triangles();
        furthest(&self.theirs.particles().normals, &self.ours.particles.normals)
    }

    /// How far colliders and the carrier are apart. Turns count as if something was 10 units away, and speeds as the way of
    /// a step.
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
        most
    }
}

fn any_vector(random: &mut Random) -> Vec3 {
    Vec3::from_array(array::from_fn(|_| random.signed_unit()))
}

fn any_rotation(random: &mut Random) -> Mat3 {
    Mat3::from_quat(Quat::from_scaled_axis(any_vector(random) * 3.0))
}

/// Any place up to `far` units away from a point, in all three directions.
fn any_place_near(point: Vec3, far: f32, random: &mut Random) -> Transform {
    Transform { rotation: any_rotation(random), translation: point + any_vector(random) * far, scale: 1.0 }
}

fn any_wind(random: &mut Random) -> Wind {
    Wind {
        direction: any_vector(random),
        speeds: [random.unit() * 500.0, random.unit() * 2000.0],
        frequency: random.unit() * 3.0,
        time: random.unit() * 100.0,
        ..Wind::default()
    }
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

/// How far something moved at most in many tries, and how far ours was from the game's.
#[derive(Debug, Default)]
struct Found {
    tries: u32,
    way: f32,
    apart: f32,
    /// The most that a difference was of the way, which counts as a unit if it is shorter.
    part: f32,
}

impl Found {
    fn add(&mut self, way: f32, apart: f32) {
        self.tries += 1;
        self.way = worst([self.way, way]);
        self.apart = worst([self.apart, apart]);
        self.part = worst([self.part, apart / way.max(1.0)]);
    }
}

/// Particles that are further apart than others, as they just touch a collider in one of both cloths. Its friction then
/// changes their speed in that one only.
#[derive(Debug, Default)]
struct Touching {
    particles: usize,
    of: usize,
}

impl Touching {
    /// What is not far for a particle in a single step, in units.
    const NEAR: f32 = 0.07;

    /// Looks at all particles of a cloth, and gives the most that all others are apart.
    fn add(&mut self, pair: &Pair) -> f32 {
        let theirs = pair.theirs.particles();
        let now = theirs.positions.iter().zip(&pair.ours.particles.positions);
        let before = theirs.previous.iter().zip(&pair.ours.previous);
        let aparts = now.zip(before).map(|(now, before)| worst([now, before].map(|(one, other)| one.distance(*other))));
        let (near, far): (Vec<_>, Vec<_>) = aparts.partition(|apart| *apart < Self::NEAR);
        self.particles += far.len();
        self.of += theirs.positions.len();
        assert!(far.iter().all(|apart| *apart < 1.0), "{}: {far:?}", pair.name);
        worst(near)
    }

    fn check(&self) {
        let Self { particles, of } = self;
        println!("{particles} of {of} particles just touch a collider");
        assert!(particles * 10_000 < *of, "{particles} of {of} are too many");
    }
}

/// The game takes reciprocal roots from a table of the processor, which are wrong by up to 0.04 %. Rules go through long
/// chains of particles, which makes more of that.
const PART_OF_WAY: f32 = 0.01;

#[test]
#[ignore = "needs the game's executable and files"]
fn each_rule_alone_does_the_same() {
    let game = game();
    let mut random = Random::new(1);
    let mut found = BTreeMap::<_, Found>::new();
    for clothing in &*CLOTHING {
        for mut pair in Body::new(&game, clothing, &mut random).cloths {
            let start = pair.fall_once();
            let bones = pair.bones();
            for number in 0..pair.fabric().rules.len() {
                // Files have no flat bends, so some are made here.
                for is_flat in [false, true] {
                    let mut fabric = Fabric::clone(pair.fabric());
                    if let Rule::Bends { has_rest, .. } = &mut fabric.rules[number] {
                        assert!(*has_rest || is_flat, "{} has flat bends", pair.name);
                        *has_rest = !is_flat;
                        pair.theirs.set_rest(number, *has_rest);
                    } else if is_flat {
                        continue;
                    }
                    let rule = fabric.rules[number].clone();
                    pair.ours = Cloth::new(Arc::new(fabric), &Pose::default());
                    for far in [0.1, 0.5, 3.0, 20.0] {
                        // Bends throw crumpled cloth millions of units away.
                        if far > 3.0 && matches!(rule, Rule::Bends { .. }) {
                            continue;
                        }
                        pair.scatter(&start, far, &mut random);
                        let before = pair.theirs.particles().positions;
                        let (stiffness, keeps_speed) = (random.unit(), random.unit() < 0.5);
                        pair.theirs.apply_rule(number, stiffness, keeps_speed);
                        pair.ours.apply_rule(number, stiffness, keeps_speed, &bones);
                        let way = furthest(&before, &pair.theirs.particles().positions);
                        found.entry(kind(&rule)).or_default().add(way, pair.particles_apart());
                    }
                }
            }
            pair.end(STEP);
        }
    }
    println!("{found:#?}");
    assert!(found.len() >= 6, "most kinds are in the game's own files");
    for (kind, Found { way, part, .. }) in found {
        assert!(way > 0.05, "{kind} do nothing");
        assert!(part < PART_OF_WAY, "{kind} are {part} of the way apart");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn colliders_alone_do_the_same() {
    let game = game();
    let mut random = Random::new(2);
    let (mut touching, mut apart, mut moved) = (Touching::default(), 0.0, 0);
    for clothing in &*CLOTHING {
        for mut pair in Body::new(&game, clothing, &mut random).cloths {
            let start = pair.fall_once();
            for _ in 0..8 {
                // All colliders are among the particles, so that many of these are in them.
                pair.scatter(&start, 3.0, &mut random);
                let positions = pair.theirs.particles().positions;
                let colliders = pair.theirs.colliders().into_iter().map(|_| {
                    let near = positions[random.below(positions.len() as u32) as usize];
                    Collider {
                        place: any_place_near(near, 1.0, &mut random),
                        velocity: any_vector(&mut random) * 50.0,
                        spin: any_vector(&mut random) * 10.0,
                    }
                });
                pair.theirs.set_colliders(&colliders.collect::<Vec<_>>());
                pair.take_state();
                let seconds = STEP * (0.2 + random.unit());
                pair.theirs.collide(seconds);
                pair.ours.collide(seconds);
                let theirs = pair.theirs.particles().positions;
                moved += positions.iter().zip(&theirs).filter(|(before, after)| before != after).count();
                apart = worst([apart, touching.add(&pair)]);
            }
            pair.end(STEP);
        }
    }
    println!("{moved} particles were in a collider, and {apart} apart");
    assert!(moved > 10_000);
    touching.check();
}

#[test]
#[ignore = "needs the game's executable and files"]
fn falling_wind_and_normals_alone_are_the_same() {
    let game = game();
    let mut random = Random::new(3);
    let [mut still, mut windy, mut normals] = [(); 3].map(|()| Found::default());
    let (mut flipped, mut as_in_files) = (0, 0.0_f32);
    for clothing in &*CLOTHING {
        for mut pair in Body::new(&game, clothing, &mut random).cloths {
            let start = pair.fall_once();
            as_in_files = as_in_files.max(pair.normals_apart());
            // Only few cloths have triangles of both kinds.
            let mut fabric = Fabric::clone(pair.fabric());
            fabric.triangles.iter_mut().for_each(|triangle| triangle.is_flipped = random.unit() < 0.3);
            pair.theirs.set_flips(&fabric.triangles.iter().map(|triangle| triangle.is_flipped).collect::<Vec<_>>());
            pair.ours = Cloth::new(Arc::new(fabric), &Pose::default());
            let Operator::Simulate { parts, .. } = pair.fabric().operators[pair.operator] else { unreachable!() };
            let part = STEP / parts as f32;
            for round in 0..6 {
                pair.scatter(&start, 1.0, &mut random);
                let wind = (round % 2 == 0).then(|| any_wind(&mut random));
                pair.set_wind(wind);
                let before = pair.theirs.particles().positions;
                pair.theirs.advance(pair.operator, STEP, part);
                pair.ours.advance(part, wind.as_slice());
                let way = furthest(&before, &pair.theirs.particles().positions);
                let found = if wind.is_some() { &mut windy } else { &mut still };
                found.add(way, pair.particles_apart());

                normals.add(1.0, pair.normals_apart());
                flipped += pair.fabric().triangles.iter().filter(|triangle| triangle.is_flipped).count();
            }
            pair.set_wind(None);
            pair.end(STEP);
        }
    }
    println!("without wind: {still:?}\nwith wind: {windy:?}\nnormals: {normals:?}, with {flipped} flipped triangles");
    // Nothing is approximated but the length of normals. Places are up to 500 units from the middle of the world.
    assert!(still.way > 0.1 && still.apart < 0.0002);
    assert!(windy.way > still.way && windy.apart < 0.0002);
    assert!(normals.apart < 0.001);
    assert!(as_in_files < 0.001, "{as_in_files} between normals, with triangles that face as their files say");
}

#[test]
#[ignore = "needs the game's executable and files"]
fn a_bone_takes_cloth_along_as_in_the_game() {
    let game = game();
    let mut random = Random::new(4);
    let mut found = Found::default();
    for clothing in &*CLOTHING {
        for mut pair in Body::new(&game, clothing, &mut random).cloths {
            let Some(carrier) = pair.fabric().carrier else { continue };
            let start = pair.fall_once();
            // From what nobody notices to what is faster than all limits.
            for size in [0.001, 0.03, 0.3, 3.0, 20.0] {
                pair.scatter(&start, 0.1, &mut random);
                let before = pair.theirs.particles().positions;
                let from = any_place_near(before[0], 20.0, &mut random);
                let turn = Mat3::from_quat(Quat::from_scaled_axis(any_vector(&mut random) * size * 0.1));
                let to = Transform {
                    rotation: turn * from.rotation,
                    translation: from.translation + any_vector(&mut random) * size,
                    scale: 1.0,
                };
                pair.theirs.carry(pair.operator, [&from, &to], STEP);
                pair.ours.carried_from = matrix(&from);
                pair.ours.carry(&carrier, matrix(&to), STEP);
                assert_eq!(pair.ours.carried_from, matrix(&to));
                found.add(furthest(&before, &pair.theirs.particles().positions), pair.particles_apart());
            }
            pair.end(STEP);
        }
    }
    println!("{found:?}");
    // The game gets small angles from their cosine, which has few digits for that.
    assert!(found.way > 50.0 && found.apart < 0.05);
}

/// Colliders do not follow a bone that turns by less than a certain angle.
#[test]
#[ignore = "needs the game's executable and files"]
fn colliders_leave_small_turns_out() {
    let game = game();
    let mut random = Random::new(6);
    let clothing = &CLOTHING[0];
    for mut pair in Body::new(&game, clothing, &mut random).cloths {
        let (bone, offset) = pair.fabric().colliders[0].bone.expect("a collider on a bone");
        for (angle, turns) in [(0.0006, false), (0.0008, true)] {
            pair.begin(STEP);
            pair.take_skin();
            let place = any_place_near(Vec3::ZERO, 10.0, &mut random);
            let mut colliders = pair.theirs.colliders();
            colliders[0].place = transform(&(matrix(&place) * offset));
            pair.theirs.set_colliders(&colliders);
            pair.take_state();
            let turned = Affine3A::from_axis_angle(any_vector(&mut random).normalize(), angle) * matrix(&place);
            pair.theirs.set_matrix(bone, turned.into());
            pair.fall(STEP, &[]);
            let spins = [pair.theirs.colliders()[0].spin, pair.ours.colliders[0].velocity.angular];
            assert_eq!(spins.map(|spin| spin != Vec3::ZERO), [turns; 2], "{angle}: {spins:?}");
            pair.end(STEP);
        }
    }
}

/// Every step begins with the same state, also in slow motion and in wind.
#[test]
#[ignore = "needs the game's executable and files"]
fn whole_steps_are_the_same() {
    let game = game();
    let mut random = Random::new(5);
    let (mut touching, mut apart, mut places) = (Touching::default(), 0.0, 0.0);
    for clothing in &*CLOTHING {
        let mut body = Body::new(&game, clothing, &mut random);
        for step in 0..24 {
            body.pose(any_vector(&mut random), (step as f32 * 0.2).sin() * 0.1);
            let slowdown = [1.0, 3.0, 1.5, 1.0][step / 6];
            let wind = (step % 2 == 0).then(|| any_wind(&mut random));
            for pair in &mut body.cloths {
                pair.theirs.set_slowdown(slowdown);
                pair.ours.slowdown = slowdown;
                pair.set_wind(wind);
                pair.begin(STEP * slowdown);
                pair.take_state();
                pair.fall(STEP * slowdown, wind.as_slice());
                apart = worst([apart, touching.add(pair)]);
                places = worst([places, pair.places_apart()]);
                pair.end(STEP * slowdown);
                pair.set_wind(None);
            }
        }
    }
    println!("particles are {apart} apart, and colliders and carriers {places}");
    // That is 0.05 degrees in a step: the game gets small angles from their cosine, which has few digits for that.
    assert!(places < 0.01);
    touching.check();
}

/// Ours gets nothing of the game's state here but what bones do to it.
///
/// Small differences grow whenever a particle just touches a collider, so no cloth stays the same forever. But neither
/// does the game's own, if it begins a little elsewhere. Ours may not part sooner than that.
#[test]
#[ignore = "needs the game's executable and files"]
fn cloth_falls_like_in_the_game_for_many_steps() {
    const STEPS: u32 = 300;
    /// After these, the body stands still.
    const MOVING: u32 = 150;
    /// How far a particle of the game's second cloth is elsewhere at first. Rules are about as exact as this.
    const ELSEWHERE: f32 = 0.0005;
    /// What one can begin to see.
    const PARTED: f32 = 0.1;

    /// How often one cloth parts from another.
    #[derive(Default)]
    struct Parting {
        /// For each cloth, the first step after which it is further than [`PARTED`] away.
        first: Vec<u32>,
        /// How far it is away at the end.
        ends: Vec<f32>,
    }

    impl Parting {
        fn report(&mut self, who: &str) -> (usize, [f32; 2]) {
            self.first.sort_unstable();
            self.ends.sort_unstable_by(f32::total_cmp);
            let together = self.first.iter().filter(|first| **first == STEPS).count();
            let count = self.ends.len();
            let ends = [self.ends[count / 2], self.ends[count * 9 / 10]];
            println!(
                "{who}: {together} of {count} never part, others from step {:?} on. At the end half of them are at most \
                 {} units apart, and nine of ten {}. The last ones: {:?}",
                &self.first[..8.min(count)],
                ends[0],
                ends[1],
                &self.ends[count.saturating_sub(4)..]
            );
            (together, ends)
        }
    }

    let game = game();
    let [mut ours, mut shifted] = [(); 2].map(|()| Parting::default());
    // All take a while in debug.
    let every = if std::env::var_os("F4_ALL_CLOTH").is_some() { 1 } else { 3 };
    for (seed, clothing) in (1..).zip(CLOTHING.iter().step_by(every)) {
        let [mut body, mut other] = [(); 2].map(|()| Body::new(&game, clothing, &mut Random::new(seed)));
        let mut random = Random::new(seed);
        for pair in &mut other.cloths {
            let mut particles = pair.theirs.particles();
            particles.positions.iter_mut().for_each(|position| *position += any_vector(&mut random) * ELSEWHERE);
            pair.theirs.set_particles(&particles);
        }
        let mut first = vec![[STEPS; 2]; body.cloths.len()];
        let mut ends = vec![[0.0; 2]; body.cloths.len()];
        for step in 0..STEPS {
            let way = if step < MOVING { any_vector(&mut random) * 0.5 + Vec3::X } else { Vec3::ZERO };
            let swing = (step.min(MOVING) as f32 * 0.1).sin() * 0.1;
            [&mut body, &mut other].into_iter().for_each(|body| body.pose(way, swing));
            for (number, (pair, other)) in body.cloths.iter_mut().zip(&mut other.cloths).enumerate() {
                pair.begin(STEP);
                pair.take_skin();
                pair.fall(STEP, &[]);
                other.begin(STEP);
                other.theirs.run(other.operator, STEP);
                let theirs = pair.theirs.particles().positions;
                let others = [&pair.ours.particles.positions, &other.theirs.particles().positions];
                ends[number] = others.map(|others| furthest(&theirs, others));
                for (first, apart) in first[number].iter_mut().zip(ends[number]) {
                    if apart > PARTED || apart.is_nan() {
                        *first = step.min(*first);
                    }
                }
                pair.end(STEP);
                other.end(STEP);
            }
        }
        for (first, ends) in first.into_iter().zip(ends) {
            for ((parting, first), end) in [&mut ours, &mut shifted].into_iter().zip(first).zip(ends) {
                parting.first.push(first);
                parting.ends.push(end);
            }
        }
    }
    let (ours_together, [middle, nine_tenths]) = ours.report("ours and the game's");
    let (shifted_together, _) = shifted.report("the game's and the same a little elsewhere");
    assert!(ours_together * 4 > shifted_together * 3, "{ours_together} and {shifted_together} stay together");
    assert!(middle < 0.02 && nine_tenths < PARTED);
}
