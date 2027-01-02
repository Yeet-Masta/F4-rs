//! Shapes as triangles and lines, compared with what Havok in the game makes of the same.

use std::{cell::RefCell, ffi::c_void, slice};

use f4_core::{
    debug::{Color, Drawing},
    random::Random,
};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    Polyhedron,
    debug::{Rounding, Surface, cloth_in_meters},
};
use glam::{Mat3, Quat, Vec3, Vec4};

use super::original::get;

/// A `hkVector4f`.
#[derive(Clone, Copy, Debug)]
#[repr(C, align(16))]
struct Vector(Vec4);

impl From<Vec3> for Vector {
    fn from(vector: Vec3) -> Self {
        Self(vector.extend(0.0))
    }
}

/// A `hkGeometry`. What the game puts into it is never freed.
struct Geometry(Box<Memory>);

impl Geometry {
    const POINTS: usize = 0x10;
    const TRIANGLES: usize = 0x20;

    fn new() -> Self {
        /// Says that an array of Havok does not own its memory.
        const BORROWED: u32 = 1 << 31;
        let mut memory = Memory::new();
        for array in [Self::POINTS, Self::TRIANGLES] {
            memory.set(array + 0xc, BORROWED);
        }
        Self(memory)
    }

    fn address(&mut self) -> *mut Memory {
        &raw mut *self.0
    }

    fn array<T>(&self, offset: usize) -> &[T] {
        let (items, count) = (self.0.get::<*const T>(offset), self.0.get::<i32>(offset + 8));
        // SAFETY: an array of Havok is an address and how many items there are.
        if count <= 0 { &[] } else { unsafe { slice::from_raw_parts(items, count as usize) } }
    }

    fn surface(&self) -> Surface {
        let points: &[Vector] = self.array(Self::POINTS);
        let triangles: &[[u32; 4]] = self.array(Self::TRIANGLES);
        Surface {
            points: points.iter().map(|point| point.0.truncate()).collect(),
            triangles: triangles.iter().map(|&[a, b, c, _]| [a, b, c]).collect(),
        }
    }
}

fn point(random: &mut Random, reach: f32) -> Vec3 {
    Vec3::from_array([(); 3].map(|()| random.between(-reach, reach)))
}

/// How much is in a surface.
fn volume(surface: &Surface) -> f32 {
    let Some(&origin) = surface.points.first() else { return 0.0 };
    let corner = |place: u32| surface.points[place as usize] - origin;
    surface.triangles.iter().map(|&[a, b, c]| corner(a).cross(corner(b)).dot(corner(c))).sum::<f32>() / 6.0
}

/// How far the farthest corner of one surface is from any corner of the other.
fn apart(one: &Surface, other: &Surface) -> f32 {
    let nearest = |point: &Vec3| other.points.iter().map(|other| point.distance(*other)).fold(f32::INFINITY, f32::min);
    one.points.iter().map(nearest).fold(0.0, f32::max)
}

/// How far the farthest corner of one surface is outside of the sides of another one without hollows.
fn outside(one: &Surface, other: &Surface) -> f32 {
    let corner = |place: u32| other.points[place as usize];
    let side = |&[a, b, c]: &[u32; 3]| {
        let [a, b, c] = [a, b, c].map(corner);
        let normal = (b - a).cross(c - a);
        let longest = a.distance(b).max(b.distance(c)).max(c.distance(a));
        // Where a narrow triangle looks depends on the last digits of its corners.
        (normal.length() > longest * 0.05).then(|| (a, normal.normalize()))
    };
    let sides: Vec<_> = other.triangles.iter().filter_map(side).collect();
    let height = |point: &Vec3| {
        sides.iter().map(|(corner, normal)| normal.dot(*point - *corner)).fold(f32::NEG_INFINITY, f32::max)
    };
    one.points.iter().map(height).fold(0.0, f32::max)
}

#[test]
#[ignore = "needs the game"]
fn capsules_have_the_same_triangles() {
    const CAPSULE: usize = 0x1_4183_19c0;
    type Create =
        unsafe extern "win64" fn(*const Vector, *const Vector, f32, i32, i32, *const [Vector; 4], *mut Memory);
    let game = game();
    game.havok();
    let mut random = Random::new(1);
    let identity = [Vec3::X, Vec3::Y, Vec3::Z, Vec3::ZERO].map(Vector::from);
    for round in 0..500 {
        let start = point(&mut random, 10.0);
        let end = match round % 5 {
            0 => start,
            1 => start + Vec3::Z * random.between(-5.0, 5.0),
            _ => point(&mut random, 10.0),
        };
        let radius = random.between(0.1, 3.0);
        let (along, around) = (1 + random.below(4) as u16, 4 + 2 * random.below(10) as u16);
        let mut theirs = Geometry::new();
        // SAFETY: the signature of `createCapsuleGeometry`.
        unsafe {
            game.function::<Create>(CAPSULE)(
                &start.into(),
                &end.into(),
                radius,
                along.into(),
                around.into(),
                &raw const identity,
                theirs.address(),
            );
        }
        let (ours, theirs) = (Surface::of_capsule([start, end], radius, along, around), theirs.surface());
        assert_eq!(ours.triangles, theirs.triangles);
        assert_eq!(ours.points.len(), theirs.points.len());
        // The game estimates roots, sines and cosines.
        let off = ours.points.iter().zip(&theirs.points).map(|(a, b)| a.distance(*b)).fold(0.0, f32::max);
        assert!(off < 2e-4, "{off} of {start} {end} {radius} {along} {around}");
    }
}

#[test]
#[ignore = "needs the game"]
fn balls_have_the_same_corners() {
    const BALL: usize = 0x1_4182_fb50;
    let game = game();
    game.havok();
    let mut random = Random::new(2);
    for _ in 0..30 {
        let (center, radius, steps) = (point(&mut random, 5.0), random.between(0.1, 3.0), 4 + random.below(13) as u8);
        let mut theirs = Geometry::new();
        // SAFETY: the signature of `createSphere`.
        unsafe {
            let create: unsafe extern "win64" fn(*const Vector, f32, i32, *mut Memory, i32) = game.function(BALL);
            create(&center.into(), radius, steps.into(), theirs.address(), -1);
        }
        let (ours, theirs) = (Surface::of_ball(center, radius, steps), theirs.surface());
        assert!(!theirs.triangles.is_empty());
        assert!(apart(&ours, &theirs) < radius * 1e-3 && apart(&theirs, &ours) < radius * 1e-3);
        assert!((volume(&ours) / volume(&theirs) - 1.0).abs() < 1e-3);
    }
}

/// The surface that the game makes around some points.
fn around(game: &Game, points: &[Vec3], radius: f32, rounding: Rounding) -> Option<Surface> {
    const AROUND: usize = 0x1_417b_b1e0;
    type Create = unsafe extern "win64" fn(*mut i32, *const Vector, i32, f32, i32, *mut Memory, i32) -> *mut i32;
    let points: Vec<Vector> = points.iter().copied().map(Vector::from).collect();
    let mode = match rounding {
        Rounding::None => 0,
        Rounding::Sharp => 1,
        Rounding::Round => 2,
    };
    let (mut surface, mut result) = (Geometry::new(), 0);
    // SAFETY: the signature of `createConvexHullGeometry` for points, which gives back whether it worked.
    unsafe {
        let create: Create = game.function(AROUND);
        create(&raw mut result, points.as_ptr(), points.len() as i32, radius, mode, surface.address(), -1);
    }
    (result == 0).then(|| surface.surface())
}

#[test]
#[ignore = "needs the game"]
fn solids_have_the_same_form() {
    let game = game();
    game.havok();
    let mut random = Random::new(3);
    let mut kinds = [0; 4];
    for round in 0..140 {
        let count = 4 + random.below(12);
        let mut points: Vec<_> = (0..count).map(|_| point(&mut random, 2.0)).collect();
        // Some lie on a plane, on a line or at one place.
        let kind = [3, 3, 3, 2, 2, 1, 0][round % 7];
        let turn = Quat::from_euler(glam::EulerRot::XYZ, random.angle(), random.angle(), random.angle());
        let size = Vec3::from_array([0, 1, 2].map(|axis| if axis < kind { 1.0 } else { 0.0 }));
        let place = point(&mut random, 3.0);
        points.iter_mut().for_each(|point| *point = place + turn * (*point * size));
        let radius = random.between(0.05, 0.5);
        for rounding in [Rounding::None, Rounding::Sharp, Rounding::Round] {
            let ours = Surface::around(&points, radius, rounding);
            let theirs = around(&game, &points, radius, rounding).unwrap_or_default();
            let context = format!("{rounding:?} {radius} of {points:?}: {ours:?} {theirs:?}");
            let (our_volume, their_volume) = (volume(&ours), volume(&theirs));
            assert_eq!(ours.triangles.is_empty(), theirs.triangles.is_empty(), "{context}");
            let size = (kind as f32).max(1.0) * 4.0;
            assert!((our_volume - their_volume).abs() < size * 4e-2, "{our_volume} {their_volume} {context}");
            if !ours.triangles.is_empty() && !(rounding == Rounding::Sharp && kind < 2) {
                let off = outside(&theirs, &ours).max(outside(&ours, &theirs));
                assert!(off < 1e-2, "{off} {context}");
                kinds[kind] += 1;
            }
        }
    }
    assert!(kinds.iter().all(|&count| count >= 20), "{kinds:?}");
}

#[test]
#[ignore = "needs the game"]
fn shapes_of_the_game_have_the_same_form() {
    const DRAW: usize = 0x1_417b_ae20;
    const CREATE: usize = 0x1_4164_d170;
    const NEW_SETTINGS: usize = 0x1_4164_d0f0;
    /// Where a `hknpShape` has its radius.
    const RADIUS: usize = 0x14;
    type Draw = unsafe extern "win64" fn(*mut i32, *const c_void, i32, *mut Memory, i32) -> *mut i32;
    /// A `hkStridedVertices`.
    #[repr(C)]
    struct Points {
        first: *const Vector,
        count: i32,
        size_of_one: i32,
    }
    let game = game();
    game.havok();
    let mut random = Random::new(4);
    for _ in 0..100 {
        let count = 5 + random.below(10);
        let points: Vec<_> = (0..count).map(|_| point(&mut random, 2.0)).collect();
        let radius = random.between(0.02, 0.2);
        let theirs: Vec<Vector> = points.iter().copied().map(Vector::from).collect();
        let list =
            Points { first: theirs.as_ptr(), count: theirs.len() as i32, size_of_one: size_of::<Vector>() as i32 };
        let mut settings = Memory::new();
        // SAFETY: the signatures of the constructor of `hknpConvexShape::BuildConfig` and of `createFromVertices`.
        let shape = unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(NEW_SETTINGS)(&raw mut *settings);
            let create: unsafe extern "win64" fn(*const Points, f32, *const Memory) -> *const c_void =
                game.function(CREATE);
            create(&raw const list, radius, &raw const *settings)
        };
        let draw = |mode: i32| {
            let (mut surface, mut result) = (Geometry::new(), 0);
            // SAFETY: the signature of `createConvexHullGeometry` for a shape.
            unsafe { game.function::<Draw>(DRAW)(&raw mut result, shape, mode, surface.address(), -1) };
            assert_eq!(result, 0);
            surface.surface()
        };
        // The game leaves out corners that change little when it makes a shape, and gives small ones less of a radius. So we
        // go on from its own.
        let radius = get::<f32>(shape as usize, RADIUS);
        let solid = Polyhedron::around(&draw(0).points).unwrap().to_shape(radius);
        for (mode, rounding) in [Rounding::None, Rounding::Sharp, Rounding::Round].into_iter().enumerate() {
            let (ours, theirs) = (solid.surface(rounding), draw(mode as i32));
            let off = outside(&theirs, &ours).max(outside(&ours, &theirs));
            let volumes = volume(&ours) / volume(&theirs);
            // The game joins triangles to one side if they look almost the same way, and then cuts it into others.
            assert!(off < 6e-2, "{rounding:?}: {off}");
            assert!((volumes - 1.0).abs() < 1e-2, "{rounding:?}: {volumes}");
        }
    }
}

#[test]
#[ignore = "needs the game"]
fn near_points_become_the_same_one() {
    const WELD: usize = 0x1_4183_0140;
    let game = game();
    game.havok();
    let mut random = Random::new(5);
    let mut lost = 0;
    for _ in 0..500 {
        // On a grid that is as fine as the distance, so that many are near each other.
        let (count, distance) = (3 + random.below(60), random.between(0.05, 0.3));
        let points: Vec<_> = (0..count).map(|_| point(&mut random, 0.5)).collect();
        let triangles: Vec<_> = (0..random.below(50)).map(|_| [(); 3].map(|()| random.below(count))).collect();
        let (mut their_points, mut their_triangles): (Vec<Vector>, Vec<[u32; 4]>) = (
            points.iter().copied().map(Vector::from).collect(),
            triangles.iter().map(|&[a, b, c]| [a, b, c, 7]).collect(),
        );
        let mut theirs = Geometry::new();
        theirs.0.set(Geometry::POINTS, their_points.as_mut_ptr());
        theirs.0.set(Geometry::POINTS + 8, count);
        theirs.0.set(Geometry::POINTS + 12, count | 1 << 31);
        theirs.0.set(Geometry::TRIANGLES, their_triangles.as_mut_ptr());
        theirs.0.set(Geometry::TRIANGLES + 8, their_triangles.len() as u32);
        theirs.0.set(Geometry::TRIANGLES + 12, their_triangles.len() as u32 | 1 << 31);
        // SAFETY: the signature of `weldVertices`. The arrays say that Havok must not free them.
        unsafe { game.function::<unsafe extern "win64" fn(*mut Memory, f32)>(WELD)(theirs.address(), distance) };
        let mut ours = Surface { points, triangles };
        ours.weld(distance);
        assert_eq!(ours, theirs.surface());
        lost += count as usize - ours.points.len();
    }
    assert!(lost > 1000, "{lost}");
}

thread_local! {
    static LINES: RefCell<Vec<([Vec3; 2], u32)>> = RefCell::default();
}

/// Takes the place of `hkDebugDisplay::displayLine`.
unsafe extern "win64" fn take_line(_: usize, start: *const Vector, end: *const Vector, color: u32) {
    // SAFETY: the callers give two places.
    let ends = unsafe { [*start, *end] }.map(|end| end.0.truncate());
    LINES.with_borrow_mut(|lines| lines.push((ends, color)));
}

fn assert_same_lines(drawing: &Drawing) {
    let theirs = LINES.take();
    assert_eq!(drawing.lines.len(), theirs.len());
    for (line, (ends, color)) in drawing.lines.iter().zip(theirs) {
        assert_eq!(line.color.to_bits(), color);
        for (ours, theirs) in line.ends.iter().zip(ends) {
            // The game estimates roots, sines and cosines.
            assert!(ours.distance(theirs) < 2e-2, "{ours} {theirs}");
        }
    }
}

#[test]
#[ignore = "needs the game"]
fn bones_and_limits_have_the_same_lines() {
    const LINE: usize = 0x1_418e_7f10;
    const ARROW: usize = 0x1_418e_8340;
    const STAR: usize = 0x1_418e_8660;
    const TARGET: usize = 0x1_4200_b020;
    const AXIS: usize = 0x1_4200_b060;
    const LIMIT: usize = 0x1_4200_b1a0;
    /// A `hkQsTransformf`: a place, a rotation and a scale.
    type Place = [Vector; 3];
    let mut game = game();
    // SAFETY: what takes its place has the arguments of `displayLine`, without the last two.
    unsafe { game.replace(LINE, take_line as *const c_void) };
    let mut random = Random::new(6);
    for round in 0..1000 {
        let (place, way) = (point(&mut random, 100.0), point(&mut random, 20.0));
        let way = if round % 50 == 0 { way * 1e-6 } else { way };
        let reach = random.between(0.1, 20.0);
        let bytes = [(); 4].map(|()| random.below(256) as u8);
        let color = Color { opacity: f32::from(bytes[3]) / 255.0, ..Color::opaque([bytes[0], bytes[1], bytes[2]]) };
        let mut drawing = Drawing::default();
        drawing.arrow(place, way, color);
        drawing.star(place, reach, color);
        drawing.look_target(place);
        let number = color.to_bits();
        // SAFETY: the signatures of `displayArrow`, `displayStar` and `DrawDebugTargetLocation`. Only `displayLine` needs
        // an object for the first argument of the first two.
        unsafe {
            let arrow: unsafe extern "win64" fn(usize, *const Vector, *const Vector, u32, i32, i32) =
                game.function(ARROW);
            arrow(0, &place.into(), &way.into(), number, 0, 0);
            let star: unsafe extern "win64" fn(usize, *const Vector, f32, u32, i32, i32) = game.function(STAR);
            star(0, &place.into(), reach, number, 0, 0);
            game.function::<unsafe extern "win64" fn(*const Vector)>(TARGET)(&place.into());
        }
        assert_same_lines(&drawing);

        let rotation = |random: &mut Random| Quat::from_array([(); 4].map(|()| random.between(-1.0, 1.0))).normalize();
        let (character, bone) = (rotation(&mut random), rotation(&mut random));
        let one = Vector(Vec4::ONE);
        let model: Place = [place.into(), Vector(character.into()), one];
        let in_model: Place = [way.into(), Vector(bone.into()), one];
        let axis = point(&mut random, 1.0).normalize();
        let limit = axis.cross(point(&mut random, 1.0)).normalize();
        let angle = random.between(0.0, 1.5);
        let mut drawing = Drawing::default();
        let at = place + character * way;
        drawing.bone_axis(at, character * bone, axis, color);
        drawing.bone_limit(way, axis, limit, angle);
        // The game turns the limit twice by the rotation of the character, so that it is only right without one.
        let unturned: Place = [Vec3::ZERO.into(), Vector(Quat::IDENTITY.into()), one];
        // SAFETY: the signatures of `DrawDebugBoneAxis` and `DrawDebugBoneLimitCone`.
        unsafe {
            let draw: unsafe extern "win64" fn(*const Place, *const Place, *const Vector, u32) = game.function(AXIS);
            draw(&raw const model, &raw const in_model, &axis.into(), number);
            let draw: unsafe extern "win64" fn(*const Place, *const Place, *const Vector, *const Vector, f32) =
                game.function(LIMIT);
            draw(&raw const unturned, &raw const in_model, &axis.into(), &limit.into(), angle);
        }
        assert_same_lines(&drawing);
    }
}

#[test]
#[ignore = "needs the game"]
fn cloth_is_drawn_at_the_same_place() {
    const PLACE: usize = 0x1_41da_f340;
    let game = game();
    game.havok();
    let mut random = Random::new(7);
    for _ in 0..200 {
        let origin = point(&mut random, 1000.0);
        // A set of bones, with the place of the cloth in it.
        let mut set = [Vector(Vec4::ZERO); 0x18];
        set[0x17] = origin.into();
        let theirs = [Vector(Vec4::ZERO); 3];
        call!(PLACE, set.as_ptr(), theirs.as_ptr() => ());
        let theirs: [Vec4; 3] = get(theirs.as_ptr() as usize, 0);
        let ours = cloth_in_meters(origin);
        assert!(ours.translation.distance(theirs[0].truncate()) < 1e-5 && ours.rotation == Mat3::IDENTITY);
        assert_eq!(Quat::from_vec4(theirs[1]), Quat::IDENTITY);
        assert!((theirs[2] - ours.scale).abs().max_element() < 1e-7);
    }
}
