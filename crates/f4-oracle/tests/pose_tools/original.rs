//! The game's own functions that map, mirror and move poses.
//!
//! What is loaded from files stays as long as the process.

use std::{ffi::c_void, mem::offset_of, ptr};

use f4_animation::{
    Distances, Placement,
    feet::{Footing, Ground, Leg, Speed, Step},
    reach::{Children, Gaze, Goal, Limb, Range, Strength},
};
use f4_oracle::game::{Game, text};
use glam::{Quat, Vec3};

/// Four numbers, a `hkVector4f`.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(16))]
pub struct Vector([f32; 4]);

/// A `hkQsTransformf`.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C)]
pub struct Qs {
    translation: Vector,
    rotation: Vector,
    scale: Vector,
}

/// Room for an object of the game, which is all 0. The largest one here has 240 bytes.
#[repr(C, align(16))]
struct Object([u8; 0x100]);

/// A `hkArray`.
#[repr(C)]
struct Array<T> {
    items: *mut T,
    count: i32,
    capacity: u32,
}

/// An object that a file has by its name, a `hkRootLevelContainer::NamedVariant`.
#[repr(C)]
struct Named {
    name: *const u8,
    class: *const u8,
    object: *const c_void,
}

/// What `hkaTwoJointsIkSolver` has to know.
#[repr(C)]
struct LimbSetup {
    /// Upper, lower, end, and the two that keep their place.
    bones: [i16; 5],
    hinge: Vector,
    cosine_of_max: f32,
    cosine_of_min: f32,
    /// In degrees.
    max_bend: f32,
    strengths: [f32; 3],
    place: Vector,
    rotation: Vector,
    grip: Vector,
    grip_rotation: Vector,
    has_place: bool,
    has_rotation: bool,
}

/// What `hkaLookAtIkSolver` has to know.
#[repr(C)]
struct GazeSetup {
    forward: Vector,
    eye: Vector,
    middle: Vector,
    cone: f32,
}

/// The limits of `hkaLookAtIkSolver`, if they are not the same to all sides.
#[repr(C)]
struct GazeSides {
    /// Up, down, left and right.
    angles: [f32; 4],
    upward: Vector,
}

/// What `hkaFootPlacementIkSolver` has to know about a leg.
#[repr(C)]
struct LegSetup {
    skeleton: *const c_void,
    /// Hip, knee and ankle.
    bones: [i16; 3],
    hinge: Vector,
    toe: Vector,
    up: Vector,
    model_up: Vector,
    /// The ground, the ankle when planted and when raised, and its highest and lowest place.
    heights: [f32; 5],
    cosine_of_max: f32,
    cosine_of_min: f32,
    feels_up: f32,
    feels_down: f32,
    holds_still: bool,
}

/// What `hkaFootPlacementIkSolver` gets in each frame.
#[repr(C)]
struct StepInput {
    animated_ankle: Qs,
    model: Qs,
    is_on: bool,
    caster: *const Caster<'static>,
    /// On and off, rising, falling, planted, raised, holding.
    speeds: [f32; 6],
    /// In degrees.
    max_bend: f32,
    filter: u32,
    uses_filter: bool,
    keeps_toe_up: bool,
}

/// What `hkaFootPlacementIkSolver` says about a frame.
#[derive(Default)]
#[repr(C)]
struct StepOutput {
    normal: Vector,
    too_low: f32,
    place: Vector,
    is_grounded: bool,
}

/// A `hkaRaycastInterface` that asks a function.
#[repr(C)]
struct Caster<'a> {
    functions: *const [*const c_void; 3],
    cast: &'a dyn Fn(Vec3, Vec3) -> Option<Ground>,
}

const _: () = {
    assert!(size_of::<Qs>() == 0x30 && size_of::<Named>() == 0x18 && size_of::<Array<u8>>() == 0x10);
    assert!(size_of::<LimbSetup>() == 0x90 && size_of::<GazeSetup>() == 0x40 && size_of::<GazeSides>() == 0x20);
    assert!(size_of::<LegSetup>() == 0x80 && size_of::<StepInput>() == 0xa0 && size_of::<StepOutput>() == 0x40);
};

impl From<Vec3> for Vector {
    fn from(vector: Vec3) -> Self {
        Self(vector.extend(0.0).to_array())
    }
}

impl From<Quat> for Vector {
    fn from(rotation: Quat) -> Self {
        Self(rotation.to_array())
    }
}

impl From<Vector> for Vec3 {
    fn from(Vector([x, y, z, _]): Vector) -> Self {
        Self::new(x, y, z)
    }
}

impl From<Placement> for Qs {
    fn from(Placement { translation, rotation, scale }: Placement) -> Self {
        Self { translation: translation.into(), rotation: rotation.into(), scale: scale.into() }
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

fn from_game(pose: &[Qs]) -> Vec<Placement> {
    pose.iter().copied().map(Placement::from).collect()
}

fn short(bone: usize) -> i16 {
    i16::try_from(bone).expect("few bones")
}

impl Object {
    fn new() -> Box<Self> {
        Box::new(Self([0; 0x100]))
    }
}

impl<T> Array<T> {
    /// # Safety
    ///
    /// The list must have been filled, and nothing may change it meanwhile.
    unsafe fn items(&self) -> &[T] {
        let count = usize::try_from(self.count).expect("a count");
        if count == 0 {
            return &[];
        }
        // SAFETY: the caller vouches for it.
        unsafe { std::slice::from_raw_parts(self.items, count) }
    }
}

/// The skeletons and mappings of a file.
pub struct File<'a> {
    pub skeletons: Vec<GameSkeleton<'a>>,
    pub mappings: Vec<GameMapping<'a>>,
}

/// A `hkaSkeletonMapper`.
#[derive(Clone, Copy)]
pub struct GameMapping<'a> {
    game: &'a Game,
    mapper: *const c_void,
}

/// A `hkaSkeleton`.
#[derive(Clone, Copy)]
pub struct GameSkeleton<'a> {
    game: &'a Game,
    skeleton: *const c_void,
}

impl<'a> File<'a> {
    /// Lets the game read a `.hkx` file.
    pub fn load(game: &'a Game, file: &[u8]) -> Self {
        /// Where a `hkNativeResource` has the address of the contents, and a `hkaAnimationContainer` its skeletons.
        const CONTENTS: usize = 0x20;
        const SKELETONS: usize = 0x10;

        game.havok();
        let mut aligned = vec![0_u128; file.len().div_ceil(size_of::<u128>())];
        // SAFETY: there is room for all bytes. The signature is that of `hkNativePackfileUtils::load`, which copies the
        // file. The root of files with skeletons is a list of named objects, and the names of classes are text.
        unsafe {
            ptr::copy_nonoverlapping(file.as_ptr(), aligned.as_mut_ptr().cast(), file.len());
            let load: unsafe extern "win64" fn(*const u128, i32, *const c_void) -> *const c_void =
                game.function(0x1_4174_a0e0);
            let resource = load(aligned.as_ptr(), i32::try_from(file.len()).expect("files are small"), ptr::null());
            let root = resource.byte_add(CONTENTS).cast::<*const Array<Named>>().read();
            let (mut skeletons, mut mappings) = (vec![], vec![]);
            for Named { class, object, .. } in (*root).items() {
                match text(*class).as_str() {
                    "hkaAnimationContainer" => {
                        let list = (*object.byte_add(SKELETONS).cast::<Array<*const c_void>>()).items();
                        skeletons.extend(list.iter().map(|&skeleton| GameSkeleton { game, skeleton }));
                    }
                    "hkaSkeletonMapper" => mappings.push(GameMapping { game, mapper: *object }),
                    _ => {}
                }
            }
            Self { skeletons, mappings }
        }
    }
}

impl GameMapping<'_> {
    /// The pose of the second skeleton, with `hkaSkeletonMapper::mapPose`.
    pub fn pose(self, pose: &[Placement], local: &[Placement], distances: Distances) -> Vec<Placement> {
        let source = match distances {
            Distances::Free => 0,
            Distances::OfRest => 1,
            Distances::OfPose => 2,
        };
        let (pose, local) = (to_game(pose), to_game(local));
        // What the game forgets to fill would not be a number.
        let nowhere = Qs { translation: Vector([f32::NAN; 4]), ..Qs::default() };
        let mut mapped = vec![nowhere; local.len()];
        // SAFETY: the signature of the function. The poses have as many bones as the skeletons of the file.
        unsafe {
            let map: unsafe extern "win64" fn(*const c_void, *const Qs, *const Qs, *mut Qs, i32) =
                self.game.function(0x1_4187_33e0);
            map(self.mapper, pose.as_ptr(), local.as_ptr(), mapped.as_mut_ptr(), source);
        }
        from_game(&mapped)
    }
}

/// From which space to which one a pose is converted.
#[derive(Clone, Copy, Debug)]
pub enum Conversion {
    ModelToWorld,
    WorldToModel,
    ParentsToWorld,
    WorldToParents,
}

impl<'a> GameSkeleton<'a> {
    /// The list with the parent of each bone.
    fn parents(&self) -> *const i16 {
        const PARENTS: usize = 0x18;
        // SAFETY: a skeleton has such a list there.
        unsafe { (*self.skeleton.byte_add(PARENTS).cast::<Array<i16>>()).items }
    }

    /// Converts a pose, with four functions of `hkaSkeletonUtils`.
    pub fn convert(&self, conversion: Conversion, pose: &[Placement], world: &Placement) -> Vec<Placement> {
        type OfModel = unsafe extern "win64" fn(i32, *const Qs, *const Qs, *mut Qs);
        type OfParents = unsafe extern "win64" fn(i32, *const i16, *const Qs, *const Qs, *mut Qs);
        let (pose, world) = (to_game(pose), Qs::from(*world));
        let count = i32::try_from(pose.len()).expect("few bones");
        let mut converted = vec![Qs::default(); pose.len()];
        // SAFETY: the signatures of the functions. All poses have as many bones as the skeleton.
        unsafe {
            let mut of_model = |address| {
                self.game.function::<OfModel>(address)(count, &raw const world, pose.as_ptr(), converted.as_mut_ptr());
            };
            match conversion {
                Conversion::ModelToWorld => of_model(0x1_4188_5580),
                Conversion::WorldToModel => of_model(0x1_4188_5710),
                Conversion::ParentsToWorld | Conversion::WorldToParents => {
                    let is_to_world = matches!(conversion, Conversion::ParentsToWorld);
                    let address = if is_to_world { 0x1_4188_5920 } else { 0x1_4188_5aa0 };
                    self.game.function::<OfParents>(address)(
                        count,
                        self.parents(),
                        &raw const world,
                        pose.as_ptr(),
                        converted.as_mut_ptr(),
                    );
                }
            }
        }
        from_game(&converted)
    }

    /// Where one bone of a pose is in the model, with `hkaSkeletonUtils::transformLocalBoneToModelBone`, and how large it
    /// is there, with `getModelSpaceScale`.
    pub fn bone_in_model(&self, pose: &[Placement], bone: usize) -> (Placement, Vec3) {
        type Place = unsafe extern "win64" fn(i32, *const i16, *const Qs, *mut Qs);
        type Size = unsafe extern "win64" fn(*const c_void, *const Qs, i32, *mut Vector);
        let (pose, bone) = (to_game(pose), i32::from(short(bone)));
        let (mut place, mut size) = (Qs::default(), Vector::default());
        // SAFETY: the signatures of both functions. The pose has as many bones as the skeleton.
        unsafe {
            self.game.function::<Place>(0x1_4188_53d0)(bone, self.parents(), pose.as_ptr(), &raw mut place);
            self.game.function::<Size>(0x1_4188_72c0)(self.skeleton, pose.as_ptr(), bone, &raw mut size);
        }
        (place.into(), size.into())
    }

    /// The bones below one, with `hkaSkeletonUtils::getDescendants`.
    pub fn descendants(&self, bone: usize) -> Vec<usize> {
        type Get = unsafe extern "win64" fn(*const c_void, i16, *mut Array<i16>, bool);
        // SAFETY: the signature of the function.
        self.list(|list| unsafe {
            self.game.function::<Get>(0x1_4188_6ce0)(self.skeleton, short(bone), list, false);
        })
    }

    /// The bones above one, with `hkaSkeletonUtils::getAncestors`.
    pub fn ancestors(&self, bone: usize) -> Vec<usize> {
        type Get = unsafe extern "win64" fn(*const c_void, i16, *mut Array<i16>);
        // SAFETY: the signature of the function.
        self.list(|list| unsafe { self.game.function::<Get>(0x1_4188_6f40)(self.skeleton, short(bone), list) })
    }

    /// The bones from one down to another, with `hkaSkeletonUtils::getBoneChain`.
    pub fn chain(&self, start: usize, end: usize) -> Option<Vec<usize>> {
        type Get = unsafe extern "win64" fn(*mut bool, *const c_void, i16, i16, *mut Array<i16>);
        let mut is_chain = false;
        // SAFETY: the signature of the function, which returns a class through its first argument.
        let chain = self.list(|list| unsafe {
            let get: Get = self.game.function(0x1_4188_6730);
            get(&raw mut is_chain, self.skeleton, short(start), short(end), list);
        });
        is_chain.then_some(chain)
    }

    /// Bones that a function of the game puts into a list, which has enough room for them.
    fn list(&self, fill: impl FnOnce(*mut Array<i16>)) -> Vec<usize> {
        let mut room = vec![0_i16; 1024];
        // The highest bit says that the memory is not Havok's.
        let mut list = Array { items: room.as_mut_ptr(), count: 0, capacity: 1024 | 1 << 31 };
        fill(&raw mut list);
        // SAFETY: the function has filled it.
        unsafe { list.items() }.iter().map(|&bone| usize::try_from(bone).expect("a bone")).collect()
    }

    /// A pose that is moved bone by bone, from one in the space of parents or of the model.
    pub fn moving(&self, pose: &[Placement], is_model: bool) -> GamePose<'a> {
        let mut object = Object::new();
        let bones = to_game(pose);
        // SAFETY: the signature of the constructor of `hkaPose`. The pose has as many bones as the skeleton.
        unsafe {
            let new: unsafe extern "win64" fn(*mut Object, i32, *const c_void, *const Qs, i32) =
                self.game.function(0x1_418b_c870);
            let count = i32::try_from(bones.len()).expect("few bones");
            new(&raw mut *object, i32::from(!is_model), self.skeleton, bones.as_ptr(), count);
        }
        GamePose { game: self.game, object, bones: bones.len() }
    }

    /// What mirrors this skeleton, made like `hkbCharacterSetup::getMirroredSkeleton` does it.
    pub fn mirror(&self, partners: &[usize], axis: Quat) -> GameMirror<'a> {
        /// By how much the original lets a rotation be off to be taken for one by quarters.
        const TOLERANCE: f32 = 0.1;
        let mut mirror = Object::new();
        let object = &raw mut *mirror;
        let partners: Vec<_> = partners.iter().copied().map(short).collect();
        let axis = Vector::from(axis);
        // SAFETY: the signatures of the constructor of `hkaMirroredSkeleton` and two of its methods. There are not more
        // partners than bones.
        unsafe {
            let new: unsafe extern "win64" fn(*mut Object, *const c_void) = self.game.function(0x1_4198_6bf0);
            new(object, self.skeleton);
            let pair: unsafe extern "win64" fn(*mut Object, *const i16, i32) = self.game.function(0x1_4198_7690);
            pair(object, partners.as_ptr(), i32::try_from(partners.len()).expect("few bones"));
            let prepare: unsafe extern "win64" fn(*mut Object, *const Vector, f32) = self.game.function(0x1_4198_7010);
            prepare(object, &raw const axis, TOLERANCE);
        }
        GameMirror { game: self.game, mirror }
    }

    /// A foot of this skeleton.
    pub fn foot(&self, leg: &Leg) -> GameFoot<'a> {
        let Limb { upper, lower, end, hinge, min_angle, max_angle, .. } = leg.limb;
        let setup = LegSetup {
            skeleton: self.skeleton,
            bones: [upper, lower, end].map(short),
            hinge: hinge.into(),
            toe: leg.toe.into(),
            up: leg.up.into(),
            model_up: leg.model_up.into(),
            heights: [leg.ground, leg.planted_height, leg.raised_height, leg.max_height, leg.min_height],
            cosine_of_max: max_angle.cos(),
            cosine_of_min: min_angle.cos(),
            feels_up: leg.feels_up,
            feels_down: leg.feels_down,
            holds_still: leg.holds_still,
        };
        let mut solver = Object::new();
        // SAFETY: the signature of the constructor of `hkaFootPlacementIkSolver`.
        unsafe {
            let new: unsafe extern "win64" fn(*mut Object, *const LegSetup) = self.game.function(0x1_4171_ec60);
            new(&raw mut *solver, &raw const setup);
        }
        GameFoot { game: self.game, solver }
    }
}

/// A `hkaPose`.
pub struct GamePose<'a> {
    game: &'a Game,
    object: Box<Object>,
    bones: usize,
}

impl GamePose<'_> {
    /// Where a bone is in the space of its parent, with `getBoneLocalSpace`.
    pub fn in_parent(&mut self, bone: usize) -> Placement {
        self.bone(0x1_4172_9cc0, bone)
    }

    /// Where a bone is in the model, with `calculateBoneModelSpace`.
    pub fn in_model(&mut self, bone: usize) -> Placement {
        self.bone(0x1_418b_dd50, bone)
    }

    fn bone(&mut self, address: usize, bone: usize) -> Placement {
        // SAFETY: the signature of both methods.
        unsafe {
            let get: unsafe extern "win64" fn(*mut Object, i32) -> *const Qs = self.game.function(address);
            (*get(&raw mut *self.object, i32::from(short(bone)))).into()
        }
    }

    /// Moves a bone in the space of its parent, with `accessBoneLocalSpace`.
    pub fn set_in_parent(&mut self, bone: usize, place: Placement) {
        // SAFETY: the signature of the method, which gives the place to write to.
        unsafe {
            let access: unsafe extern "win64" fn(*mut Object, i32) -> *mut Qs = self.game.function(0x1_418b_ce80);
            *access(&raw mut *self.object, i32::from(short(bone))) = place.into();
        }
    }

    /// Moves a bone in the space of the model, with `accessBoneModelSpace`.
    pub fn set_in_model(&mut self, bone: usize, place: Placement, children: Children) {
        // SAFETY: as above.
        unsafe {
            let access: unsafe extern "win64" fn(*mut Object, i32, i32) -> *mut Qs = self.game.function(0x1_418b_d380);
            let follow = i32::from(children == Children::Follow);
            *access(&raw mut *self.object, i32::from(short(bone)), follow) = place.into();
        }
    }

    /// All bones in the space of their parents, with `getSyncedPoseLocalSpace`.
    pub fn pose(&mut self) -> Vec<Placement> {
        self.all(0x1_418b_c8f0)
    }

    /// All bones in the space of the model, with `getSyncedPoseModelSpace`.
    pub fn model(&mut self) -> Vec<Placement> {
        self.all(0x1_418b_c910)
    }

    fn all(&mut self, address: usize) -> Vec<Placement> {
        // SAFETY: the signature of both methods, which give one of the lists of the pose.
        let bones = unsafe {
            let get: unsafe extern "win64" fn(*mut Object) -> *const Array<Qs> = self.game.function(address);
            from_game((*get(&raw mut *self.object)).items())
        };
        assert_eq!(bones.len(), self.bones);
        bones
    }

    /// Moves a limb, with `hkaTwoJointsIkSolver::solve`.
    pub fn reach(&mut self, limb: &Limb, goal: &Goal, strength: Strength) {
        let twist = |bone: Option<usize>| bone.map_or(-1, short);
        let setup = LimbSetup {
            bones: [
                short(limb.upper),
                short(limb.lower),
                short(limb.end),
                twist(limb.upper_twist),
                twist(limb.lower_twist),
            ],
            hinge: limb.hinge.into(),
            cosine_of_max: limb.max_angle.cos(),
            cosine_of_min: limb.min_angle.cos(),
            max_bend: limb.max_bend.map_or(0.0, f32::to_degrees),
            strengths: [strength.upper, strength.lower, strength.end],
            place: goal.place.unwrap_or_default().into(),
            rotation: goal.rotation.unwrap_or_default().into(),
            grip: limb.grip.translation.into(),
            grip_rotation: limb.grip.rotation.into(),
            has_place: goal.place.is_some(),
            has_rotation: goal.rotation.is_some(),
        };
        let mut is_done = false;
        // SAFETY: the signature of the function, which returns a class through its first argument.
        unsafe {
            let solve: unsafe extern "win64" fn(*mut bool, *const LimbSetup, *mut Object) =
                self.game.function(0x1_418b_e770);
            solve(&raw mut is_done, &raw const setup, &raw mut *self.object);
        }
        assert!(is_done);
    }
}

impl Drop for GamePose<'_> {
    fn drop(&mut self) {
        // SAFETY: the signature of the destructor, for an object that was constructed.
        unsafe {
            let destroy: unsafe extern "win64" fn(*mut Object) = self.game.function(0x1_4172_9680);
            destroy(&raw mut *self.object);
        }
    }
}

/// A `hkaMirroredSkeleton`. It stays as long as the process.
pub struct GameMirror<'a> {
    game: &'a Game,
    mirror: Box<Object>,
}

impl GameMirror<'_> {
    /// Where `bone` belongs if its partner is at `place`, with `mirrorPairedBone`.
    pub fn place(&self, place: &Placement, bone: usize, is_addition: bool) -> Placement {
        let mut place = Qs::from(*place);
        // SAFETY: the signature of the method.
        unsafe {
            let mirror: unsafe extern "win64" fn(*const Object, *mut Qs, i32, bool) = self.game.function(0x1_4198_6e40);
            mirror(&raw const *self.mirror, &raw mut place, i32::from(short(bone)), is_addition);
        }
        place.into()
    }

    /// The motion of an actor, with `mirrorExtractedMotion`.
    pub fn motion(&self, motion: &Placement) -> Placement {
        let mut motion = Qs::from(*motion);
        // SAFETY: the signature of the method.
        unsafe {
            let mirror: unsafe extern "win64" fn(*const Object, *mut Qs) = self.game.function(0x1_4198_6e20);
            mirror(&raw const *self.mirror, &raw mut motion);
        }
        motion.into()
    }
}

/// Turns a bone toward a target, with `hkaLookAtIkSolver::solve`. Says whether that is within range, too.
pub fn look_at(game: &Game, gaze: &Gaze, bone: &Placement, target: Vec3, strength: f32) -> (Quat, bool) {
    let (cone, sides) = match gaze.range {
        Range::Cone(angle) => (angle, None),
        Range::Sides { upward, left, right, up, down } => {
            (0.0, Some(GazeSides { angles: [up, down, left, right], upward: upward.into() }))
        }
    };
    let setup = GazeSetup { forward: gaze.forward.into(), eye: gaze.eye.into(), middle: gaze.middle.into(), cone };
    let target = Vector::from(target);
    let mut bone = Qs::from(*bone);
    let mut is_in_range = false;
    // SAFETY: the signature of the function, which returns a class through its first argument. Without limits to the
    // sides, it gets none.
    unsafe {
        type Solve =
            unsafe extern "win64" fn(*mut bool, *const GazeSetup, *const Vector, f32, *mut Qs, *const GazeSides);
        game.function::<Solve>(0x1_4203_6060)(
            &raw mut is_in_range,
            &raw const setup,
            &raw const target,
            strength,
            &raw mut bone,
            sides.as_ref().map_or(ptr::null(), ptr::from_ref),
        );
    }
    (Placement::from(bone).rotation, is_in_range)
}

/// A `hkaFootPlacementIkSolver`.
pub struct GameFoot<'a> {
    game: &'a Game,
    solver: Box<Object>,
}

impl GameFoot<'_> {
    /// Lets the foot stand on the ground, with `doFootPlacement`.
    pub fn place(&mut self, step: &Step, pose: &mut GamePose, cast: &dyn Fn(Vec3, Vec3) -> Option<Ground>) -> Footing {
        let functions = [ptr::null(), ptr::null(), cast_ray as *const c_void];
        let caster = Caster { functions: &raw const functions, cast };
        let speed = step.speed;
        let input = StepInput {
            animated_ankle: step.animated_ankle.into(),
            model: step.model.into(),
            is_on: step.is_on,
            caster: (&raw const caster).cast(),
            speeds: [speed.on_off, speed.rising, speed.falling, speed.planted, speed.raised, speed.holding],
            max_bend: step.max_bend.map_or(0.0, f32::to_degrees),
            filter: 0,
            uses_filter: false,
            keeps_toe_up: step.keeps_toe_up,
        };
        let mut output = StepOutput::default();
        // SAFETY: the signature of the method. It calls only `castRay` of the interface, and not after it has returned.
        unsafe {
            let solve: unsafe extern "win64" fn(*mut Object, *const StepInput, *mut StepOutput, *mut Object) =
                self.game.function(0x1_4171_ed10);
            solve(&raw mut *self.solver, &raw const input, &raw mut output, &raw mut *pose.object);
        }
        let StepOutput { normal, too_low, place, is_grounded } = output;
        Footing { normal: normal.into(), too_low, place: place.into(), is_grounded }
    }
}

/// How fast a foot is if nobody says it, by the constructor of `hkaFootPlacementIkSolver::Input`.
pub fn usual_speed(game: &Game) -> Speed {
    let mut input = Object::new();
    // SAFETY: the signature of the constructor, and the speeds are where `StepInput` has them.
    let [on_off, rising, falling, planted, raised, holding] = unsafe {
        let new: unsafe extern "win64" fn(*mut Object) = game.function(0x1_4171_ec00);
        new(&raw mut *input);
        (&raw const *input).byte_add(offset_of!(StepInput, speeds)).cast::<[f32; 6]>().read()
    };
    Speed { on_off, rising, falling, planted, raised, holding }
}

/// Stands for `hkaRaycastInterface::castRay` without a filter.
unsafe extern "win64" fn cast_ray(
    caster: *const Caster,
    has_hit: *mut bool,
    start: *const Vector,
    end: *const Vector,
    part: *mut f32,
    normal: *mut Vector,
) -> *mut bool {
    // SAFETY: the game passes the caster that it got, and places for the results.
    unsafe {
        let ground = ((*caster).cast)((*start).into(), (*end).into());
        has_hit.write(ground.is_some());
        if let Some(ground) = ground {
            part.write(ground.part);
            normal.write(ground.normal.into());
        }
    }
    has_hit
}
