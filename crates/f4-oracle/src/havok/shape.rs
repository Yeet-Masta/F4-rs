//! Shapes that bodies can have, and rays against them.

use std::{ffi::c_void, ptr};

use f4_core::maths::Transform;
use glam::Vec3;

use super::{Array, Havok, Place, Vector, call};
use crate::{game::Game, shading::Memory};

/// A shape of Havok. It stays as long as the process.
#[derive(Clone, Copy)]
pub struct Shape<'a> {
    havok: Havok<'a>,
    /// A `hknpShape`.
    address: *const c_void,
}

/// What a [`Shape`] is made of.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Kind {
    /// Corners with everything between them, and a radius around it.
    Convex,
    /// The same with its sides.
    Polytope,
    /// A ball.
    Ball,
    /// A line with a radius around it.
    Capsule,
    /// A single triangle.
    Triangle,
    /// Any number of triangles, compressed.
    Mesh,
    /// The same with convex shapes among them, for which [`Shape::triangles`] can be wrong.
    MixedMesh,
    /// Other shapes that stay where they are in it.
    FixedParts,
    /// Other shapes that may move in it.
    MovingParts,
    /// Another shape with a size.
    Scaled,
}

/// A triangle of a shape.
#[derive(Clone, Copy, Debug)]
pub struct Triangle {
    /// Its corners.
    pub corners: [Vec3; 3],
    /// Which one it is, as in [`Hit::key`]. This is right for a [`Kind::Mesh`] only.
    pub key: u32,
}

/// Where a ray hits something first.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Hit {
    /// How far along the ray, from 0 at its start to 1 at its end.
    pub fraction: f32,
    /// The point.
    pub position: Vec3,
    /// Points away from the surface, to the side from which the ray comes.
    pub normal: Vec3,
    /// Which part of the shape it is, and which part of that, from the highest bit down. What is left are ones.
    pub key: u32,
}

/// A `hknpCollisionResult`.
#[derive(Clone, Copy)]
#[repr(C)]
struct CollisionResult {
    position: Vector,
    normal: Vector,
    fraction: f32,
    ray: BodyInfo,
    hit: BodyInfo,
    kind: u32,
    result: u32,
}

/// A `hknpCollisionResult::BodyInfo`.
#[derive(Clone, Copy)]
#[repr(C)]
struct BodyInfo {
    body: u32,
    material: u16,
    key: u32,
    filter: u32,
    user_data: u64,
}

const _: () = assert!(size_of::<CollisionResult>() == 0x60);

impl<'a> Havok<'a> {
    /// A ball around the origin.
    pub fn ball(self, radius: f32) -> Shape<'a> {
        let centre = Vector::default();
        // SAFETY: the signature of `hknpSphereShape::createSphereShape`.
        let address = unsafe {
            self.game.function::<unsafe extern "win64" fn(*const Vector, f32) -> *const c_void>(0x1_4157_8260)(
                &raw const centre,
                radius,
            )
        };
        Shape::of(self, address).expect("Havok makes any ball")
    }

    /// A block around the origin, with these distances from there to its sides.
    pub fn block(self, half_size: Vec3) -> Shape<'a> {
        /// Of the edges. Contacts are more stable if it is not 0.
        const RADIUS: f32 = 0.01;
        const SHRINK_BY_RADIUS: usize = 0x04;

        let half_size = Vector::from(half_size);
        let mut config = Memory::new();
        // SAFETY: the signatures of the constructor of `hknpConvexShape::BuildConfig`, and of `createFromHalfExtents`.
        let address = unsafe {
            self.game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4164_d0f0)(&raw mut *config);
            config.set(SHRINK_BY_RADIUS, true);
            let create: unsafe extern "win64" fn(*const Vector, f32, *const Memory) -> *const c_void =
                self.game.function(0x1_4164_de00);
            create(&raw const half_size, RADIUS, &raw const *config)
        };
        Shape::of(self, address).expect("Havok makes any block")
    }
}

impl<'a> Shape<'a> {
    /// The shape at an address, if there is one. Shapes of the game are never freed here, as each keeps a reference.
    pub(super) fn of(havok: Havok<'a>, address: *const c_void) -> Option<Self> {
        (!address.is_null()).then_some(Self { havok, address })
    }

    pub(super) fn game(self) -> &'a Game {
        self.havok.game
    }

    pub(super) fn address(self) -> *const c_void {
        self.address
    }

    /// What kind it is.
    ///
    /// # Panics
    ///
    /// If the game's meshes should not have such a shape.
    pub fn kind(self) -> Kind {
        const GET_TYPE: usize = 4;
        const CONVEX_SHAPES: usize = 0x9c;
        // SAFETY: the signature of `hknpShape::getType`.
        let number =
            unsafe { self.virtual_function::<unsafe extern "win64" fn(*const c_void) -> u32>(GET_TYPE)(self.address) };
        match number {
            0 => Kind::Convex,
            1 => Kind::Polytope,
            2 => Kind::Ball,
            3 => Kind::Capsule,
            4 => Kind::Triangle,
            // SAFETY: a `hknpCompressedMeshShape` has the number of its convex shapes here.
            5 if unsafe { *self.address.byte_add(CONVEX_SHAPES).cast::<i32>() } > 0 => Kind::MixedMesh,
            5 => Kind::Mesh,
            7 => Kind::FixedParts,
            8 => Kind::MovingParts,
            11 => Kind::Scaled,
            _ => panic!("shapes of type {number} are not expected"),
        }
    }

    /// The virtual function with this number, as `F`.
    ///
    /// # Safety
    ///
    /// As for [`Game::function`].
    unsafe fn virtual_function<F: Copy>(self, number: usize) -> F {
        // SAFETY: an object starts with the address of its functions, and the caller vouches for the type.
        unsafe { self.havok.game.function(*(*self.address.cast::<*const usize>()).add(number)) }
    }

    /// The surface as the game itself makes it from the shape.
    pub fn triangles(self) -> Vec<Triangle> {
        const BUILD_SURFACE_GEOMETRY: usize = 28;

        #[repr(C)]
        struct Config {
            radius_mode: u32,
            stores_keys: bool,
            mask: *const c_void,
            level_of_detail: u32,
        }
        #[repr(C)]
        struct Geometry {
            head: [usize; 2],
            vertices: Array<Vector>,
            triangles: Array<[i32; 4]>,
        }

        /// The sides of convex shapes, moved out by the radius. Rays hit them there.
        const MOVED_BY_RADIUS: u32 = 1;
        let config = Config { radius_mode: MOVED_BY_RADIUS, stores_keys: true, mask: ptr::null(), level_of_detail: 0 };
        let mut geometry = Geometry { head: [0; 2], vertices: Array::new(), triangles: Array::new() };
        let mut result = 0;
        // SAFETY: the signature of `hknpShape::buildSurfaceGeometry`, with the place for its result first. Havok fills the
        // two arrays, and they are not used after this.
        let (vertices, triangles) = unsafe {
            type Build = unsafe extern "win64" fn(*const c_void, *mut i32, *const Config, *mut Geometry);
            let build: Build = self.virtual_function(BUILD_SURFACE_GEOMETRY);
            build(self.address, &raw mut result, &raw const config, &raw mut geometry);
            (geometry.vertices.items(), geometry.triangles.items())
        };
        let corner = |index: i32| Vec3::from(vertices[usize::try_from(index).expect("an index of a corner")]);
        let triangle = |&[a, b, c, number]: &[i32; 4]| Triangle {
            corners: [a, b, c].map(corner),
            key: self.key(number.cast_unsigned()),
        };
        triangles.iter().map(triangle).collect()
    }

    /// The key of the part with this number.
    fn key(self, number: u32) -> u32 {
        const KEY_BITS: usize = 0x12;
        // SAFETY: a `hknpShape` has the number of bits in its keys here.
        let unused = u32::BITS - u32::from(unsafe { *self.address.cast::<u8>().add(KEY_BITS) });
        // Without bits there is only one part.
        number.checked_shl(unused).map_or(u32::MAX, |key| key | ((1 << unused) - 1))
    }

    /// Where a ray between two points first hits the shape. All of them are in the space of the shape.
    pub fn cast_ray(self, from: Vec3, to: Vec3) -> Option<Hit> {
        // Havok uses it for the hit, but not for the ray.
        let place = Place::new(&Transform::IDENTITY);
        let [shape, place] = [self.address.expose_provenance(), (&raw const place).expose_provenance()];
        cast(self.havok.game, from, to, |query, collector| {
            // SAFETY: the signature of `hknpShapeQueryInterface::castRay`.
            unsafe { call(0x1_409e_5100, [query, shape, place, collector]) }
        })
    }
}

/// Lets `run` cast a ray, with the addresses of a `hknpRayCastQuery` and of a `hknpClosestHitCollector`.
pub(super) fn cast(game: &Game, from: Vec3, to: Vec3, run: impl FnOnce(usize, usize)) -> Option<Hit> {
    const RESULT: usize = 0x20;
    const HAS_HIT: usize = 0x80;

    let [from, to] = [from, to].map(Vector::from);
    let [mut query, mut collector] = [(); 2].map(|()| Memory::new());
    // SAFETY: the signatures of the constructors. Both objects are smaller than their places.
    unsafe {
        game.function::<unsafe extern "win64" fn(*mut Memory, *const Vector, *const Vector)>(0x1_4023_7980)(
            &raw mut *query,
            &raw const from,
            &raw const to,
        );
        game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4001_f8a0)(&raw mut *collector);
    }
    run((&raw mut *query).expose_provenance(), (&raw mut *collector).expose_provenance());
    let CollisionResult { position, normal, fraction, hit, .. } = collector.get(RESULT);
    (collector.get::<u8>(HAS_HIT) != 0).then(|| Hit {
        fraction,
        position: position.into(),
        normal: normal.into(),
        key: hit.key,
    })
}
