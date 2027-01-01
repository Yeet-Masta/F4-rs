//! Rays against the owner's shapes, which the game itself has loaded.

use std::collections::BTreeMap;

use f4_core::{maths::Transform, random::Random};
use f4_formats::{
    archive::Archive,
    nif::{
        Nif,
        shape::{TriShape, VertexPart},
    },
};
use f4_oracle::{
    data,
    game::game,
    havok::{Hit, Kind, Triangle},
};
use f4_scene::mesh;
use glam::Vec3;

use super::{any_rotation, any_vector, at, collision_data, mesh};

/// The ends of a ray from outside through a random point of the box around `corners`.
fn any_ray(random: &mut Random, corners: impl Iterator<Item = Vec3>) -> (Vec3, Vec3) {
    let (low, high) =
        corners.fold((Vec3::INFINITY, Vec3::NEG_INFINITY), |(low, high), corner| (low.min(corner), high.max(corner)));
    let target = (low + high) / 2.0 + any_vector(random) * (high - low) / 2.0;
    let reach = (high - low).length() + 0.1;
    let way = any_vector(random).normalize() * reach;
    (target + way, target - way)
}

/// How far along a ray it first meets one of these triangles, from 0 to 1. They have two sides.
fn first_meeting(triangles: &[[Vec3; 3]], from: Vec3, to: Vec3) -> Option<f64> {
    let (start, way) = (from.as_dvec3(), (to - from).as_dvec3());
    let meeting = |corners: &[Vec3; 3]| {
        let [a, b, c] = corners.map(Vec3::as_dvec3);
        let (side, other_side) = (b - a, c - a);
        let normal = side.cross(other_side);
        let fraction = (a - start).dot(normal) / way.dot(normal);
        let point = start + way * fraction - a;
        let u = point.cross(other_side).dot(normal) / normal.length_squared();
        let v = side.cross(point).dot(normal) / normal.length_squared();
        // Without a surface, or along it, these are no numbers, and no range has them.
        ((0.0..=1.0).contains(&fraction) && u >= 0.0 && v >= 0.0 && u + v <= 1.0).then_some(fraction)
    };
    triangles.iter().filter_map(meeting).min_by(f64::total_cmp)
}

/// How far behind the surface at `expected` a ray hits, measured straight from the surface: along a ray that only just
/// touches it, the smallest difference is far.
fn behind(hit: &Hit, expected: f64, from: Vec3, to: Vec3) -> f64 {
    (f64::from(hit.fraction) - expected) * f64::from(hit.normal.dot(from - to).abs())
}

/// How far a point is from the plane of a triangle, and how far beyond its sides.
fn distance(triangle: &Triangle, point: Vec3) -> (f64, f64) {
    let [a, b, c] = triangle.corners.map(Vec3::as_dvec3);
    let point = point.as_dvec3();
    let normal = (b - a).cross(c - a).normalize();
    let beyond = |(from, to): (glam::DVec3, glam::DVec3)| (point - from).dot((to - from).cross(normal).normalize());
    ((point - a).dot(normal).abs(), [(a, b), (b, c), (c, a)].map(beyond).into_iter().fold(0.0, f64::max))
}

/// A number with 16 bits. Meshes have no numbers that are not finite.
fn from_half(bits: u16) -> f32 {
    let fraction = f32::from(bits & 0x3ff) / 1024.0;
    let size = match bits >> 10 & 0x1f {
        0 => fraction * 2f32.powi(-14),
        exponent => (1.0 + fraction) * 2f32.powi(i32::from(exponent) - 15),
    };
    if bits >> 15 == 0 { size } else { -size }
}

/// The corners of a visible shape.
fn corners(shape: &TriShape) -> Vec<Vec3> {
    let layout = shape.geometry.layout;
    let position = layout.offset(VertexPart::Position).expect("vertices have positions");
    let corner = |vertex: &[u8]| {
        let vertex = &vertex[position..];
        Vec3::from_array(std::array::from_fn(|axis| {
            if layout.has_full_precision() {
                f32::from_le_bytes(vertex.as_chunks().0[axis])
            } else {
                from_half(u16::from_le_bytes(vertex.as_chunks().0[axis]))
            }
        }))
    };
    shape.vertices.chunks(layout.size()).map(corner).collect()
}

/// The triangles that one sees of a mesh, in the units of the game.
fn visible_triangles(mesh: &Nif) -> Vec<[Vec3; 3]> {
    let mut triangles = Vec::new();
    for part in mesh::parts(mesh) {
        let place = part.place.in_mesh();
        let corners = corners(part.shape);
        triangles
            .extend(part.shape.triangles.iter().map(|ends| ends.map(|end| place.point(corners[usize::from(end)]))));
    }
    triangles
}

/// The meshes here collide where one sees them, so this needs nothing of Havok to know where the triangles are.
#[test]
#[ignore = "needs the game's executable and files"]
fn rays_hit_what_one_sees() {
    const MESHES: [(&str, Kind); 5] = [
        (r"Meshes\Architecture\Buildings\Hightech\Skin\HitExtAWallInTallLong01.nif", Kind::Mesh),
        (r"Meshes\Architecture\Buildings\Hightech\Roof\HitExtRoofFloorAMid01.nif", Kind::Mesh),
        (r"Meshes\Architecture\Buildings\Hightech\Skin\HitExtACornerATall01.nif", Kind::Mesh),
        (r"Meshes\Architecture\Roof\RoofCorOut01.nif", Kind::Mesh),
        (r"Meshes\Architecture\Airport\BOSLPParts\BOSLPLeftArmPart07.nif", Kind::Polytope),
    ];
    /// In metres. The collision is stored with fewer bits than the picture, and a radius is added to the arm.
    const TOLERANCE: f64 = 2e-3;

    let game = game();
    let havok = game.havok();
    let mut random = Random::new(3);
    for (path, kind) in MESHES {
        let mesh = mesh(path);
        let visible: Vec<_> =
            visible_triangles(&mesh).into_iter().map(|corners| corners.map(|corner| corner * havok.scale())).collect();
        let shapes: Vec<_> =
            collision_data(&mesh).flat_map(|data| havok.load_collision(data).shapes()).flatten().collect();
        let [shape] = shapes[..] else { panic!("{path} has {} shapes", shapes.len()) };
        assert_eq!(shape.kind(), kind, "{path}");
        let [mut hits, mut differences] = [0; 2];
        for _ in 0..2000 {
            let (from, to) = any_ray(&mut random, visible.iter().flatten().copied());
            let expected = first_meeting(&visible, from, to);
            let hit = shape.cast_ray(from, to);
            hits += u32::from(hit.is_some());
            differences += u32::from(match (expected, hit) {
                (None, None) => false,
                (Some(expected), Some(hit)) => behind(&hit, expected, from, to).abs() > TOLERANCE,
                _ => true,
            });
        }
        assert!(hits > 100, "only {hits} rays hit {path}");
        // Rays that only just pass an edge.
        assert!(differences <= 10, "{differences} of {hits} rays differ for {path}");
    }
}

/// What the rays of a test did with shapes of a kind.
#[derive(Clone, Copy, Debug, Default)]
struct Found {
    shapes: u32,
    hits: u32,
    /// Rays that missed a triangle, or hit beyond its edges.
    differences: u32,
}

/// How far a shape of a kind may be from its triangles in metres, and how many of its hits there are for each ray that may
/// do something else.
fn allowed(kind: Kind) -> (f64, u32) {
    match kind {
        // Rays hit a triangle a little beyond its edges, so that none slips through between two.
        Kind::Convex | Kind::Polytope | Kind::Triangle | Kind::Mesh => (1e-3, 500),
        // Flat triangles are only near a round surface.
        Kind::Ball | Kind::Capsule => (0.05, 500),
        // Some parts are round. And Havok moves the sides of a part out by its radius, which makes long spikes of sharp
        // edges. Rays do not hit those outside of the box that it has stored for the part, but the triangles have them.
        Kind::MixedMesh | Kind::FixedParts | Kind::MovingParts | Kind::Scaled => (0.05, 20),
    }
}

/// Every kind of shape, against the triangles that the game makes of it.
#[test]
#[ignore = "needs the game's executable and files"]
fn rays_hit_the_triangles_of_shapes() {
    /// One of so many meshes is used. Then it goes on with others until enough rays have hit.
    const EVERY: usize = 101;
    /// Only these, so that the sample is the same whatever else is installed.
    const ARCHIVES: [&str; 2] = ["Fallout4 - Meshes.ba2", "Fallout4 - MeshesExtra.ba2"];
    /// The kinds that must be in the sample. More than `ENOUGH` rays have to hit each.
    const WANTED: [Kind; 4] = [Kind::Polytope, Kind::Capsule, Kind::Mesh, Kind::MovingParts];
    const ENOUGH: u32 = 50;

    let game = game();
    let havok = game.havok();
    let mut random = Random::new(4);
    let mut found = BTreeMap::<Kind, Found>::new();
    let has_enough =
        |found: &BTreeMap<Kind, Found>, kind: &Kind| found.get(kind).is_some_and(|found| found.hits > ENOUGH);
    let archives = ARCHIVES.map(|name| Archive::open(data::folder().join(name)).unwrap());
    let entries = archives.iter().flat_map(|archive| archive.entries().iter().map(move |entry| (archive, entry)));
    let meshes: Vec<_> =
        entries.filter(|(_, entry)| data::path_of(entry).to_ascii_lowercase().ends_with(".nif")).collect();
    let sample = (0..EVERY).flat_map(|first| meshes.iter().skip(first).step_by(EVERY));
    for (number, &(archive, entry)) in sample.enumerate() {
        if number >= meshes.len().div_ceil(EVERY) && WANTED.iter().all(|kind| has_enough(&found, kind)) {
            break;
        }
        let path = data::path_of(entry);
        let mesh = Nif::read(&archive.read(entry).unwrap());
        // Some are of newer versions, which the game does not read either.
        let Ok(mesh) = mesh else { continue };
        let shapes = collision_data(&mesh).flat_map(|data| havok.load_collision(data).shapes()).flatten();
        for shape in shapes {
            let kind = shape.kind();
            let triangles = shape.triangles();
            let corners: Vec<_> = triangles.iter().map(|triangle| triangle.corners).collect();
            let found = found.entry(kind).or_default();
            found.shapes += 1;
            let (tolerance, _) = allowed(kind);
            for _ in 0..20 {
                let (from, to) = any_ray(&mut random, corners.iter().flatten().copied());
                let expected = first_meeting(&corners, from, to);
                let Some(hit) = shape.cast_ray(from, to) else {
                    found.differences += u32::from(expected.is_some());
                    continue;
                };
                found.hits += 1;
                let Hit { fraction, position, key, .. } = hit;
                assert!(position.abs_diff_eq(from.lerp(to, fraction), 1e-3), "{path}: {position} is not on the ray");
                // Only these meshes say which of their triangles it is.
                let is_hit = |triangle: &&Triangle| kind != Kind::Mesh || triangle.key == key;
                let (off, beyond) = triangles
                    .iter()
                    .filter(is_hit)
                    .map(|triangle| distance(triangle, position))
                    .min_by(|one, other| (one.0 + one.1).total_cmp(&(other.0 + other.1)))
                    .unwrap_or_else(|| panic!("{path}: no triangle has the key {key:#x}"));
                let is_late = expected.is_some_and(|expected| behind(&hit, expected, from, to) > tolerance);
                found.differences += u32::from(is_late || off > tolerance || beyond > 1e-3);
            }
        }
    }
    println!("{found:#?}");
    for kind in WANTED {
        assert!(has_enough(&found, &kind), "too few rays hit a {kind:?}: {found:?}");
    }
    for (kind, Found { hits, differences, .. }) in found {
        assert!(differences * allowed(kind).1 <= hits, "{differences} of {hits} rays differ for {kind:?}");
    }
}

#[test]
#[ignore = "needs the game's executable and files"]
fn rays_in_a_world_hit_where_the_shape_is() {
    let game = game();
    let havok = game.havok();
    let mut random = Random::new(5);
    let mesh = mesh(r"Meshes\Architecture\Roof\RoofCorOut01.nif");
    let collision = havok.load_collision(collision_data(&mesh).next().expect("the roof has a collision"));
    let shape = collision.shapes()[0].expect("its body has a shape");
    let corners: Vec<_> = shape.triangles().iter().flat_map(|triangle| triangle.corners).collect();
    for _ in 0..20 {
        let rotation = any_rotation(&mut random);
        let place = Transform { rotation, translation: any_vector(&mut random) * 50.0, scale: 1.0 };
        let mut world = havok.world();
        let [body] = world.add_collision(collision, &place)[..] else { panic!("the roof has one body") };
        assert!(world.motion(body).place.rotation.abs_diff_eq(place.rotation, 1e-4), "the body is not in its place");
        let mut hits = 0;
        for _ in 0..100 {
            let (from, to) = any_ray(&mut random, corners.iter().copied());
            let alone = shape.cast_ray(from, to);
            let in_world = world.cast_ray(place.point(from), place.point(to));
            assert_eq!(alone.is_some(), in_world.is_some(), "from {from} to {to}");
            if let (Some(alone), Some(in_world)) = (alone, in_world) {
                hits += 1;
                assert!((alone.fraction - in_world.fraction).abs() < 1e-3, "{alone:?} and {in_world:?}");
                assert!(place.point(alone.position).abs_diff_eq(in_world.position, 1e-3), "{alone:?} and {in_world:?}");
                assert!(
                    (place.rotation * alone.normal).abs_diff_eq(in_world.normal, 1e-3),
                    "{alone:?} and {in_world:?}"
                );
            }
        }
        assert!(hits > 10, "only {hits} of 100 rays hit");
        assert!(world.cast_ray(at(0.0, 0.0, 500.0).translation, at(0.0, 0.0, 400.0).translation).is_none());
    }
}

#[test]
#[ignore = "needs the game's executable"]
#[should_panic(expected = "the game cannot load the collision")]
fn other_data_is_no_collision() {
    game().havok().load_collision(b"this is not a file of Havok, but it is long enough to be one of 64 bytes");
}
