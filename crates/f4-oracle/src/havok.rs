//! The game's own physics engine, Havok, in the test process.
//!
//! [`Game::havok`] starts it as the game does. Then [`Havok`] makes shapes and worlds, and loads the collision data of
//! the owner's meshes. Everything runs on one thread: the game itself steps its worlds with several.
//!
//! Lengths are in Havok's units, which are metres. The game multiplies its own units by [`Havok::scale`] to get them.

mod animation;
mod behavior;
mod cloth;
mod shape;
mod world;

use std::{arch::asm, ffi::c_void, ptr, sync::Once};

use f4_core::maths::Transform;
use glam::{Mat3, Vec3};

pub use self::{
    animation::{AnimationFile, GameAnimation, GameSkeleton},
    behavior::{Behaviors, Bone, Character, Clip, Controls, Event, Node, Ragdoll, State, Track},
    cloth::{Bounds, Cloth, ClothBones, ClothFile, ClothNode, Collider, Particles, Vertices},
    shape::{Hit, Kind, Shape, Triangle},
    world::{Body, Motion, World},
};
use crate::{game::Game, shading::Memory};

/// The physics engine, which has been started.
#[derive(Clone, Copy)]
pub struct Havok<'a> {
    game: &'a Game,
}

/// The collision of a mesh: bodies with their shapes, as the game has loaded them from the file.
#[derive(Clone, Copy)]
pub struct Collision<'a> {
    havok: Havok<'a>,
    /// A `hknpPhysicsSystemData`.
    data: *const c_void,
}

/// Four numbers as `hkVector4f` has them. Positions and directions do not use the last one.
#[derive(Clone, Copy, Debug, Default)]
#[repr(C, align(16))]
struct Vector([f32; 4]);

/// A `hkTransformf`: the axes of the turned object and where it is.
#[derive(Clone, Copy, Debug)]
#[repr(C)]
struct Place {
    axes: [Vector; 3],
    position: Vector,
}

/// A `hkArray`.
#[derive(Clone, Copy)]
#[repr(C)]
struct Array<T> {
    items: *const T,
    count: i32,
    capacity: u32,
}

const _: () = assert!(size_of::<Place>() == 0x40 && size_of::<Array<u8>>() == 0x10);

impl From<Vec3> for Vector {
    fn from(vector: Vec3) -> Self {
        Self(vector.extend(0.0).to_array())
    }
}

impl From<Vector> for Vec3 {
    fn from(Vector([x, y, z, _]): Vector) -> Self {
        Self::new(x, y, z)
    }
}

impl Place {
    /// # Panics
    ///
    /// If it has a size, which places in Havok do not have.
    fn new(transform: &Transform) -> Self {
        assert_eq!(transform.scale, 1.0, "bodies cannot be scaled");
        let Mat3 { x_axis, y_axis, z_axis } = transform.rotation;
        Self { axes: [x_axis, y_axis, z_axis].map(Vector::from), position: transform.translation.into() }
    }
}

impl From<Place> for Transform {
    fn from(place: Place) -> Self {
        let [x, y, z] = place.axes.map(Vec3::from);
        Self { rotation: Mat3::from_cols(x, y, z), translation: place.position.into(), scale: 1.0 }
    }
}

impl<T: Copy> Array<T> {
    /// An empty array that Havok may fill. What it puts there is never freed.
    fn new() -> Self {
        /// Havok does not free what an array with this flag has.
        const NOT_OWNED: u32 = 1 << 31;
        Self { items: ptr::null(), count: 0, capacity: NOT_OWNED }
    }

    /// The items.
    ///
    /// # Safety
    ///
    /// It must be an array of Havok with items of this type, and nothing may change it meanwhile.
    unsafe fn items(&self) -> &[T] {
        match usize::try_from(self.count) {
            // SAFETY: the caller vouches for it.
            Ok(count) if count > 0 => unsafe { std::slice::from_raw_parts(self.items, count) },
            _ => &[],
        }
    }
}

impl Game {
    /// Havok, started when it is first asked for.
    pub fn havok(&self) -> Havok<'_> {
        static STARTED: Once = Once::new();
        STARTED.call_once(|| {
            /// What Havok's start needs of the code for meshes, which is there already if a scene was loaded: where the
            /// game keeps each, and what makes it. These are `BSPointerAllocator` and the classes that meshes can have.
            const NEEDED: [(usize, usize); 2] = [(0x1_45c0_a1a0, 0x1_41bb_74a0), (0x1_45c0_a208, 0x1_41bb_a480)];
            // SAFETY: the signatures of the `SDMInit` of both and of `InitializeHavokSystem`.
            unsafe {
                for (place, initialize) in NEEDED {
                    if (*self.global::<*const c_void>(place)).is_null() {
                        self.function::<unsafe extern "win64" fn()>(initialize)();
                    }
                }
                call(0x1_41db_acf0, [0; 4]);
            }
        });
        Havok { game: self }
    }
}

impl<'a> Havok<'a> {
    /// How many of Havok's units one of the game's has.
    pub fn scale(self) -> f32 {
        // SAFETY: `bhkConvert::fBS2HkScaleSC`, a number that its initializer has set.
        unsafe { *self.game.global(0x1_4654_2c50) }
    }

    /// Lets the game read the data of a `bhkPhysicsSystem`.
    ///
    /// # Panics
    ///
    /// If it is not such data.
    pub fn load_collision(self, file: &[u8]) -> Collision<'a> {
        const SOURCE: usize = 0x398;
        const DATA: usize = 0x10;

        let size = u32::try_from(file.len()).expect("blocks of meshes are small");
        let mut bytes = [&size.to_le_bytes(), file].concat();
        let source = Memory::new();
        let mut stream = Memory::new();
        stream.set(SOURCE, source.address());
        // SAFETY: the signatures of the constructor of `NiMemStream`, and of `CreateObject` and `LoadBinary` of
        // `bhkPhysicsSystem`. The last reads from the source that a `NiStream` has here, and uses nothing else of it.
        // The object stays as long as the process.
        let data: *const c_void = unsafe {
            let open: unsafe extern "win64" fn(*const Memory, *mut u8, usize) = self.game.function(0x1_41b4_0260);
            open(&raw const *source, bytes.as_mut_ptr(), bytes.len());
            let system = self.game.function::<unsafe extern "win64" fn() -> *const u8>(0x1_41d8_3830)();
            let load: unsafe extern "win64" fn(*const u8, *const Memory) = self.game.function(0x1_41d8_3730);
            load(system, &raw const *stream);
            system.add(DATA).cast::<*const c_void>().read()
        };
        assert!(!data.is_null(), "the game cannot load the collision");
        Collision { havok: self, data }
    }
}

impl<'a> Collision<'a> {
    /// The shapes of its bodies. A body can be without one.
    pub fn shapes(self) -> Vec<Option<Shape<'a>>> {
        const BODIES: usize = 0x40;
        // SAFETY: a `hknpPhysicsSystemData` has a list of `hknpBodyCinfo` here, and nothing changes it.
        let bodies = unsafe { (*self.data.byte_add(BODIES).cast::<Array<world::NewBody>>()).items() };
        bodies.iter().map(|body| Shape::of(self.havok, body.shape)).collect()
    }
}

/// Calls a function of Havok that does arithmetic, with up to four numbers or addresses. The game lets the processor take
/// numbers that are almost 0 for 0 since it started Havok. Rust's code must not run like that, so this lasts only as long
/// as the call.
///
/// # Safety
///
/// The address must be that of a function for which these arguments are right, none of which may be floats.
unsafe fn call(address: usize, arguments: [usize; 4]) {
    // SAFETY: the caller vouches for it.
    unsafe { ask(address, arguments) };
}

/// Calls such a function for its answer, which is a number or an address. Of a `bool` only the lowest byte counts.
///
/// # Safety
///
/// As for [`call`].
unsafe fn ask(address: usize, [first, second, third, fourth]: [usize; 4]) -> usize {
    let answer;
    // SAFETY: the caller vouches for the function. The stack has room for what Windows' functions store there, and the
    // control register of the floats gets its old value back.
    unsafe {
        asm!(
            "sub rsp, 48",
            "stmxcsr [rsp + 32]",
            "mov r10d, [rsp + 32]",
            "or r10d, 0x8000",
            "mov [rsp + 36], r10d",
            "ldmxcsr [rsp + 36]",
            "call rax",
            "ldmxcsr [rsp + 32]",
            "add rsp, 48",
            inout("rax") address => answer,
            in("rcx") first,
            in("rdx") second,
            in("r8") third,
            in("r9") fourth,
            clobber_abi("win64"),
        );
    }
    answer
}
