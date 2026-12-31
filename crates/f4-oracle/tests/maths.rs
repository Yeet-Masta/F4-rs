//! `f4_core::maths` against the game.
//!
//! Sums and products are compared bit for bit. Where `glam` uses another method than the game, such as
//! exact sines for polynomials, a tolerance says how far they may differ. No such result reaches a
//! random number or a comparison in a script.

use std::{f32::consts::FRAC_PI_2, sync::Once};

use f4_core::maths::{
    AngleOrder, Contact, Frustum, Plane, Side, Sphere, Transform, direction, heading, inverse, is_position,
    raw_heading, rotation,
};
use f4_oracle::{
    assert_same,
    game::game,
    numbers::{many_cases, number, same},
};
use glam::{Mat3, Quat, Vec3};
use proptest::{prelude::*, sample::select};

/// A matrix as the game stores it: that of `glam`, column after column, each with a zero behind it.
#[repr(C, align(16))]
#[derive(Clone, Copy, Debug, Default)]
struct StoredMatrix([[f32; 4]; 3]);

impl From<Mat3> for StoredMatrix {
    fn from(from: Mat3) -> Self {
        Self(from.to_cols_array_2d().map(|[x, y, z]| [x, y, z, 0.0]))
    }
}

impl From<StoredMatrix> for Mat3 {
    fn from(from: StoredMatrix) -> Self {
        Self::from_cols_array_2d(&from.0.map(|[x, y, z, _]| [x, y, z]))
    }
}

/// A transform as the game stores it.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
struct Stored {
    rotation: StoredMatrix,
    translation: Vec3,
    scale: f32,
}

impl From<Transform> for Stored {
    fn from(from: Transform) -> Self {
        Self { rotation: from.rotation.into(), translation: from.translation, scale: from.scale }
    }
}

/// A quaternion as the game stores it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct StoredQuat {
    w: f32,
    x: f32,
    y: f32,
    z: f32,
}

impl From<Quat> for StoredQuat {
    fn from(from: Quat) -> Self {
        Self { w: from.w, x: from.x, y: from.y, z: from.z }
    }
}

impl From<StoredQuat> for Quat {
    fn from(StoredQuat { w, x, y, z }: StoredQuat) -> Self {
        Self::from_xyzw(x, y, z, w)
    }
}

/// A plane or a sphere as the game stores it.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
struct StoredShape {
    vector: Vec3,
    number: f32,
}

impl From<Plane> for StoredShape {
    fn from(from: Plane) -> Self {
        Self { vector: from.normal, number: from.distance }
    }
}

impl From<Sphere> for StoredShape {
    fn from(from: Sphere) -> Self {
        Self { vector: from.center, number: from.radius }
    }
}

fn vector() -> impl Strategy<Value = Vec3> {
    [number(), number(), number()].prop_map(Vec3::from_array)
}

/// Any rotation, with many quarter and half turns.
fn turn() -> impl Strategy<Value = Quat> {
    let angle = || prop_oneof![3 => -7.0f32..7.0, 1 => (-4i8..=4).prop_map(|quarters| f32::from(quarters) * 90f32.to_radians())];
    [angle(), angle(), angle()].prop_map(|[x, y, z]| Quat::from_euler(glam::EulerRot::XYZ, x, y, z))
}

fn transform() -> impl Strategy<Value = Transform> {
    (turn(), vector(), number()).prop_map(|(turn, translation, scale)| Transform {
        rotation: Mat3::from_quat(turn),
        translation,
        scale,
    })
}

fn order() -> impl Strategy<Value = AngleOrder> {
    select(vec![AngleOrder::Xyz, AngleOrder::Xzy, AngleOrder::Zxy, AngleOrder::Zyx])
}

fn sphere() -> impl Strategy<Value = Sphere> {
    (vector(), 0.0f32..500.0).prop_map(|(center, radius)| Sphere { center, radius })
}

macro_rules! assert_same_vector {
    ($rust:expr, $original:expr) => {
        let (rust, original): (Vec3, Vec3) = ($rust, $original);
        prop_assert!((0..3).all(|i| same(rust[i], original[i])), "{} here, {} in the game", rust, original);
    };
}

macro_rules! assert_same_shape {
    ($rust:expr, $original:expr) => {
        let (rust, original): (StoredShape, StoredShape) = ($rust.into(), $original);
        assert_same_vector!(rust.vector, original.vector);
        assert_same!(rust.number, original.number);
    };
}

macro_rules! assert_near {
    ($rust:expr, $original:expr, $tolerance:expr) => {
        let (rust, original) = ($rust, $original);
        prop_assert!(rust.abs_diff_eq(original, $tolerance), "{} here, {} in the game", rust, original);
    };
}

/// Whether two quaternions are the same rotation.
fn same_turn(a: Quat, b: Quat, tolerance: f32) -> bool {
    a.abs_diff_eq(b, tolerance) || a.abs_diff_eq(-b, tolerance)
}

proptest! {
    #![proptest_config(many_cases())]

    #[test]
    #[ignore = "needs the game's executable"]
    fn directions(a in vector(), b in vector(), short in prop::bool::weighted(0.1)) {
        let game = game();
        let a = if short { a * 1e-9 } else { a };
        // SAFETY: the signatures of `Unitize`, `UnitizeGetLength`, `UnitCross` and `UnitizeVector`.
        unsafe {
            let mut original = a;
            game.function::<unsafe extern "win64" fn(&mut Vec3)>(0x1400269b0)(&mut original);
            assert_same_vector!(direction(a), original);

            let mut original = a;
            let length = game.function::<unsafe extern "win64" fn(&mut Vec3) -> f32>(0x14010d960)(&mut original);
            assert_same_vector!(direction(a), original);
            assert_same!(if a.length() > 1e-6 { a.length() } else { 0.0 }, length);

            let mut original = Vec3::ZERO;
            game.function::<unsafe extern "win64" fn(&Vec3, &mut Vec3, &Vec3)>(0x1400ddc30)(&a, &mut original, &b);
            assert_same_vector!(direction(a.cross(b)), original);

            // This one looks square roots up in a table, which the game makes when it starts.
            static TABLE: Once = Once::new();
            TABLE.call_once(|| game.function::<unsafe extern "win64" fn()>(0x141bc5530)());
            if a.length() > 1e-6 {
                let mut original = a;
                game.function::<unsafe extern "win64" fn(&mut Vec3)>(0x140df4090)(&mut original);
                assert_near!(direction(a), original, 0.005);
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn headings(mut vector in vector(), zero in select(vec![None, None, None, Some(0), Some(1)])) {
        let game = game();
        if let Some(axis) = zero {
            vector[axis] = 0.0;
        }
        // SAFETY: the signatures of `GetZAngleFromVector` and `GetUnclampedZAngleFromVector`.
        unsafe {
            let function = |address| game.function::<unsafe extern "win64" fn(&Vec3) -> f32>(address)(&vector);
            assert_same!(heading(vector).unwrap_or(f32::MAX), function(0x141b8f780));
            assert_same!(raw_heading(vector).unwrap_or(f32::MAX), function(0x141b8f7d0));
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn positions(mut vector in vector(), axis in 0..3usize, odd in select(vec![0.0, f32::MAX, f32::MIN, f32::NAN, f32::INFINITY])) {
        let game = game();
        vector[axis] = odd;
        // SAFETY: the signature of `IsOk`.
        let original = unsafe { game.function::<unsafe extern "win64" fn(&Vec3) -> bool>(0x141b8f6d0)(&vector) };
        prop_assert_eq!(is_position(vector), original);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn rotations_from_angles(order in order(), angles in [-7.0f32..7.0, -7.0f32..7.0, -7.0f32..7.0]) {
        let game = game();
        let [x, y, z] = angles;
        let (address, a, b, c) = match order {
            AngleOrder::Xyz => (0x141b90da0, x, y, z),
            AngleOrder::Xzy => (0x141b91080, x, z, y),
            AngleOrder::Zxy => (0x141b92840, z, x, y),
            AngleOrder::Zyx => (0x141b918e0, z, y, x),
        };
        let rust = rotation::from_angles(order, Vec3::from_array(angles));
        let mut original = StoredMatrix::default();
        // SAFETY: the signature of `FromEulerAngles`.
        unsafe { game.function::<unsafe extern "win64" fn(&mut StoredMatrix, f32, f32, f32)>(address)(&mut original, a, b, c) };
        assert_near!(rust, Mat3::from(original), 2e-6);
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn quaternions_from_angles(angles in [-7.0f32..7.0, -7.0f32..7.0, -7.0f32..7.0]) {
        let [x, y, z] = angles;
        let mut original = StoredQuat::default();
        // SAFETY: the signature of `NiQuaternion::FromEulerAnglesXYZ`.
        unsafe {
            game().function::<unsafe extern "win64" fn(&mut StoredQuat, f32, f32, f32)>(0x141ba9370)(&mut original, x, y, z);
        }
        // Despite its name, it turns in another order, and counterclockwise about y.
        let rust = Quat::from_mat3(&rotation::from_angles(AngleOrder::Zyx, Vec3::new(x, -y, z)));
        prop_assert!(same_turn(rust, original.into(), 1e-5), "{rust} here, {original:?} in the game");
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn angles_of_rotations(order in order(), turn in turn()) {
        let game = game();
        let matrix = Mat3::from_quat(turn);
        let address = match order {
            AngleOrder::Xyz => 0x141b906a0,
            AngleOrder::Xzy => 0x141b907b0,
            AngleOrder::Zxy => 0x141b926f0,
            AngleOrder::Zyx => 0x141b90ac0,
        };
        let (mut a, mut b, mut c) = (0.0, 0.0, 0.0);
        type ToAngles = unsafe extern "win64" fn(&StoredMatrix, &mut f32, &mut f32, &mut f32) -> bool;
        // SAFETY: the signature of `ToEulerAngles`.
        let unique = unsafe { game.function::<ToAngles>(address)(&matrix.into(), &mut a, &mut b, &mut c) };
        let original = match order {
            AngleOrder::Xyz => Vec3::new(a, b, c),
            AngleOrder::Xzy => Vec3::new(a, c, b),
            AngleOrder::Zxy => Vec3::new(b, c, a),
            AngleOrder::Zyx => Vec3::new(c, b, a),
        };
        let rust = rotation::to_angles(order, &matrix);
        // Within a tenth of a degree of a quarter turn, `glam` can lose some degrees of the other two
        // angles to rounding, and the game all of the first. At a quarter turn the game's angles are of
        // another rotation, except for `Xzy`.
        let from_quarter_turn = (b.abs() - FRAC_PI_2).abs();
        if from_quarter_turn > 0.002 {
            assert_near!(rotation::from_angles(order, rust), matrix, 1e-3);
        }
        if !unique && order == AngleOrder::Xzy {
            assert_near!(rotation::from_angles(order, original), matrix, 1e-3);
        }
        if from_quarter_turn > 0.07 {
            assert_near!(rotation::from_angles(order, rust), matrix, 1e-5);
            for i in 0..3 {
                let difference = (rust[i] - original[i] + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU);
                prop_assert!((difference - std::f32::consts::PI).abs() < 1e-4, "{rust} here, {original} in the game");
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn rotations_about_an_axis(axis in vector(), angle in -7.0f32..7.0, turn in turn()) {
        let game = game();
        prop_assume!(axis.length() > 1e-3);
        // SAFETY: the signatures of `MakeRotation`, `MakeZRotation` and `ExtractAngleAndAxis`.
        unsafe {
            let mut original = StoredMatrix::default();
            type Make = unsafe extern "win64" fn(&mut StoredMatrix, f32, f32, f32, f32);
            game.function::<Make>(0x14027f2b0)(&mut original, angle, axis.x, axis.y, axis.z);
            assert_near!(rotation::from_axis(axis, angle), Mat3::from(original), 2e-6);

            game.function::<unsafe extern "win64" fn(&mut StoredMatrix, f32)>(0x140187f70)(&mut original, angle);
            assert_near!(rotation::from_axis(Vec3::Z, angle), Mat3::from(original), 2e-6);

            let matrix = Mat3::from_quat(turn);
            let (mut angle, mut axis) = (0.0, Vec3::ZERO);
            type Extract = unsafe extern "win64" fn(&StoredMatrix, &mut f32, &mut f32, &mut f32, &mut f32);
            game.function::<Extract>(0x141b90350)(&matrix.into(), &mut angle, &mut axis.x, &mut axis.y, &mut axis.z);
            let (rust_axis, rust_angle) = rotation::to_axis(&matrix);
            // The arc cosine is as inexact near no turn and a half turn.
            prop_assert!((rust_angle - angle).abs() < 1e-3, "{rust_angle} here, {angle} in the game");
            assert_near!(rotation::from_axis(rust_axis, rust_angle), matrix, 1e-5);
            // Close to a half turn the game loses the axis to rounding.
            if angle < 3.1 {
                assert_near!(rotation::from_axis(axis, angle), matrix, 2e-3);
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn quaternions(turn in turn()) {
        let game = game();
        // SAFETY: the signatures of `ToRotation` and `FromRotation`.
        unsafe {
            let mut original = StoredMatrix::default();
            game.function::<unsafe extern "win64" fn(&StoredQuat, &mut StoredMatrix)>(0x1401a27b0)(&turn.into(), &mut original);
            prop_assert_eq!(Mat3::from_quat(turn), Mat3::from(original));

            let mut back = StoredQuat::default();
            game.function::<unsafe extern "win64" fn(&mut StoredQuat, &StoredMatrix)>(0x141ba94c0)(&mut back, &original);
            let rust = Quat::from_mat3(&Mat3::from(original));
            prop_assert!(same_turn(rust, back.into(), 1e-5), "{rust} here, {back:?} in the game");
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn curves(turns in [turn(), turn(), turn(), turn()], part in 0.0f32..=1.0) {
        let game = game();
        // The game expects its callers to choose the sign that makes the way short.
        let near = |a: Quat, b: Quat| if a.dot(b) < 0.0 { -b } else { b };
        let [a, b, c, d] = turns;
        let (b, c, d) = (near(a, b), near(a, c), near(a, d));
        type Slerp = unsafe extern "win64" fn(&mut StoredQuat, f32, &StoredQuat, &StoredQuat);
        type Logarithm = unsafe extern "win64" fn(&mut StoredQuat, &StoredQuat) -> *const StoredQuat;
        type Handle = unsafe extern "win64" fn(&mut StoredQuat, &StoredQuat, &StoredQuat, &StoredQuat);
        type Curve = unsafe extern "win64" fn(&mut StoredQuat, f32, &StoredQuat, &StoredQuat, &StoredQuat, &StoredQuat);
        let mut original = StoredQuat::default();
        // SAFETY: the signatures of `Slerp`, `Intermediate` and `Squad`.
        unsafe {
            game.function::<Slerp>(0x141ba8c10)(&mut original, part, &a.into(), &b.into());
            assert_near!(rotation::blend(a, b, part), Quat::from(original), 1e-6);

            game.function::<Logarithm>(0x141ba8e90)(&mut original, &turns[1].into());
            assert_near!(rotation::logarithm(turns[1]), Quat::from(original).xyz(), 1e-6);

            let after = near(b, c);
            game.function::<Handle>(0x141ba8f50)(&mut original, &a.into(), &b.into(), &after.into());
            // The arc cosine is inexact near 1.
            assert_near!(rotation::handle(a, b, after), Quat::from(original), 1e-3);

            game.function::<Curve>(0x141ba9200)(&mut original, part, &a.into(), &b.into(), &c.into(), &d.into());
            assert_near!(rotation::curve(a, b, c, d, part), Quat::from(original), 1e-5);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn inverses(columns in [vector(), vector(), vector()], flat in prop::bool::weighted(0.1), small in any::<bool>()) {
        let [a, b, c] = columns.map(|column| if small { column * 1e-3 } else { column });
        let matrix = Mat3::from_cols(a, b, if flat { a * 2.0 } else { c });
        let mut original = StoredMatrix::default();
        type Inverse = unsafe extern "win64" fn(&StoredMatrix, &mut StoredMatrix) -> bool;
        // SAFETY: the signature of `Inverse`.
        let exists = unsafe { game().function::<Inverse>(0x140244840)(&matrix.into(), &mut original) };
        // The order of the sums differs, which matters where they cancel out.
        let size = a.length() * b.length() * c.length();
        if (matrix.determinant().abs() - 1e-6).abs() > size * 1e-6 {
            prop_assert_eq!(inverse(&matrix).is_some(), exists);
        }
        if let Some(rust) = inverse(&matrix) && matrix.determinant().abs() > size * 0.01 {
            let largest = original.0.into_iter().flatten().fold(0.0, |largest: f32, x| largest.max(x.abs()));
            assert_near!(rust, Mat3::from(original), largest * 1e-4);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn transforms(transform in transform(), point in vector(), stretch in vector(), identity in any::<bool>(), growth in -2e-4f32..2e-4) {
        let game = game();
        type Apply = unsafe extern "win64" fn(&Vec3, &Stored, &mut Vec3);
        type ApplyAll = unsafe extern "win64" fn(&Stored, u16, *const Vec3, *mut Vec3);
        type Invert = unsafe extern "win64" fn(&Stored, &mut Stored);
        let stored = Stored::from(transform);
        // SAFETY: the signatures of `TransformPoint`, `TransformPoints`, `Invert`, `InvertNonUniform`
        // and `IsIdentity`.
        unsafe {
            let mut original = Vec3::ZERO;
            game.function::<Apply>(0x141b8f880)(&point, &stored, &mut original);
            assert_same_vector!(transform.point(point), original);
            let mut originals = [Vec3::ZERO; 2];
            game.function::<ApplyAll>(0x141b8ff80)(&stored, 2, [point, stretch].as_ptr(), originals.as_mut_ptr());
            assert_same_vector!(transform.point(point), originals[0]);
            assert_same_vector!(transform.point(stretch), originals[1]);

            let mut original = Stored::from(Transform::IDENTITY);
            game.function::<Invert>(0x14000ae10)(&stored, &mut original);
            let rust = transform.inverse();
            prop_assert_eq!(rust.rotation, Mat3::from(original.rotation));
            assert_same!(rust.scale, original.scale);
            // The game subtracts from zero, which never gives -0.
            assert_same_vector!(rust.translation + 0.0, original.translation + 0.0);

            let stretched = Transform { rotation: transform.rotation * Mat3::from_diagonal(stretch), ..transform };
            if stretch.abs().min_element() > 0.01 && transform.scale.abs() > 1e-3 {
                game.function::<Invert>(0x1402bf370)(&stretched.into(), &mut original);
                let rust = stretched.inverse_of_stretched().unwrap();
                let size = 1.0 / stretch.abs().min_element();
                assert_near!(rust.rotation, Mat3::from(original.rotation), size * 1e-5);
                assert_same!(rust.scale, original.scale);
                let far = size * transform.translation.length() * rust.scale.abs();
                assert_near!(rust.translation, original.translation, far * 2e-5);
            }

            let nearly = if identity { Transform { scale: 1.0 + growth, ..Transform::IDENTITY } } else { transform };
            let original = game.function::<unsafe extern "win64" fn(&Stored) -> bool>(0x141b8fea0)(&nearly.into());
            prop_assert_eq!(nearly.is_identity(), original);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn planes(points in [vector(), vector(), vector()], point in vector(), sphere in sphere(), on in prop::bool::weighted(0.1)) {
        let game = game();
        type Through = unsafe extern "win64" fn(&mut StoredShape, &Vec3, &Vec3, &Vec3);
        let [a, b, c] = points;
        let plane = Plane::through(points);
        let mut original = StoredShape::default();
        // SAFETY: the signatures of the constructor of `NiPlane` and of both `WhichSide`.
        unsafe {
            game.function::<Through>(0x141baad10)(&mut original, &a, &b, &c);
            assert_same_shape!(plane, original);

            let point = if on { a } else { point };
            let sides = [Side::On, Side::Front, Side::Back];
            let side = game.function::<unsafe extern "win64" fn(&StoredShape, &Vec3) -> i64>(0x141bd0d30)(&plane.into(), &point);
            prop_assert_eq!(plane.side_of(point), sides[side as usize]);

            let radius = if on { plane.distance_to(sphere.center).abs() } else { sphere.radius };
            let sphere = Sphere { radius, ..sphere };
            let side = game.function::<unsafe extern "win64" fn(&StoredShape, &StoredShape) -> i32>(0x1401d1f10)(&sphere.into(), &plane.into());
            prop_assert_eq!(sphere.side_of(&plane), sides[side as usize]);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn spheres(points in prop::collection::vec(vector(), 0..6), a in sphere(), b in sphere(), transform in transform(), centers in select(vec!["any", "any", "same", "close"])) {
        let game = game();
        let b = match centers {
            "same" => Sphere { center: a.center, ..b },
            "close" => Sphere { center: a.center + b.center.clamp_length_max(5.0), radius: a.radius },
            _ => b,
        };
        let mut original = StoredShape::default();
        // SAFETY: the signatures of `ComputeFromData`, `Merge` and `Update`.
        unsafe {
            type Around = unsafe extern "win64" fn(&mut StoredShape, i32, *const Vec3);
            game.function::<Around>(0x141bb1a90)(&mut original, points.len() as i32, points.as_ptr());
            assert_same_shape!(Sphere::around(&points), original);

            let mut original = a.into();
            game.function::<unsafe extern "win64" fn(&mut StoredShape, &StoredShape)>(0x141bc67a0)(&mut original, &b.into());
            assert_same_shape!(a.merge(b), original);

            type Update = unsafe extern "win64" fn(&mut StoredShape, &StoredShape, &Stored);
            game.function::<Update>(0x141bb19a0)(&mut original, &a.into(), &transform.into());
            assert_same_shape!(a.transformed(&transform), original);
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn moving_spheres(a in sphere(), b in sphere(), velocities in [vector(), vector()], toward in any::<bool>(), still in prop::bool::weighted(0.1), time in 0.0f32..5.0, size in select(vec![1.0f32, 1.0, 0.01]), touching in prop::bool::weighted(0.1)) {
        let game = game();
        let [mut va, vb] = velocities;
        if toward {
            va = vb + (b.center - a.center) * (va.x / 100.0) + va * 0.1;
        }
        let [mut a, mut b] =
            [a, b].map(|Sphere { center, radius }| Sphere { center: center * size, radius: (radius * size).round() });
        let [mut va, vb] = [va, vb].map(|velocity| velocity * size);
        if touching {
            a.center = a.center.round();
            b.center = a.center + Vec3::Z * (a.radius + b.radius);
        }
        if still {
            va = vb;
        }
        type Meets = unsafe extern "win64" fn(f32, &StoredShape, &Vec3, &StoredShape, &Vec3) -> bool;
        type Finds = unsafe extern "win64" fn(
            f32, &StoredShape, &Vec3, &StoredShape, &Vec3, &mut f32, &mut Vec3, bool, &mut Vec3, &mut Vec3,
        ) -> bool;
        // SAFETY: the signatures of `TestIntersect` and `FindIntersect`.
        unsafe {
            let meets = game.function::<Meets>(0x141bb2000)(time, &a.into(), &va, &b.into(), &vb);
            prop_assert_eq!(a.meets(va, b, vb, time), meets);

            let (mut when, mut point, mut normal, mut other_normal) = (0.0, Vec3::ZERO, Vec3::ZERO, Vec3::ZERO);
            let found = game.function::<Finds>(0x141bb2160)(
                time, &a.into(), &va, &b.into(), &vb, &mut when, &mut point, true, &mut normal, &mut other_normal,
            );
            let rust = a.contact(va, b, vb, time);
            prop_assert_eq!(rust.is_some(), found);
            if let Some(Contact { time, point: rust_point, normal: rust_normal }) = rust {
                // Now and then the game gives -0.
                assert_same!(time + 0.0, when + 0.0);
                assert_same_vector!(rust_point, point);
                assert_same_vector!(rust_normal, normal);
                prop_assert_eq!(-rust_normal, other_normal);
            }
        }
    }

    #[test]
    #[ignore = "needs the game's executable"]
    fn frustums(edges in [number(), number(), number(), number()], depths in [number(), number()], orthographic: bool, camera in transform()) {
        #[repr(C)]
        struct StoredFrustum { edges: [f32; 4], depths: [f32; 2], orthographic: bool }

        let game = game();
        let [left, right, top, bottom] = edges;
        let [near, far] = depths;
        let rust = Frustum { left, right, top, bottom, near, far, orthographic }.planes(&camera);
        let mut original = [StoredShape::default(); 7];
        type Set = unsafe extern "win64" fn(&mut [StoredShape; 7], &StoredFrustum, &Stored);
        // SAFETY: the signature of `NiFrustumPlanes::Set`; the seventh plane is room for its flags.
        unsafe { game.function::<Set>(0x141bab570)(&mut original, &StoredFrustum { edges, depths, orthographic }, &camera.into()) };
        for (rust, original) in rust.into_iter().zip(original) {
            assert_same_shape!(rust, original);
        }
    }

    /// Functions of the game that `glam` or `std` replaces without code of our own.
    #[test]
    #[ignore = "needs the game's executable"]
    fn replaced_by_crates(turns in [turn(), turn()], points in [vector(), vector()], length in 0.5f32..1.0, x in number(), y in number()) {
        let game = game();
        let [a, b] = turns;
        let [first, second] = turns.map(Mat3::from_quat);
        type Combine = unsafe extern "win64" fn(&StoredMatrix, &mut StoredMatrix, &StoredMatrix) -> *const StoredMatrix;
        type Move = unsafe extern "win64" fn(&StoredMatrix, &Vec3, u32, *const Vec3, *mut Vec3);
        type Turn = unsafe extern "win64" fn(&StoredMatrix, u32, *const Vec3, *mut Vec3);
        type Unary = unsafe extern "win64" fn(&mut StoredQuat, &StoredQuat) -> *const StoredQuat;
        // SAFETY: the signatures of `TransposeTimes`, `TransformVertices`, `TransformNormals`,
        // `FastNormalize`, `Exp` and `NiFastATan2`.
        unsafe {
            let mut original = StoredMatrix::default();
            game.function::<Combine>(0x141b91df0)(&first.into(), &mut original, &second.into());
            assert_near!(first.transpose() * second, Mat3::from(original), 1e-6);

            let mut originals = [Vec3::ZERO; 2];
            game.function::<Move>(0x141b92030)(&first.into(), &points[1], 2, points.as_ptr(), originals.as_mut_ptr());
            let size = points[0].length().max(points[1].length());
            assert_near!(first * points[0] + points[1], originals[0], size * 1e-6);
            assert_near!(first * points[1] + points[1], originals[1], size * 1e-6);
            game.function::<Turn>(0x141b923e0)(&first.into(), 2, points.as_ptr(), originals.as_mut_ptr());
            assert_near!(first * points[0], originals[0], size * 1e-6);

            // An approximation for sums of unit quaternions.
            let mut original = StoredQuat::from(a * length);
            game.function::<unsafe extern "win64" fn(&mut StoredQuat)>(0x1408067e0)(&mut original);
            assert_near!((a * length).normalize(), Quat::from(original), if length < 0.7 { 0.02 } else { 2e-3 });

            // Close to a full turn the game's result is not a unit quaternion.
            let bend = rotation::logarithm(b);
            if bend.length() < 3.1 {
                game.function::<Unary>(0x141bc68c0)(&mut original, &Quat::from_vec4(bend.extend(0.0)).into());
                assert_near!(Quat::from_scaled_axis(bend * 2.0), Quat::from(original), 1e-3);
            }

            let original = game.function::<unsafe extern "win64" fn(f32, f32) -> f32>(0x141ba8930)(y, x);
            prop_assert!((y.atan2(x) - original).abs() < 2e-5, "{} here, {original} in the game", y.atan2(x));
        }
    }
}
