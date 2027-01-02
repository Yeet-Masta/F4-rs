//! Bodies of the owner's meshes in a world of the game's own Havok, and the same ones for ours.

use std::{collections::HashMap, ffi::c_void, sync::Arc};

use f4_core::maths::Transform;
use f4_gameplay::debris::{Near, Surroundings};
use f4_oracle::{game::Game, shading::Memory};
use f4_physics::{BodyKey, Bounds, Filter, Layers, METER, Shape, System, World};
use glam::{Mat3, Vec3, Vec4};

/// A world of Havok. All lengths here are in units of the game.
pub struct Originals<'a> {
    game: &'a Game,
    memory: Box<Memory>,
}

/// The first part of a `hknpBody`.
#[derive(Clone, Copy)]
#[repr(C, align(16))]
struct Body {
    place: [Vec4; 4],
    flags: u32,
    filter: u32,
    shape: *const c_void,
    bounds: [u16; 8],
    number: u32,
    _rest: [u32; 11],
}

const _: () = assert!(size_of::<Body>() == 0x90);

/// The place of the list of bodies in a world.
const BODIES: usize = 0x20;

impl<'a> Originals<'a> {
    pub fn new(game: &'a Game) -> Self {
        const ALLOCATOR: usize = 0x30;
        const IS_MULTITHREADED: usize = 0x50;
        const PERSISTENT_ALLOCATOR: usize = 0x1_4654_2bf8;

        game.havok();
        let [mut settings, mut memory] = [(); 2].map(|()| Memory::new());
        // SAFETY: the signatures of the constructors of `hknpWorldCinfo` and `hknpWorld`, with the allocator that the game
        // made when it started Havok. Both are smaller than their places.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_416a_3c70)(&raw mut *settings);
            settings.set(ALLOCATOR, *game.global::<usize>(PERSISTENT_ALLOCATOR));
            settings.set(IS_MULTITHREADED, false);
            let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = game.function(0x1_414b_a770);
            create(&raw mut *memory, &raw const *settings);
        }
        Self { game, memory }
    }

    pub fn address(&self) -> usize {
        self.memory.address()
    }

    /// Adds the bodies of a `bhkPhysicsSystem` at a place, and returns their numbers.
    pub fn add(&mut self, file: &[u8], place: &Transform) -> Vec<u32> {
        const SOURCE: usize = 0x398;
        const DATA: usize = 0x10;
        const SYSTEM_BODIES: usize = 0x20;

        let mut bytes = [&(file.len() as u32).to_le_bytes(), file].concat();
        let source = Memory::new();
        let mut stream = Memory::new();
        stream.set(SOURCE, source.address());
        let Mat3 { x_axis, y_axis, z_axis } = place.rotation;
        let place =
            [x_axis.extend(0.0), y_axis.extend(0.0), z_axis.extend(0.0), (place.translation / METER).extend(1.0)];
        let system = Box::leak(Memory::new());
        // SAFETY: the signatures of the constructor of `NiMemStream`, of `CreateObject` and `LoadBinary` of
        // `bhkPhysicsSystem`, which reads from the source that a `NiStream` has here, and of the constructor of
        // `hknpPhysicsSystem` and its `addToWorld`. The system stays as long as the process.
        unsafe {
            type Create = unsafe extern "win64" fn(
                *mut Memory,
                *const c_void,
                *mut Memory,
                *const [Vec4; 4],
                i32,
                u8,
                i32,
            ) -> usize;
            let open: unsafe extern "win64" fn(*const Memory, *mut u8, usize) = self.game.function(0x1_41b4_0260);
            open(&raw const *source, bytes.as_mut_ptr(), bytes.len());
            let loaded = self.game.function::<unsafe extern "win64" fn() -> *const u8>(0x1_41d8_3830)();
            let load: unsafe extern "win64" fn(*const u8, *const Memory) = self.game.function(0x1_41d8_3730);
            load(loaded, &raw const *stream);
            let data = loaded.add(DATA).cast::<*const c_void>().read();
            assert!(!data.is_null(), "the game cannot load the collision");
            let create: Create = self.game.function(0x1_414d_e1f0);
            create(system, data, &raw mut *self.memory, &raw const place, 0, 0, 5);
            let add: unsafe extern "win64" fn(*mut Memory, i32, u8, i32) = self.game.function(0x1_414d_eb80);
            add(system, 1, 0, 1);
        }
        let count = system.get::<u32>(SYSTEM_BODIES + 8);
        let numbers = system.get::<*const u32>(SYSTEM_BODIES);
        // SAFETY: the list of the bodies that were added.
        (0..count as usize).map(|index| unsafe { *numbers.add(index) }).collect()
    }

    fn body(&self, number: u32) -> *mut Body {
        // SAFETY: the list has a place for each number that the world has given.
        unsafe { self.memory.get::<*mut Body>(BODIES).add(number as usize) }
    }

    pub fn place(&self, number: u32) -> Transform {
        // SAFETY: as above.
        let [x, y, z, place] = unsafe { (*self.body(number)).place }.map(Vec4::truncate);
        Transform { rotation: Mat3::from_cols(x, y, z), translation: place * METER, scale: 1.0 }
    }

    pub fn set_filter(&mut self, number: u32, filter: Filter) {
        const IS_OFF: u32 = 1 << 14;
        let bits = u32::from(filter.layer) | if filter.is_off { IS_OFF } else { 0 };
        // SAFETY: as above, and nothing else uses the body now.
        unsafe { (*self.body(number)).filter = bits };
    }
}

/// The same bodies for our side.
#[derive(Default)]
pub struct Bodies(Vec<Own>);

struct Own {
    key: BodyKey,
    shape: Arc<Shape>,
    place: Transform,
    bounds: Bounds,
    filter: Filter,
    is_trigger: bool,
}

impl Bodies {
    /// Adds the bodies of a system, which are at these places and have these filters.
    pub fn add(&mut self, world: &mut World, system: &System, of: impl Fn(usize) -> (Transform, Filter, bool)) {
        let key = world.add(system, &Transform::IDENTITY);
        for (index, (&key, body)) in world.bodies(key).to_vec().iter().zip(&system.bodies).enumerate() {
            let (place, filter, is_trigger) = of(index);
            let pose =
                f4_physics::Pose { position: place.translation, rotation: glam::Quat::from_mat3(&place.rotation) };
            world.put(key, pose);
            let bounds = world.bounds(key).unwrap();
            self.0.push(Own { key, shape: Arc::clone(&body.shape), place, bounds, filter, is_trigger });
        }
    }

    pub fn shape(&self, index: usize) -> &Shape {
        &self.0[index].shape
    }

    pub fn filter(&self, index: usize) -> Filter {
        self.0[index].filter
    }

    pub fn bounds(&self, index: usize) -> Bounds {
        self.0[index].bounds
    }

    /// The places of bodies in the list, by the keys that obstacles have.
    pub fn indices(&self) -> HashMap<u64, usize> {
        self.0.iter().enumerate().map(|(index, own)| (slotmap::Key::data(&own.key).as_ffi(), index)).collect()
    }
}

impl Surroundings for Bodies {
    fn each_body(&self, bounds: Bounds, each: &mut dyn FnMut(Near<'_>)) {
        for own in self.0.iter().filter(|own| own.bounds.touches(&bounds)) {
            each(Near {
                key: own.key,
                shape: &own.shape,
                place: own.place,
                last_place: own.place,
                filter: own.filter,
                is_trigger: own.is_trigger,
                is_shown: true,
            });
        }
    }
}

/// An empty world of ours, in which everything collides.
pub fn empty() -> World {
    World::new(Layers { collides: [u64::MAX; 64], triggers: 0 })
}

/// A box around a place.
pub fn around(place: Vec3, size: f32) -> Bounds {
    Bounds { min: place - size, max: place + size }
}
