//! Which patches of grass a camera sees, compared with the game.

use f4_oracle::{game::game, shading::Memory};
use f4_render::{View, grass::is_seen};
use glam::{Vec3, Vec4};
use proptest::prelude::*;

use super::constants::any_view;

/// What `BSMultiStreamInstanceTriShape::CullGroups` says about a patch.
fn original(view: &View, end: f32, middle: Vec3, half_size: Vec3) -> bool {
    const CULL: usize = 0x141cc4870;
    let [mut shape, mut group, mut camera] = [(); 3].map(|()| Memory::new());
    group.set(0x20, middle);
    group.set(0x30, half_size);
    let groups = [group.address()];
    shape.set(0x170, groups.as_ptr());
    shape.set(0x180, 1_u32);
    shape.set(0x190, end);
    camera.set(0x70, view.view.row(2));
    camera.set(0x70 + 0x30, view.position.extend(1.0));
    // From the picture back to the world: what is inside has a part of its size in each direction.
    let combined = view.projection * view.view;
    let [x, y, depth, size] = [0, 1, 2, 3].map(|row| combined.row(row));
    let planes = [depth, Vec4::NAN, size + x, size - x, size - y, size + y].map(|plane| {
        let normal = plane.truncate();
        let scale = normal.length_recip();
        // The game replaces the second one, which is far away.
        (normal * scale).extend((normal.dot(view.position) - plane.w) * scale)
    });
    let game = game();
    // SAFETY: the signature of the function, which only reads these objects and writes into the patch.
    unsafe {
        let cull: unsafe extern "win64" fn(*const Memory, *const [Vec4; 6], *const Memory) -> bool =
            game.function(CULL);
        cull(&raw const *shape, &raw const planes, &raw const *camera)
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(20_000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn cameras_see_the_same_patches(
        view in any_view(),
        end in 100.0_f32..8000.0,
        way in prop::array::uniform3(-8000.0_f32..8000.0),
        half_size in prop::array::uniform3(30.0_f32..1500.0),
    ) {
        let middle = view.position + Vec3::from(way);
        let half_size = Vec3::from(half_size);
        let ours = is_seen(&view, end, middle, half_size);
        // At the very edge of the view, the last bits decide.
        let is_clear = [0.999, 1.001].map(|scale| is_seen(&view, end, middle, half_size * scale)) == [ours; 2];
        prop_assume!(is_clear);
        prop_assert_eq!(ours, original(&view, end, middle, half_size));
    }
}

#[test]
fn some_patches_are_seen() {
    use f4_core::maths::{Frustum, Transform};
    let frustum = Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 5.0, far: 1e5, orthographic: false };
    let view = View::new(&Transform::IDENTITY, &frustum);
    let sees = |x: f32, y: f32| is_seen(&view, 1000.0, Vec3::new(x, y, 0.0), Vec3::splat(30.0));
    assert!(sees(500.0, 0.0) && sees(1029.0, 0.0) && !sees(1031.0, 0.0));
    assert!(!sees(-50.0, 0.0) && sees(500.0, 550.0) && !sees(500.0, 570.0));
}
