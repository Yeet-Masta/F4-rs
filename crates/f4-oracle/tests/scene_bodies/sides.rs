//! The corners of the sides of solids, in the size of the file and in others, as the game's own shapes have them.

use std::ffi::c_void;

use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{Bounds, METER, Shape, shape::Corners};
use f4_scene::collision;
use glam::{Vec3, Vec4};

use super::{
    havok::{self, Columns},
    original::scaled,
    questions::Collision,
    shapes::{every, systems},
};

/// A side of a `hknpShape`.
#[derive(Debug)]
struct Side {
    corners: Vec<Vec3>,
    /// Half of the smallest angle to what is beside it, as the game has it when the side touches something.
    spread: Option<i32>,
}

/// A virtual function of a `hknpShape` by its number, as `F`.
///
/// # Safety
///
/// As for [`Game::function`], and the shape has to be one.
unsafe fn virtual_function<F: Copy>(game: &Game, shape: *const c_void, number: usize) -> F {
    // SAFETY: an object starts with the address of its functions, and the caller vouches for the type.
    unsafe { game.function(*(*shape.cast::<*const usize>()).add(number)) }
}

/// The sides of a solid shape.
fn sides(game: &Game, shape: *const c_void) -> Vec<Side> {
    type Count = unsafe extern "win64" fn(*const c_void) -> i32;
    type Corners = unsafe extern "win64" fn(*const c_void, i32, *mut Columns<1>, *mut Columns<1>) -> i32;
    /// From a direction, a point, what the search for the nearest points left and for which shape, the side that touched
    /// last, and room for a plane and an angle.
    type Touching = unsafe extern "win64" fn(
        *const c_void,
        *const Columns<1>,
        *const Columns<1>,
        *const Memory,
        bool,
        i32,
        *mut Columns<1>,
        *mut i32,
    ) -> i32;
    /// No side has more corners, as they are counted with 8 bits.
    const MOST_CORNERS: usize = 256;

    // SAFETY: the signatures of `getNumberOfFaces`, `getFaceVertices` and `getSupportingFace`.
    let (count, corners, touching) = unsafe {
        (
            virtual_function::<Count>(game, shape, 12),
            virtual_function::<Corners>(game, shape, 14),
            virtual_function::<Touching>(game, shape, 15),
        )
    };
    // SAFETY: as above.
    let count = unsafe { count(shape) };
    let side = |index| {
        let (mut plane, mut spread) = (Columns([Vec4::ZERO]), -1);
        let mut found = vec![Columns([Vec4::ZERO]); MOST_CORNERS];
        // No corner was the nearest.
        let search = Memory::new();
        // SAFETY: there is room for everything that they write.
        let (count, touches) = unsafe {
            let count = corners(shape, index, &raw mut plane, found.as_mut_ptr());
            let inward = Columns([-plane.0[0]]);
            let nowhere = Columns([Vec4::ZERO]);
            let plane = &raw mut plane;
            (
                count,
                touching(
                    shape,
                    &raw const inward,
                    &raw const nowhere,
                    &raw const *search,
                    false,
                    index,
                    plane,
                    &raw mut spread,
                ),
            )
        };
        let corners = found[..count as usize].iter().map(|corner| corner.0[0].truncate()).collect();
        // Two sides can look into almost the same direction.
        Side { corners, spread: (touches == index).then_some(spread) }
    };
    (0..count).map(side).collect()
}

#[test]
#[ignore = "needs the game's executable and files"]
fn sides_have_the_same_corners_in_any_size() {
    /// The size of a `hknpBodyCinfo`, which starts with its shape.
    type NewBody = [*const c_void; 12];
    const BODIES: usize = 0x40;
    /// The class for solids in another size. If one is made larger again, its edges get another width than ours.
    const SIZED: &[u8] = b"hknpScaledConvexShape";
    /// How far a corner may be from its place at most, in meters.
    const MOST_MOVED: f32 = 5e-3;
    /// A hundredth of a millimeter.
    const THINNEST: f32 = 1e-5 * METER;

    let game = game();
    game.havok();
    let (mut count, mut resized, mut angles, mut rounded, mut moved) = (0, 0, 0, 0, 0);
    systems(every(29), |path, data| {
        let system = collision::system(data).unwrap();
        let has_sides = |shape: &Shape| matches!(shape, Shape::Convex { sides, .. } if !sides.is_empty());
        if !system.bodies.iter().any(|body| has_sides(&body.shape)) {
            return;
        }
        let is_sized = data.windows(SIZED.len()).any(|name| name == SIZED);
        let data = Collision::load(&game, data).0;
        for size in [1.0, 0.25, 1.7, 3.0] {
            if is_sized && size != 1.0 {
                continue;
            }
            let theirs = if size == 1.0 { data } else { scaled(&game, data, size) };
            // SAFETY: a `hknpPhysicsSystemData` has such a list here, and nothing changes it.
            let theirs: &[NewBody] = unsafe { havok::list(theirs, BODIES) };
            let ours = system.for_size(size);
            for (body, [theirs, ..]) in ours.bodies.iter().zip(theirs).filter(|(body, _)| has_sides(&body.shape)) {
                let Shape::Convex { points, corners, .. } = &*body.shape else { continue };
                let theirs = sides(&game, *theirs);
                assert_eq!(corners.len(), theirs.len(), "{path}");
                // Of a plate without any thickness, only rounding says how much thinner it gets.
                let is_flat = Bounds::around(points.iter().copied()).half_size().min_element() < THINNEST;
                for (Corners { corners, spread }, theirs) in corners.iter().zip(&theirs) {
                    let own: Vec<_> =
                        corners.iter().map(|&corner| points[usize::from(corner)] * (size / METER)).collect();
                    let extent = own.iter().map(|corner| corner.abs().max_element()).fold(0.0, f32::max);
                    assert_eq!(own.len(), theirs.corners.len(), "{path} in size {size}");
                    let off = own.iter().zip(&theirs.corners).map(|(own, their)| own.distance(*their));
                    let farthest = off.fold(0.0, f32::max);
                    let is_moved = farthest > 1e-4 + extent * 1e-5;
                    // Some that get very thin have another thickness than in the game, which is no matter of corners.
                    let allowed = if size == 1.0 { 0.0 } else { MOST_MOVED };
                    assert!(!is_moved || farthest < allowed, "{path} in size {size}: {own:?}, {theirs:?}");
                    moved += usize::from(is_moved);
                    count += 1;
                    resized += usize::from(size != 1.0);
                    if let Some(wanted) = theirs.spread.filter(|_| !is_flat || size == 1.0) {
                        // How much a solid is stretched along each axis is compared without any tolerance. So of some
                        // cubes, one of both worlds knows the angles, and the other one does not.
                        let is_rounded = size != 1.0 && (wanted == 0) != (*spread == 0);
                        assert!(
                            is_rounded || i32::from(*spread) == wanted,
                            "{path} in size {size}: {spread}, {wanted}"
                        );
                        angles += 1;
                        rounded += usize::from(is_rounded);
                    }
                }
            }
        }
    });
    println!(
        "{count} sides, {resized} of them in another size, and {angles} angles, {rounded} of which only one world has; {moved} moved"
    );
    assert!(
        count > 4_000 && resized > 3_000 && angles * 20 > count * 19 && (rounded + moved) * 50 < count,
        "{count}, {resized}, {angles}, {rounded}, {moved}"
    );
}
