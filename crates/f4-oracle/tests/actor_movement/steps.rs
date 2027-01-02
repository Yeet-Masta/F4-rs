//! Steps: the game's own `IsStep` and ours look at the same edges of meshes.

use std::{
    ffi::c_void,
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering},
    },
};

use f4_core::random::Random;
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    Filter, Layers, METER, Pose, Shape, Stance,
    character::Temper,
    engine::walker::{Gait, ShapeWalker, Touch, stairs::Stride},
};
use glam::{Quat, Vec3};

use crate::{
    both::{Kind, any_turn, any_vector, number, samples},
    original_controller::{MadeUp, at, bhk_world, four_legs, own_body, stance_number, two_legs},
    original_walker::{self, Contact},
    worlds,
};

const FILTER: Filter = Filter { layer: Layers::CHARACTER, part: 0, group: 9999, is_linked: false, is_off: false };

/// Every so many materials are stairs in this test.
static STAIRS: AtomicU32 = AtomicU32::new(5);

fn is_stairs(surface: u32) -> bool {
    surface.is_multiple_of(STAIRS.load(Ordering::Relaxed))
}

/// Stands for what the game asks its forms.
extern "win64" fn theirs_is_stairs(surface: u32) -> bool {
    is_stairs(surface)
}

/// A place beside a corner of a mesh that was turned, in meters.
fn beside(shape: &Shape, rotation: Quat, random: &mut Random) -> Vec3 {
    let corner = match shape {
        Shape::Mesh(mesh) if !mesh.points.is_empty() => mesh.points[random.below(mesh.points.len() as u32) as usize],
        Shape::Convex { points, .. } => points[random.below(points.len() as u32) as usize],
        _ => Vec3::ZERO,
    };
    rotation * corner / METER + any_vector(random) * 0.3
}

/// `bhkCharacterController::IsStep` for somebody who is made up.
fn theirs(
    game: &Game,
    controller: &mut MadeUp,
    orientation: usize,
    facing: Quat,
    stride: &Stride,
    contact: &Contact,
) -> bool {
    const RADIUS: usize = 0x370;
    const STEP: usize = 0x424;
    const BONUS: usize = 0x428;
    const DEPTH: usize = 0x430;
    const ORIENTATION: usize = 0x268;
    const IS_ANIMAL: u32 = 1;
    controller.put(stride.feet, Vec3::ZERO);
    controller.turn(facing);
    let memory = &mut controller.memory;
    memory.set(at::STANCE, stance_number(Some(stride.stance)));
    memory.set(at::FLAGS, if stride.ends.is_some() { IS_ANIMAL } else { 0 });
    memory.set(RADIUS, stride.radius);
    memory.set(STEP, stride.height);
    memory.set(BONUS, stride.bonus);
    memory.set(DEPTH, stride.depth);
    memory.set(ORIENTATION, orientation);
    // SAFETY: its signature, with a controller that has all fields that it reads.
    unsafe {
        let is_step: unsafe extern "win64" fn(*mut Memory, *const Contact) -> bool = game.function(0x1_41d9_ce30);
        is_step(&raw mut *controller.memory, contact)
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn steps_are_found_in_the_same_way() {
    /// What the game asks about a material. Its forms would set it.
    const IS_STAIRS: usize = 0x1_4654_3db0;
    const PLACES: usize = 40;
    let game = game();
    let meshes = samples(&game, 41, Kind::Mesh);
    let solids = samples(&game, 203, Kind::FixedSolid);
    let mut random = Random::new(29);
    let two_legs = two_legs(&game);
    let four_legs = four_legs(&game, [Vec3::Y * 0.7, Vec3::NEG_Y * 0.7, Vec3::NEG_X, Vec3::X]);
    // SAFETY: the address of a function that tells whether a material is that of stairs.
    unsafe { *game.global::<*const c_void>(IS_STAIRS) = theirs_is_stairs as *const c_void };
    // The form of a body that is no capsule has no radius of its own.
    let ball = Shape::Sphere { center: Vec3::ZERO, radius: METER };
    let own_body = own_body(original_walker::shape(&game, &ball));
    let (mut counts, mut shown) = ([[0_usize; 2]; 2], 0);
    for sample in meshes.iter().chain(&solids) {
        let mut both = worlds::both(&game);
        let rotation = if random.below(3) == 0 { any_turn(&mut random) } else { Quat::IDENTITY };
        both.add(sample, Pose { position: Vec3::ZERO, rotation });
        let world = bhk_world(&mut both.theirs);
        let mut controller = MadeUp::new(&world);
        controller.set_body(&own_body);
        for _ in 0..PLACES {
            let ball = Shape::Sphere { center: Vec3::ZERO, radius: 0.3 * METER };
            let mut walker = ShapeWalker::new(Arc::new(ball), FILTER, Gait::default());
            walker.position = beside(&sample.ours.bodies[0].shape, rotation, &mut random);
            let seen = walker.position;
            walker.step(&mut both.ours, 1.0 / 60.0, &mut (), &mut Vec::new());
            let height = 0.2 + random.unit() * 0.4;
            let low = height * (random.unit() * 1.6);
            let facing = Quat::from_rotation_z(random.angle());
            let feet = seen - Vec3::Z * low;
            let is_animal = random.below(3) == 0;
            let stride = Stride {
                stance: [Stance::Ground, Stance::Air, Stance::Jump][(random.below(9) / 4) as usize],
                feet,
                radius: 0.25 + random.unit() * 0.2,
                height,
                bonus: if random.below(4) == 0 { 0.5 } else { 0.0 },
                depth: Stride::depth_for(height, Temper::default().steepest),
                ends: is_animal.then(|| [Vec3::Y, Vec3::NEG_Y].map(|end| feet + facing * end * 0.7)),
            };
            for touch in walker.touches() {
                let piece = sample.known.number(0, touch.piece);
                let contact = Contact {
                    point: touch.point.extend(0.0),
                    normal: touch.normal.extend(0.0),
                    distance: touch.distance,
                    fraction: 0.0,
                    body: number(touch.body),
                    piece,
                    own_piece: 0,
                    filter: 0,
                };
                let orientation = if is_animal { four_legs.address() } else { two_legs };
                let theirs = theirs(&game, &mut controller, orientation, facing, &stride, &contact);
                let ours = stride.can_climb(&both.ours, touch, is_stairs);
                counts[usize::from(theirs)][usize::from(ours != theirs)] += 1;
                if ours != theirs && shown < 8 {
                    shown += 1;
                    show(&stride, touch, theirs);
                }
            }
        }
    }
    println!("walls: {:?} the same and others, steps: {:?}", counts[0], counts[1]);
    assert!(counts.iter().all(|[same, others]| *same > 2_000 && others * 500 < *same), "{counts:?}");
}

fn show(stride: &Stride, touch: &Touch, theirs: bool) {
    println!("{theirs} in the game: {stride:?}\n   {touch:?}");
}
