//! Ragdolls of characters, which the game's own `hkbRagdollDriver` drives in a world of its physics engine.
//!
//! In the game, a scene says which ragdoll belongs to a graph, and the steps of the world say when it is driven. Neither
//! is here, so [`Character::give_ragdoll`], [`Character::drive`] and [`Character::take_over`] do what they would.

use std::{
    ffi::c_void,
    sync::{Mutex, PoisonError},
};

use glam::{Quat, Vec4};

use super::{Bone, Character, Place, Vector, place};
use crate::{
    game::Game,
    havok::{Array, ask, call},
    shading::Memory,
};

/// Members of a `hkbCharacter`.
mod member {
    use super::place::CHARACTER;

    pub const DRIVER: usize = CHARACTER + 0x40;
    pub const INTERFACE: usize = CHARACTER + 0x48;
}

/// The ragdoll that a character got.
pub struct Ragdoll {
    /// A `hkbnpPhysicsInterface`, by which behavior talks with a world.
    physics: Box<Memory>,
    /// The `hkbnpRagdollInterface`.
    interface: *mut c_void,
}

/// The parts of what comes out of a graph that are about ragdolls, by the numbers of their tracks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(usize)]
pub enum Track {
    /// How bones are pushed towards the pose.
    Followed = 13,
    /// How many seconds that takes to begin.
    Begin = 14,
    /// How joints pull towards the pose.
    Powered = 15,
    /// How the place of the character follows from the ragdoll.
    Place = 16,
    /// Which bones follow the pose exactly.
    Held = 17,
    /// Bones that are held at places.
    Put = 18,
    /// How much of the animation there is in the pose of the ragdoll.
    Blend = 19,
}

/// What is in such a track.
#[derive(Clone, Debug, PartialEq)]
pub struct Controls {
    /// How much it counts. With 0 it is off.
    pub part: f32,
    /// Its numbers. Several for each item.
    pub numbers: Vec<f32>,
    /// Which item each bone has, or which bone each item is for. Some tracks have no such list.
    pub bones: Vec<i8>,
}

/// A `hkbGeneratorOutput::TrackHeader`.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Header {
    capacity: i16,
    length: i16,
    offset: i16,
    item_size: i16,
    part: f32,
    flags: i8,
    kind: i8,
}

/// Says that each bone has the number of an item.
const PALETTE: i8 = 4;
/// Says that each item has the number of a bone.
const SPARSE: i8 = 8;

impl Header {
    /// Where the list of bones begins, after the numbers.
    fn bones(self) -> usize {
        (self.capacity as usize * self.item_size as usize).next_multiple_of(16)
    }
}

/// The new number of each bone that a graph names, for the ragdoll that is driven now.
static NUMBERS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

/// Takes the place of `GetRagdollBoneIndexImpl`, which looks for these numbers among what the scene has put to the ragdoll.
extern "win64" fn number_of_bone(_: usize, _: usize, bone: i16) -> i16 {
    let numbers = NUMBERS.lock().unwrap_or_else(PoisonError::into_inner);
    let number = usize::try_from(bone).ok().and_then(|bone| numbers.get(bone));
    number.map_or(bone, |&number| number as i16)
}

impl Game {
    /// Lets [`Character::renumber_ragdoll`] say which bone of a ragdoll is which, and keeps graphs with a ragdoll from
    /// looking for a whole world around them, for the rest of the process.
    pub fn stand_in_for_ragdolls(&mut self) {
        const GET_NUMBER: usize = 0x1_40f9_8ef0;
        /// `GraphPhysicsStepListener::AddGraphToUpdate`, `bhkWorld::AddPhysicsStepListener`, and
        /// `BShkbAnimationGraph::InterpPose`, which takes the pose of the ragdoll over. Tests say themselves when a ragdoll
        /// is driven and when its pose is taken over.
        const MOVE: [usize; 3] = [0x1_4163_c4f0, 0x1_41d7_2090, 0x1_4161_d9a0];

        extern "win64" fn nothing(_: usize, _: usize, _: usize) {}
        // SAFETY: the signatures of the functions. The first two arguments of the first one are an interface and a context,
        // and the others give nothing back.
        unsafe {
            self.replace(GET_NUMBER, number_of_bone as *const c_void);
            MOVE.into_iter().for_each(|function| self.replace(function, nothing as *const c_void));
        }
    }
}

impl Ragdoll {
    /// Where the `hkbnpRagdollInterface` is.
    pub fn address(&self) -> *mut c_void {
        self.interface
    }
}

impl Character<'_> {
    /// Gives the character a ragdoll, whose bodies are made in a world but do not take part in it yet.
    ///
    /// # Safety
    ///
    /// For a `hknpWorld` and a `hknpRagdollData` of the same game, which live as long as the character.
    pub unsafe fn give_ragdoll(&mut self, world: *mut c_void, data: *const c_void) -> Ragdoll {
        const RAGDOLLS: i32 = 0x20;
        /// Where a `bhkWorld` has its `hkbnpPhysicsInterface`.
        const INTERFACE_OF_WORLD: usize = 0x30;

        let physics = Memory::new();
        let interface = Box::leak(Memory::new());
        // SAFETY: the signatures of the constructors of `hkbnpPhysicsInterface`, with nothing for threads, and of
        // `hkbnpRagdollInterface`, and of two functions of `hkbCharacter`. The caller vouches for the rest.
        unsafe {
            let new: unsafe extern "win64" fn(usize, *mut c_void, usize, usize, usize) =
                self.game.function(0x1_418d_4200);
            new(physics.address(), world, 0, 0, 0);
            call(0x1_4173_5f50, [interface.address(), physics.address(), data.expose_provenance(), 0]);
            let character = self.graph.address() + place::CHARACTER;
            if self.graph.get::<usize>(member::DRIVER) == 0 {
                self.game.function::<unsafe extern "win64" fn(usize, i32)>(0x1_4187_f150)(character, RAGDOLLS);
            }
            call(0x1_4187_efe0, [character, interface.address(), 0, 0]);
        }
        let mut stand_in = Memory::new();
        stand_in.set(INTERFACE_OF_WORLD, physics.address());
        self.world = Some(stand_in);
        Ragdoll { physics, interface: (&raw mut *interface).cast() }
    }

    /// Lets the character find its bones among those of a mesh, which has them in another order. `numbers` has the new
    /// number of each bone. In the game, `ReplaceRagdoll` does this with what it finds in a scene.
    ///
    /// # Safety
    ///
    /// For a `hknpRagdollData` of the same game that lives as long as the character, and that this was not called for yet.
    pub unsafe fn renumber_ragdoll(&mut self, data: *const c_void, numbers: &[usize]) {
        const SKELETON: usize = 0x78;
        const REFERENCE_POSE: usize = 0x38;
        const SIZE: usize = 0xc0;
        /// `m_ragdollToAnimationSkeletonMapper` and the one for the other way.
        const MAPPERS: [usize; 2] = [0x28, 0x30];
        const SKELETONS: usize = 0x10;
        const SIMPLE: usize = 0x50;
        const CHAINS: usize = 0x60;

        /// Gives an object a list of its own in place of one that it shares.
        ///
        /// # Safety
        ///
        /// There must be a `hkArray` with items of this size.
        unsafe fn copied<const SIZE: usize>(object: &mut Memory, list: usize) -> &'static mut [[u8; SIZE]] {
            #[derive(Clone, Copy)]
            #[repr(align(16))]
            struct Aligned<const SIZE: usize>([u8; SIZE]);
            let Array { items, count, capacity } = object.get::<Array<Aligned<SIZE>>>(list);
            // SAFETY: the caller vouches for it. The copy has the same layout without its alignment.
            unsafe {
                let copy = Array { items, count, capacity }.items().to_vec().leak();
                object.set(list, Array { items: copy.as_ptr(), count, capacity });
                std::slice::from_raw_parts_mut(copy.as_mut_ptr().cast(), copy.len())
            }
        }

        numbers.clone_into(&mut NUMBERS.lock().unwrap_or_else(PoisonError::into_inner));
        let units = self.game.havok().scale().recip();
        // SAFETY: the members of a `hknpRagdollData`, a `hkaSkeleton`, a `hkbCharacterSetup` and a `hkaSkeletonMapper`,
        // none of which anything else uses now. Bones of the ragdoll are the first ones in the first mapping, and the
        // second ones in the other.
        unsafe {
            let skeleton = data.byte_add(SKELETON).cast::<*const u8>().read();
            let rest = &*skeleton.add(REFERENCE_POSE).cast::<Array<Place>>();
            for index in 0..rest.items().len() {
                let place = rest.items.cast_mut().add(index);
                for number in &mut (*place).translation.0 {
                    *number *= units;
                }
            }
            let setup = self.graph.get::<*const u8>(place::SETUP);
            for (way, mapper) in MAPPERS.into_iter().enumerate() {
                // Others with the same files go on using the mapping that was loaded, so this one gets a copy.
                let place = setup.add(mapper).cast::<*const Memory>().cast_mut();
                let mut copy = Memory::new();
                (&raw mut *copy).cast::<u8>().copy_from(place.read().cast::<u8>(), SIZE);
                let simple = copied::<0x40>(&mut copy, SIMPLE);
                let chains = copied::<0x70>(&mut copy, CHAINS);
                let renumber = |item: &mut [u8], at: usize| {
                    let bytes = &mut item[2 * at..][..2];
                    let number = i16::from_le_bytes([bytes[0], bytes[1]]);
                    let new = numbers[usize::try_from(number).expect("all bones of a mapping are there")] as i16;
                    bytes.copy_from_slice(&new.to_le_bytes());
                };
                simple.iter_mut().for_each(|item| renumber(item, way));
                for item in chains {
                    [0, 1].into_iter().for_each(|end| renumber(item, 2 * way + end));
                }
                copy.set(SKELETONS + 8 * way, skeleton);
                place.write(Box::leak(copy));
            }
        }
    }

    /// Puts the bodies of the ragdoll into their world.
    pub fn show_ragdoll(&mut self, ragdoll: &Ragdoll) {
        const WORLD: usize = 0x18;
        let mut result = 0_usize;
        // SAFETY: the signatures of `addRagdollToWorld` of `hkbnpRagdollInterface`, and of `commitAddBodies` of `hknpWorld`.
        unsafe {
            let interface = ragdoll.interface.expose_provenance();
            call(0x1_4173_70c0, [interface, (&raw mut result).expose_provenance(), ragdoll.physics.address(), 0]);
            call(0x1_414b_e430, [ragdoll.physics.get(WORLD), 0, 0, 0]);
        }
    }

    /// Lets the graph have played another pose.
    pub fn set_pose(&mut self, pose: &[Bone]) {
        self.put_pose(place::OUTPUT, pose);
    }

    /// Says how the character lay last, with what it took over from its ragdoll.
    pub fn set_last_pose(&mut self, pose: &[Bone]) {
        self.put_pose(place::POSE, pose);
    }

    fn put_pose(&mut self, output: usize, pose: &[Bone]) {
        const POSE: usize = 2;
        let (header, data) = self.track(output, POSE);
        // SAFETY: the track has room for the bones of the skeleton. After them come their weights, and that all count.
        unsafe {
            assert!(pose.len() <= (*header).capacity as usize);
            (*header).length = pose.len() as i16;
            (*header).part = 1.0;
            for (index, bone) in pose.iter().enumerate() {
                data.cast::<Place>().add(index).write(Place::of(bone));
            }
            let weights = data.cast::<Place>().add(pose.len()).cast::<f32>();
            (0..=pose.len()).for_each(|index| weights.add(index).write(1.0));
        }
    }

    /// What the graph played, before the ragdoll has a say in it. [`pose`](Self::pose) is what becomes of it in a scene.
    pub fn played_pose(&self) -> Vec<Bone> {
        self.pose_of(place::OUTPUT)
    }

    /// Whether the files gave the character a ragdoll of its own, which only knows its skeleton.
    pub fn has_ragdoll(&self) -> bool {
        self.graph.get::<usize>(member::INTERFACE) != 0
    }

    /// The header and the data of a track of what came out of the graph.
    fn track(&self, output: usize, track: usize) -> (*mut Header, *mut u8) {
        const COUNT: usize = 4;
        // SAFETY: a character that was loaded has both outputs, with so many tracks.
        unsafe {
            let tracks = self.graph.get::<*const *mut u8>(output).read();
            let count = tracks.add(COUNT).cast::<i32>().read();
            assert!((track as i32) < count, "there are only {count} tracks");
            let header = tracks.add(0x10 * (track + 1)).cast::<Header>();
            (header, tracks.offset((*header).offset.into()))
        }
    }

    /// What the graph says about the ragdoll.
    pub fn controls(&self, track: Track) -> Controls {
        let (header, data) = self.track(place::OUTPUT, track as usize);
        // SAFETY: a track has so many items, and after them the list of bones.
        unsafe {
            let header = *header;
            let numbers = header.length.max(0) as usize * header.item_size as usize / 4;
            let bones = match header.flags {
                flags if flags & PALETTE != 0 => header.capacity,
                flags if flags & SPARSE != 0 => header.length,
                _ => 0,
            };
            Controls {
                part: header.part,
                numbers: (0..numbers).map(|index| data.cast::<f32>().add(index).read()).collect(),
                bones: (0..bones as usize).map(|index| data.add(header.bones() + index).cast::<i8>().read()).collect(),
            }
        }
    }

    /// Lets the graph have said something else about the ragdoll.
    ///
    /// # Panics
    ///
    /// If the track has no room for so much.
    pub fn set_controls(&mut self, track: Track, controls: &Controls) {
        let (header, data) = self.track(place::OUTPUT, track as usize);
        // SAFETY: as in `controls`, and all of it is within the capacity of the track.
        unsafe {
            let size = (*header).item_size as usize / 4;
            let length = controls.numbers.len() / size.max(1);
            assert!(length <= (*header).capacity as usize, "{track:?} has no room: {:?}", *header);
            (*header).part = controls.part;
            (*header).length = length as i16;
            data.cast::<f32>().copy_from(controls.numbers.as_ptr(), controls.numbers.len());
            if !controls.bones.is_empty() {
                assert!(controls.bones.len() <= (*header).capacity as usize);
                (*header).flags |= if track == Track::Put { SPARSE } else { PALETTE };
                data.add((*header).bones()).cast::<i8>().copy_from(controls.bones.as_ptr(), controls.bones.len());
            }
        }
    }

    /// Lets the ragdoll follow the pose of the graph, before a step of its world, for a character at some place. With no
    /// time, it is put where the pose is.
    pub fn drive(&mut self, ragdoll: &Ragdoll, at: &Bone, seconds: f32) {
        type Drive = unsafe extern "win64" fn(usize, f32, usize, *mut c_void);
        self.stand_at(at);
        let context = self.context_in(&ragdoll.physics);
        // SAFETY: the signatures of `preGenerate` of `hkbRagdollDriver`, which comes before a graph plays, and of its
        // `driveToPose`.
        unsafe {
            call(0x1_416f_de60, [self.graph.get(member::DRIVER), 0, 0, 0]);
            let drive: Drive = self.game.function(0x1_416f_de80);
            drive(self.graph.get(member::DRIVER), seconds, context.address(), self.graph.get(place::OUTPUT));
        }
    }

    /// Takes the pose of the ragdoll over after a step of its world. Gives the pose, and where the character is then.
    pub fn take_over(&mut self, ragdoll: &Ragdoll, at: &Bone) -> (Vec<Bone>, Bone) {
        type Take = unsafe extern "win64" fn(usize, usize, f32, *mut c_void);
        self.stand_at(at);
        let context = self.context_in(&ragdoll.physics);
        // SAFETY: the signature of `hkbRagdollDriver::postPhysics`, without any time that the world is behind.
        let place = unsafe {
            let take: Take = self.game.function(0x1_416f_f3a0);
            take(self.graph.get(member::DRIVER), context.address(), 0.0, self.graph.get(place::OUTPUT));
            self.place_of_character(place::OUTPUT).read()
        };
        (self.pose_of(place::OUTPUT), bone(&place))
    }

    /// The pose of the ragdoll in the world, in units of the physics engine.
    pub fn pose_of_ragdoll(&self, ragdoll: &Ragdoll) -> Vec<Bone> {
        const GET_SKELETON: usize = 0x1_4173_6cc0;
        const GET_POSE: usize = 0x1_4173_6de0;
        const BONES: usize = 0x28;
        // SAFETY: the signatures of `getSkeleton` and `getPoseWorldSpace` of `hkbnpRagdollInterface`. The pose has as many
        // bones as the skeleton.
        unsafe {
            let interface = ragdoll.interface.expose_provenance();
            let skeleton = std::ptr::with_exposed_provenance::<u8>(ask(GET_SKELETON, [interface, 0, 0, 0]));
            let count = (*skeleton.add(BONES).cast::<Array<[usize; 2]>>()).items().len();
            let mut pose = vec![Place::IDENTITY; count];
            call(GET_POSE, [interface, pose.as_mut_ptr().expose_provenance(), 0, 0]);
            pose.iter().map(bone).collect()
        }
    }

    fn stand_at(&mut self, at: &Bone) {
        let there =
            Place { translation: at.translation.into(), rotation: Vector(at.rotation.into()), scale: at.scale.into() };
        // SAFETY: both places belong to the character, and nothing else uses them now.
        unsafe {
            self.place_of_character(place::OUTPUT).write(there);
            self.place_of_character(place::POSE).write(there);
        }
    }

    /// A `hkbContext` for the character in a world.
    fn context_in(&self, physics: &Memory) -> Box<Memory> {
        let context = Memory::new();
        // SAFETY: the signature of its constructor. Nothing is there for attachments.
        unsafe {
            call(0x1_4172_0530, [context.address(), self.graph.address() + place::CHARACTER, physics.address(), 0]);
        };
        context
    }
}

impl Place {
    const IDENTITY: Self =
        Self { translation: Vector([0.0; 4]), rotation: Vector([0.0, 0.0, 0.0, 1.0]), scale: Vector([1.0; 4]) };

    fn of(bone: &Bone) -> Self {
        Self { translation: bone.translation.into(), rotation: Vector(bone.rotation.into()), scale: bone.scale.into() }
    }
}

fn bone(place: &Place) -> Bone {
    let Place { translation, rotation, scale } = *place;
    Bone {
        name: String::new(),
        translation: translation.into(),
        rotation: Quat::from_vec4(Vec4::from_array(rotation.0)),
        scale: scale.into(),
    }
}
