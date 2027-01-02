//! What debris has to do, whatever its solver is like.

use std::sync::Arc;

use f4_core::{maths::Plane, random::Random};
use glam::{Quat, Vec3};

use super::{Form, Grains, Obstacle, ObstacleId, PieceKey, Push, Rules, Solver, State, Surface};
use crate::{
    METER,
    body::{Pose, Velocity},
    shape::Bounds,
};

/// What the game asks for.
const RULES: Rules = Rules {
    gravity: Vec3::new(0.0, 0.0, -9.81 * METER),
    radius: 0.025 * METER,
    friction: [0.6; 2],
    friction_between: 0.3,
    bounce: 0.25,
    damping: 0.5,
    top_speed: 50.0 * METER,
    rest_speed: 0.015 * METER,
};
const FRAME: f32 = 1.0 / 60.0;

fn at(x: f32, y: f32, z: f32) -> Pose {
    Pose { position: Vec3::new(x, y, z), rotation: Quat::IDENTITY }
}

fn still() -> Velocity {
    Velocity::default()
}

fn speed(x: f32, y: f32, z: f32) -> Velocity {
    Velocity { linear: Vec3::new(x, y, z), angular: Vec3::new(3.0, -5.0, 2.0) }
}

/// A block of balls that are as far apart as the game wants them.
fn block(x: u8, y: u8, z: u8) -> Arc<Grains> {
    let place = |index: u8| f32::from(index) * 0.75 * 0.05 * METER;
    let places = (0..x).flat_map(|x| (0..y).flat_map(move |y| (0..z).map(move |z| (x, y, z))));
    let places: Vec<_> = places.map(|(x, y, z)| Vec3::new(place(x), place(y), place(z))).collect();
    Arc::new(Grains::new(&places, RULES.radius).unwrap())
}

/// A square of two triangles around a place, which faces a direction.
fn sheet(thing: u64, pose: Pose, half: f32) -> Obstacle {
    let points = vec![[-half, -half], [half, -half], [half, half], [-half, half]];
    let points: Vec<_> = points.into_iter().map(|[x, y]| Vec3::new(x, y, 0.0)).collect();
    let bounds = Bounds::around(points.iter().map(|&point| pose.position + pose.rotation * point));
    let surface = Arc::new(Surface::new(points, [[0, 1, 2], [0, 2, 3]]));
    Obstacle {
        id: ObstacleId { thing, part: 0 },
        form: Form::Surface { surface, scale: 1.0 },
        pose,
        last_pose: pose,
        bounds,
    }
}

fn floor() -> Obstacle {
    sheet(1, at(0.0, 0.0, 0.0), 1000.0)
}

fn solid(thing: u64, pose: Pose, half: Vec3) -> Obstacle {
    let axes = [Vec3::X, Vec3::Y, Vec3::Z];
    let sides =
        axes.iter().flat_map(|&axis| [axis, -axis]).map(|normal| Plane { normal, distance: half.dot(normal.abs()) });
    let corners = Bounds { min: -half, max: half }.corners().map(|corner| pose.position + pose.rotation * corner);
    Obstacle {
        id: ObstacleId { thing, part: 0 },
        form: Form::Solid(sides.collect()),
        pose,
        last_pose: pose,
        bounds: Bounds::around(corners),
    }
}

/// The places of the balls of a piece in the world.
fn balls(solver: &Solver, key: PieceKey) -> Vec<Vec3> {
    let piece = &solver.pieces[solver.find(key).unwrap()];
    let pose = solver.state(key).unwrap().pose;
    piece.grains.points.iter().map(|&point| pose.position + pose.rotation * (piece.grains.center() + point)).collect()
}

fn run(solver: &mut Solver, seconds: f32, obstacles: &[Obstacle]) {
    for _ in 0..(seconds / FRAME).round() as u32 {
        solver.step(FRAME, obstacles, &[]);
    }
}

/// The energy of everything, for a ball of weight 1.
fn energy(solver: &Solver) -> f64 {
    let of = |piece: &super::Piece| {
        let height = f64::from(piece.state().pose.position.z + (piece.state().pose.rotation * piece.grains.center()).z);
        f64::from(piece.energy()) - f64::from(piece.mass()) * f64::from(RULES.gravity.z) * height
    };
    solver.pieces.iter().map(of).sum()
}

#[test]
fn what_falls_freely_is_as_fast_as_it_should_be() {
    let mut solver = Solver::new(Rules { damping: 0.0, ..RULES });
    let key = solver.add(&block(2, 2, 2), at(0.0, 0.0, 0.0), speed(100.0, 0.0, 0.0));
    run(&mut solver, 1.0, &[]);
    let state = solver.state(key).unwrap();
    let fallen = -0.5 * 9.81 * METER;
    assert!((state.pose.position.z - fallen).abs() < 0.02 * fallen.abs(), "{state:?}");
    assert!((state.velocity.linear.z - 2.0 * fallen).abs() < 1.0 && (state.pose.position.x - 100.0).abs() < 2.0);
}

#[test]
fn pieces_come_to_rest_on_all_kinds_of_ground() {
    let ball = |radius: f32| Obstacle {
        id: ObstacleId::default(),
        form: Form::Ball { radius },
        pose: at(0.0, 0.0, -radius),
        last_pose: at(0.0, 0.0, -radius),
        bounds: Bounds::around([Vec3::new(0.0, 0.0, -radius)]).grown(radius),
    };
    let capsule = Obstacle { form: Form::Capsule { half_length: 500.0, radius: 9000.0 }, ..ball(9000.0) };
    let grounds = [floor(), solid(1, at(0.0, 0.0, -5.0), Vec3::new(900.0, 900.0, 5.0)), ball(9000.0), capsule];
    for ground in grounds {
        for form in [block(1, 1, 1), block(4, 1, 1), block(4, 4, 1), block(3, 3, 3)] {
            let mut solver = Solver::new(RULES);
            let key = solver.add(&form, at(1.0, 2.0, 60.0), speed(50.0, 20.0, 0.0));
            run(&mut solver, 6.0, std::slice::from_ref(&ground));
            let state = solver.state(key).unwrap();
            assert!(!state.is_awake, "{} balls on {:?}: {state:?}", form.count(), ground.form);
            let lowest = balls(&solver, key).iter().map(|ball| ball.z).fold(f32::INFINITY, f32::min);
            assert!((-0.6..0.5).contains(&(lowest - RULES.radius)), "{lowest} on {:?}", ground.form);
        }
    }
}

#[test]
fn nothing_gets_through_thin_walls() {
    let mut random = Random::new(5);
    let wall = Pose { position: Vec3::ZERO, rotation: Quat::from_rotation_y(1.2) };
    let walls = [sheet(1, wall, 2000.0), solid(1, wall, Vec3::new(2000.0, 2000.0, 0.05))];
    for wall in walls {
        let normal = wall.pose.rotation * Vec3::Z;
        for form in [block(1, 1, 1), block(5, 1, 1), block(4, 3, 1), block(3, 3, 3)] {
            let mut solver = Solver::new(RULES);
            let keys: Vec<_> = (0..60)
                .map(|_| {
                    let side = if random.below(2) == 0 { 1.0 } else { -1.0 };
                    let along = Vec3::new(random.between(-300.0, 300.0), random.between(-300.0, 300.0), 0.0);
                    let position = wall.pose.rotation * (along + Vec3::Z * side * random.between(8.0, 90.0));
                    let linear = -normal * side * random.between(100.0, 3490.0) + along;
                    let angular = Vec3::splat(random.between(-60.0, 60.0));
                    (side, solver.add(&form, Pose { position, rotation: Quat::IDENTITY }, Velocity { linear, angular }))
                })
                .collect();
            for frame in 0..60 {
                // Also in frames that take long.
                solver.step(if frame % 7 == 0 { 1.0 / 24.0 } else { FRAME }, std::slice::from_ref(&wall), &[]);
                for (side, key) in &keys {
                    let heights = balls(&solver, *key).into_iter().map(|ball| side * normal.dot(ball));
                    let lowest = heights.fold(f32::INFINITY, f32::min);
                    // At the highest speed, an edge can dip into it for a moment.
                    let limit = if frame < 50 { -0.3 * RULES.radius } else { 0.0 };
                    assert!(lowest > limit, "{lowest} in frame {frame}, {} balls", form.count());
                }
            }
        }
    }
}

/// A floor with walls around a square.
fn bin(half: f32) -> [Obstacle; 5] {
    let wall = |thing: u64, x: f32, y: f32| {
        let thick = |way: f32| if way == 0.0 { half + 10.0 } else { 5.0 };
        solid(thing, at(x * (half + 5.0), y * (half + 5.0), 0.0), Vec3::new(thick(x), thick(y), 2000.0))
    };
    [floor(), wall(2, 1.0, 0.0), wall(3, -1.0, 0.0), wall(4, 0.0, 1.0), wall(5, 0.0, -1.0)]
}

/// Throws many pieces into a bin, and returns the energy after each step.
fn pile(solver: &mut Solver, count: u32, seed: u32) -> Vec<f64> {
    let mut random = Random::new(seed);
    let forms = [block(2, 2, 1), block(4, 1, 1), block(2, 2, 2), block(3, 2, 1)];
    for index in 0..count {
        let height = 20.0 + 6.0 * index as f32;
        let pose = at(random.between(-9.0, 9.0), random.between(-9.0, 9.0), height);
        solver.add(&forms[index as usize % forms.len()], pose, speed(0.0, 0.0, -50.0));
    }
    let ground = bin(15.0);
    (0..900)
        .map(|_| {
            solver.step(FRAME, &ground, &[]);
            energy(solver)
        })
        .collect()
}

#[test]
fn piles_come_to_rest_without_gaining_energy() {
    for seed in 1..4 {
        let mut solver = Solver::new(RULES);
        let energies = pile(&mut solver, 80, seed);
        for (step, pair) in energies.windows(2).enumerate() {
            assert!(pair[1] <= pair[0] + 1e-3 * pair[0].abs(), "step {step}: {} after {}", pair[1], pair[0]);
        }
        assert_eq!(solver.moving_balls(), 0, "after 15 seconds");
        // They lie on each other and not in each other.
        let all: Vec<Vec<Vec3>> = solver.pieces.iter().map(|piece| balls(&solver, piece.key)).collect();
        let mut deepest = 0.0_f32;
        for (index, one) in all.iter().enumerate() {
            for other in &all[index + 1..] {
                for ball in one {
                    for near in other {
                        deepest = deepest.max(2.0 * RULES.radius - ball.distance(*near));
                    }
                }
            }
        }
        assert!(deepest < 0.6 * RULES.radius, "{deepest}");
        assert!(all.iter().flatten().all(|ball| ball.z > RULES.radius - 0.5));
        assert!(all.iter().flatten().any(|ball| ball.z > 3.0 * RULES.radius), "no pile");
    }
}

#[test]
fn results_do_not_depend_on_threads() {
    let run = |threads: usize| {
        let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
        pool.install(|| {
            let mut solver = Solver::new(RULES);
            pile(&mut solver, 120, 9);
            let keys: Vec<_> = solver.pieces.iter().map(|piece| piece.key).collect();
            keys.iter().map(|&key| solver.state(key).unwrap()).collect::<Vec<_>>()
        })
    };
    let alone = run(1);
    assert!(alone == run(8) && alone == run(3));
}

#[test]
fn what_lies_on_something_falls_when_that_goes() {
    let mut solver = Solver::new(RULES);
    let table = solid(7, at(0.0, 0.0, 50.0), Vec3::new(30.0, 30.0, 2.0));
    let lower = solver.add(&block(4, 4, 1), at(0.0, 0.0, 60.0), still());
    let upper = solver.add(&block(3, 3, 1), at(1.0, 1.0, 68.0), still());
    run(&mut solver, 4.0, &[floor(), table.clone()]);
    for key in [lower, upper] {
        let state = solver.state(key).unwrap();
        assert!(!state.is_awake && state.pose.position.z > 50.0, "{state:?}");
    }
    let before = solver.state(lower);
    run(&mut solver, 1.0, &[floor(), table]);
    assert_eq!(solver.state(lower), before);
    run(&mut solver, 4.0, &[floor()]);
    for key in [lower, upper] {
        let state = solver.state(key).unwrap();
        assert!(!state.is_awake && state.pose.position.z < 15.0, "{state:?}");
    }
}

#[test]
fn what_leans_on_a_piece_falls_when_that_goes() {
    let mut solver = Solver::new(RULES);
    let lower = solver.add(&block(6, 6, 2), at(0.0, 0.0, 3.0), still());
    let upper = solver.add(&block(3, 3, 1), at(3.0, 3.0, 12.0), still());
    run(&mut solver, 3.0, &[floor()]);
    let before = solver.state(upper).unwrap();
    assert!(!before.is_awake && before.pose.position.z > 6.0, "{before:?}");
    solver.retain(|key| key != lower);
    run(&mut solver, 2.0, &[floor()]);
    let after = solver.state(upper).unwrap();
    assert!(!after.is_awake && after.pose.position.z < 3.0 && solver.state(lower).is_none(), "{after:?}");
}

#[test]
fn a_door_pushes_debris_along() {
    for thickness in [0.5, 20.0] {
        let mut solver = Solver::new(RULES);
        let key = solver.add(&block(2, 2, 2), at(10.0 + thickness, 0.0, 3.0), still());
        let half = Vec3::new(thickness, 100.0, 100.0);
        let mut door = solid(2, at(0.0, 0.0, 90.0), half);
        run(&mut solver, 3.0, &[floor(), door.clone()]);
        assert!(!solver.state(key).unwrap().is_awake);
        for _ in 0..60 {
            let next = Pose { position: door.pose.position + Vec3::X * 3.0, ..door.pose };
            door = Obstacle { last_pose: door.pose, ..solid(2, next, half) };
            solver.step(FRAME, &[floor(), door.clone()], &[]);
        }
        let place = solver.state(key).unwrap().pose.position;
        assert!(place.x > 180.0 + thickness && place.x < 330.0 && place.z > 0.0, "{place} at {thickness}");
    }
}

#[test]
fn explosions_throw_what_rests() {
    let mut solver = Solver::new(RULES);
    let keys = [-30.0, 30.0, 300.0].map(|x| solver.add(&block(2, 2, 2), at(x, 0.0, 3.0), still()));
    run(&mut solver, 2.0, &[floor()]);
    let before = keys.map(|key| solver.state(key).unwrap());
    assert!(before.iter().all(|state| !state.is_awake));
    solver.step(FRAME, &[floor()], &[Push { center: Vec3::ZERO, radius: 100.0, speeds: [0.0, 500.0], lift: 1.0 }]);
    let after = keys.map(|key| solver.state(key).unwrap());
    assert!(after[0].velocity.linear.x < -150.0 && after[1].velocity.linear.x > 150.0);
    assert!(after[0].velocity.linear.z > 150.0);
    assert_eq!(after[2], before[2]);
}

#[test]
fn far_from_the_origin_it_is_the_same() {
    let far = Vec3::new(-131_072.0, 98_304.0, 0.0);
    let run_at = |offset: Vec3| {
        let mut solver = Solver::new(RULES);
        let ground = Pose { position: offset, rotation: Quat::IDENTITY };
        let key = solver.add(&block(3, 2, 1), at(offset.x, offset.y, 50.0), speed(80.0, 10.0, 0.0));
        run(&mut solver, 5.0, &[sheet(1, ground, 1000.0)]);
        let state = solver.state(key).unwrap();
        assert!(!state.is_awake);
        state.pose.position - offset
    };
    let (near, far) = (run_at(Vec3::ZERO), run_at(far));
    assert!(near.distance(far) < 10.0 && (near.z - far.z).abs() < 0.1, "{near} and {far}");
}

/// Without weight, and without anything that slows pieces down.
const FREE: Rules = Rules { gravity: Vec3::ZERO, damping: 0.0, ..RULES };

#[test]
fn pieces_lose_speed_by_themselves_and_have_a_highest_one() {
    let mut solver = Solver::new(Rules { damping: 0.5, ..FREE });
    let usual = solver.add(&block(2, 1, 1), at(0.0, 0.0, 0.0), speed(100.0, 0.0, 0.0));
    let fast = solver.add(&block(2, 1, 1), at(0.0, 500.0, 0.0), speed(1e6, 0.0, 0.0));
    solver.step(FRAME, &[], &[]);
    assert!(solver.state(fast).unwrap().pose.position.x <= RULES.top_speed * FRAME + 1.0);
    run(&mut solver, 1.0 - FRAME, &[]);
    // Half of it each second, all the time, leaves e^-0.5.
    let left = solver.state(usual).unwrap().velocity.linear.x;
    assert!((left - 60.65).abs() < 0.5, "{left}");
}

#[test]
fn nothing_rests_in_the_air() {
    let mut solver = Solver::new(FREE);
    let key = solver.add(&block(2, 2, 1), at(0.0, 0.0, 50.0), still());
    run(&mut solver, 3.0, &[floor()]);
    assert!(solver.state(key).unwrap().is_awake && !solver.lay_to_rest(key));
}

#[test]
fn what_hits_the_floor_keeps_a_part_of_its_speed() {
    for (fast, expected) in [(400.0, 400.0 * RULES.bounce), (30.0, 0.0)] {
        let mut solver = Solver::new(FREE);
        let falling = Velocity { linear: Vec3::Z * -fast, angular: Vec3::ZERO };
        let key = solver.add(&block(3, 3, 1), at(0.0, 0.0, 20.0), falling);
        run(&mut solver, 1.0, &[floor()]);
        let after = solver.state(key).unwrap().velocity.linear.z;
        assert!((after - expected).abs() < 0.01 * fast, "{after} after {fast}");
    }
}

#[test]
fn pieces_in_each_other_go_apart_without_jumping() {
    let mut solver = Solver::new(FREE);
    let apart = 2.0 * RULES.radius - 0.5;
    let keys = [0.0, apart].map(|x| solver.add(&block(1, 1, 1), at(x, 0.0, 0.0), still()));
    run(&mut solver, 0.5, &[]);
    let [one, other] = keys.map(|key| solver.state(key).unwrap().pose.position);
    let gap = one.distance(other) - 2.0 * RULES.radius;
    assert!((-0.01..0.3).contains(&gap), "{gap}");
    // Both went as far.
    assert!(((one + other) / 2.0).distance(Vec3::X * apart / 2.0) < 0.01);
}

#[test]
fn pieces_slide_less_far_over_others_that_are_rough() {
    let way = |friction_between: f32| {
        let mut solver = Solver::new(Rules { friction_between, ..RULES });
        solver.add(&block(40, 6, 1), at(-20.0, -6.0, 2.0), still());
        run(&mut solver, 2.0, &[floor()]);
        let key = solver.add(&block(3, 3, 1), at(0.0, 0.0, 6.0), speed(45.0, 0.0, 0.0));
        run(&mut solver, 0.5, &[floor()]);
        solver.state(key).unwrap().pose.position.x
    };
    let (rough, smooth) = (way(0.6), way(0.0));
    assert!(rough > 0.0 && smooth > 1.5 * rough, "{rough} and {smooth}");
}

#[test]
fn what_lies_on_a_lift_goes_along_with_it() {
    let mut solver = Solver::new(RULES);
    let key = solver.add(&block(3, 3, 1), at(0.0, 0.0, 12.0), still());
    let half = Vec3::new(50.0, 50.0, 5.0);
    let mut lift = solid(3, at(0.0, 0.0, 0.0), half);
    run(&mut solver, 2.0, std::slice::from_ref(&lift));
    for _ in 0..120 {
        let next = Pose { position: lift.pose.position + Vec3::new(1.0, 0.0, 0.5), ..lift.pose };
        lift = Obstacle { last_pose: lift.pose, ..solid(3, next, half) };
        solver.step(FRAME, std::slice::from_ref(&lift), &[]);
    }
    let place = solver.state(key).unwrap().pose.position - lift.pose.position;
    assert!(place.x.abs() < 15.0 && (5.0..10.0).contains(&place.z), "{place}");
}

#[test]
fn what_swings_around_takes_along_what_is_at_its_end() {
    let half = Vec3::new(100.0, 1.0, 20.0);
    let bar = |angle: f32| Pose { rotation: Quat::from_rotation_z(angle), ..at(0.0, 0.0, 20.0) };
    let mut solver = Solver::new(RULES);
    let key = solver.add(&block(2, 2, 2), at(95.0, 10.0, 3.0), still());
    run(&mut solver, 2.0, &[floor(), solid(2, bar(0.0), half)]);
    assert!(!solver.state(key).unwrap().is_awake);
    solver.step(FRAME, &[floor(), Obstacle { last_pose: bar(0.0), ..solid(2, bar(0.6), half) }], &[]);
    let place = solver.state(key).unwrap().pose.position;
    assert!(place.y.atan2(place.x) > 0.6, "{place}");
}

#[test]
fn crowds_stay_between_thin_walls() {
    // In the corners of a room of sheets, being pushed out of one piece can be being pushed through a wall.
    let side = |thing: u64, axis: Vec3| {
        sheet(thing, Pose { position: axis * 30.0, rotation: Quat::from_rotation_arc(Vec3::Z, axis) }, 60.0)
    };
    let mut random = Random::new(8);
    let axes = [Vec3::X, Vec3::NEG_X, Vec3::Y, Vec3::NEG_Y, Vec3::Z, Vec3::NEG_Z];
    let walls: Vec<_> = (1..).zip(axes).map(|(thing, axis)| side(thing, axis)).collect();
    let mut solver = Solver::new(RULES);
    for _ in 0..120 {
        let [x, y, z] = [(); 3].map(|()| random.between(-20.0, 20.0));
        let [fast_x, fast_y, fast_z] = [(); 3].map(|()| random.between(-3000.0, 3000.0));
        solver.add(&block(3, 2, 2), at(x, y, z), speed(fast_x, fast_y, fast_z));
    }
    for _ in 0..240 {
        solver.step(FRAME, &walls, &[]);
        for piece in &solver.pieces {
            let State { pose, .. } = piece.state();
            let center = pose.position + pose.rotation * piece.grains.center();
            assert!(center.abs().max_element() < 30.0, "{center}");
        }
    }
}

#[test]
fn bad_numbers_do_no_harm() {
    let mut solver = Solver::new(RULES);
    let bad = solver.add(&block(2, 1, 1), at(0.0, 0.0, 9.0), speed(f32::NAN, 0.0, 0.0));
    let lost = solver.add(&block(2, 1, 1), at(f32::INFINITY, 0.0, 9.0), still());
    let good = solver.add(&block(2, 1, 1), at(0.0, 0.0, 20.0), still());
    solver.step(f32::NAN, &[floor()], &[]);
    run(&mut solver, 3.0, &[floor()]);
    assert!([bad, lost].iter().all(|&key| !solver.state(key).unwrap().is_awake));
    let state = solver.state(good).unwrap();
    assert!(state.pose.position.z > 0.0 && state.pose.position.z < 9.0, "{state:?}");
}

#[test]
#[ignore = "measures the speed"]
fn pieces_in_a_millisecond() {
    const SIDE: u32 = 60;
    let mut random = Random::new(3);
    let points = (0..=SIDE).flat_map(|y| (0..=SIDE).map(move |x| (x, y)));
    let points: Vec<_> = points
        .map(|(x, y)| Vec3::new(x as f32 * 20.0 - 600.0, y as f32 * 20.0 - 600.0, random.between(0.0, 6.0)))
        .collect();
    let squares = (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| y * (SIDE + 1) + x));
    let triangles = squares.flat_map(|first| {
        let above = first + SIDE + 1;
        [[first, first + 1, above], [first + 1, above + 1, above]]
    });
    let bounds = Bounds::around(points.iter().copied());
    let surface = Arc::new(Surface::new(points, triangles));
    let pose = at(0.0, 0.0, 0.0);
    let ground = [Obstacle {
        id: ObstacleId::default(),
        form: Form::Surface { surface, scale: 1.0 },
        pose,
        last_pose: pose,
        bounds,
    }];
    for (count, half) in [(1000, 400.0), (1000, 60.0), (3000, 500.0)] {
        for threads in [1, 4] {
            let pool = rayon::ThreadPoolBuilder::new().num_threads(threads).build().unwrap();
            let mut solver = Solver::new(RULES);
            let forms = [block(2, 2, 1), block(4, 1, 1), block(2, 2, 2), block(3, 2, 2)];
            for index in 0..count {
                let pose = at(random.between(-half, half), random.between(-half, half), random.between(10.0, 300.0));
                solver.add(&forms[index % forms.len()], pose, speed(0.0, 0.0, 50.0));
            }
            let (mut moved, mut spent) = (0, 0.0);
            let mut slowest = 0.0_f64;
            for _ in 0..240 {
                moved += solver.pieces.iter().filter(|piece| piece.is_awake()).count();
                let start = std::time::Instant::now();
                pool.install(|| solver.step(FRAME, &ground, &[]));
                let taken = start.elapsed().as_secs_f64() * 1000.0;
                (spent, slowest) = (spent + taken, slowest.max(taken));
            }
            println!(
                "{count} pieces over {half}, {threads} threads: {:.0} in a millisecond, slowest step {slowest:.2} ms, {} left",
                moved as f64 / spent,
                solver.pieces.iter().filter(|piece| piece.is_awake()).count()
            );
        }
    }
}
