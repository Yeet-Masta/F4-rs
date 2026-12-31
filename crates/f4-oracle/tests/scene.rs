//! Where things in cells are, compared with the game.

use f4_core::maths::Transform;
use f4_forms::{light::RoomLight, placed::PlacedObject};
use f4_oracle::{game::game, shading::Memory};
use f4_scene::{cell, light};
use glam::{Mat3, Vec3};
use proptest::prelude::*;

/// A matrix with places for four numbers in each row, as the game has them.
type Stored = [[f32; 4]; 3];

/// Its rows, which are the columns of ours.
fn matrix(rows: Stored) -> Mat3 {
    Mat3::from_cols_array_2d(&rows.map(|[x, y, z, _]| [x, y, z]))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(5000))]

    #[test]
    #[ignore = "needs the game's executable"]
    fn things_stand_as_in_the_game(
        angle in [-7.0f32..7.0, -7.0f32..7.0, -7.0f32..7.0],
        position in [-1e5f32..1e5, -1e5f32..1e5, -1e4f32..1e4],
        scale in any::<u16>(),
    ) {
        const THING: u8 = 0x40;
        let game = game();
        let mut thing = Memory::new();
        thing.set(0x1a, THING);
        thing.set(0xc0, angle);
        thing.set(0x108, scale);
        let mut rows = Stored::default();
        // SAFETY: the signatures of `TESObjectREFR::GetOrientation` and `GetScale`, which only read these fields.
        let original = unsafe {
            game.function::<unsafe extern "win64" fn(usize, &mut Stored) -> usize>(0x1_4040_8790)(thing.address(), &mut rows);
            game.function::<unsafe extern "win64" fn(usize) -> f32>(0x1_403f_8540)(thing.address())
        };
        let mut placed = PlacedObject::default();
        (placed.angle, placed.position, placed.scale) = (angle.into(), position.into(), scale);
        let Transform { rotation, translation, scale } = cell::place(&placed);
        prop_assert!(rotation.abs_diff_eq(matrix(rows), 2e-6), "{rotation} and {rows:?}");
        prop_assert_eq!(translation, Vec3::from(position));
        prop_assert_eq!(scale, original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn light_in_rooms_comes_from_the_same_side(direction in -400..400i32, height in -400..400i32) {
        type Turn = unsafe extern "win64" fn(&mut Stored, f32);
        type Multiply = unsafe extern "win64" fn(&Stored, &mut Stored, &Stored) -> usize;
        let game = game();
        let [mut about_z, mut about_y, mut both] = [Stored::default(); 3];
        let [z, y] = [direction, height].map(|angle| (angle as f32).to_radians());
        // SAFETY: the signatures of `MakeZRotation`, `MakeYRotation` and the product of two matrices.
        unsafe {
            game.function::<Turn>(0x1_4018_7f70)(&mut about_z, z);
            game.function::<Turn>(0x1_402b_f470)(&mut about_y, y);
            game.function::<Multiply>(0x1_4000_a490)(&about_z, &mut both, &about_y);
        }
        // `Sun::UpdateInteriorLightDir` turns the light like this, and `NiDirectionalLight` shines along the first row.
        let ours = light::direction(&RoomLight { direction, height, ..RoomLight::default() });
        let original = matrix(both).x_axis;
        prop_assert!(ours.abs_diff_eq(original, 1e-5), "{ours} and {original}");
    }
}
