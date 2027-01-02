//! What the player carries: the game's own `hknpBSMouseSpringAction` and ours pull the same things.

use std::ffi::c_void;

use f4_core::{maths::Transform, random::Random};
use f4_oracle::{
    game::{Game, game},
    shading::Memory,
};
use f4_physics::{
    BodyKey, METER, Physics, Pose,
    engine::carry::{Pull, Spring},
};
use f4_world::physics::{CellPhysics, Pace};
use glam::{Mat3, Quat, Vec3};

use crate::{
    both::{Kind, Sample, any_turn, any_vector, number, samples},
    frames::layers,
    original::{Columns, NONE, Number, World, vector},
    stage::{Stage, prepare},
    worlds,
};

/// A `hknpBSMouseSpringAction`.
struct Theirs(Box<Memory>);

impl Theirs {
    /// Takes a body of the game's world as `PlayerCharacter::CreateMouseSpring` does.
    fn new(world: &World, body: Number, pull: Pull, target: Vec3, eyes: Mat3) -> Self {
        /// The fields of its `Cinfo`.
        const GRIP: usize = 0;
        const ROTATION: usize = 0x40;
        const TARGET: usize = 0x70;
        const POINT: usize = 0x80;
        const BODY: usize = 0x90;
        const NUMBERS: usize = 0x94;

        let Columns([x, y, z, _]) = world.body(body).place;
        let rotation = Mat3::from_cols(x.truncate(), y.truncate(), z.truncate());
        let (mut settings, mut action) = (Memory::new(), Memory::new());
        settings.set(GRIP, columns(eyes.transpose() * rotation));
        settings.set(ROTATION, columns(rotation));
        settings.set(TARGET, vector(target / METER));
        settings.set(POINT, vector(middle(world, body)));
        settings.set(BODY, body);
        settings.set(NUMBERS, [pull.strongest, pull.elasticity, pull.damping, pull.kept]);
        // SAFETY: the signature of its constructor, which only copies.
        unsafe {
            let create: unsafe extern "win64" fn(*mut Memory, *const Memory) = world.game.function(0x1_41dc_1f50);
            create(&raw mut *action, &raw const *settings);
        }
        Self(action)
    }

    /// Lets the world apply it before each step: `hknpActionManager::addAction`.
    fn enter(&self, world: &mut World) {
        let mut result = 0;
        // SAFETY: the signatures of `hknpWorld::getActionManager` and of `addAction`, whose answer comes back in a place.
        unsafe {
            let manager: unsafe extern "win64" fn(usize) -> usize = world.game.function(0x1_414c_1c10);
            let add: unsafe extern "win64" fn(usize, *mut i32, usize) = world.game.function(0x1_414d_50b0);
            add(manager(world.memory.address()), &raw mut result, self.0.address());
        }
        assert_eq!(result, 0, "the game does not take it");
    }

    /// Takes it out again: `hknpActionManager::removeAction`.
    fn leave(&self, world: &mut World) {
        let mut result = 0;
        // SAFETY: as above.
        unsafe {
            let manager: unsafe extern "win64" fn(usize) -> usize = world.game.function(0x1_414c_1c10);
            let remove: unsafe extern "win64" fn(usize, *mut i32, usize) = world.game.function(0x1_414d_5440);
            remove(manager(world.memory.address()), &raw mut result, self.0.address());
        }
    }

    /// `setWorldPosition` and `setGoalRotation`
    fn face(&mut self, game: &Game, target: Vec3, eyes: Mat3, by_hand: Mat3) {
        let (target, eyes, by_hand) = (vector(target / METER), columns(eyes), columns(by_hand));
        // SAFETY: their signatures.
        unsafe {
            type Put = unsafe extern "win64" fn(*mut Memory, *const Columns<1>);
            type Turn = unsafe extern "win64" fn(*mut Memory, *const Columns<4>, *const Columns<4>);
            game.function::<Put>(0x1_41dc_2060)(&raw mut *self.0, &raw const target);
            game.function::<Turn>(0x1_41dc_2080)(&raw mut *self.0, &raw const by_hand, &raw const eyes);
        }
    }

    /// `applyActionForPhysicsUpdate`
    fn pull_between(&mut self, world: &mut World, seconds: f32) {
        // SAFETY: its signature.
        unsafe {
            type Apply = unsafe extern "win64" fn(*mut Memory, usize, f32) -> i32;
            world.game.function::<Apply>(0x1_41dc_2040)(&raw mut *self.0, world.memory.address(), seconds);
        }
    }
}

fn columns(rotation: Mat3) -> Columns<4> {
    let Mat3 { x_axis, y_axis, z_axis } = rotation;
    Columns([x_axis, y_axis, z_axis, Vec3::ZERO].map(|axis| axis.extend(0.0)))
}

/// The middle of the box around the shape of a body, as the game's `calcAabb` has it.
fn middle(world: &World, body: Number) -> Vec3 {
    const BODIES: usize = 0x20;
    const SIZE: usize = 0x90;
    const SHAPE: usize = 0x48;
    const CALC_AABB: usize = 6;
    let (place, mut corners) = (columns(Mat3::IDENTITY), [vector(Vec3::ZERO); 2]);
    // SAFETY: the list of bodies, each of which has a shape, and the signature of that virtual function.
    unsafe {
        type Around = unsafe extern "win64" fn(*const c_void, *const Columns<4>, *mut [Columns<1>; 2]);
        let shape = *world.memory.get::<*const u8>(BODIES).add(body as usize * SIZE + SHAPE).cast::<*const c_void>();
        let around = *(*shape.cast::<*const Around>()).add(CALC_AABB);
        around(shape, &raw const place, &raw mut corners);
    }
    let [low, high] = corners.map(Columns::vector);
    (low + high) * 0.5
}

/// As the game's settings have it: by hand, by magic, and limp things by magic.
const PULLS: [Pull; 3] = [
    Pull { elasticity: 0.2, damping: 0.5, kept: 0.75, strongest: 250.0 },
    Pull { elasticity: 0.075, damping: 0.5, kept: 0.95, strongest: 1000.0 },
    Pull { elasticity: 0.1, damping: 0.9, kept: 0.7, strongest: 1000.0 },
];

fn any_pull(random: &mut Random) -> Pull {
    match random.below(4) {
        // So weak that there is a limit to it.
        3 => Pull { strongest: 20.0, ..PULLS[0] },
        known => PULLS[known as usize],
    }
}

/// The number that so many of some are below.
fn below(all: &mut [f32], part: f32) -> f32 {
    all.sort_by(f32::total_cmp);
    all[((all.len() - 1) as f32 * part) as usize]
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn springs_pull_as_in_the_game() {
    let (game, mut random) = (game(), Random::new(6));
    let samples = [Kind::Solid, Kind::Compound].map(|kind| samples(&game, 29, kind)).into_iter().flatten();
    let (mut velocities, mut spins) = (Vec::new(), Vec::new());
    let mut moving = 0;
    for sample in samples.collect::<Vec<_>>().iter() {
        let mut both = worlds::both(&game);
        both.add(sample, Pose { position: any_vector(&mut random) * 1000.0, rotation: any_turn(&mut random) });
        let body = both.body(0);
        let (pull, eyes) = (any_pull(&mut random), Mat3::from_quat(any_turn(&mut random)));
        let center = both.ours.body(body).unwrap().center;
        let mut ours = Spring::new(&both.ours, body, pull, center, eyes).unwrap();
        let mut theirs = Theirs::new(&both.theirs, number(body), pull, center, eyes);
        theirs.enter(&mut both.theirs);
        let (mut target, mut eyes) = (center, eyes);
        for step in 0..30 {
            // At first it stays where it is, then it is moved, and now and then somebody turns quickly.
            if step > 2 {
                target += any_vector(&mut random) * 20.0;
                eyes = Mat3::from_quat(Quat::from_scaled_axis(any_vector(&mut random) * 0.1)) * eyes;
            }
            if step % 10 == 9 {
                both.set_speed(0, any_vector(&mut random) * 5.0, any_vector(&mut random) * 5.0);
            }
            let by_hand = Mat3::from_quat(Quat::from_rotation_z(step as f32 * 0.02));
            ours.target = target;
            ours.face(eyes, by_hand);
            theirs.face(&game, target, eyes, by_hand);

            worlds::follow(&mut both);
            ours.pull(&mut both.ours, 1.0 / 60.0);
            worlds::step(&mut both);
            let [own, other] = worlds::states(&both, body);
            moving += usize::from(own.velocity.length() > 0.1);
            velocities.push(own.velocity.distance(other.velocity));
            spins.push((own.axes * own.spin).distance(other.axes * other.spin));
        }
        theirs.leave(&mut both.theirs);
    }
    let [velocity, spin] =
        [&mut velocities, &mut spins].map(|all| [0.5, 0.98, 1.0].map(|part| below(all, part)));
    assert!(moving * 10 > velocities.len() * 9, "only {moving} move");
    println!("{} pulls: {velocity:?} meters a second and {spin:?} radians a second", velocities.len());
    // The original divides with fast instructions, which are right to 23 bits only. A rotation by less than 0.0001 is an
    // error of rounding in both, but not always the same one, and a step makes 60 times as much of it.
    assert!(velocity[2] < 1e-3 && spin[2] < 1e-4 * 60.0, "{velocity:?}, {spin:?}");
}

/// A room of the game and one of ours, in which somebody carries something around for frames of any length. Nothing is ever
/// put back to the same place.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn carried_things_end_where_they_do_in_the_game() {
    const FRAMES: usize = 400;
    let (mut game, mut random) = (game(), Random::new(7));
    prepare(&mut game);
    let samples = samples(&game, 61, Kind::Solid);
    let (mut apart, mut farthest, mut without_step) = (Vec::new(), 0.0_f32, 0);
    for round in 0..40 {
        let (sample, start) = (&samples[random.below(samples.len() as u32) as usize], any_vector(&mut random) * 10_000.0);
        let mut stage = Stage::new(&game, round % 2 == 0, start);
        stage.forget_time();
        let mut pace = Pace::default();
        let mut ours = if round % 2 == 0 {
            CellPhysics::of_room(layers(), start)
        } else {
            CellPhysics::outside(layers(), start)
        };
        let pose = Pose { position: start, rotation: any_turn(&mut random) };
        let system = ours.engine.add(&sample.ours, &place(pose));
        let key: BodyKey = ours.engine.bodies(system)[0];
        let theirs_system = stage.physics.add(sample.theirs, pose, 1, false);
        let body = theirs_system.bodies()[0];
        assert_ne!(body, NONE);

        let (pull, mut eyes) = (any_pull(&mut random), Mat3::from_quat(any_turn(&mut random)));
        let mut target = ours.engine.body(key).unwrap().center;
        ours.hold(Spring::new(&ours.engine, key, pull, target, eyes).unwrap());
        let mut theirs = Theirs::new(&stage.physics, body, pull, target, eyes);
        theirs.enter(&mut stage.physics);
        let (way, turn) = (any_vector(&mut random) * 300.0, Quat::from_scaled_axis(any_vector(&mut random)));
        for frame in 0..FRAMES {
            let seconds = random.between(0.004, 0.03);
            // Somebody walks, and stands still from time to time.
            if frame % 100 < 70 {
                target += way * seconds;
                eyes = Mat3::from_quat(Quat::IDENTITY.slerp(turn, seconds)) * eyes;
            }
            stage.set_time(seconds, 1.0);
            let steps = pace.begin_frame(seconds, 1.0);
            ours.springs[0].target = target;
            ours.springs[0].face(eyes, Mat3::IDENTITY);
            theirs.face(stage.game, target, eyes, Mat3::IDENTITY);
            // `PlayerCharacter::UpdateMouseSprings` does this at its end.
            if steps.count == 0 {
                without_step += 1;
                theirs.pull_between(&mut stage.physics, steps.time);
            }
            stage.update();
            ours.update(&mut pace, &steps, &mut [], &mut Vec::new());
            let own = ours.engine.body(key).unwrap().center / METER;
            let other = stage.physics.motion(stage.physics.body(body).motion).center.vector();
            apart.push(own.distance(other));
            farthest = farthest.max(other.distance(start / METER));
        }
        theirs.leave(&mut stage.physics);
        stage.physics.hide(&theirs_system);
    }
    let far = [0.5, 0.98, 1.0].map(|part| below(&mut apart, part));
    println!("up to {farthest} meters from where it began, {without_step} frames without a step: {far:?} meters apart");
    assert!(farthest > 10.0 && without_step > 1000);
    assert!(far[2] < 0.002, "{far:?}");
}

fn place(pose: Pose) -> Transform {
    Transform { rotation: Mat3::from_quat(pose.rotation), translation: pose.position, scale: 1.0 }
}
