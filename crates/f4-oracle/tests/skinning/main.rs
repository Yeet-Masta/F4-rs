//! Skeletons, poses and skins of the owner's files, compared with what the game does with them.
//!
//! The game itself loads the mesh of a skeleton and those of a body, moves the bones to a pose, looks for the bones of
//! each skin and works out their matrices, the sphere around the skin and its corners.

mod clothes;
mod drawing;
mod things;

use std::{
    collections::{BTreeMap, BTreeSet, HashMap},
    ffi::{CString, c_void},
    fs, ptr,
    sync::{LazyLock, Once},
};

use f4_animation::{Animation, Contents, Pose, Skeleton};
use f4_core::{
    maths::{Sphere, Transform},
    name::Name,
    random::Random,
};
use f4_formats::{
    hkx::Packfile,
    nif::{Block, Nif, shape::TriShape},
    plugin,
};
use f4_forms::{
    Forms,
    form::FormId,
    load_order::{ADD_ONS, Found, LoadOrder},
};
use f4_oracle::{
    data::{self, path_of},
    game::{Game, game},
    scenes::SceneObject,
    shading::{self, Memory},
};
use f4_platform::files::{Files, Settings, in_folder};
use f4_render::{skin, surface::bone_matrices};
use f4_scene::{
    actor::{Actor, Body, Project, Worn, models_on},
    mesh,
};
use glam::{Mat3, Quat, Vec3, Vec4};

/// The main plugin of the game, whose add-ons are in [`ADD_ONS`].
const MAIN: &str = "Fallout4.esm";

/// The records and files of the game and its official add-ons. Others would change what tests find.
struct Owned {
    forms: Forms,
    files: Files,
    /// The paths of all Havok files with animations below `Meshes`, in lower case and in order.
    animations: Vec<String>,
    /// The same for all meshes.
    meshes: Vec<String>,
}

static OWNED: LazyLock<Owned> = LazyLock::new(|| {
    let folder = data::folder();
    let mut files = Files::new(&folder);
    files.add_all(&Settings::default(), &ADD_ONS, &[]).unwrap();
    let names = [MAIN].into_iter().chain(ADD_ONS).filter(|name| folder.join(name).exists());
    let contents: HashMap<_, _> = names.map(|name| (name.to_owned(), fs::read(folder.join(name)).unwrap())).collect();
    let found = contents.iter().map(|(name, content)| {
        let written = fs::metadata(folder.join(name)).unwrap().modified().unwrap();
        Found { name: name.clone(), written, header: plugin::read(content).unwrap().0 }
    });
    let order = LoadOrder::new(found.collect(), &[], "").unwrap();
    let mut forms = Forms::default();
    for plugin in order.plugins() {
        forms.load(plugin, &contents[&plugin.name], None).unwrap();
    }
    let is_own = |name: &str| name.starts_with("Fallout4 - ") || name.starts_with("DLC");
    let archives = data::archives().into_iter();
    let archives = archives.filter(|(path, _)| is_own(&path.file_name().unwrap().to_string_lossy()));
    let paths = archives.flat_map(|(_, archive)| {
        archive.entries().iter().map(|entry| path_of(entry).to_ascii_lowercase()).collect::<Vec<_>>()
    });
    // A file can be in several archives.
    let paths: BTreeSet<_> = paths.filter_map(|path| path.strip_prefix(r"meshes\").map(str::to_owned)).collect();
    let (animations, others): (Vec<_>, Vec<_>) =
        paths.into_iter().partition(|path| path.contains(r"\animations\") && path.ends_with(".hkx"));
    let meshes = others.into_iter().filter(|path| path.ends_with(".nif")).collect();
    Owned { forms, files, animations, meshes }
});

fn read(path: &str) -> f4_formats::Result<Vec<u8>> {
    OWNED.files.read(&in_folder(path, r"Meshes\"))
}

/// A skeleton with the contents of its mesh.
struct Rig {
    mesh: Vec<u8>,
    skeleton: Skeleton,
    root: Option<Name>,
    project: Project,
}

/// Somebody, with the paths of what they wear.
struct Dressed {
    rig: Rig,
    models: Vec<String>,
}

impl Dressed {
    /// Nothing if files of the body are not there.
    fn new(body: &Body<'_>) -> Option<Self> {
        let models = body.models.iter().filter_map(|look| look.model.path.clone()).collect();
        let mesh = read(body.skeleton).ok()?;
        let project = Project::load(body.behavior, read).ok()?;
        let skeleton = read(&project.skeleton).ok()?;
        let skeleton = Contents::read(&Packfile::read(&skeleton).unwrap()).unwrap().skeletons.remove(0);
        Some(Self { rig: Rig { mesh, skeleton, root: body.root, project }, models })
    }
}

/// Every race, once for each skeleton with the same body.
fn races() -> Vec<Dressed> {
    let forms = &OWNED.forms;
    let mut races = BTreeMap::new();
    for body in forms.races.iter().filter_map(|race| Body::of_race(race, forms)) {
        if let Some(dressed) = Dressed::new(&body) {
            races.insert((body.skeleton.to_ascii_lowercase(), dressed.models.clone()), dressed);
        }
    }
    races.into_values().collect()
}

/// People who wear many clothes at once, which do not even have to fit together. All clothes of the game are there.
fn wearers() -> Vec<Dressed> {
    const HUMAN: FormId = FormId(0x13746);
    /// So that files are found soon when something differs.
    const CLOTHES: usize = 10;
    let forms = &OWNED.forms;
    let human = forms.races.get(HUMAN).unwrap();
    let body = Body::of_race(human, forms).unwrap();
    let armor: Vec<_> = forms.armor.iter().collect();
    let wearers = armor.chunks(CLOTHES).enumerate().map(|(number, clothes)| {
        let models = clothes.iter().flat_map(|piece| models_on([*piece], human, number % 2 == 0, forms));
        Dressed::new(&Body { models: models.collect(), ..body.clone() }).unwrap()
    });
    wearers.collect()
}

/// Some animations of a project, which replace the whole pose.
fn animations(project: &Project, random: &mut Random, count: usize) -> Vec<Animation> {
    let (folder, _) = project
        .skeleton
        .to_ascii_lowercase()
        .rsplit_once(r"\characterassets\")
        .map_or_else(|| (String::new(), ()), |(folder, _)| (format!(r"{folder}\animations\"), ()));
    let paths: Vec<_> = OWNED.animations.iter().filter(|path| path.starts_with(&folder)).collect();
    if paths.is_empty() {
        return Vec::new();
    }
    let chosen = (0..count).map(|_| paths[random.below(u32::try_from(paths.len()).unwrap()) as usize]);
    let contents = chosen.map(|path| Contents::read(&Packfile::read(&read(path).unwrap()).unwrap()).unwrap());
    contents.flat_map(|contents| contents.animations).collect()
}

fn any_place(random: &mut Random) -> Transform {
    let turn = [(); 4].map(|()| random.between(-1.0, 1.0));
    Transform {
        rotation: Mat3::from_quat(Quat::from_array(turn).normalize()),
        translation: Vec3::from([(); 3].map(|()| random.between(-1000.0, 1000.0))),
        scale: random.between(0.5, 2.0),
    }
}

/// A `hkQsTransformf`.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct Qs([Vec4; 3]);

/// A `BSTArray` or the like: where its items are, its capacity and its size.
type List = (usize, u64, u64);

fn list<T>(items: &[T]) -> List {
    (items.as_ptr() as usize, items.len() as u64, items.len() as u64)
}

/// Classes of blocks that have a place or belong to a skin.
fn is_needed(class: &str) -> bool {
    ["Node", "TriShape", "BSSkin"].iter().any(|part| class.contains(part))
}

/// Somebody in the game: the mesh of a skeleton whose bones move.
struct Theirs<'a> {
    game: &'a Game,
    scene: SceneObject<'a>,
    /// The bone for what belongs to no other.
    root: SceneObject<'a>,
    /// For each bone of the skeleton, a node and -1, or 0 if there is none.
    mapping: Vec<(usize, i64)>,
}

impl<'a> Theirs<'a> {
    fn new(game: &'a Game, rig: &Rig) -> Self {
        let scene = game.load_scene(rig.mesh.clone(), is_needed);
        // The first scene makes the game ready for more classes.
        static READY: Once = Once::new();
        READY.call_once(|| {
            // SAFETY: these let the game load three more classes and skins, as it does when it starts.
            unsafe {
                let register: unsafe extern "win64" fn(*const i8, usize) = game.function(0x1_41bb_a390);
                register(c"BSSubIndexTriShape".as_ptr(), 0x1_41cd_4e50);
                register(c"BSMeshLODTriShape".as_ptr(), 0x1_428b_d030);
                register(c"BSBlastNode".as_ptr(), 0x1_41cc_0440);
                game.function::<unsafe extern "win64" fn()>(0x1_41bb_3e50)();
            }
        });
        let names: Vec<_> = rig.skeleton.bones().iter().map(|bone| CString::new(&*bone.name).unwrap()).collect();
        // A `hkaSkeleton` has a list of bones here, each of which has its name and whether it is locked.
        let bones: Vec<_> = names.iter().map(|name| (name.as_ptr() as usize, 0_usize)).collect();
        let mut skeleton = Memory::new();
        skeleton.set(40, (bones.as_ptr(), u32::try_from(bones.len()).unwrap()));
        let mut mapping: List = (0, 0, 0);
        let project = 0_usize;
        // SAFETY: the signature of `BShkbUtils::CreateBoneMapping`, which only reads the names of the bones, and keeps
        // the list. It does not use the name of the project.
        let mapping = unsafe {
            let create: unsafe extern "win64" fn(*const usize, *const Memory, usize, *mut List) =
                game.function(0x1_4170_4610);
            create(&raw const project, &raw const *skeleton, scene.address(), &raw mut mapping);
            std::slice::from_raw_parts(mapping.0 as *const (usize, i64), names.len()).to_vec()
        };
        let root = rig.root.and_then(|name| scene.all().into_iter().find(|object| Name::new(&object.name()) == name));
        Self { game, scene, root: root.unwrap_or(scene), mapping }
    }

    fn take(&self, pose: &Pose) {
        let pose: Vec<_> = pose
            .bones
            .iter()
            .map(|bone| Qs([bone.translation.extend(0.0), Vec4::from(bone.rotation), bone.scale.extend(0.0)]))
            .collect();
        let mapping = list(&self.mapping);
        let project = 0_usize;
        // SAFETY: the signature of `BShkbUtils::SyncSceneGraphs`. The pose has a place for each bone of the list.
        unsafe {
            let sync: unsafe extern "win64" fn(*const Qs, *const List, i32, *const usize) =
                self.game.function(0x1_4170_4940);
            sync(pose.as_ptr(), &raw const mapping, -1, &raw const project);
        }
        self.scene.update(None);
    }

    /// Lets the bones move each skin of a mesh.
    fn wear(&self, file: Vec<u8>) -> Vec<Skin<'a>> {
        let shapes = self.game.load_scene(file, is_needed).all().into_iter().filter(|object| object.is("BSGeometry"));
        let skins: Vec<_> = shapes.filter_map(|shape| Skin::of(self.game, shape)).collect();
        skins.iter().for_each(|skin| self.bind(skin.skin));
        self.scene.update(None);
        skins
    }

    /// Looks for the bones of a skin in the skeleton.
    fn bind(&self, skin: SceneObject<'_>) {
        // The closure gets the `BipedAnim` with its root, the skin and the number of the bone.
        let owner = [0, self.root.address()];
        let skin_address = skin.address();
        let mut index = 0_u32;
        let closure = (&raw const owner, &raw const skin_address, &raw mut index);
        // SAFETY: a skin has its bones here, and how many there are. The signature is that of the closure in
        // `BipedAnim::AttachSkinnedObject` for each of them, which changes these lists but not their size. The skin needs
        // to know in which space it is.
        unsafe {
            let bones: Vec<usize> = list_of(skin, 0x10);
            let bind: unsafe extern "win64" fn(*const c_void, *const usize) -> u32 = self.game.function(0x1_401c_4fc0);
            for bone in &bones {
                bind((&raw const closure).cast(), bone);
            }
            skin.set(0x48, self.scene.address());
        }
    }
}

/// The items of a `BSTArray` in an object.
///
/// # Safety
///
/// The object must have one with such items there.
unsafe fn list_of<T: Copy>(object: SceneObject<'_>, offset: usize) -> Vec<T> {
    // SAFETY: the caller vouches for it.
    unsafe {
        let (items, count) = (object.get::<*const T>(offset), object.get::<u32>(offset + 0x10));
        (0..count as usize).map(|index| items.add(index).read()).collect()
    }
}

/// A shape in the game with its skin.
struct Skin<'a> {
    game: &'a Game,
    shape: SceneObject<'a>,
    skin: SceneObject<'a>,
}

impl<'a> Skin<'a> {
    /// The skin of a shape, if it has one.
    fn of(game: &'a Game, shape: SceneObject<'a>) -> Option<Self> {
        // SAFETY: a `BSGeometry` has its skin here, and a skin how many bones it has.
        let (skin, bones) = unsafe {
            let skin = shape.at(0x140);
            if skin.address() == 0 {
                return None;
            }
            (skin, skin.get::<u32>(0x38) as usize)
        };
        // SAFETY: these are the fields for what is allocated.
        unsafe {
            // Where the matrices go, those of the last picture too, and how many bytes there are for them. The game would
            // ask for memory in a way that is not ready here. Everything else of a scene stays as well.
            for offset in [0xa0, 0xa8] {
                skin.set(offset, Vec::leak(vec![Vec4::ZERO; bones * 3]).as_mut_ptr());
            }
            skin.set(0xb8, u32::try_from(bones * size_of::<[Vec4; 3]>()).unwrap());
        }
        Some(Self { game, shape, skin })
    }

    fn matrices(&self) -> Vec<f32> {
        /// How many pictures the game has drawn. It only works out the matrices anew for the next one.
        const LAST_PICTURE: usize = 0xbc;
        // SAFETY: the signature of `BSGraphics::Utility::CalculateBoneMatrices`. Then the skin has them here, with 12
        // numbers for each bone.
        unsafe {
            let bones = self.skin.get::<u32>(0x38) as usize;
            self.skin.set(LAST_PICTURE, u32::MAX);
            self.game.function::<unsafe extern "win64" fn(usize)>(0x1_41d2_3a20)(self.shape.address());
            std::slice::from_raw_parts(self.skin.get::<*const f32>(0xa0), bones * 12).to_vec()
        }
    }

    /// The sphere around it, in the space of the whole scene.
    fn bound(&self) -> Sphere {
        let mut bound = Qs([Vec4::ZERO; 3]);
        // SAFETY: the signature of `BSSkin::Instance::UpdateModelBound`, which writes four numbers.
        unsafe {
            let update: unsafe extern "win64" fn(usize, *mut Qs) = self.game.function(0x1_41bb_3090);
            update(self.skin.address(), &raw mut bound);
        }
        Sphere { center: bound.0[0].truncate(), radius: bound.0[0].w }
    }

    /// Where its corners are in the world.
    fn corners(&self, shape: &TriShape) -> Vec<Vec3> {
        let mut corners = vec![Vec4::ZERO; usize::from(shape.vertex_count)];
        let mut access = [0_usize; 8];
        access[5] = shape.vertices.as_ptr() as usize;
        // SAFETY: the signature of `BSGraphics::Utility::ApplySkinningToGeometry`, which is given the corners and has
        // room for the new ones. The shape has its own place here, from which they are counted.
        unsafe {
            let apply: unsafe extern "win64" fn(usize, *mut Vec4, *mut Vec4, *const usize) =
                self.game.function(0x1_41d2_a9d0);
            apply(self.shape.address(), corners.as_mut_ptr(), ptr::null_mut(), access.as_ptr());
            let origin = Vec3::from(self.shape.get::<[f32; 3]>(0xa0));
            corners.into_iter().map(|corner| corner.truncate() + origin).collect()
        }
    }
}

/// How far two numbers can be apart that both follow from places a few thousand units away.
const NEAR: f32 = 5e-3;

#[test]
#[ignore = "needs the game's executable and files"]
fn races_move_as_in_the_game() {
    let (_, skins) = compare_all(&races(), 3);
    assert!(skins > 300);
}

/// Some clothes have bones that people do not.
#[test]
#[ignore = "needs the game's executable and files"]
fn clothes_move_as_in_the_game() {
    let (added, skins) = compare_all(&wearers(), 2);
    assert!(added > 1000 && skins > 1000);
}

/// Nodes can say that animations do not change where they are along an axis, or their size.
#[test]
#[ignore = "needs the game's executable and files"]
fn flags_of_nodes_keep_places() {
    /// Where a node has its flags in the game. The ones for this are four of them.
    const FLAGS: usize = 0x108;
    const KEPT: u32 = 0xf_0000;
    let mut random = Random::new(2);
    let game = game();
    for Dressed { rig, .. } in races().iter().step_by(20) {
        let mut file = Nif::read(&rig.mesh).unwrap();
        let theirs = Theirs::new(&game, rig);
        for block in &mut file.blocks {
            let Block::NiNode(node) = block else { continue };
            node.placed.flags = node.placed.flags & !KEPT | random.number() & KEPT;
            let name = node.placed.object.name;
            for object in theirs.scene.all().into_iter().filter(|object| Name::new(&object.name()) == name) {
                // SAFETY: everything that has a place has its flags here.
                unsafe { object.set(FLAGS, object.get::<u32>(FLAGS) & !KEPT | node.placed.flags & KEPT) };
            }
        }
        let mut ours = Actor::new(&file, &rig.skeleton, rig.root).unwrap();
        let mut kept = 0;
        for animation in animations(&rig.project, &mut random, 3) {
            let pose = animation.pose(random.between(0.0, animation.duration()), &rig.skeleton);
            ours.take(&pose);
            theirs.take(&pose);
            for object in theirs.scene.all().into_iter().filter(|object| object.is("NiNode")) {
                let Some(bone) = ours.find(Name::new(&object.name())) else { continue };
                let ours = ours.bone(bone);
                // SAFETY: and its place in the world here, of which the last four numbers are where it is and its size.
                let theirs = Vec4::from(unsafe { object.get::<[f32; 4]>(0xa0) });
                assert!(ours.translation.extend(ours.scale).abs_diff_eq(theirs, NEAR), "{}: {ours:?}", object.name());
                kept += 1;
            }
        }
        assert!(kept > 30, "only {kept} nodes");
    }
}

/// Compares all these people in several poses each. Gives how many bones came with what they wear, and how many skins
/// were compared.
fn compare_all(people: &[Dressed], poses: usize) -> (usize, usize) {
    let mut random = Random::new(1);
    let (mut added, mut skins) = (0, 0);
    let mut game = game();
    // SAFETY: `BSGraphics::Utility::LoadSSFMetadata` reads a file about cuts through the body, and says whether there is
    // one.
    unsafe { game.replace(0x1_41d2_a2f0, shading::nothing as *const c_void) };
    for Dressed { rig, models } in people {
        let file = Nif::read(&rig.mesh).unwrap();
        let mut ours = Actor::new(&file, &rig.skeleton, rig.root).unwrap();
        let theirs = Theirs::new(&game, rig);
        let bones = ours.bones().len();
        let mut worn = Vec::new();
        for contents in models.iter().filter_map(|path| read(path).ok()) {
            let mesh = Nif::read(&contents).unwrap();
            let parts = ours.wear(&mesh);
            worn.push((mesh, parts, theirs.wear(contents)));
        }
        added += ours.bones().len() - bones;
        for animation in animations(&rig.project, &mut random, poses) {
            let pose = animation.pose(random.between(0.0, animation.duration()), &rig.skeleton);
            let place = any_place(&mut random);
            ours.move_to(place);
            ours.take(&pose);
            theirs.scene.place(&place);
            theirs.take(&pose);
            skins += worn.iter().map(|(mesh, parts, theirs)| compare_mesh(&ours, parts, mesh, theirs)).sum::<usize>();
        }
    }
    println!("{} people, {added} bones with what they wear, {skins} skins", people.len());
    (added, skins)
}

/// Compares the skins of a mesh that somebody wears, and says how many there are.
fn compare_mesh(actor: &Actor, parts: &[Worn], mesh: &Nif, theirs: &[Skin]) -> usize {
    let skinned = |block: &usize| mesh.blocks[*block].shape().is_some_and(|shape| shape.geometry.skin.0.is_some());
    let parts = parts.iter().filter(|part| skinned(&part.block));
    let mut count = 0;
    for part in parts {
        let shape = mesh.blocks[part.block].shape().unwrap();
        let name = &shape.geometry.placed.object.name;
        let theirs = theirs.iter().filter(|skin| Name::new(&skin.shape.name()) == *name);
        let [theirs] = theirs.collect::<Vec<_>>()[..] else { continue };
        compare(actor, part, (mesh, shape), theirs);
        count += 1;
    }
    count
}

fn compare(actor: &Actor, part: &Worn, (mesh, shape): (&Nif, &TriShape), theirs: &Skin) {
    let name = &shape.geometry.placed.object.name;
    let bones: Vec<_> = actor.places(&part.hold).collect();
    let (matrices, original) = (bone_matrices(&bones), theirs.matrices());
    assert_eq!(matrices.len(), original.len());
    for (number, (ours, theirs)) in matrices.iter().zip(&original).enumerate() {
        assert!((ours - theirs).abs() < NEAR, "{name}, number {number}: {ours}, not {theirs}");
    }
    let fitted = mesh::fitted_bones(mesh, shape).unwrap();
    let spheres = bones
        .iter()
        .zip(&fitted.bones)
        .map(|(&bone, fitted)| (bone, fitted.bound.transformed(&fitted.transform.inverse())));
    let sphere = skin::bound(spheres).unwrap();
    let ours = sphere.transformed(&actor.place().inverse());
    let original = theirs.bound();
    assert!(
        ours.center.abs_diff_eq(original.center, NEAR) && (ours.radius - original.radius).abs() < NEAR,
        "{name}: {ours:?}, not {original:?}"
    );
    let ours = skin::corners(shape.geometry.layout, &shape.vertices, &bones).unwrap();
    for (number, (ours, theirs)) in ours.iter().zip(theirs.corners(shape)).enumerate() {
        // The files have rounded both, so that a corner can be a little outside.
        let outside = ours.distance(sphere.center) - sphere.radius;
        assert!(outside < 0.2 + sphere.radius * 1e-3, "{name}, corner {number} is {outside} outside");
        assert!(ours.abs_diff_eq(theirs, NEAR), "{name}, corner {number}: {ours}, not {theirs}");
    }
}
