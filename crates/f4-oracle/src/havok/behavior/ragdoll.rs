//! Ragdolls of characters, which the game's own `hkbRagdollDriver` drives in a world of its physics engine.
//!
//! In the game, a scene says which ragdoll belongs to a graph, and the steps of the world say when it is driven. Neither
//! is here, so [`Character::give_ragdoll`], [`Character::drive`] and [`Character::take_over`] do what they would.

use std::ffi::c_void;

use glam::{Quat, Vec4};

use super::{Bone, Character, Place, Vector, place};
use crate::{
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
        Ragdoll { physics, interface: (&raw mut *interface).cast() }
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
        // SAFETY: the signature of `hkbRagdollDriver::driveToPose`.
        unsafe {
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
        let there = Place {
            translation: at.translation.into(),
            rotation: Vector(at.rotation.into()),
            scale: at.scale.into(),
        };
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
        unsafe { call(0x1_4172_0530, [context.address(), self.graph.address() + place::CHARACTER, physics.address(), 0]) };
        context
    }
}

impl Place {
    const IDENTITY: Self =
        Self { translation: Vector([0.0; 4]), rotation: Vector([0.0, 0.0, 0.0, 1.0]), scale: Vector([1.0; 4]) };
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
