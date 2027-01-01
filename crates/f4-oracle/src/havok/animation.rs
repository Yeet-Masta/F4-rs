//! Animations and poses, as the game's own code samples and mixes them.
//!
//! What is loaded stays as long as the process.
//!
//! The game lets the processor take numbers that are almost 0 for 0, which is not done here. It changes nothing that is
//! larger than the smallest ordinary number.

use std::{
    ffi::{CString, c_char, c_void},
    ptr,
};

use f4_animation::{Cut, Layer, Placement};
use f4_core::maths::Transform;
use glam::{Mat3, Quat, Vec3};

use super::{Array, Havok, Vector};
use crate::{
    game::{Game, text},
    shading::Memory,
};

/// The animations and skeletons of a file, a `hkaAnimationContainer`.
#[derive(Clone, Copy)]
pub struct AnimationFile<'a> {
    game: &'a Game,
    container: *const c_void,
}

/// A `hkaAnimationBinding` with its animation.
#[derive(Clone, Copy)]
pub struct GameAnimation<'a> {
    game: &'a Game,
    binding: *const c_void,
    animation: *const c_void,
}

/// A `hkaSkeleton`.
#[derive(Clone, Copy)]
pub struct GameSkeleton<'a> {
    game: &'a Game,
    skeleton: *const c_void,
}

/// A `hkQsTransformf`.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
struct Qs {
    translation: Vector,
    rotation: Vector,
    scale: Vector,
}

/// An object that a file has by its name, a `hkRootLevelContainer::NamedVariant`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Named {
    name: *const u8,
    class: *const u8,
    object: *const c_void,
}

/// What `hkaSampleAndCombineUtils::blendAdditive` has to know.
#[repr(C)]
struct Addition {
    tracks: *const Qs,
    last_track: i32,
    bones: i32,
    partitions: i32,
    weight: f32,
    weights: *const u8,
    track_to_bone: *const i16,
    partition_indices: *const i16,
    skeleton_partitions: *const c_void,
}

const _: () = assert!(size_of::<Qs>() == 0x30 && size_of::<Named>() == 0x18 && size_of::<Addition>() == 0x38);

impl From<Placement> for Qs {
    fn from(Placement { translation, rotation, scale }: Placement) -> Self {
        Self { translation: translation.into(), rotation: Vector(rotation.to_array()), scale: scale.into() }
    }
}

impl From<Qs> for Placement {
    fn from(Qs { translation, rotation, scale }: Qs) -> Self {
        Self { translation: translation.into(), rotation: Quat::from_array(rotation.0), scale: scale.into() }
    }
}

fn to_game(pose: &[Placement]) -> Vec<Qs> {
    pose.iter().copied().map(Qs::from).collect()
}

fn from_game(pose: Vec<Qs>) -> Vec<Placement> {
    pose.into_iter().map(Placement::from).collect()
}

/// Reads a field of an object.
///
/// # Safety
///
/// The object must have a field of this type there.
unsafe fn field<T: Copy>(object: *const c_void, offset: usize) -> T {
    // SAFETY: the caller vouches for it.
    unsafe { object.byte_add(offset).cast::<T>().read() }
}

/// The function at a place in the list of an object's virtual functions.
///
/// # Safety
///
/// The object must have such a list with a function of this type there.
unsafe fn method<F: Copy>(object: *const c_void, index: usize) -> F {
    // SAFETY: the caller vouches for it. The list's address is the first field.
    unsafe { field::<*const c_void>(object, 0).cast::<F>().add(index).read() }
}

impl<'a> Havok<'a> {
    /// Lets the game read a `.hkx` file, and gives the animations and skeletons in it.
    ///
    /// # Panics
    ///
    /// If it has none.
    pub fn load_animations(self, file: &[u8]) -> AnimationFile<'a> {
        /// Where a `hkNativeResource` has the address of the contents.
        const CONTENTS: usize = 0x20;
        let mut aligned = vec![0_u128; file.len().div_ceil(size_of::<u128>())];
        // SAFETY: there is room for all bytes.
        unsafe { ptr::copy_nonoverlapping(file.as_ptr(), aligned.as_mut_ptr().cast(), file.len()) };
        let size = i32::try_from(file.len()).expect("files are small");
        // SAFETY: the signature of `hkNativePackfileUtils::load`, which copies the file. Without a registry it uses its
        // own. The root of all files with animations is a list of named objects.
        let objects = unsafe {
            let load: unsafe extern "win64" fn(*const u128, i32, *const c_void) -> *const c_void =
                self.game.function(0x1_4174_a0e0);
            let resource = load(aligned.as_ptr(), size, ptr::null());
            (*field::<*const Array<Named>>(resource, CONTENTS)).items()
        };
        // SAFETY: the names of classes are text.
        let container = objects.iter().find(|object| unsafe { text(object.class) } == "hkaAnimationContainer");
        let container = container.expect("a file with animations or skeletons").object;
        AnimationFile { game: self.game, container }
    }

    /// Mixes two poses, with `hkaSkeletonUtils::blendPoses` and its copy `blendPosesNoAlias`.
    ///
    /// # Panics
    ///
    /// If the two do not give the same.
    pub fn blend(self, one: &[Placement], other: &[Placement], weight: f32) -> Vec<Placement> {
        let (one, other) = (to_game(one), to_game(other));
        let [mixed, same] = [0x1_4188_5e10, 0x1_4188_6090].map(|address| {
            let mut mixed = vec![Qs::default(); one.len()];
            // SAFETY: the signature of both functions. All three poses have as many bones.
            unsafe {
                let blend: unsafe extern "win64" fn(u32, *const Qs, *const Qs, f32, *mut Qs) =
                    self.game.function(address);
                blend(count(&one), one.as_ptr(), other[..one.len()].as_ptr(), weight, mixed.as_mut_ptr());
            }
            from_game(mixed)
        });
        assert_eq!(mixed, same, "two copies of a function");
        mixed
    }

    /// The same with a weight for each bone, with one of the functions `blendPosesNoAlias`.
    pub fn blend_bones(self, one: &[Placement], other: &[Placement], weights: &[f32]) -> Vec<Placement> {
        let (one, other) = (to_game(one), to_game(other));
        let mut mixed = vec![Qs::default(); one.len()];
        // SAFETY: the signature of the function. All four have as many bones.
        unsafe {
            let blend: unsafe extern "win64" fn(u32, *const Qs, *const Qs, *const f32, *mut Qs) =
                self.game.function(0x1_4188_5f30);
            let (other, weights) = (&other[..one.len()], &weights[..one.len()]);
            blend(count(&one), one.as_ptr(), other.as_ptr(), weights.as_ptr(), mixed.as_mut_ptr());
        }
        from_game(mixed)
    }

    /// Adds one pose to another, with `hkaSampleAndCombineUtils::blendAdditive`.
    ///
    /// # Panics
    ///
    /// If the layer does not add anything.
    pub fn add(self, pose: &[Placement], addition: &[Placement], layer: Layer, weight: f32) -> Vec<Placement> {
        let hint = match layer {
            Layer::Replaces => panic!("the game does this with another function"),
            Layer::AddsToParent => 1,
            Layer::AddsToBone => 2,
        };
        let (mut pose, addition) = (to_game(pose), to_game(&addition[..pose.len()]));
        let bones = i32::try_from(pose.len()).expect("few bones");
        let mut addition = Addition {
            tracks: addition.as_ptr(),
            last_track: bones - 1,
            bones,
            partitions: 0,
            weight,
            weights: ptr::null(),
            track_to_bone: ptr::null(),
            partition_indices: ptr::null(),
            skeleton_partitions: ptr::null(),
        };
        // SAFETY: the signature of the function. Without lists, each track is for the bone with the same number.
        unsafe {
            let add: unsafe extern "win64" fn(*mut Addition, *mut Qs, i32) = self.game.function(0x1_4188_9350);
            add(&raw mut addition, pose.as_mut_ptr(), hint);
        }
        from_game(pose)
    }

    /// Puts the values of tracks where their bones are, with `hkbClipGeneratorUtils::convertTrackPoseToBonePose`.
    /// Gives nothing for bones without a track. Without a list, each track has the bone with its own number.
    pub fn bones_of_tracks(self, tracks: &[Placement], bones: &[i16], count: usize) -> Vec<Option<Placement>> {
        /// Where the tracks of a `hkbGeneratorOutput` have the header for poses, and where poses begin.
        const POSE: usize = 0x30;
        const START: usize = 0x40;

        let mut tracks = to_game(tracks);
        let mut output = vec![Qs::default(); START.div_ceil(size_of::<Qs>()) + count + count.div_ceil(12) + 1];
        let header = output.as_mut_ptr().cast::<u8>();
        let weights = START + count * size_of::<Qs>();
        let short = |number: usize| i16::try_from(number).expect("few bones");
        let list =
            Array { items: bones.as_ptr(), count: i32::try_from(bones.len()).expect("few tracks"), capacity: 1 << 31 };
        let output_address = header;
        let nothing = Memory::new();
        // SAFETY: the signature of the function. The output has the headers of three kinds of tracks, and room for the
        // poses, a weight for each bone and one more. Partitions and the mirrored skeleton are not used.
        unsafe {
            header.add(4).cast::<i32>().write(3);
            header.add(POSE).cast::<[i16; 4]>().write([
                short(count),
                short(count),
                short(START),
                short(size_of::<Qs>()),
            ]);
            type Convert = unsafe extern "win64" fn(
                i32,
                *mut Qs,
                *const *mut u8,
                *const Array<i16>,
                *const i16,
                i16,
                *const c_void,
                *const Qs,
                bool,
                *const c_void,
                *const c_void,
                *const Memory,
                bool,
            );
            self.game.function::<Convert>(0x1_419a_c9f0)(
                i32::try_from(tracks.len()).expect("few tracks"),
                tracks.as_mut_ptr(),
                &raw const output_address,
                &raw const list,
                ptr::null(),
                0,
                ptr::null(),
                ptr::null(),
                false,
                ptr::null(),
                ptr::null(),
                &raw const *nothing,
                true,
            );
            (0..count)
                .map(|bone| {
                    let weight = header.add(weights).cast::<f32>().add(bone).read();
                    let place = header.add(START).cast::<Qs>().add(bone).read_unaligned();
                    (weight != 0.0).then(|| place.into())
                })
                .collect()
        }
    }

    /// The bones as the game puts them into a scene, with `BShkbUtils::SyncSceneGraphs`.
    pub fn in_scene(self, pose: &[Placement]) -> Vec<Transform> {
        /// Where a `BSFlattenedBoneTree` has its list of bones, how large each of them is, and what each has first: a
        /// `NiTransform`.
        const BONES: usize = 0x148;
        const BONE: usize = 0xa0;

        let pose = to_game(pose);
        let mut bones = vec![[0_u128; BONE / size_of::<u128>()]; pose.len()];
        let mut tree = Memory::new();
        tree.set(BONES, bones.as_mut_ptr());
        let places: Vec<_> = (0..pose.len()).map(|index| (tree.address(), index)).collect();
        let size = count(&pose);
        // The list of a `BSTArray`, with its capacity and size.
        let list = (places.as_ptr() as usize, u64::from(size), u64::from(size));
        // SAFETY: the signature of the function. The tree has no nodes, so that its bones get the transforms. The name
        // of the project is not used.
        unsafe {
            let sync: unsafe extern "win64" fn(*const Qs, *const (usize, u64, u64), i32, *const Memory) =
                self.game.function(0x1_4170_4940);
            sync(pose.as_ptr(), &raw const list, -1, &raw const *tree);
        }
        bones
            .iter()
            .map(|bone| {
                // SAFETY: a `NiTransform` is four times four numbers: the axes, then the place and the size.
                let [x, y, z, place] = unsafe { ptr::from_ref(bone).cast::<[Vector; 4]>().read_volatile() };
                let [x, y, z] = [x, y, z].map(Vec3::from);
                Transform { rotation: Mat3::from_cols(x, y, z), translation: place.into(), scale: place.0[3] }
            })
            .collect()
    }
}

/// How many bones a pose has.
fn count(pose: &[Qs]) -> u32 {
    u32::try_from(pose.len()).expect("few bones")
}

impl<'a> AnimationFile<'a> {
    /// The animations in it.
    pub fn animations(self) -> Vec<GameAnimation<'a>> {
        const BINDINGS: usize = 0x30;
        const ANIMATION: usize = 0x18;
        self.objects(BINDINGS)
            .iter()
            .map(|&binding| {
                // SAFETY: a binding has a link to its animation there.
                GameAnimation { game: self.game, binding, animation: unsafe { field(binding, ANIMATION) } }
            })
            .collect()
    }

    /// The skeletons in it.
    pub fn skeletons(self) -> Vec<GameSkeleton<'a>> {
        const SKELETONS: usize = 0x10;
        self.objects(SKELETONS).iter().map(|&skeleton| GameSkeleton { game: self.game, skeleton }).collect()
    }

    fn objects(&self, offset: usize) -> &[*const c_void] {
        // SAFETY: a container has lists of links at both places that are asked for, and nothing changes them.
        unsafe { (*self.container.byte_add(offset).cast::<Array<*const c_void>>()).items() }
    }
}

impl GameAnimation<'_> {
    /// Where its tracks are at a time, and the values of its tracks of numbers.
    pub fn tracks(&self, time: f32) -> (Vec<Placement>, Vec<f32>) {
        const COUNTS: usize = 0x18;
        const SAMPLE: usize = 4;
        // SAFETY: an animation has the numbers of its tracks there, and its method `sampleTracks` fills as many.
        unsafe {
            let [transforms, numbers] =
                field::<[i32; 2]>(self.animation, COUNTS).map(|count| usize::try_from(count).expect("a count"));
            // The game's functions may write a little more than they say.
            let mut places = vec![Qs::default(); transforms + 4];
            let mut values = vec![0.0; numbers + 4];
            let sample: unsafe extern "win64" fn(*const c_void, f32, *mut Qs, *mut f32) =
                method(self.animation, SAMPLE);
            sample(self.animation, time, places.as_mut_ptr(), values.as_mut_ptr());
            places.truncate(transforms);
            values.truncate(numbers);
            (from_game(places), values)
        }
    }

    /// Which bone each track moves, or nothing if each moves the one with its own number.
    pub fn bones(&self) -> &[i16] {
        const BONES: usize = 0x20;
        // SAFETY: a binding has a list of them there, which nothing changes.
        unsafe { (*self.binding.byte_add(BONES).cast::<Array<i16>>()).items() }
    }

    /// The numbers of a skeleton after the tracks of numbers have changed some of them, with
    /// `hkbClipGeneratorUtils::generateWeightedFloatSlots`.
    pub fn slots(&self, tracks: &[f32], rest: &[f32]) -> Vec<f32> {
        let [mut tracks, mut slots] = [tracks.to_vec(), rest.to_vec()];
        let [track_count, slot_count] = [&tracks, &slots].map(|list| i32::try_from(list.len()).expect("few numbers"));
        // SAFETY: the signature of the function. It gets as many numbers as it is told.
        unsafe {
            let put: unsafe extern "win64" fn(i32, *mut f32, i32, *const c_void, f32, *mut f32) =
                self.game.function(0x1_419a_cdf0);
            put(track_count, tracks.as_mut_ptr(), slot_count, self.binding, 1.0, slots.as_mut_ptr());
        }
        slots
    }

    /// What moves the whole actor, a `hkaDefaultAnimatedReferenceFrame`.
    fn motion(&self) -> Option<*const c_void> {
        const MOTION: usize = 0x20;
        // SAFETY: an animation has a link there, which can be empty.
        let motion: *const c_void = unsafe { field(self.animation, MOTION) };
        (!motion.is_null()).then_some(motion)
    }

    /// Where the actor is at a time, if the animation moves it.
    pub fn motion_at(&self, time: f32) -> Option<Placement> {
        const AT: usize = 4;
        let motion = self.motion()?;
        let mut place = Qs::default();
        // SAFETY: the signature of `getReferenceFrame`.
        unsafe {
            let at: unsafe extern "win64" fn(*const c_void, f32, *mut Qs) = method(motion, AT);
            at(motion, time, &raw mut place);
        }
        Some(place.into())
    }

    /// How the actor moves from one time to another, if the animation moves it.
    pub fn motion_between(&self, from: f32, to: f32, loops: i32, cut: Cut) -> Option<Placement> {
        const BETWEEN: usize = 5;
        let motion = self.motion()?;
        let mut place = Qs::default();
        // SAFETY: the signature of `getDeltaReferenceFrame`.
        unsafe {
            let between: unsafe extern "win64" fn(*const c_void, f32, f32, i32, *mut Qs, f32, f32) =
                method(motion, BETWEEN);
            between(motion, from, to, loops, &raw mut place, cut.start, cut.end);
        }
        Some(place.into())
    }
}

impl GameSkeleton<'_> {
    /// Which bone has a name, with `hkaSkeletonUtils::findBoneWithName`.
    pub fn find(&self, name: &str) -> Option<usize> {
        let name = CString::new(name).expect("a name without zeros");
        // SAFETY: the signature of the function. Without one to compare names, it uses that of Havok.
        let bone = unsafe {
            let find: unsafe extern "win64" fn(*const c_void, *const c_char, *const c_void) -> i32 =
                self.game.function(0x1_4188_6610);
            find(self.skeleton, name.as_ptr(), ptr::null())
        };
        usize::try_from(bone).ok()
    }

    /// Where the bones of a pose are in the model, with `hkaSkeletonUtils::transformLocalPoseToModelPose`.
    pub fn in_model(&self, pose: &[Placement]) -> Vec<Placement> {
        const PARENTS: usize = 0x18;
        let pose = to_game(pose);
        let mut model = vec![Qs::default(); pose.len()];
        // SAFETY: the signature of the function. The skeleton has a list of parents there, with one for each bone.
        unsafe {
            let parents = (*self.skeleton.byte_add(PARENTS).cast::<Array<i16>>()).items();
            assert_eq!(parents.len(), pose.len(), "a pose of another skeleton");
            let transform: unsafe extern "win64" fn(u32, *const i16, *const Qs, *mut Qs) =
                self.game.function(0x1_4188_53a0);
            transform(count(&pose), parents.as_ptr(), pose.as_ptr(), model.as_mut_ptr());
        }
        from_game(model)
    }
}
