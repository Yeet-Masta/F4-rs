//! Questions about how somebody moves and lies.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use f4_ai::conditions::{ParameterKind::Number, Question};
use f4_core::maths;
use f4_world::ActorKey;
use glam::Vec3;

use super::{Function, axis, one, people::movement::Movement, subject};

/// What these questions have to know. Most of it says [`Movement`].
pub trait Motion: Movement {
    /// In which direction somebody moves, in radians from where they look. It can be many turns.
    fn moving_toward(&self, actor: ActorKey) -> f32;

    /// How fast the body of somebody moves along each axis of the world, in meters in a second. Nothing without a body.
    fn velocity(&self, actor: ActorKey) -> Option<Vec3>;

    /// Whether somebody turns.
    fn is_turning(&self, actor: ActorKey) -> bool;

    /// Whether somebody sprints.
    fn is_sprinting(&self, actor: ActorKey) -> bool;

    /// Whether somebody is on a path.
    fn is_on_path(&self, actor: ActorKey) -> bool;

    /// How somebody lies, as their spine says. Nothing without one.
    fn posture(&self, actor: ActorKey) -> Option<Posture>;

    /// How somebody was bumped into last, if they do something now.
    fn bump(&self, actor: ActorKey) -> Option<Bump>;

    /// Why somebody who flies has to land.
    fn landing(&self, actor: ActorKey) -> Option<Landing>;

    /// How high the thing is that somebody uses.
    fn height_of_used(&self, actor: ActorKey) -> f32;
}

/// How somebody lies.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Posture {
    /// On their back.
    pub faces_up: bool,
    /// On their right side.
    pub is_left_up: bool,
}

/// How somebody was bumped into.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bump {
    /// Its kind, as a number of the game.
    pub kind: u32,
    /// From where it came, in radians.
    pub direction: f32,
}

/// Why somebody has to land.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Landing {
    /// They want to be down soon.
    Hasty,
    /// They fall.
    Crash,
}

/// As the game has it, which is a little less than it should be.
const DEGREES_IN_RADIAN: f32 = 57.295_776;

/// The function with this number, if it is about these.
pub(super) fn function<W: Motion>(id: u16) -> Option<Function<W>> {
    Some(match id {
        25 => Function::<W>::how_much("IsMoving", side),
        81 => Function::<W>::whether("IsRotating", W::is_turning),
        // Without a spine both are true.
        106 => Function::<W>::whether("IsFacingUp", |world, actor| {
            world.posture(actor).is_none_or(|posture| posture.faces_up)
        }),
        274 => Function::<W>::whether("IsSmallBump", |world, actor| {
            /// What the game calls a small bump. It is also the number of no bump at all.
            const SMALL: u32 = 0;

            world.bump(actor).is_some_and(|bump| bump.kind == SMALL)
        }),
        285 => Function::<W>::whether("IsLeftUp", |world, actor| {
            world.posture(actor).is_none_or(|posture| posture.is_left_up)
        }),
        446 => Function::<W>::asked("GetVelocity", |world, question| {
            const UNITS_IN_METER: f32 = 69.991_25;

            let velocity = subject(world, question).and_then(|actor| world.velocity(actor));
            velocity.zip(axis(question, 0)).map_or(0.0, |(velocity, axis)| velocity[axis] * UNITS_IN_METER)
        })
        .with(one(Number)),
        568 => Function::<W>::whether("IsSprinting", W::is_sprinting),
        642 => Function::<W>::how_much("GetLastBumpDirection", |world, actor| {
            world.bump(actor).map_or(0.0, |bump| in_degrees(bump.direction))
        }),
        646 => {
            Function::<W>::whether("GetIsCrashLandRequest", |world, actor| world.landing(actor) == Some(Landing::Crash))
        }
        647 => {
            Function::<W>::whether("GetIsHastyLandRequest", |world, actor| world.landing(actor) == Some(Landing::Hasty))
        }
        680 => Function::<W>::how_much("GetActivationHeight", W::height_of_used),
        683 => Function::<W>::how_much("GetPathingCurrentSpeed", |world, actor| {
            world.path(actor).map_or(0.0, |path| path.velocity.length())
        }),
        684 => Function::<W>::asked("GetPathingCurrentSpeedAngle", angle_of_speed).with(one(Number)),
        704 => Function::<W>::whether("IsPathing", W::is_on_path),
        _ => return None,
    })
}

/// To which side somebody moves: 1 forward, 2 back, 3 left, 4 right, and 0 if they stand or are very slow.
fn side(world: &impl Motion, actor: ActorKey) -> f32 {
    /// In game units in a second.
    const LEAST_SPEED: f32 = 5.0;
    /// Less than this from where they look is forward.
    const FORWARD: f32 = FRAC_PI_4;
    /// More than this is back.
    const BACK: f32 = 3.0 * FRAC_PI_4;

    let speed = world.speed(actor);
    if speed.is_nan() || speed < LEAST_SPEED {
        return 0.0;
    }
    match within_half_turns(world.moving_toward(actor)) {
        angle if angle.abs() < FORWARD => 1.0,
        angle if angle > 0.0 && angle < BACK => 4.0,
        angle if angle <= 0.0 && angle > -BACK => 3.0,
        _ => 2.0,
    }
}

/// The same angle between minus and plus half a turn.
fn within_half_turns(angle: f32) -> f32 {
    if angle > PI {
        (angle + PI) % TAU - PI
    } else if angle < -PI {
        (angle - PI) % TAU + PI
    } else {
        angle
    }
}

/// An angle in degrees, between 0 and a whole turn.
fn in_degrees(radians: f32) -> f32 {
    const TURN: f32 = 360.0;

    match DEGREES_IN_RADIAN * radians {
        angle if angle > TURN => angle % TURN,
        angle if angle < 0.0 => angle % TURN + TURN,
        angle => angle,
    }
}

/// For X, how far somebody goes up or down on their path now; for Z, in which direction they go. In degrees.
fn angle_of_speed(world: &impl Motion, question: &Question<'_>) -> f32 {
    let Some(path) = subject(world, question).and_then(|actor| world.path(actor)) else { return 0.0 };
    let velocity = path.velocity;
    let angle = match axis(question, 0) {
        Some(0) => {
            let steepness = angle_from_level(velocity);
            if velocity.z > 0.0 { -steepness } else { steepness }
        }
        Some(2) => maths::heading(velocity).unwrap_or(0.0),
        _ => 0.0,
    };
    in_degrees(angle)
}

/// The angle between a vector and the ground, in radians. For no vector at all it is half a turn, as in the original.
fn angle_from_level(vector: Vec3) -> f32 {
    let flat = vector.x * vector.x + vector.y * vector.y;
    let part = flat.sqrt() / (vector.z * vector.z + flat).sqrt();
    if part > -1.0 { part.min(1.0).acos() } else { PI }
}

#[cfg(test)]
mod tests {
    use super::{FRAC_PI_4, PI, Vec3, angle_from_level, in_degrees, within_half_turns};

    #[test]
    fn angles_end_at_half_a_turn() {
        assert_eq!([PI, -PI, 1.0].map(within_half_turns), [PI, -PI, 1.0]);
        // A little more than half a turn to one side is a little less to the other.
        assert!((within_half_turns(PI + 0.5) - (0.5 - PI)).abs() < 1e-5);
        assert!((within_half_turns(-PI - 0.5) - (PI - 0.5)).abs() < 1e-5);
    }

    #[test]
    fn degrees_are_within_a_turn() {
        assert!((in_degrees(-PI / 2.0) - 270.0).abs() < 0.001);
        assert!((in_degrees(5.0 * PI) - 180.0).abs() < 0.001);
    }

    #[test]
    fn steepness_is_measured_from_the_ground() {
        assert_eq!(angle_from_level(Vec3::new(3.0, 4.0, 0.0)), 0.0);
        assert!((angle_from_level(Vec3::new(0.0, 5.0, -5.0)) - FRAC_PI_4).abs() < 1e-5);
        assert_eq!(angle_from_level(Vec3::ZERO), PI);
    }
}
