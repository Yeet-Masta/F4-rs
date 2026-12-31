//! Where things in cells are, compared with the game.

use f4_core::{
    maths::{Frustum, Sphere, Transform},
    name::Name,
};
use f4_formats::nif::{
    Block, Link, Nif,
    object::{Node, Object, Placed},
    shape::{Geometry, Skin, SkinBone, SkinBones, TriShape, VertexLayout},
};
use f4_forms::{light::RoomLight, placed::PlacedObject};
use f4_oracle::{game::game, shading::Memory};
use f4_render::{View, surface::bone_matrices};
use f4_scene::{cell, facing::Facing, light, mesh};
use glam::{Mat3, Quat, Vec3};
use proptest::prelude::*;

/// A matrix with places for four numbers in each row, as the game has them.
type Stored = [[f32; 4]; 3];

/// Its rows, which are the columns of ours.
fn matrix(rows: Stored) -> Mat3 {
    Mat3::from_cols_array_2d(&rows.map(|[x, y, z, _]| [x, y, z]))
}

/// A place as the game has it: three rows, then where it is and its size.
fn stored(Transform { rotation, translation, scale }: Transform) -> [[f32; 4]; 4] {
    let [x, y, z] = [rotation.x_axis, rotation.y_axis, rotation.z_axis].map(|axis| axis.extend(0.0).to_array());
    [x, y, z, translation.extend(scale).to_array()]
}

/// A mesh with a shape that these bones move.
fn mesh_with_bones(bones: &[(Transform, Transform)]) -> Nif {
    let placed = |transform| Placed {
        object: Object { name: Name::new(""), extra_data: Vec::new(), controller: Link(None) },
        flags: 0,
        transform,
        collision: Link(None),
    };
    let geometry = Geometry {
        placed: placed(Transform::IDENTITY),
        bound: Sphere::default(),
        skin: Link(Some(1)),
        shader: Link(None),
        alpha: Link(None),
        layout: VertexLayout { bits: 0 },
    };
    let nodes: Vec<_> = (3..3 + bones.len()).map(|number| Link(Some(number))).collect();
    let fitted = bones.iter().map(|&(_, transform)| SkinBone { bound: Sphere::default(), transform }).collect();
    let skin = Skin { skeleton: Link(None), data: Link(Some(2)), bones: nodes.clone(), scales: Vec::new() };
    let mut blocks = vec![
        Block::BSTriShape(Box::new(TriShape {
            geometry,
            vertex_count: 0,
            vertices: Vec::new(),
            triangles: Vec::new(),
        })),
        Block::BSSkinInstance(Box::new(skin)),
        Block::BSSkinBoneData(Box::new(SkinBones { bones: fitted })),
    ];
    let node = |&(place, _): &_| Block::NiNode(Box::new(Node { placed: placed(place), children: Vec::new() }));
    blocks.extend(bones.iter().map(node));
    Nif { blocks, roots: [vec![Link(Some(0))], nodes].concat() }
}

fn places(sizes: std::ops::Range<f32>) -> impl Strategy<Value = Transform> {
    let turn = (-1.0f32..1.0, -1.0f32..1.0, -1.0f32..1.0, 0.125f32..1.0);
    (turn, prop::array::uniform3(-1e3f32..1e3), sizes).prop_map(|((x, y, z, w), translation, scale)| Transform {
        rotation: Mat3::from_quat(Quat::from_xyzw(x, y, z, w).normalize()),
        translation: translation.into(),
        scale,
    })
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

    #[test]
    #[ignore = "needs the game's executable"]
    fn bones_have_the_games_matrices(bones in prop::collection::vec((places(0.125..3.0), places(0.5..1.5)), 1..5)) {
        const FITTED: usize = 0x100;
        const PLACES: usize = 0x800;
        const MATRICES: usize = 0xc00;
        let mut bones = bones;
        for (_, fitted) in &mut bones {
            // As in all files.
            fitted.scale = 1.0;
        }
        let mut memory = Memory::new();
        let start = memory.address();
        // The object with what bones were fitted to, and what the function gets: where factors for sizes are (nowhere), the
        // number of the bone, that object, where the matrices are and how many numbers were written.
        memory.set(0x10, start + FITTED);
        memory.set(0x40, [start + 0x80, start + 0x88, start, start + 0x90, start + 0x98]);
        memory.set(0x90, start + MATRICES);
        for (number, &(place, fitted)) in bones.iter().enumerate() {
            memory.set(FITTED + number * 0x50 + 0x10, stored(fitted));
            memory.set(PLACES + number * 0x40, stored(place));
            memory.set(0x70, start + PLACES + number * 0x40);
            // SAFETY: the signature of the closure in `CalculateBoneMatrices`, which uses these fields.
            unsafe {
                game().function::<unsafe extern "win64" fn(usize, usize) -> u32>(0x1_41d2_cf80)(start + 0x40, start + 0x70);
            }
        }
        let mesh = mesh_with_bones(&bones);
        let ours = bone_matrices(&mesh::parts(&mesh)[0].bones);
        prop_assert_eq!(ours.len(), bones.len() * 12);
        for (number, ours) in ours.into_iter().enumerate() {
            let original: f32 = memory.get(MATRICES + number * 4);
            prop_assert!((ours - original).abs() < 2e-3, "{number}: {ours} and {original}");
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn parts_turn_to_the_camera(
        parent in places(0.125..3.0), local in places(0.5..1.5), camera in places(1.0..1.5), mode in 0..8_u16, special in 0..20,
    ) {
        const NODE: usize = 0;
        const PARENT: usize = 0x200;
        const CAMERA: usize = 0x400;
        let place = parent * local;
        // From the same place, from above, and looking along the y axis.
        let camera = match special {
            0 => Transform { translation: place.translation, ..camera },
            1 => Transform { translation: place.translation + place.rotation.y_axis * 50.0, ..camera },
            2 => Transform { translation: place.translation + Vec3::Z * 50.0, ..camera },
            3 => Transform { rotation: place.rotation * Mat3::from_cols(-Vec3::Y, Vec3::X, Vec3::Z), ..camera },
            4 => Transform { translation: place.translation - camera.rotation.x_axis * 50.0, ..camera },
            _ => camera,
        };
        // Where the camera is on the axis that something turns around, or looks along the one that something keeps, only
        // rounding decides.
        let away = camera.translation - place.translation;
        let is_clear = match mode {
            0 => camera.rotation.x_axis.reject_from(place.rotation.y_axis).length() > 0.01,
            1 | 3 => away.reject_from(place.rotation.y_axis).length() > 0.5,
            5 => away.truncate().length() > 0.5,
            _ => true,
        };
        prop_assume!(is_clear);
        let mut memory = Memory::new();
        let start = memory.address();
        memory.set(NODE + 0x28, start + PARENT);
        memory.set(NODE + 0x30, stored(local));
        memory.set(NODE + 0x140, mode);
        memory.set(PARENT + 0x70, stored(parent));
        memory.set(CAMERA + 0x70, stored(camera));
        // SAFETY: the signature of `NiBillboardNode::RotateToCamera`, which uses these fields.
        unsafe {
            game().function::<unsafe extern "win64" fn(usize, usize)>(0x1_41bb_7da0)(start + NODE, start + CAMERA);
        }
        let rows: Stored = memory.get(NODE + 0x70);
        let view = View::new(&camera, &Frustum { left: -1.0, right: 1.0, top: 1.0, bottom: -1.0, near: 1.0, far: 9.0, orthographic: false });
        let ours = Facing::new(mode).map_or(place.rotation, |facing| facing.turn(&place, &view));
        prop_assert!(ours.abs_diff_eq(matrix(rows), 2e-3), "{ours} and {rows:?}, special {special}");
    }
}
