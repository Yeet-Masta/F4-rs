//! Questions to a [`World`] of bodies whose answers can be worked out by hand.

use std::{
    f32::consts::{FRAC_PI_2, PI},
    sync::Arc,
};

use f4_core::maths::Transform;
use f4_physics::{
    Body, Bounds, Filter, Hit, Layers, METER, Material, Motion, Near, Pose, Ray, Shape, Sought, Sweep, System, World,
    body::{Damping, Mass, TopSpeed},
    shape::{Heights, Mesh, Part, Triangle},
};
use glam::{Mat3, Quat, Vec2, Vec3};

fn body(shape: Shape, surfaces: &[u32]) -> Body {
    Body {
        shape: Arc::new(shape),
        materials: surfaces.iter().map(|&surface| Material { surface, ..Material::default() }).collect(),
        pose: Pose::default(),
        motion: Motion::Fixed,
        mass: Mass::default(),
        shape_mass: None,
        damping: Damping::default(),
        top_speed: TopSpeed::default(),
        filter: Filter::default(),
        is_trigger: false,
        reports_hits: false,
        starts_held: false,
    }
}

fn system(body: Body) -> System {
    System { bodies: vec![body], joints: Vec::new() }
}

fn at(place: Vec3) -> Transform {
    Transform { translation: place, ..Transform::IDENTITY }
}

fn world() -> World {
    World::new(Layers { collides: [u64::MAX; 64], triggers: 0 })
}

fn ball(radius: f32) -> Shape {
    Shape::Sphere { center: Vec3::ZERO, radius }
}

fn part(shape: Shape, place: Vec3, material: u16) -> Part {
    Part { shape: Arc::new(shape), place: at(place), material }
}

/// A square of two triangles at a height of 0, with a ball of radius 1 above it.
fn square() -> Shape {
    let corner = |x, y| Vec3::new(x, y, 0.0) * 10.0;
    Shape::Mesh(Mesh {
        points: vec![corner(-1.0, -1.0), corner(1.0, -1.0), corner(1.0, 1.0), corner(-1.0, 1.0)],
        triangles: vec![Triangle { corners: [0, 1, 2], material: 1 }, Triangle { corners: [0, 2, 3], material: 2 }],
        solids: vec![part(ball(1.0), Vec3::new(5.0, -2.0, 3.0), 3)],
        radius: 0.5,
        seams: None,
    })
}

fn ray(from: Vec3, to: Vec3) -> Ray {
    Ray { from, to, sought: Sought::default() }
}

/// What a hit says about the piece.
fn piece(hit: &Hit) -> (u32, Option<u32>, Option<u32>, Option<u32>) {
    (hit.surface, hit.part, hit.triangle, hit.solid)
}

#[test]
fn rays_name_the_piece_of_a_mesh() {
    let mut world = world();
    world.add(&system(body(square(), &[10, 11, 12, 13])), &at(Vec3::Z * 100.0));
    let down = |x: f32, y: f32| ray(Vec3::new(x, y, 110.0), Vec3::new(x, y, 90.0));
    let hit = world.ray(&down(5.0, -6.0)).unwrap();
    assert_eq!((hit.point, hit.normal, hit.distance), (Vec3::new(5.0, -6.0, 100.0), Vec3::Z, 10.0));
    assert_eq!(piece(&hit), (11, None, Some(0), None));
    assert_eq!(world.ray(&down(-5.0, 6.0)).as_ref().map(piece), Some((12, None, Some(1), None)));
    let hit = world.ray(&down(5.0, -2.0)).unwrap();
    assert_eq!((hit.point.z, piece(&hit)), (104.0, (13, None, None, Some(0))));
    // The ball and what is below it, the nearest first.
    let mut hits = Vec::new();
    world.ray_all(&down(5.0, -2.0), &mut hits);
    assert_eq!(hits.iter().map(|hit| hit.distance).collect::<Vec<_>>(), [6.0, 10.0]);
    assert_eq!(world.ray(&down(11.0, 0.0)), None);
}

/// Rays meet only the round part of a capsule, but all of one that is in a mesh. Other shapes meet all of both.
#[test]
fn rays_go_deeper_into_capsules_than_shapes_do() {
    let capsule = Shape::Capsule { ends: [Vec3::NEG_X * 50.0, Vec3::X * 50.0], radius: 100.0 };
    let mesh = Shape::Mesh(Mesh { solids: vec![part(capsule.clone(), Vec3::ZERO, 0)], ..Mesh::default() });
    let compound = Shape::Compound(vec![part(capsule.clone(), Vec3::ZERO, 0)]);
    for (shape, height) in [(capsule, 99.0), (compound, 99.0), (mesh, 100.0)] {
        let mut world = world();
        world.add(&system(body(shape, &[])), &Transform::IDENTITY);
        let hit = world.ray(&ray(Vec3::Z * 300.0, Vec3::ZERO)).unwrap();
        assert!((hit.point.z - height).abs() < 1e-3, "{hit:?}");
        let visitor = ball(10.0);
        let pose = Pose { position: Vec3::Z * 120.0, rotation: Quat::IDENTITY };
        let near = Near { shape: &visitor, pose, distance: 50.0, sought: Sought::default() };
        let mut hits = Vec::new();
        world.closest(&near, &mut hits);
        assert!((hits[0].distance - 10.0).abs() < 1e-3, "{hits:?}");
    }
}

#[test]
fn bodies_are_scaled_and_turned() {
    let mut world = world();
    let compound = Shape::Compound(vec![part(ball(1.0), Vec3::X * 4.0, 0), part(square(), Vec3::ZERO, 0)]);
    let place = Transform { rotation: Mat3::from_rotation_z(FRAC_PI_2), translation: Vec3::Z * 50.0, scale: 2.0 };
    let key = world.add(&system(body(compound, &[10, 11, 12, 13])), &place);
    // What was 4 to the east is 8 to the north now, and twice as large.
    let hit = world.ray(&ray(Vec3::new(0.0, 8.0, 60.0), Vec3::new(0.0, 8.0, 40.0))).unwrap();
    assert!((hit.distance - 8.0).abs() < 1e-5 && hit.normal.abs_diff_eq(Vec3::Z, 1e-5), "{hit:?}");
    assert_eq!(piece(&hit), (10, Some(0), None, None));
    let hit = world.ray(&ray(Vec3::new(4.0, 10.0, 60.0), Vec3::new(4.0, 10.0, 40.0))).unwrap();
    assert!((hit.distance - 2.0).abs() < 1e-5, "{hit:?}");
    assert_eq!(piece(&hit), (13, Some(1), None, Some(0)));
    // With its radius, the mesh reaches 1 beyond its triangles. Their boxes have a margin.
    let bounds = world.bounds(world.bodies(key)[0]).unwrap();
    assert!((bounds.min.x + 21.0).abs() < 0.1 && (bounds.max.z - 58.0).abs() < 0.1, "{bounds:?}");
}

#[test]
fn normals_turn_with_the_body() {
    let mut world = world();
    let place = Transform { rotation: Mat3::from_rotation_x(FRAC_PI_2), ..Transform::IDENTITY };
    world.add(&system(body(square(), &[])), &place);
    // What was up is south now.
    let hit = world.ray(&ray(Vec3::new(-5.0, -9.0, 2.0), Vec3::new(-5.0, 9.0, 2.0))).unwrap();
    assert!(hit.normal.abs_diff_eq(-Vec3::Y, 1e-5) && hit.point.y.abs() < 1e-5, "{hit:?}");
}

#[test]
fn triangles_know_that_they_are_met_from_behind() {
    let over = Mat3::from_rotation_x(PI);
    let compound = Shape::Compound(vec![part(ball(1.0), Vec3::X * 50.0, 0), part(square(), Vec3::ZERO, 0)]);
    let bodies = [(square(), Mat3::IDENTITY, true), (compound, over, false)];
    for (shape, rotation, has_front_above) in bodies {
        let mut world = world();
        world.add(&system(body(shape, &[])), &Transform { rotation, ..Transform::IDENTITY });
        // Both hits are on the same triangle, and their normals point to whoever asks.
        let [above, below] = [20.0, -20.0].map(|height| {
            let from = Vec3::new(3.0, 7.0, height);
            world.ray(&ray(from, from - Vec3::Z * 2.0 * height)).unwrap()
        });
        assert!(above.triangle.is_some() && above.triangle == below.triangle, "{above:?} {below:?}");
        assert!(above.normal.z > 0.0 && below.normal.z < 0.0, "{above:?} {below:?}");
        assert_eq!([&above, &below].map(|hit| world.is_back(hit)), [!has_front_above, has_front_above]);
    }
    // What is round has no back.
    let mut world = world();
    world.add(&system(body(ball(1.0), &[])), &Transform::IDENTITY);
    assert!(!world.is_back(&world.ray(&ray(Vec3::Z * -5.0, Vec3::Z * 5.0)).unwrap()));
}

#[test]
fn shapes_stop_where_they_touch() {
    let mut world = world();
    world.add(&system(body(square(), &[10, 11, 12, 13])), &Transform::IDENTITY);
    let shape = ball(2.0);
    let sweep = |from: Vec3, to: Vec3| Sweep {
        shape: &shape,
        from: Pose { position: from, rotation: Quat::IDENTITY },
        to,
        sought: Sought::default(),
    };
    let hit = world.sweep(&sweep(Vec3::new(-5.0, 5.0, 10.0), Vec3::new(-5.0, 5.0, -10.0))).unwrap();
    // The radii of both, and 1 mm more.
    assert!((hit.distance - (10.0 - 2.5 + 0.001 * METER)).abs() < 2e-3, "{hit:?}");
    assert!(hit.point.abs_diff_eq(Vec3::new(-5.0, 5.0, 0.5), 1e-4) && hit.normal.abs_diff_eq(Vec3::Z, 1e-4));
    assert_eq!(piece(&hit), (12, None, Some(1), None));
    // Beside the edge, a ray would miss.
    assert!(world.sweep(&sweep(Vec3::new(-12.0, 0.0, 10.0), Vec3::new(-12.0, 0.0, -10.0))).is_some());
    assert!(world.sweep(&sweep(Vec3::new(-12.6, 0.0, 10.0), Vec3::new(-12.6, 0.0, -10.0))).is_none());
    assert!(world.sweep(&sweep(Vec3::new(-5.0, 5.0, 10.0), Vec3::new(-5.0, 5.0, 3.0))).is_none());
    let mut hits = Vec::new();
    world.sweep_all(&sweep(Vec3::new(5.0, -2.0, 10.0), Vec3::new(5.0, -2.0, -10.0)), &mut hits);
    assert_eq!(hits.iter().map(piece).collect::<Vec<_>>(), [(13, None, None, Some(0)), (11, None, Some(0), None)]);
}

#[test]
fn what_is_near_has_a_distance() {
    let mut world = world();
    world.add(&system(body(square(), &[10, 11, 12, 13])), &Transform::IDENTITY);
    let shape = Shape::block(Vec3::ONE);
    let near = |position: Vec3, distance: f32| {
        let pose = Pose { position, rotation: Quat::IDENTITY };
        let mut hits = Vec::new();
        world.closest(&Near { shape: &shape, pose, distance, sought: Sought::default() }, &mut hits);
        hits
    };
    let [ball, triangle] = near(Vec3::new(5.0, -2.0, 7.0), 6.0)[..] else { panic!("the ball and one triangle") };
    assert_eq!((piece(&ball), piece(&triangle)), ((13, None, None, Some(0)), (11, None, Some(0), None)));
    assert!((ball.distance - 2.0).abs() < 1e-5 && (triangle.distance - 5.5).abs() < 1e-5, "{ball:?}, {triangle:?}");
    assert!(ball.point.abs_diff_eq(Vec3::new(5.0, -2.0, 4.0), 1e-4) && ball.normal.abs_diff_eq(Vec3::Z, 1e-4));
    assert_eq!(near(Vec3::new(5.0, -2.0, 7.0), 1.9), []);
    // It reaches 0.4 into the triangle and its radius.
    let inside = near(Vec3::new(-5.0, 5.0, 1.1), 0.0);
    assert!((inside[0].distance + 0.4).abs() < 1e-5 && inside[0].normal.abs_diff_eq(Vec3::Z, 1e-5), "{inside:?}");
}

#[test]
fn questions_see_only_what_they_ask_for() {
    let mut world = world();
    let filter = |layer, group| Filter { layer, group, ..Filter::default() };
    let wall = |layer, group| Body { filter: filter(layer, group), ..body(ball(1.0), &[layer.into()]) };
    for (place, layer, group) in [(1.0, 4, 1), (2.0, 5, 1), (3.0, 5, 2)] {
        world.add(&system(wall(layer, group)), &at(Vec3::X * place * 10.0));
    }
    let surfaces = |sought: Sought| {
        let mut hits = Vec::new();
        world.ray_all(&Ray { from: Vec3::ZERO, to: Vec3::X * 50.0, sought }, &mut hits);
        hits.iter().map(|hit| (hit.surface, hit.distance)).collect::<Vec<_>>()
    };
    assert_eq!(surfaces(Sought::default()), [(4, 9.0), (5, 19.0), (5, 29.0)]);
    // Those of the same group are left out.
    assert_eq!(surfaces(Sought { filter: filter(1, 2), layers: None }), [(4, 9.0), (5, 19.0)]);
    assert_eq!(surfaces(Sought { filter: filter(1, 9), layers: Some(1 << 5) }), [(5, 19.0), (5, 29.0)]);
    let mut bodies = Vec::new();
    let all = Bounds { min: Vec3::splat(-5.0), max: Vec3::new(25.0, 5.0, 5.0) };
    world.bodies_in(all, Sought { filter: filter(1, 9), layers: Some(1 << 5) }, &mut bodies);
    assert_eq!(bodies.len(), 1);
}

/// Only in this layer do triangles have a filter of their own.
#[test]
fn triangles_of_characters_have_filters() {
    let found = |layer| {
        let mut world = world();
        let other = Filter { layer: 7, group: 1, ..Filter::default() };
        let mut body = Body { filter: Filter { layer, group: 1, ..Filter::default() }, ..body(square(), &[0, 1, 2]) };
        body.materials[2].filter = Some(other);
        world.add(&system(body), &Transform::IDENTITY);
        let sought = Sought { filter: Filter { group: 2, ..Filter::default() }, layers: Some(1 << layer) };
        let down = |x: f32, y: f32| Ray { from: Vec3::new(x, y, 1.0), to: Vec3::new(x, y, -1.0), sought };
        [down(5.0, -6.0), down(-5.0, 6.0)].map(|ray| world.ray(&ray).is_some())
    };
    assert_eq!(found(Layers::CHARACTER), [true, false]);
    assert_eq!(found(1), [true, true]);
}

#[test]
fn bodies_come_move_and_go() {
    let mut world = world();
    let down = ray(Vec3::Z * 10.0, Vec3::Z * -10.0);
    let key = world.add(&system(body(ball(1.0), &[])), &Transform { scale: 2.0, ..Transform::IDENTITY });
    let hit = world.ray(&down).unwrap();
    let body = world.bodies(key)[0];
    assert_eq!((hit.body, hit.distance, hit.surface), (body, 8.0, 0));
    world.put(body, Pose { position: Vec3::Z * -5.0, rotation: Quat::IDENTITY });
    assert_eq!(world.ray(&down).map(|hit| hit.distance), Some(13.0));
    world.remove(key);
    assert_eq!((world.ray(&down), world.bounds(body), world.bodies(key).len()), (None, None, 0));
    world.put(body, Pose::default());
    assert_eq!(world.ray(&down), None);
}

#[test]
fn empty_shapes_are_never_found() {
    let mut world = world();
    for shape in [Shape::Compound(Vec::new()), Shape::Mesh(Mesh::default())] {
        world.add(&system(body(shape, &[])), &at(Vec3::ONE));
    }
    assert_eq!(world.ray(&ray(Vec3::ZERO, Vec3::splat(2.0))), None);
    assert_eq!(world.ray(&ray(Vec3::ONE, Vec3::ONE)), None);
}

/// Ground of two squares from west to east and one from south to north, 10 wide and 20 deep. Only its north-eastern
/// corner is not at 0, but 8 high.
fn hill() -> Shape {
    Shape::Heights(Heights {
        width: 3,
        spacing: Vec2::new(10.0, 20.0),
        heights: vec![0.0, 0.0, 0.0, 0.0, 0.0, 8.0],
        materials: vec![1],
    })
}

#[test]
fn rays_meet_both_sides_of_ground() {
    let mut world = world();
    world.add(&system(body(hill(), &[20, 21])), &at(Vec3::new(100.0, 0.0, 50.0)));
    let down = |x: f32, y: f32| ray(Vec3::new(100.0 + x, y, 90.0), Vec3::new(100.0 + x, y, 10.0));
    // North-west and south-east of the line between the south-western and the north-eastern corner.
    for (x, y, height, triangle, surface) in [
        (1.0, 18.0, 0.0, 0, 21),
        (9.0, 2.0, 0.0, 1, 21),
        // The second square has no material of its own. Its halves go up to the corner that is 8 high.
        (11.0, 18.0, 0.8, 2, 20),
        (19.0, 10.0, 4.0, 3, 20),
    ] {
        let hit = world.ray(&down(x, y)).unwrap();
        assert_eq!(piece(&hit), (surface, None, Some(triangle), None), "{x} {y}");
        assert!((hit.point.z - 50.0 - height).abs() < 1e-3, "{x} {y}: {hit:?}");
    }
    let Ray { from, to, .. } = down(1.0, 18.0);
    assert_eq!(world.ray(&ray(to, from)).unwrap().normal, -Vec3::Z);
    for (x, y) in [(-1.0, 1.0), (21.0, 1.0), (1.0, -1.0), (1.0, 21.0)] {
        assert_eq!(world.ray(&down(x, y)), None, "{x} {y} is beside it");
    }
}

#[test]
fn things_stop_on_ground_and_are_near_it() {
    let mut world = world();
    world.add(&system(body(hill(), &[20, 21])), &Transform::IDENTITY);
    let shape = ball(2.0);
    let from = Pose { position: Vec3::new(5.0, 16.0, 12.0), rotation: Quat::IDENTITY };
    let sweep = Sweep { shape: &shape, from, to: Vec3::new(5.0, 16.0, 0.0), sought: Sought::default() };
    let hit = world.sweep(&sweep).unwrap();
    // It goes 1 mm into the ground.
    assert!((hit.distance - 10.0 - 1e-3 * METER).abs() < 1e-3 && hit.normal.abs_diff_eq(Vec3::Z, 1e-4), "{hit:?}");
    let mut hits = Vec::new();
    world.closest(&Near { shape: &shape, pose: from, distance: 10.1, sought: Sought::default() }, &mut hits);
    assert!((hits[0].distance - 10.0).abs() < 1e-4 && hits[0].triangle == Some(0), "{hits:?}");
    // Ground can ask as well: it is taken apart into its triangles.
    let mut others = self::world();
    others.add(&system(body(ball(2.0), &[])), &at(from.position));
    hits.clear();
    let ground = hill();
    others
        .closest(&Near { shape: &ground, pose: Pose::default(), distance: 10.1, sought: Sought::default() }, &mut hits);
    assert!((hits[0].distance - 10.0).abs() < 1e-4, "{hits:?}");
}

#[test]
fn ground_without_squares_is_never_found() {
    for (width, count) in [(0, 0), (0, 5), (1, 5), (5, 5), (7, 5), (3, 5)] {
        let heights = Heights { width, spacing: Vec2::ONE, heights: vec![1.0; count], materials: Vec::new() };
        let mut world = world();
        world.add(&system(body(Shape::Heights(heights), &[])), &Transform::IDENTITY);
        assert_eq!(world.ray(&ray(Vec3::new(0.5, 0.2, 9.0), Vec3::new(0.5, 0.2, -9.0))), None, "{width} {count}");
    }
}
