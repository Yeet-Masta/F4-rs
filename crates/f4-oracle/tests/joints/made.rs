//! Joints that no file has: with other limits, with motors that run, welded, and held to the world.

use std::f32::consts::FRAC_PI_2;

use f4_core::random::Random;
use f4_oracle::{game::game, shading::Memory};
use f4_physics::{Joint, METER, body::Limit};
use f4_scene::collision;
use glam::{Mat3, Quat, Vec3};

use crate::{
    original::Collision,
    samples::{self, Sample},
    steps::{Differences, any_turn, compare, compare_steps, compare_twins},
    twins::{self, Twins},
};

const TRANSFORMS: usize = 0x30;
const ATOMS: usize = 0x20;

/// Samples with a kind of joint that were changed in some way.
fn changed(classes: &[&str], most: usize, change: impl Fn(&mut Sample)) -> Vec<Sample> {
    let mut samples = samples::with_all(classes, most);
    samples.iter_mut().for_each(change);
    samples
}

/// Two bodies with only one joint of a kind, for each that the samples have.
fn with_single(samples: &[Sample], kind: &str, mut action: impl FnMut(&Sample, usize)) {
    for sample in samples {
        for (joint, _) in sample.kinds().iter().enumerate().filter(|(_, found)| **found == kind) {
            action(sample, joint);
        }
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn narrow_hinges_stop_as_in_the_game() {
    let kind = samples::LIMITED_HINGE;
    let samples = changed(&[kind], 8, |sample| {
        sample.set_number(kind, &["atoms", "angLimit", "minAngle"], -0.1);
        sample.set_number(kind, &["atoms", "angLimit", "maxAngle"], 0.05);
        sample.set_number(kind, &["atoms", "angLimit", "angularLimitsTauFactor"], 0.7);
        sample.set_number(kind, &["atoms", "angFriction", "maxFrictionTorque"], 0.5);
    });
    compare(&game(), &samples, 2).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn narrow_limbs_stop_as_in_the_game() {
    let kind = samples::LIMB;
    let samples = changed(&[kind], 8, |sample| {
        sample.set_number(kind, &["atoms", "twistLimit", "minAngle"], -0.05);
        sample.set_number(kind, &["atoms", "twistLimit", "maxAngle"], 0.1);
        sample.set_number(kind, &["atoms", "coneLimit", "maxAngle"], 0.1);
        sample.set_number(kind, &["atoms", "planesLimit", "minAngle"], -0.05);
        sample.set_number(kind, &["atoms", "planesLimit", "maxAngle"], 0.05);
        sample.set_number(kind, &["atoms", "angFriction", "maxFrictionTorque"], 0.3);
    });
    compare(&game(), &samples, 2).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn narrow_sliders_stop_and_rub_as_in_the_game() {
    let kind = samples::SLIDER;
    let samples = changed(&[kind], 8, |sample| {
        sample.set_number(kind, &["atoms", "linLimit", "min"], -0.01);
        sample.set_number(kind, &["atoms", "linLimit", "max"], 0.02);
        sample.set_number(kind, &["atoms", "friction", "maxFrictionForce"], 2.0);
    });
    compare(&game(), &samples, 6).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn ropes_hold_as_in_the_game() {
    let kind = samples::ROD;
    let samples = changed(&[kind], 1, |sample| {
        sample.set_number(kind, &["atoms", "spring", "length"], 0.3);
        sample.set_number(kind, &["atoms", "spring", "maxLength"], 0.6);
    });
    compare(&game(), &samples, 10).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn joints_hold_to_the_world_as_in_the_game() {
    let samples: Vec<_> = [samples::BALL, samples::LIMITED_HINGE, samples::LIMB]
        .iter()
        .flat_map(|kind| changed(&[kind], 3, Sample::hold_to_world))
        .collect();
    compare(&game(), &samples, 2).check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn welds_hold_as_in_the_game() {
    /// How long a `hkTransformf` is.
    const PLACE: usize = 0x40;

    let game = game();
    let samples = samples::with(samples::LIMB, 4);
    let mut differences = Differences::default();
    let mut random = Random::new(5);
    with_single(&samples, samples::LIMB, |sample, joint| {
        let mut ours = collision::system(&sample.data).unwrap();
        ours.joints =
            vec![Joint { turn: [Limit::Locked; 3], lean: [None; 2], friction: 0.0, motor: None, ..ours.joints[joint] }];
        let theirs = Collision::load(&game, &sample.data);
        twins::keep_joint(theirs, joint);
        let weld = Box::leak(Memory::new());
        // SAFETY: the constructor of `hkpFixedConstraintData`. Both kinds of data begin with two places.
        unsafe {
            game.function::<unsafe extern "win64" fn(*mut Memory)>(0x1_4192_b430)(weld);
            let data = twins::joint_data(theirs);
            let places = (*data).byte_add(TRANSFORMS).cast::<[u8; 2 * PLACE]>().read();
            (&raw mut *weld).byte_add(TRANSFORMS).cast::<[u8; 2 * PLACE]>().write(places);
            data.write((&raw mut *weld).cast());
        }
        let mut twins = Twins::with(&game, ours, theirs, any_turn(&mut random));
        compare_twins(&mut twins, &mut random, &mut differences);
    });
    differences.check();
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn hinges_turn_by_themselves_as_in_the_game() {
    let kind = samples::LIMITED_HINGE;
    let game = game();
    let mut random = Random::new(7);
    let mut differences = Differences::default();
    for target in [0.4, -0.2] {
        let samples = changed(&[kind, samples::MOTOR], 15, |sample| {
            sample.set_number(kind, &["atoms", "angMotor", "targetAngle"], target);
        });
        with_single(&samples, kind, |sample, joint| {
            let mut twins = Twins::with_joint(&game, sample, joint, any_turn(&mut random));
            let Joint { frames: [first, second], motor: Some(_), .. } = twins.held().joint else { return };
            let apart = second.rotation * Quat::from_rotation_x(target) * first.rotation.conjugate();
            twins.switch_on(0x1_4192_ad30);
            twins.pull(apart);
            compare_twins(&mut twins, &mut random, &mut differences);
            compare_steps(&mut twins, &mut random, &mut differences, |twins| {
                twins.switch_on(0x1_4192_ad30);
                twins.pull(apart);
            });
        });
    }
    differences.check();
}

/// A rotation for the motors of a limb, and how a file has it. Many files have none that fits their joint: then the limb is
/// half a turn away from it, and the last digit decides which way it goes.
fn any_target() -> (Quat, Vec<u8>) {
    let turn = Quat::from_scaled_axis(Vec3::new(0.3, 0.5, -0.4));
    let columns = Mat3::from_quat(turn).to_cols_array_2d();
    let numbers = columns.iter().flat_map(|[x, y, z]| [*x, *y, *z, 0.0]);
    (turn, numbers.flat_map(f32::to_le_bytes).collect())
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn limbs_move_by_themselves_as_in_the_game() {
    let kind = samples::LIMB;
    let game = game();
    let mut random = Random::new(7);
    let mut differences = Differences::default();
    let (turn, bytes) = any_target();
    let samples = changed(&[kind, samples::MOTOR], 15, |sample| {
        sample.change(kind, &["atoms", "ragdollMotors", "target_bRca"], |_| bytes.clone());
    });
    with_single(&samples, kind, |sample, joint| {
        let mut twins = Twins::with_joint(&game, sample, joint, any_turn(&mut random));
        let Joint { frames: [first, _], motor: Some(_), .. } = twins.held().joint else { return };
        let apart = turn * first.rotation.conjugate();
        twins.switch_on(0x1_4193_0310);
        twins.pull(apart);
        compare_twins(&mut twins, &mut random, &mut differences);
        compare_steps(&mut twins, &mut random, &mut differences, |twins| {
            twins.switch_on(0x1_4193_0310);
            twins.pull(apart);
        });
    });
    differences.check();
}

/// The motors pull and the joints rub, as the files say both. If somebody switches motors on, joints stop rubbing.
#[test]
#[ignore = "needs the game's executable and its archives"]
fn files_switch_motors_on_as_in_the_game() {
    let game = game();
    let mut random = Random::new(17);
    for (kind, motor) in [(samples::LIMITED_HINGE, "angMotor"), (samples::LIMB, "ragdollMotors")] {
        let samples = changed(&[kind, samples::MOTOR], 15, |sample| {
            sample.change(kind, &["atoms", motor, "isEnabled"], |_| vec![1]);
            sample.set_number(kind, &["atoms", "angFriction", "maxFrictionTorque"], 0.5);
            if kind == samples::LIMB {
                sample.change(kind, &["atoms", motor, "target_bRca"], |_| any_target().1);
            } else {
                sample.set_number(kind, &["atoms", motor, "targetAngle"], 0.4);
            }
        });
        let mut differences = Differences::default();
        with_single(&samples, kind, |sample, joint| {
            let mut twins = Twins::with_joint(&game, sample, joint, any_turn(&mut random));
            if twins.held().joint.motor.is_some() {
                assert!(twins.held().joint.pull.is_some());
                compare_twins(&mut twins, &mut random, &mut differences);
            }
        });
        differences.check();
    }
}

#[test]
#[ignore = "needs the game's executable and its archives"]
fn sliders_move_by_themselves_as_in_the_game() {
    /// Where the motors of a hinge and of a slider are among their parts.
    const OF_HINGE: usize = ATOMS + 0xa0 + 0x10;
    const OF_SLIDER: usize = ATOMS + 0x90 + 0x10;
    const RUNS: usize = ATOMS + 0x90 + 0x02;

    let game = game();
    let mut random = Random::new(9);
    let mut differences = Differences::default();
    let source = &samples::with_all(&[samples::LIMITED_HINGE, samples::MOTOR], 1)[0];
    let loaded = Collision::load(&game, &source.data);
    let hinges = collision::system(&source.data).unwrap().joints;
    let hinge = hinges.iter().position(|joint| joint.motor.is_some() && joint.lean == [None; 2]).unwrap();
    twins::keep_joint(loaded, hinge);
    // The force of a hinge is a torque, which has another unit.
    let mut motor = hinges[hinge].motor.unwrap();
    motor.torque = (motor.torque.0 / METER, motor.torque.1 / METER);
    // SAFETY: both kinds of data have the address of their motor here.
    let address = unsafe { (*twins::joint_data(loaded)).byte_add(OF_HINGE).cast::<usize>().read() };
    for _ in 0..3 {
        let samples = changed(&[samples::SLIDER], 4, |sample| {
            sample.set_number(samples::SLIDER, &["atoms", "friction", "maxFrictionForce"], 0.0);
        });
        with_single(&samples, samples::SLIDER, |sample, joint| {
            let mut ours = collision::system(&sample.data).unwrap();
            ours.joints = vec![Joint { motor: Some(motor), ..ours.joints[joint] }];
            let theirs = Collision::load(&game, &sample.data);
            twins::keep_joint(theirs, joint);
            // SAFETY: as above.
            unsafe {
                let data = *twins::joint_data(theirs);
                data.byte_add(OF_SLIDER).cast::<usize>().write(address);
                data.byte_add(RUNS).cast::<u8>().write(1);
            }
            let mut twins = Twins::with(&game, ours, theirs, any_turn(&mut random));
            twins.pull(Quat::from_rotation_x(FRAC_PI_2));
            compare_twins(&mut twins, &mut random, &mut differences);
        });
    }
    differences.check();
}
