//! The same bodies and joints in a world of the game and in one of ours. Nothing touches, so that only joints push, but for
//! [`Twins::that_touch`].

use std::ffi::c_void;

use f4_core::maths::Transform;
use f4_oracle::{game::Game, shading::Memory};
use f4_physics::{
    BodyKey, Change, Drive, Engine, Filter, Layers, METER, Physics, Pose, System, SystemKey, Velocity,
    engine::{Space, joint::Held},
};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3};
use slotmap::Key;

use crate::{
    original::{Collision, Columns, Number, World, vector},
    samples::Sample,
};

/// How long a step is, in seconds.
pub const SECONDS: f32 = 1.0 / 60.0;

/// Both worlds.
pub struct Twins<'a> {
    pub ours: Engine,
    pub theirs: World<'a>,
    pub system: SystemKey,
}

/// How a motion is and moves, in meters.
#[derive(Clone, Copy, Debug)]
pub struct State {
    pub center: Vec3,
    pub velocity: Vec3,
    pub spin: Vec3,
}

pub fn number(key: BodyKey) -> Number {
    key.data().as_ffi() as u32
}

/// A filter of the game that lets nothing touch: all that it can be asked is answered with no, or with 0 pairs.
fn filter() -> *const c_void {
    const FUNCTIONS: usize = 32;
    /// Another kind than the one that listens to joints, which is 1.
    const KIND: usize = 0xff;

    extern "win64" fn nothing() -> usize {
        0
    }
    let functions = Box::leak(Box::new([nothing as extern "win64" fn() -> usize; FUNCTIONS]));
    let object = Box::leak(Box::new([functions.as_ptr() as usize, 0, KIND, 0, 0, 0, 0, 0]));
    object.as_ptr().cast()
}

/// A world of the game for one thread, in which nothing comes to rest, and where either everything touches or nothing.
fn world(game: &Game, touches: bool) -> World<'_> {
    const ALLOCATOR: usize = 0x30;
    const IS_MULTITHREADED: usize = 0x50;
    const GRAVITY: usize = 0x60;
    const BROAD_PHASE: usize = 0xa0;
    const FILTER: usize = 0xa8;
    const COMES_TO_REST: usize = 0xdc;
    const PERSISTENT_ALLOCATOR: usize = 0x1_4654_2bf8;

    let gravity = game.havok().gravity();
    let [mut settings, mut memory] = [(); 2].map(|()| Memory::new());
    // SAFETY: the signatures of the constructors of `hknpWorldCinfo`, `hknpBSBroadPhaseConfig` and `hknpWorld`, with the
    // allocator that the game made when it started Havok. The world keeps the configuration and the filter.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_416a_3c70)(&raw mut *settings);
        settings.set(ALLOCATOR, *game.global::<usize>(PERSISTENT_ALLOCATOR));
        settings.set(IS_MULTITHREADED, false);
        settings.set(COMES_TO_REST, false);
        settings.set(GRAVITY, vector(gravity));
        if !touches {
            settings.set(FILTER, filter());
        }
        let layers = Box::leak(Memory::new());
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_41dc_daf0)(layers);
        settings.set(BROAD_PHASE, &raw const *layers);
        let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_414b_a770);
        create(&raw mut *memory, &raw const *settings);
    }
    World { game, memory }
}

/// Forgets all joints of a `hknpPhysicsSystemData` but one.
pub fn keep_joint(collision: Collision, joint: usize) {
    const JOINTS: usize = 0x50;
    const COUNT: usize = 0x58;
    /// A `hknpConstraintCinfo`.
    type Entry = [u64; 3];

    // SAFETY: the list of joints is here, and only this test knows of the object.
    unsafe {
        let count = collision.address().byte_add(COUNT).cast::<i32>().cast_mut();
        assert!(joint < count.read() as usize);
        let all = collision.address().byte_add(JOINTS).cast::<*mut Entry>().read();
        all.write(all.add(joint).read());
        count.write(1);
    }
}

/// Adds the bodies of a mesh to a world with their joints, which [`World::add`] leaves out.
fn add(world: &mut World, collision: Collision, pose: Pose) {
    const ADD_NOW: i32 = 1;
    /// Joints are made with the bodies.
    const WITH_JOINTS: i32 = 4;
    type Create = unsafe extern "win64" fn(*mut Memory, *const c_void, *mut Memory, *const Columns<4>, i32, u8, i32);
    type Add = unsafe extern "win64" fn(*mut Memory, i32, u8, i32);

    let place = Columns::place(pose);
    let system = Box::leak(Memory::new());
    // SAFETY: the signatures of the constructor of `hknpPhysicsSystem` and of its `addToWorld`. The object stays as long as
    // the process, as it refers to the world.
    unsafe {
        let create: Create = world.game.function(0x1_414d_e1f0);
        create(system, collision.address(), &raw mut *world.memory, &raw const place, 0, 0, WITH_JOINTS);
        world.game.function::<Add>(0x1_414d_eb80)(system, ADD_NOW, 0, 1);
    }
}

impl<'a> Twins<'a> {
    /// Gives both worlds the bodies of a sample, turned in some way.
    pub fn new(game: &'a Game, sample: &Sample, rotation: Quat) -> Self {
        let ours = collision::system(&sample.data).unwrap();
        Self::with(game, ours, Collision::load(game, &sample.data), rotation)
    }

    /// The same with only one of its joints.
    pub fn with_joint(game: &'a Game, sample: &Sample, joint: usize, rotation: Quat) -> Self {
        let mut ours = collision::system(&sample.data).unwrap();
        ours.joints = vec![ours.joints[joint]];
        let theirs = Collision::load(game, &sample.data);
        keep_joint(theirs, joint);
        Self::with(game, ours, theirs, rotation)
    }

    /// The same as [`Self::new`], but bodies collide, also those that a joint holds together.
    pub fn that_touch(game: &'a Game, sample: &Sample, rotation: Quat) -> Self {
        Self::that_touch_turned(game, sample, [rotation; 2])
    }

    /// The same, where the game gets another rotation than we do.
    pub fn that_touch_turned(game: &'a Game, sample: &Sample, rotations: [Quat; 2]) -> Self {
        let ours = collision::system(&sample.data).unwrap();
        let mut twins = Self::start(game, &ours, Collision::load(game, &sample.data), rotations, true);
        for body in twins.bodies() {
            twins.ours.change(body, Change::Filter(Filter::default()));
        }
        twins
    }

    /// Lets the motors of ours pull the first body of the only joint to where it is turned so against the second one.
    pub fn pull(&mut self, apart: Quat) {
        let (first, _) = self.held().bodies;
        let turned = |body| if body == first { apart } else { Quat::IDENTITY };
        let rotations = self.bodies().into_iter().map(turned).collect();
        self.ours.drive(self.system, Some(&Drive { rotations, strength: 1.0 }));
    }

    /// Lets the game switch the motors of its only joint on, as it does in each frame for a body that goes with a pose.
    /// `function` does that for the kind of joint.
    pub fn switch_on(&mut self, function: usize) {
        /// The list of all `hknpConstraint`.
        const JOINTS: usize = 0x128;
        const DATA: usize = 0x8;
        const MEMORY: usize = 0x28;
        type Switch = unsafe extern "win64" fn(*mut c_void, *mut c_void, bool);

        let world = &self.theirs;
        // SAFETY: the signature of `setMotorEnabled` of a hinge and `setMotorsEnabled` of a limb. The world has a joint.
        unsafe {
            let joint = world.memory.get::<*const u8>(JOINTS);
            let [data, memory] = [DATA, MEMORY].map(|place| joint.add(place).cast::<*mut c_void>().read());
            world.game.function::<Switch>(function)(data, memory, true);
        }
    }

    /// The first joint of ours.
    pub fn held(&self) -> &Held {
        &self.ours.group(self.system).unwrap().joints[0]
    }

    pub fn with(game: &'a Game, mut system: System, collision: Collision, rotation: Quat) -> Self {
        for body in &mut system.bodies {
            body.filter.is_off = true;
        }
        Self::start(game, &system, collision, [rotation; 2], false)
    }

    /// `rotations` has that of ours and that of theirs.
    fn start(game: &'a Game, system: &System, collision: Collision, rotations: [Quat; 2], touches: bool) -> Self {
        let layers = Layers { collides: [u64::MAX; 64], triggers: 0 };
        let mut ours = Engine::with_one_cell(layers, Space { size: 2000.0 * METER, ..Space::EXTERIOR });
        let mut theirs = world(game, touches);
        let place = Transform { rotation: Mat3::from_quat(rotations[0]), translation: Vec3::ZERO, scale: 1.0 };
        let system = ours.add(system, &place);
        add(&mut theirs, collision, Pose { position: Vec3::ZERO, rotation: rotations[1] });
        Self { ours, theirs, system }
    }

    pub fn bodies(&self) -> Vec<BodyKey> {
        self.ours.bodies(self.system).to_vec()
    }

    /// The bodies that something can push.
    pub fn moving(&self) -> Vec<BodyKey> {
        let can_move = |body: &BodyKey| self.ours.motion(*body).is_some_and(|motion| !motion.is_keyframed());
        self.bodies().into_iter().filter(can_move).collect()
    }

    pub fn set_speed(&mut self, body: BodyKey, velocity: Vec3, spin: Vec3) {
        self.ours.change(body, Change::Velocity(Velocity { linear: velocity * METER, angular: spin }));
        self.theirs.set_speed(number(body), velocity, spin);
    }

    /// How a body is in ours and in theirs.
    pub fn states(&self, body: BodyKey) -> [State; 2] {
        let ours = self.ours.motion(body).unwrap();
        let theirs = self.theirs.motion(self.theirs.body(number(body)).motion);
        [
            State { center: ours.center, velocity: ours.velocity, spin: ours.spin },
            State { center: theirs.center.vector(), velocity: theirs.velocity.vector(), spin: theirs.spin.vector() },
        ]
    }

    pub fn step(&mut self) {
        self.ours.step(SECONDS, &mut Vec::new());
        step(&mut self.theirs);
    }

    /// Takes all motions of ours to where they are in theirs, so that the next step begins from the same state.
    pub fn follow(&mut self) {
        let Self { ours, theirs, .. } = self;
        ours.go(|motion| {
            let theirs = theirs.motion(theirs.body(number(motion.bodies[0])).motion);
            motion.center = theirs.center.vector();
            motion.axes = theirs.axes.rotation();
            motion.velocity = theirs.velocity.vector();
            motion.spin = theirs.spin.vector();
            motion.last_velocity = theirs.last_velocity.vector();
            motion.last_spin = theirs.last_spin.vector();
        });
    }
}

/// Lets time pass in a world of the game.
fn step(world: &mut World) {
    #[repr(C)]
    struct Step {
        seconds: f32,
        allocator: usize,
        threads: i32,
        other_threads: i32,
    }
    const STEP_ALLOCATOR: usize = 0x1_4654_2bf0;
    type Collide = unsafe extern "win64" fn(*mut Memory, *const Step, *mut c_void, *mut *mut c_void);
    type Solve = unsafe extern "win64" fn(*mut Memory, *mut *mut c_void, *mut c_void);

    let mut data = std::ptr::null_mut::<c_void>();
    // SAFETY: the allocator that the game made when it started Havok, and the signatures of `stepCollide` and `stepSolve` of
    // `hknpWorld`, which need no queue for threads here.
    unsafe {
        let step =
            Step { seconds: SECONDS, allocator: *world.game.global(STEP_ALLOCATOR), threads: 1, other_threads: 0 };
        let collide: Collide = world.game.function(0x1_414b_d2b0);
        collide(&raw mut *world.memory, &raw const step, std::ptr::null_mut(), &raw mut data);
        let solve: Solve = world.game.function(0x1_414b_d500);
        solve(&raw mut *world.memory, &raw mut data, std::ptr::null_mut());
    }
}

/// The `hkpConstraintData` of the first joint.
pub fn joint_data(collision: Collision) -> *mut *mut c_void {
    const JOINTS: usize = 0x50;
    // SAFETY: the list of joints is here, and each begins with the address of its data.
    unsafe { collision.address().byte_add(JOINTS).cast::<*mut *mut c_void>().read() }
}
