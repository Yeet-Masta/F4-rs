//! What holds bodies together.

use std::f32::consts::{FRAC_PI_2, PI};

use f4_core::maths::Transform;
use f4_formats::Result;
use f4_physics::{
    Joint, METER, Pose,
    body::{Lean, Limit, Motor},
};
use glam::{Quat, Vec3};

use super::{
    NONE,
    fields::{Fields, invalid},
};

/// How hard something is turned, in the units of the game.
const TORQUE: f32 = METER * METER;

/// Reads how two of `bodies` bodies are held together.
pub fn read(joint: Fields, bodies: usize) -> Result<Joint> {
    let body = |name| {
        let body = joint.number(name)?;
        let is_there = body < bodies || body == NONE;
        if is_there { Ok((body != NONE).then_some(body)) } else { Err(invalid(&joint.0, "it holds no body")) }
    };
    let (first, second) = (body("bodyA")?, body("bodyB")?);
    let first = first.ok_or_else(|| invalid(&joint.0, "it holds no body"))?;
    let data = joint.link("constraintData")?;
    let (data, strength) = if data.0.class_name() == "hknpBreakableConstraintData" {
        (data.link("constraintData")?, Some(data.real("threshold")? * METER))
    } else {
        (data, None)
    };
    Ok(Joint { bodies: (first, second), strength, ..kind(data)? })
}

/// A joint that holds everything.
fn fixed(frames: [Pose; 2]) -> Joint {
    Joint {
        bodies: (0, None),
        frames,
        slide: [Limit::Locked; 3],
        turn: [Limit::Locked; 3],
        lean: [None; 2],
        length: None,
        stiffness: 1.0,
        friction: 0.0,
        motor: None,
        pull: None,
        strength: None,
    }
}

/// Reads all about a joint but for its bodies and whether it breaks.
fn kind(data: Fields) -> Result<Joint> {
    let atoms = data.link("atoms")?;
    Ok(match data.0.class_name() {
        "hkpFixedConstraintData" => fixed(frames(atoms)?),
        "hkpBallAndSocketConstraintData" => Joint { turn: [Limit::Free; 3], ..fixed(pivots(atoms)?) },
        "hkpHingeConstraintData" => {
            let mut joint = fixed(frames(atoms)?);
            *axis(&mut joint.turn, atoms.link("2dAng")?, "freeRotationAxis")? = Limit::Free;
            joint
        }
        "hkpLimitedHingeConstraintData" => hinge(atoms)?,
        "hkpRagdollConstraintData" => limb(atoms)?,
        "hkpPrismaticConstraintData" => slider(atoms)?,
        "hkpStiffSpringConstraintData" => {
            let spring = atoms.link("spring")?;
            let length = (spring.real("length")? * METER, spring.real("maxLength")? * METER);
            Joint { length: Some(length), slide: [Limit::Free; 3], turn: [Limit::Free; 3], ..fixed(pivots(atoms)?) }
        }
        _ => return Err(invalid(&data.0, "this joint is not known")),
    })
}

/// A door, a knee, or something else that turns around one axis.
fn hinge(atoms: Fields) -> Result<Joint> {
    let limit = atoms.link("angLimit")?;
    let friction = atoms.link("angFriction")?;
    let own_motor = atoms.link("angMotor")?;
    let frames = frames(atoms)?;
    let mut joint = Joint {
        stiffness: limit.real("angularLimitsTauFactor")?,
        friction: when_enabled(friction, "maxFrictionTorque")? * TORQUE,
        motor: motor(own_motor.optional_link("motor")?, TORQUE)?,
        ..fixed(frames)
    };
    *axis(&mut joint.turn, limit, "limitAxis")? = angles(limit)?;
    if own_motor.flag("isEnabled")? {
        let around = Vec3::AXES.get(own_motor.number("motorAxis")?).copied();
        let around = around.ok_or_else(|| invalid(&own_motor.0, "there are only three axes"))?;
        joint.pull = Some(pull(Quat::from_axis_angle(around, own_motor.real("targetAngle")?), &frames));
    }
    Ok(joint)
}

/// A shoulder, a hip, or something else that leans and turns.
fn limb(atoms: Fields) -> Result<Joint> {
    let [twist, cone, planes] = ["twistLimit", "coneLimit", "planesLimit"].map(|name| atoms.link(name));
    let (twist, friction) = (twist?, atoms.link("angFriction")?);
    // There is one for each axis, and all are the same.
    let own_motors = atoms.link("ragdollMotors")?;
    let motors = own_motors.list("motors")?;
    let frames = frames(atoms)?;
    let first = motors.get(0).and_then(|motor| motor.as_object()).map(Fields);
    let mut joint = Joint {
        turn: [Limit::Free; 3],
        lean: [lean(cone?)?, lean(planes?)?],
        stiffness: twist.real("angularLimitsTauFactor")?,
        friction: when_enabled(friction, "maxFrictionTorque")? * TORQUE,
        motor: motor(first, TORQUE)?,
        ..fixed(frames)
    };
    if own_motors.flag("isEnabled")? {
        // This is how the frame of the first body should be turned in the second body.
        let [first, _] = frames.map(|frame| frame.rotation);
        joint.pull = Some(Quat::from_mat3(&own_motors.axes("target_bRca")?) * first.conjugate());
    }
    *axis(&mut joint.turn, twist, "twistAxis")? = angles(twist)?;
    Ok(joint)
}

/// A drawer, or something else that slides along one axis.
///
/// Some files switch its motor on, but none has one.
fn slider(atoms: Fields) -> Result<Joint> {
    let limit = atoms.link("linLimit")?;
    let mut joint = Joint {
        friction: when_enabled(atoms.link("friction")?, "maxFrictionForce")? * METER,
        motor: motor(atoms.link("motor")?.optional_link("motor")?, METER)?,
        ..fixed(frames(atoms)?)
    };
    let range = (limit.real("min")? * METER, limit.real("max")? * METER);
    *axis(&mut joint.slide, limit, "axisIndex")? = Limit::Between(range.0, range.1);
    Ok(joint)
}

/// How the first body is turned, seen from the second one, if the first frame is turned by `turn` against the second one.
fn pull(turn: Quat, frames: &[Pose; 2]) -> Quat {
    frames[1].rotation * turn * frames[0].rotation.conjugate()
}

/// The places of a joint in both of its bodies.
fn frames(atoms: Fields) -> Result<[Pose; 2]> {
    let places = atoms.link("transforms")?;
    let pose = |Transform { rotation, translation, .. }: Transform| Pose {
        position: translation,
        rotation: Quat::from_mat3(&rotation),
    };
    Ok([pose(places.place("transformA")?), pose(places.place("transformB")?)])
}

/// The same for joints that turn in any way, which have no axes.
fn pivots(atoms: Fields) -> Result<[Pose; 2]> {
    let places = atoms.link("pivots")?;
    let pose = |name| places.vector(name).map(|place| Pose { position: place * METER, rotation: Quat::IDENTITY });
    Ok([pose("translationA")?, pose("translationB")?])
}

/// The limit of the axis that a member of `atom` names.
fn axis<'a>(limits: &'a mut [Limit; 3], atom: Fields, name: &str) -> Result<&'a mut Limit> {
    limits.get_mut(atom.number(name)?).ok_or_else(|| invalid(&atom.0, "there are only three axes"))
}

/// The angles that a limit allows, which is all of them if it is switched off.
fn angles(limit: Fields) -> Result<Limit> {
    if !limit.flag("isEnabled")? {
        return Ok(Limit::Free);
    }
    Ok(Limit::Between(limit.real("minAngle")?, limit.real("maxAngle")?))
}

/// A number that counts only if its part of the joint is switched on.
fn when_enabled(atom: Fields, name: &str) -> Result<f32> {
    if atom.flag("isEnabled")? { atom.real(name) } else { Ok(0.0) }
}

/// How far an axis can lean.
fn lean(limit: Fields) -> Result<Option<Lean>> {
    /// Says that the angles are 0 where the axes are at a right angle, and grow as they come together.
    const FROM_RIGHT_ANGLE: usize = 1;

    if !limit.flag("isEnabled")? {
        return Ok(None);
    }
    let (min, max) = (limit.real("minAngle")?, limit.real("maxAngle")?);
    let (min, max) = if limit.number("angleMeasurementMode")? == FROM_RIGHT_ANGLE {
        (FRAC_PI_2 - max, FRAC_PI_2 - min)
    } else {
        (min, max)
    };
    let axis = |name| {
        let axis = limit.number(name)?;
        if axis < 3 { Ok(axis as u8) } else { Err(invalid(&limit.0, "there are only three axes")) }
    };
    // Some files have -100 for no limit.
    let angles = (min.clamp(0.0, PI), max.clamp(0.0, PI));
    Ok(Some(Lean { axes: [axis("twistAxisInA")?, axis("refAxisInB")?], angles }))
}

fn motor(motor: Option<Fields>, unit: f32) -> Result<Option<Motor>> {
    let Some(motor) = motor else { return Ok(None) };
    Ok(Some(Motor {
        torque: (motor.real("minForce")? * unit, motor.real("maxForce")? * unit),
        stiffness: motor.real("tau")?,
        damping: motor.real("damping")?,
        speed_by_distance: motor.real("proportionalRecoveryVelocity")?,
        least_speed: motor.real("constantRecoveryVelocity")?,
    }))
}
