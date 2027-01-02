//! The game's own cloth: hair and clothes of actors.
//!
//! [`Havok::load_cloth`] reads the data of a mesh, and [`ClothFile::dress`] puts the cloth on the bones of a scene that
//! [`Game::load_scene`](crate::game::Game::load_scene) has loaded. Each [`Cloth`] gets a world of its own, in which it is
//! the only one. [`Cloth::begin_frame`] and [`Cloth::step`] then do what the game does in a frame. The parts of a step can
//! also be had one by one: [`Cloth::begin_step`] takes the bones of the scene, [`Cloth::run`] is a single operator, and
//! [`Cloth::end_step`] gives bones back to the scene.
//!
//! What happens while cloth falls is in `parts`, such as [`Cloth::apply_rule`].
//!
//! Lengths are in the units of the game, unlike in the rest of its Havok. What is made here stays as long as the process.

mod parts;

use std::{iter, mem::MaybeUninit, ptr, sync::Once};

use f4_animation::Placement;
use f4_core::maths::Transform;
use glam::{Mat3, Mat4, Quat, Vec3};

use super::{Array, Havok, Place, Vector, ask, call};
use crate::{game::text, scenes::SceneObject, shading::Memory};

/// The cloth in a mesh, a `BSClothExtraData`.
#[derive(Clone, Copy)]
pub struct ClothFile<'a> {
    havok: Havok<'a>,
    address: usize,
}

/// A piece of cloth that somebody wears, a `hclClothInstance`, in a `hclBSWorld` of its own.
pub struct Cloth<'a> {
    havok: Havok<'a>,
    address: usize,
    /// The world, whose functions want it at a fixed place.
    world: &'static Memory,
    /// What the world has for the vertices that exist only during a step.
    scratch: Vec<Line>,
}

/// Some memory with the alignment that Havok wants.
#[derive(Clone, Copy)]
#[repr(C, align(128))]
struct Line([u8; 128]);

/// The particles of a cloth, which its operator `hclSimulateOperator` moves.
#[derive(Clone, Debug, PartialEq)]
pub struct Particles {
    /// Where they are.
    pub positions: Vec<Vec3>,
    /// Where they were one step before, from which their speed comes.
    pub previous: Vec<Vec3>,
    /// Which way the cloth faces at each.
    pub normals: Vec<Vec3>,
}

/// The vertices in a `hclBuffer`.
#[derive(Clone, Debug, PartialEq)]
pub struct Vertices {
    /// Where they are.
    pub positions: Vec<Vec3>,
    /// Which way the surface faces at each. Empty if nobody asked for them.
    pub normals: Vec<Vec3>,
}

/// Something that the cloth cannot go through, a `hclCollidable`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Collider {
    /// Its place.
    pub place: Transform,
    /// How far it moves in a second.
    pub velocity: Vec3,
    /// The axis around which it turns, as long as the angle in a second.
    pub spin: Vec3,
}

/// The lowest and the highest corner of a box. An empty one has them the wrong way round.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    /// The lowest corner.
    pub low: Vec3,
    /// The highest corner.
    pub high: Vec3,
}

/// A bone in the scene, a `NiNode`.
#[derive(Clone, Debug, PartialEq)]
pub struct ClothNode {
    /// Where it is in memory, which tells it from others.
    pub address: usize,
    /// What it is called.
    pub name: String,
    /// What it hangs on, or 0.
    pub parent: usize,
    /// Its place in the space of what it hangs on.
    pub local: Transform,
    /// Its place in the world.
    pub world: Transform,
}

/// How a cloth hangs on bones, a `BSClothUtils::BSTransformSet`. Lists have an item for each bone of its own skeleton.
#[derive(Clone, Debug)]
pub struct ClothBones {
    /// What the bones are in the scene. Some are missing there.
    pub nodes: Vec<Option<ClothNode>>,
    /// Whether the cloth moves it.
    pub written: Vec<bool>,
    /// Whether the cloth needs to know where it is.
    pub read: Vec<bool>,
    /// Whether its place at the end of the frame is guessed from the last two steps.
    pub predicted: Vec<bool>,
    /// The topmost bone that the scene has.
    pub root: Option<usize>,
    /// Where the bones are in the space of the topmost one, if nothing moves them.
    pub from_root: Vec<Placement>,
    /// Where the scene has the bones at the end of this frame.
    pub target: Vec<Placement>,
    /// Where the cloth had them at the end of the last one.
    pub last: Vec<Placement>,
    /// Where bones of the cloth are at the end of this frame.
    pub guessed: Vec<Placement>,
    /// The bones that the cloth moves, and those above them, with their places after the last step.
    pub moving: Vec<(usize, Placement)>,
    /// Where the operators find them, and where they put them.
    pub matrices: Vec<Mat4>,
    /// For normals: the inverses of the matrices, with rows and columns exchanged.
    pub normal_matrices: Vec<Mat4>,
    /// Where the topmost bone was in the last frame.
    pub previous_root: Placement,
    /// Which state lets the cloth follow the bones, and which lets it fall.
    pub states: [Option<usize>; 2],
}

/// A `hkQsTransformf`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Qs([Vector; 3]);

/// A `hclOperatorExecutionData`.
#[repr(C)]
struct Execution {
    seconds: f32,
    world: usize,
    cloth: usize,
    scratch: usize,
    /// Whether buffers and bones are told when somebody uses them, which is how bones get in and out.
    notifies: bool,
    timing: f32,
}

const _: () = assert!(size_of::<Qs>() == 0x30 && size_of::<Execution>() == 0x28);

impl From<Qs> for Placement {
    fn from(Qs([translation, rotation, scale]): Qs) -> Self {
        Self { translation: translation.into(), rotation: Quat::from_array(rotation.0), scale: scale.into() }
    }
}

impl From<&Placement> for Qs {
    fn from(Placement { translation, rotation, scale }: &Placement) -> Self {
        Self([(*translation).into(), Vector(rotation.to_array()), (*scale).into()])
    }
}

/// The field of an object at a distance from its start.
///
/// # Safety
///
/// The object must have one of this type there.
unsafe fn field<T: Copy>(object: usize, offset: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { ptr::with_exposed_provenance::<T>(object + offset).read() }
}

/// Changes the field of an object at a distance from its start.
///
/// # Safety
///
/// The object must have one of this type there, which nothing else uses meanwhile.
unsafe fn put<T>(object: usize, offset: usize, value: T) {
    // SAFETY: the caller vouches for it.
    unsafe { ptr::with_exposed_provenance_mut::<T>(object + offset).write(value) };
}

/// The items of a `hkArray` in an object.
///
/// # Safety
///
/// The object must have one of this type there, and nothing may change it meanwhile.
unsafe fn list<T: Copy>(object: usize, offset: usize) -> Vec<T> {
    // SAFETY: the caller vouches for it.
    unsafe { field::<Array<T>>(object, offset).items().to_vec() }
}

fn vectors(list: Vec<Vector>) -> Vec<Vec3> {
    list.into_iter().map(Vec3::from).collect()
}

fn index(number: u32) -> Option<usize> {
    usize::try_from(number.cast_signed()).ok()
}

impl ClothNode {
    /// The one at an address, unless that is null.
    ///
    /// # Safety
    ///
    /// The address must be null or that of a `NiAVObject`.
    unsafe fn at(address: usize) -> Option<Self> {
        /// Where the text of a name comes after its head.
        const TEXT: usize = 0x18;
        if address == 0 {
            return None;
        }
        // SAFETY: the caller vouches for the object, which has these fields. Transforms have the axes of the turned
        // object one after the other, then the place and the size.
        unsafe {
            let transform = |offset| {
                let [x, y, z, place] = field::<[Vector; 4]>(address, offset);
                let rotation = Mat3::from_cols(x.into(), y.into(), z.into());
                Transform { rotation, translation: place.into(), scale: place.0[3] }
            };
            let name: usize = field(address, 0x10);
            let name = if name == 0 { String::new() } else { text(ptr::with_exposed_provenance(name + TEXT)) };
            Some(Self { address, name, parent: field(address, 0x28), local: transform(0x30), world: transform(0x70) })
        }
    }
}

impl<'a> Havok<'a> {
    /// Lets the game read the cloth of a mesh.
    ///
    /// # Panics
    ///
    /// If it is not such data.
    pub fn load_cloth(self, file: &[u8]) -> ClothFile<'a> {
        const SOURCE: usize = 0x398;
        /// Where the number of cloths is.
        const COUNT: usize = 0x28;

        let size = u32::try_from(file.len()).expect("blocks of meshes are small");
        let bytes = [&size.to_le_bytes(), file].concat();
        let source = Memory::new();
        let mut stream = Memory::new();
        stream.set(SOURCE, source.address());
        // SAFETY: the signatures of the constructor of `NiMemStream`, and of `CreateObject` and `LoadBinary` of
        // `BSClothExtraData`. The last reads from the source that a `NiStream` has here, and uses nothing else of it.
        let (address, count) = unsafe {
            let open: unsafe extern "win64" fn(*const Memory, *const u8, usize) = self.game.function(0x1_41b4_0260);
            open(&raw const *source, bytes.as_ptr(), bytes.len());
            let address = ask(0x1_41da_6240, [0; 4]);
            call(0x1_41da_5d80, [address, stream.address(), 0, 0]);
            (address, field::<u32>(address, COUNT))
        };
        assert_ne!(count, 0, "the game cannot load the cloth");
        ClothFile { havok: self, address }
    }

    /// Lets there be a wind for each new cloth to take, which does not blow, and keeps the game from printing that some
    /// cloth passes no movement on.
    fn prepare_cloth(self) {
        static ONCE: Once = Once::new();
        const WINDS: usize = 0x1_4654_2cb8;
        const COUNT: usize = 0x1_4654_2bec;
        const ERRORS: usize = 0x1_45b0_3130;
        const DID_NOT_SET_CARRIER: usize = 0x763_ab3b;
        ONCE.call_once(|| {
            let wind: &'static _ = Box::leak(Memory::new());
            let winds: &'static _ = Box::leak(Box::new([wind.address()]));
            let direction = Vector::from(Vec3::X);
            // SAFETY: the signatures of the constructor of `hclBSClothParameterizedWindAction` and of
            // `hkDefaultError::setEnabled`, and where the game has the list of all winds and its only `hkDefaultError`.
            unsafe {
                call(0x1_41dd_6e70, [wind.address(), (&raw const direction).expose_provenance(), 0, 0]);
                self.game.global::<*const usize>(WINDS).write(winds.as_ptr());
                self.game.global::<u32>(COUNT).write(1);
                call(0x1_4199_7240, [self.game.global::<usize>(ERRORS).read(), DID_NOT_SET_CARRIER, 0, 0]);
            }
        });
    }
}

impl<'a> ClothFile<'a> {
    /// Puts all cloths of the file on somebody, as `BSClothExtraData::CreateInstance` does. Can be done once.
    ///
    /// `mesh` is what has the cloth, `body` has the bones, which may be the same, and `place` is where the body is.
    ///
    /// # Panics
    ///
    /// If it was done before.
    pub fn dress(self, mesh: SceneObject<'a>, body: SceneObject<'a>, place: &Transform) -> Vec<Cloth<'a>> {
        const CLOTHS: usize = 0x60;
        const COUNT: usize = 0x70;
        /// Whether a wind blows, in a `hclBSClothParameterizedWindAction`.
        const BLOWS: usize = 0x58;
        const ACTIONS: usize = 0x50;

        self.havok.prepare_cloth();
        let mut transform = Memory::new();
        transform.set_transform(0, place);
        // SAFETY: the signature of `CreateInstance`, and the list of cloths in the object, which is a `BSTArray`.
        let cloths: Vec<usize> = unsafe {
            assert_eq!(field::<u32>(self.address, COUNT), 0, "the cloth is worn already");
            call(0x1_41da_6890, [self.address, mesh.address(), transform.address(), body.address()]);
            let first = field::<usize>(self.address, CLOTHS);
            (0..field::<u32>(self.address, COUNT) as usize).map(|index| field(first, index * 8)).collect()
        };
        for &cloth in &cloths {
            // SAFETY: each has a list of what acts on it, which is only the wind.
            for wind in unsafe { list::<usize>(cloth, ACTIONS) } {
                // SAFETY: a flag in such an action.
                unsafe { put(wind, BLOWS, false) };
            }
        }
        cloths.into_iter().map(|address| Cloth::new(self.havok, address)).collect()
    }

    /// Takes the cloth along as `BSClothExtraData::TeleportToMatchBoneTransform`, which the game does with hair when it
    /// has put a new head on somebody.
    pub fn follow_bone(self, bone: SceneObject<'a>) {
        const NAME: usize = 0x10;
        // SAFETY: the signature of the function, which wants the address of a name.
        unsafe { call(0x1_41da_6eb0, [self.address, bone.address() + NAME, 0, 0]) };
    }
}

impl<'a> Cloth<'a> {
    const SIMULATED: usize = 0x20;
    const BUFFERS: usize = 0x30;
    const BONES: usize = 0x40;
    /// The kind of `hclVolumeConstraintMx`.
    const VOLUME: u32 = 0x11;

    fn new(havok: Havok<'a>, address: usize) -> Self {
        let world: &'static Memory = Box::leak(Memory::new());
        // A `hclWorld::Options`, which says that bones are told when a step begins and ends.
        let options = true;
        // SAFETY: the signatures of the constructor of `hclBSWorld` and of `hclWorld::addClothInstance`.
        unsafe {
            call(0x1_41d7_7630, [world.address(), (&raw const options).expose_provenance(), 0, 0]);
            call(0x1_41dc_f1c0, [world.address(), address, 0, 0]);
        }
        Self { havok, address, world, scratch: Vec::new() }
    }

    /// The simulated part, a `hclSimClothInstance`. Every cloth of the game has exactly one.
    fn simulated(&self) -> usize {
        // SAFETY: a cloth has a list of them here.
        let parts = unsafe { list::<usize>(self.address, Self::SIMULATED) };
        assert_eq!(parts.len(), 1, "a cloth with one simulated part");
        parts[0]
    }

    /// Its `BSTransformSet`. Every cloth of the game has exactly one.
    fn bone_set(&self) -> usize {
        // SAFETY: a cloth has a list of them here.
        let sets = unsafe { list::<usize>(self.address, Self::BONES) };
        assert_eq!(sets.len(), 1, "a cloth on one skeleton");
        sets[0]
    }

    /// Where its particles are.
    pub fn particles(&self) -> Particles {
        let simulated = self.simulated();
        // SAFETY: it has these lists.
        let [positions, previous, normals] =
            [0x18, 0x28, 0x38].map(|offset| vectors(unsafe { list(simulated, offset) }));
        Particles { positions, previous, normals }
    }

    /// Puts its particles elsewhere.
    ///
    /// # Panics
    ///
    /// If there are not as many.
    pub fn set_particles(&mut self, particles: &Particles) {
        let simulated = self.simulated();
        for (offset, new) in [(0x18, &particles.positions), (0x28, &particles.previous), (0x38, &particles.normals)] {
            // SAFETY: it has these lists.
            let old = unsafe { field::<Array<Vector>>(simulated, offset) };
            assert_eq!(usize::try_from(old.count), Ok(new.len()), "as many particles as before");
            for (place, &new) in new.iter().enumerate() {
                // SAFETY: the list is as long as the new one, and only this cloth uses it.
                unsafe { old.items.cast_mut().add(place).write(Vector(new.extend(1.0).to_array())) };
            }
        }
    }

    /// The boxes around all particles, around those that can hit something, and around those that can hit the ground.
    pub fn bounds(&self) -> [Bounds; 3] {
        let simulated = self.simulated();
        // SAFETY: it has three `hkAabb` here.
        let boxes: [[Vector; 2]; 3] = unsafe { field(simulated, 0x50) };
        boxes.map(|[low, high]| Bounds { low: low.into(), high: high.into() })
    }

    /// Makes new boxes around its particles, with `hclSimClothInstance::updateAabbs`.
    pub fn update_bounds(&mut self) {
        // SAFETY: the signature of the function.
        unsafe { call(0x1_41dd_ab90, [self.simulated(), 0, 0, 0]) };
    }

    /// What it cannot go through, in the order of the file.
    pub fn colliders(&self) -> Vec<Collider> {
        const COLLIDERS: usize = 0xd0;
        // SAFETY: it has a list of `hclCollidable`, which have these fields.
        unsafe {
            let colliders = list::<usize>(self.simulated(), COLLIDERS).into_iter();
            colliders
                .map(|address| Collider {
                    place: field::<Place>(address, 0x20).into(),
                    velocity: field::<Vector>(address, 0x60).into(),
                    spin: field::<Vector>(address, 0x70).into(),
                })
                .collect()
        }
    }

    /// Puts what it cannot go through elsewhere.
    ///
    /// # Panics
    ///
    /// If there are not as many.
    pub fn set_colliders(&mut self, colliders: &[Collider]) {
        const COLLIDERS: usize = 0xd0;
        // SAFETY: it has a list of `hclCollidable`.
        let places = unsafe { list::<usize>(self.simulated(), COLLIDERS) };
        assert_eq!(places.len(), colliders.len(), "as many colliders as before");
        for (address, collider) in iter::zip(places, colliders) {
            let speeds = [collider.velocity, collider.spin].map(Vector::from);
            // SAFETY: they have a `hkTransformf`, and both speeds after it.
            unsafe {
                put(address, 0x20, Place::new(&collider.place));
                put(address, 0x60, speeds);
            };
        }
    }

    /// Where the bone was, whose movement is passed on to the particles, when that was last done.
    pub fn carrier(&self) -> Transform {
        // SAFETY: the simulated part has a `hkTransformf` here.
        unsafe { field::<Place>(self.simulated(), 0x120) }.into()
    }

    /// Says where that bone was.
    pub fn set_carrier(&mut self, place: &Transform) {
        // SAFETY: as above.
        unsafe { put(self.simulated(), 0x120, Place::new(place)) };
    }

    /// Which kind each of its rules has, a `hclConstraintSet::Type`, in the order of the file.
    pub fn rule_kinds(&self) -> Vec<u32> {
        // SAFETY: the simulated part has its data here, which has a list of rules, and each of them a number.
        unsafe {
            let data: usize = field(self.simulated(), 0x10);
            list::<usize>(data, 0xb8).into_iter().map(|rule| field(rule, 0x18)).collect()
        }
    }

    /// The addresses of what it remembers about volumes, each after the number of the rule.
    fn volumes(&self) -> Vec<(usize, usize)> {
        /// A `hclSimClothInstance::ConstraintInstanceData`.
        #[derive(Clone, Copy)]
        #[repr(C)]
        struct Remembered {
            rule: i32,
            data: usize,
        }
        let kinds = self.rule_kinds();
        // SAFETY: the simulated part has a list of them.
        let all = unsafe { list::<Remembered>(self.simulated(), 0xb0) }.into_iter();
        let all = all.map(|found| (usize::try_from(found.rule).expect("the number of a rule"), found.data));
        all.filter(|&(rule, _)| kinds[rule] == Self::VOLUME).collect()
    }

    /// Where the pieces with a volume are and how they were turned at last, each after the number of the rule.
    pub fn volume_frames(&self) -> Vec<(usize, Transform, Mat3)> {
        let volumes = self.volumes().into_iter();
        // SAFETY: a `hclVolumeConstraintInstanceData` has a `hkTransformf` and a `hkMatrix3f`.
        let volumes = volumes.map(|(rule, data)| unsafe {
            let [x, y, z] = field::<[Vector; 3]>(data, 0x50);
            (rule, field::<Place>(data, 0x10).into(), Mat3::from_cols(x.into(), y.into(), z.into()))
        });
        volumes.collect()
    }

    /// Changes them. The numbers of the rules have to be the same.
    pub fn set_volume_frames(&mut self, frames: &[(usize, Transform, Mat3)]) {
        for ((rule, data), (of, place, turn)) in iter::zip(self.volumes(), frames) {
            assert_eq!(rule, *of, "the frame of another rule");
            let turn = [turn.x_axis, turn.y_axis, turn.z_axis].map(Vector::from);
            // SAFETY: as above.
            unsafe {
                put(data, 0x10, Place::new(place));
                put(data, 0x50, turn);
            }
        }
    }

    /// Which kind of stiffness its links have, and the two factors for it.
    pub fn stiffness(&self) -> (i32, [f32; 2]) {
        // SAFETY: the simulated part has these fields.
        unsafe { (field(self.simulated(), 0x1cc), field(self.simulated(), 0x1d0)) }
    }

    /// Says how many times slower than usual time passes, with `hclConstraintStiffnessModelUtil::setStiffnessModel`. The
    /// game does it in each frame.
    pub fn set_slowdown(&mut self, slowdown: f32) {
        const SLOW_MOTION: i32 = 2;
        // SAFETY: the signature of the function.
        unsafe {
            let set: unsafe extern "win64" fn(usize, i32, f32, f32) = self.havok.game.function(0x1_41dd_9cd0);
            set(self.address, SLOW_MOTION, slowdown, 1.0);
        }
    }

    /// How much stiffness is left to a rule of a kind in a part of a step, with
    /// `hclConstraintStiffnessModelUtil::getStiffness`.
    pub fn stiffness_of(havok: Havok<'a>, rule: u32, model: i32, part: i32, parts: i32, factors: [f32; 2]) -> f32 {
        const KIND: usize = 0x18;
        let mut set = Memory::new();
        set.set(KIND, rule);
        // SAFETY: the signature of the function, which reads nothing but the kind of the rule.
        unsafe {
            let stiffness: unsafe extern "win64" fn(*const Memory, i32, i32, i32, f32, f32) -> f32 =
                havok.game.function(0x1_41dd_9bb0);
            stiffness(&raw const *set, model, part, parts, factors[0], factors[1])
        }
    }

    /// Which of its states it is in.
    pub fn state(&self) -> usize {
        // SAFETY: a cloth has the number here.
        unsafe { field::<u32>(self.address, 0x18) as usize }
    }

    /// Puts it into another state, with `hclClothInstance::setCurrentState`.
    pub fn set_state(&mut self, state: usize) {
        // SAFETY: the signature of the function.
        unsafe { call(0x1_41dd_c510, [self.address, state, 0, 0]) };
    }

    /// How it hangs on bones.
    pub fn bones(&self) -> ClothBones {
        let set = self.bone_set();
        // SAFETY: the set has these fields, and its lists of bones are all as long as the first. Bit fields are lists of
        // `u32`, and two of the lists are a `BSTArray`.
        unsafe {
            let matrices = |offset| -> Vec<Mat4> {
                let columns = list::<[Vector; 4]>(set, offset).into_iter();
                columns.map(|[x, y, z, w]| Mat4::from_cols_array_2d(&[x.0, y.0, z.0, w.0])).collect()
            };
            let count = matrices(0x10).len();
            let bits = |offset| -> Vec<bool> {
                let words = list::<u32>(set, offset);
                (0..count).map(|bone| words[bone / 32] >> (bone % 32) & 1 != 0).collect()
            };
            let places = |offset| list::<Qs>(set, offset).into_iter().map(Placement::from).collect();
            let nodes: usize = field(set, 0x88);
            let moving: usize = field(set, 0xe8);
            ClothBones {
                nodes: (0..count).map(|bone| ClothNode::at(field(nodes, bone * 8))).collect(),
                written: bits(0x40),
                read: bits(0x58),
                predicted: bits(0x70),
                root: index(field(set, 0x188)),
                from_root: places(0x100),
                target: places(0x110),
                last: places(0x120),
                guessed: places(0x130),
                moving: (0..field::<u32>(set, 0xf8) as usize)
                    .map(|number| {
                        let moving = moving + number * 0x40;
                        (field::<u32>(moving, 0x30) as usize, field::<Qs>(moving, 0).into())
                    })
                    .collect(),
                matrices: matrices(0x10),
                normal_matrices: matrices(0x20),
                previous_root: field::<Qs>(set, 0x140).into(),
                states: [0x198, 0x19c].map(|offset| index(field(set, offset))),
            }
        }
    }

    /// Changes a matrix that operators read or write, and the one for normals with it.
    ///
    /// # Panics
    ///
    /// If there is no such bone.
    pub fn set_matrix(&mut self, bone: usize, matrix: Mat4) {
        for (offset, matrix) in [(0x10, matrix), (0x20, matrix.inverse().transpose())] {
            // SAFETY: the set has a list of them here.
            let matrices = unsafe { field::<Array<[Vector; 4]>>(self.bone_set(), offset) };
            assert!(bone < usize::try_from(matrices.count).expect("a count"), "no bone {bone}");
            // SAFETY: just checked that it is in the list, and only this cloth uses it.
            unsafe { matrices.items.cast_mut().add(bone).write(matrix.to_cols_array_2d().map(Vector)) };
        }
    }

    /// Says how large some bones are, which makes cloth below them larger, with `BSClothUtils::ScaleSkinBones`.
    ///
    /// # Panics
    ///
    /// If the scene does not have one of them.
    pub fn scale_bones(&mut self, sizes: &[(usize, Vec3)]) {
        /// An entry of a `BSTHashMap` from names to sizes.
        #[repr(C)]
        struct Entry {
            name: usize,
            size: Vec3,
            next: *const Entry,
        }
        const NAME: usize = 0x10;
        const SLOTS: usize = 0x0c;
        const END: usize = 0x18;
        const ENTRIES: usize = 0x28;

        let nodes = self.bones().nodes;
        let end = Entry { name: 0, size: Vec3::ZERO, next: ptr::null() };
        // All are in the same slot, whatever their names, as there is only one.
        let mut entries: Vec<_> = sizes
            .iter()
            .map(|&(bone, size)| {
                let node = nodes[bone].as_ref().expect("a bone of the scene");
                // SAFETY: a node has the address of its name here, and the same name is always at the same.
                Entry { name: unsafe { field(node.address, NAME) }, size, next: &raw const end }
            })
            .collect();
        for number in 1..entries.len() {
            entries[number - 1].next = &raw const entries[number];
        }
        let mut map = Memory::new();
        map.set(SLOTS, 1_u32);
        map.set(END, &raw const end);
        map.set(ENTRIES, if entries.is_empty() { ptr::null() } else { entries.as_ptr() });
        // SAFETY: the signature of the function, which only looks sizes up.
        unsafe { call(0x1_41da_b060, [self.address, map.address(), 0, 0]) };
    }

    /// Takes it from one place of the body to another, as if it had always been there, with `BSClothUtils::Teleport`.
    pub fn teleport(&mut self, from: &Placement, to: &Placement) -> Placement {
        let [from, to] = [from, to].map(Qs::from);
        let mut way = MaybeUninit::<Qs>::uninit();
        // SAFETY: the signature of the function, whose fifth argument gets the way between both. Without a fourth, it
        // moves all bones.
        unsafe {
            let teleport: unsafe extern "win64" fn(usize, *const Qs, *const Qs, usize, *mut Qs) =
                self.havok.game.function(0x1_41da_afc0);
            teleport(self.address, &raw const from, &raw const to, 0, way.as_mut_ptr());
            way.assume_init().into()
        }
    }

    /// Passes the way from one place to another on to where the particles were before, with
    /// `hclCharacterUtils::transferMotionPrevBufferOnly`.
    pub fn carry_previous(&mut self, from: &Placement, to: &Placement, [move_part, turn_part]: [f32; 2]) {
        let [mut from, mut to] = [from, to].map(Qs::from);
        // SAFETY: the signature of the function.
        unsafe {
            let carry: unsafe extern "win64" fn(usize, *mut Qs, *mut Qs, f32, f32) =
                self.havok.game.function(0x1_41dd_e340);
            carry(self.simulated(), &raw mut from, &raw mut to, move_part, turn_part);
        }
    }

    /// Puts what it cannot go through where the bones are, with `hclCharacterUtils::repositionPerInstanceCollidables`.
    pub fn place_colliders(&mut self) {
        // SAFETY: the signature of the function.
        unsafe { call(0x1_41dd_e070, [self.address, 0, 0, 0]) };
    }

    /// Starts to pass on movement from where the bones are now, with
    /// `hclCharacterUtils::resetPreviousTransferMotionTransform`.
    pub fn reset_carrier(&mut self) {
        // SAFETY: the signature of the function.
        unsafe { call(0x1_41dd_e490, [self.address, self.simulated(), 0, 0]) };
    }

    /// Says how a frame is cut into steps, with `BSTransformSet::BeginFrame`.
    ///
    /// `rest` is the time that the steps did not reach at the end of the last frame and of this one.
    pub fn begin_frame(&mut self, rest: [f32; 2], frame: f32, step: f32, steps: u32) {
        // SAFETY: the signature of the function.
        unsafe {
            let begin: unsafe extern "win64" fn(usize, f32, f32, f32, f32, u32) =
                self.havok.game.function(0x1_41da_d830);
            begin(self.bone_set(), rest[0], rest[1], frame, step, steps);
        }
    }

    /// Lets it fall, or only follow the bones. Takes effect in the next step, if that is done by [`Self::solve`].
    pub fn set_goal(&mut self, falls: bool) {
        // SAFETY: `eTargetLodLevel` of the set.
        unsafe { put(self.bone_set(), 0x194, i32::from(falls)) };
    }

    /// Says whether it is to hang still when it is seen first.
    pub fn set_settles(&mut self, settles: bool) {
        // SAFETY: `bSettleOnTransitionToSim` of the set.
        unsafe { put(self.bone_set(), 0x1b7, settles) };
    }

    /// Lets it start anew, which `BSClothExtraData::SetWorld` does when it gets to another world: in the state in which
    /// it follows the bones, if it can and may.
    pub fn restart(&mut self, can_follow: bool) {
        let [following, falling] = self.bones().states;
        self.set_state(following.filter(|_| can_follow && falling.is_some()).unwrap_or(0));
        self.forget();
        // SAFETY: `TransitionToSimulateStage` of the set.
        unsafe { put(self.bone_set(), 0x1a0, -1) };
    }

    /// The middle of the space in which it falls.
    pub fn origin(&self) -> Vec3 {
        // SAFETY: `SimulationOffset` of the set.
        unsafe { field::<Vector>(self.bone_set(), 0x170) }.into()
    }

    /// Does what `bhkWorld::InitializeClothJobs` does at the start of a frame when somebody is far from that middle:
    /// moves it to them.
    pub fn recenter(&mut self) {
        const FAR: f32 = 30_000.0;
        let bones = self.bones();
        let root =
            bones.root.and_then(|root| bones.nodes[root].as_ref()).map_or(Vec3::ZERO, |root| root.world.translation);
        let from = Placement { translation: root - self.origin(), ..Placement::IDENTITY };
        if from.translation.length_squared() > FAR * FAR {
            self.teleport(&from, &Placement::IDENTITY);
            // SAFETY: as above.
            unsafe { put(self.bone_set(), 0x170, Vector::from(root)) };
        }
    }

    /// Makes the next frame its first, with `BSTransformSet::ResetPrediction`.
    pub fn forget(&mut self) {
        // SAFETY: the signature of the function.
        unsafe { call(0x1_41da_da50, [self.bone_set(), 0, 0, 0]) };
    }

    /// Lets the next step be the first in which it falls, before which colliders are put in their places.
    pub fn begin_to_fall(&mut self) {
        // SAFETY: `bFirstStepInSimulate` of the set.
        unsafe { put(self.bone_set(), 0x1b6, true) };
    }

    /// The numbers of the operators of its state, in their order.
    pub fn operators(&self) -> Vec<usize> {
        // SAFETY: the data of a cloth has a list of states, and each of them one of operators.
        let operators: Vec<u32> = unsafe {
            let data: usize = field(self.address, 0x10);
            list(list::<usize>(data, 0x58)[self.state()], 0x18)
        };
        operators.into_iter().map(|number| number as usize).collect()
    }

    /// A step as a whole.
    pub fn step(&mut self, seconds: f32) {
        self.begin_step(seconds);
        for operator in self.operators() {
            self.run(operator, seconds);
        }
        self.end_step(seconds);
    }

    /// A step as the game does it in a job, with `BSClothJobs::SolveClothJob`, which also goes on from one state to the
    /// next. `settings` are the length of a step as it is without slow motion, and how many steps cloth gets that is to
    /// hang still.
    pub fn solve(&mut self, seconds: f32, settings: (f32, u32)) {
        /// A `ClothJobData`.
        #[repr(C, align(16))]
        struct Job {
            head: [usize; 2],
            execution: Execution,
            rest: [u32; 2],
        }
        const _: () = assert!(size_of::<Job>() == 0x40);
        const JOBS: usize = 0x1_4385_1fa0;
        const STEP: usize = 0x1_4654_2c1c;
        const STEPS_TO_SETTLE: usize = 0x1_4385_1fb8;

        self.prepare_scratch();
        let mut job = Job { head: [0; 2], execution: self.execution(seconds), rest: [0; 2] };
        let game = self.havok.game;
        // SAFETY: the signature of the function, which gets the number of a job in the list of all jobs. The list, the
        // length of a step and the number of steps are at these addresses, and tests with the game run one by one.
        unsafe {
            game.global::<*mut Job>(JOBS).write(&raw mut job);
            game.global::<f32>(STEP).write(settings.0);
            game.global::<u32>(STEPS_TO_SETTLE).write(settings.1);
            call(0x1_41d7_32b0, [0; 4]);
            game.global::<*mut Job>(JOBS).write(ptr::null_mut());
        }
    }

    /// The first part of a step: takes the bones of the scene, with `hclClothInstance::_preExecuteCloth`.
    pub fn begin_step(&mut self, seconds: f32) {
        self.prepare_scratch();
        self.execute(0x1_41dd_cd00, seconds);
    }

    /// Gives memory to the buffers that exist only during a step.
    fn prepare_scratch(&mut self) {
        let world = self.world.address();
        // SAFETY: the signatures of `hclWorld::calcStepBufferSize` and `allocateBuffers`. With a single cloth in the
        // world, the latter shares the memory out to the buffers of that cloth, until the next step.
        unsafe {
            let size = ask(0x1_41dc_fd90, [world, 1, 0, 0]) as u32 as usize;
            self.scratch = vec![Line([0; 128]); size.div_ceil(128) + 1];
            call(0x1_41dd_0400, [world, self.scratch.as_mut_ptr().expose_provenance(), 1, 0]);
        }
    }

    /// Runs the operator with a number, with `hclOperatorDispatcher::_dispatchCpu`. Only between the first and the last
    /// part of a step.
    pub fn run(&mut self, operator: usize, seconds: f32) {
        const OPERATORS: usize = 0x48;
        let execution = self.execution(seconds);
        // SAFETY: the signature of the function, and the data of a cloth has a list of operators.
        unsafe {
            let data: usize = field(self.address, 0x10);
            let operator = list::<usize>(data, OPERATORS)[operator];
            call(0x1_41dd_9500, [operator, (&raw const execution).expose_provenance(), 0, 0]);
        }
    }

    /// The last part of a step: gives bones to the scene, with `hclClothInstance::_postExecuteCloth`.
    pub fn end_step(&mut self, seconds: f32) {
        self.execute(0x1_41dd_d090, seconds);
    }

    fn execution(&self, seconds: f32) -> Execution {
        let scratch = self.scratch.as_ptr().expose_provenance();
        Execution { seconds, world: self.world.address(), cloth: self.address, scratch, notifies: true, timing: 0.0 }
    }

    fn execute(&mut self, address: usize, seconds: f32) {
        let mut execution = self.execution(seconds);
        // SAFETY: both functions that are called this way have this signature.
        unsafe { call(address, [self.address, (&raw mut execution).expose_provenance(), 0, 0]) };
    }

    /// The buffers that exist only during a step.
    pub fn scratch_buffers(&self) -> Vec<usize> {
        const DEFINITIONS: usize = 0x28;
        /// The kind of a `hclScratchBufferDefinition`.
        const SCRATCH: u32 = 6;
        // SAFETY: the data of a cloth has a list of `hclBufferDefinition`, which have a name and a kind.
        let kinds: Vec<u32> = unsafe {
            let data: usize = field(self.address, 0x10);
            list::<usize>(data, DEFINITIONS).into_iter().map(|buffer| field(buffer, 0x18)).collect()
        };
        kinds.iter().enumerate().filter(|(_, kind)| **kind == SCRATCH).map(|(number, _)| number).collect()
    }

    /// The vertices in one of its buffers. Only between the first and the last part of a step.
    pub fn vertices(&self, buffer: usize) -> Vertices {
        // SAFETY: a cloth has a list of buffers.
        let buffer = unsafe { list::<usize>(self.address, Self::BUFFERS)[buffer] };
        let [positions, normals] = [0x10, 0x38].map(|offset| {
            let (first, count) = Self::vertex_list(buffer, offset);
            // SAFETY: all buffers of the game's cloth have a `hkVector4f` for each.
            (0..count).map(|number| unsafe { first.add(number).read() }.into()).collect()
        });
        Vertices { positions, normals }
    }

    /// Changes the vertices in one of its buffers. Only between the first and the last part of a step.
    ///
    /// # Panics
    ///
    /// If there are not as many.
    pub fn set_vertices(&mut self, buffer: usize, vertices: &Vertices) {
        // SAFETY: a cloth has a list of buffers.
        let buffer = unsafe { list::<usize>(self.address, Self::BUFFERS)[buffer] };
        for (offset, new) in [(0x10, &vertices.positions), (0x38, &vertices.normals)] {
            let (first, count) = Self::vertex_list(buffer, offset);
            assert_eq!(count, new.len(), "as many vertices as before");
            for (number, &new) in new.iter().enumerate() {
                // SAFETY: as above, and only this cloth uses the buffer.
                unsafe { first.add(number).write(Vector(new.extend(1.0).to_array())) };
            }
        }
    }

    /// A `hclVectorBuffer` of a buffer: where its first item is, and how many there are.
    fn vertex_list(buffer: usize, offset: usize) -> (*mut Vector, usize) {
        // SAFETY: a buffer has one at both places that are asked for.
        let (first, count, stride) =
            unsafe { (field(buffer, offset), field::<u32>(buffer, offset + 8), field::<u8>(buffer, offset + 12)) };
        assert!(count == 0 || usize::from(stride) == size_of::<Vector>(), "vertices of four numbers");
        (first, count as usize)
    }
}
