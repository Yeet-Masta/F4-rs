//! What is asked of an engine, as text for a log: the same lines that Havok has for its own commands.
//!
//! Lengths are in meters here, as in Havok. [`Command::of`] converts what the game asks.

use std::fmt;

use f4_core::debug::Line;
use glam::{Mat3, Quat, Vec3};
use slotmap::Key;

use crate::{
    BodyKey, METER, Velocity,
    body::{Change, Filter, Motion, Pose},
    engine::{Pivot, Waking},
};

/// Something that an engine is asked to do with a body.
///
/// Bodies, motions, materials and properties are numbers here, as in the text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Command {
    /// Make a body that moves in some way.
    Create {
        /// The body.
        body: u32,
        /// What moves it.
        motion: u32,
    },
    /// Put a body into the world.
    Add {
        /// The body.
        body: u32,
        /// How that is done.
        mode: i32,
        /// What else is done.
        flags: u8,
        /// Whether no more follow.
        is_last: bool,
    },
    /// Forget a body.
    Destroy(u32),
    /// Take a body out of the world.
    Remove {
        /// The body.
        body: u32,
        /// Whether no more follow.
        is_last: bool,
    },
    /// Let a body move with another one.
    Attach {
        /// The body.
        body: u32,
        /// The other one.
        to: u32,
        /// What happens to the weight.
        weighing: i32,
    },
    /// Let a body move by itself again.
    Detach {
        /// The body.
        body: u32,
        /// What happens to the weight.
        weighing: i32,
    },
    /// Put a body somewhere.
    Place {
        /// The body.
        body: u32,
        /// Where.
        pose: Pose,
        /// What that does to others.
        waking: Waking,
    },
    /// Put a body somewhere without turning it.
    Move {
        /// The body.
        body: u32,
        /// Where.
        position: Vec3,
        /// What that does to others.
        waking: Waking,
    },
    /// Turn a body.
    Turn {
        /// The body.
        body: u32,
        /// How it is turned then.
        rotation: Quat,
        /// What stays where it is.
        pivot: Pivot,
        /// What that does to others.
        waking: Waking,
    },
    /// Give a body a speed.
    SetVelocity(u32, Velocity),
    /// Give a body a speed, and let it turn as it does.
    SetLinearVelocity(u32, Vec3),
    /// Let a body turn this fast.
    SetAngularVelocity(u32, Vec3),
    /// Hit a body in its center.
    Push(u32, Vec3),
    /// Hit a body so that it only turns.
    Twist(u32, Vec3),
    /// Hit a body somewhere.
    PushAt {
        /// The body.
        body: u32,
        /// How hard.
        impulse: Vec3,
        /// Where.
        point: Vec3,
    },
    /// Give a body the speed that some point of it has then.
    SetVelocityAt {
        /// The body.
        body: u32,
        /// How fast.
        velocity: Vec3,
        /// Which point.
        point: Vec3,
    },
    /// Let a body go back by a part of the last step.
    TakeBack(u32, f32),
    /// Let something else move a body.
    SetMotion {
        /// The body.
        body: u32,
        /// What moves it.
        motion: u32,
    },
    /// Give a body another mass, or a density if it is negative.
    SetMass(u32, f32),
    /// Give a body another center of mass.
    SetCenter(u32, Vec3),
    /// Give a body another form.
    SetShape(u32, i32),
    /// Give a body other limits and losses of speed.
    SetProperties(u32, u16),
    /// Let a body be made of something else.
    SetMaterial {
        /// The body.
        body: u32,
        /// The material.
        material: u16,
        /// What happens to contacts that are known.
        contacts: u8,
    },
    /// Let contacts of a body be handled in another way.
    SetQuality {
        /// The body.
        body: u32,
        /// The way.
        quality: u8,
        /// What happens to contacts that are known.
        contacts: u8,
    },
    /// Let a body move again.
    Wake(u32),
    /// Let a body rest.
    Sleep(u32),
    /// Let a body collide with other things, by the number that Havok has for a [`Filter`].
    SetFilter(u32, u32),
    /// Switch something about a body on or off.
    SetFlags {
        /// The body.
        body: u32,
        /// Whether on.
        is_on: bool,
        /// A bit for each.
        flags: u32,
    },
    /// Find all contacts of a body anew.
    FindContacts(u32),
    /// Look whether the contacts of a body still hold.
    CheckContacts(u32),
    /// Allow or forbid that a body comes to rest.
    AllowRest(u32, bool),
    /// Look for contacts of a body from farther away.
    LookAhead {
        /// The body.
        body: u32,
        /// From how far.
        distance: f32,
        /// How fast something comes, so that its box gets larger in this direction.
        velocity: Vec3,
    },
    /// Let everything fall in some way.
    SetGravity(Vec3),
    /// Give a material this much friction.
    SetFriction(u16, f32),
    /// Let a material bounce this much.
    SetBounce(u16, f32),
}

impl Command {
    /// What the game asks with a [`Change`]. Some changes have no command of their own in Havok: these are nothing.
    pub fn of(body: BodyKey, change: &Change) -> Option<Self> {
        let body = number(body);
        Some(match *change {
            Change::Pose(pose) => {
                Self::Place { body, pose: Pose { position: pose.position / METER, ..pose }, waking: Waking::All }
            }
            Change::Velocity(Velocity { linear, angular }) => {
                Self::SetVelocity(body, Velocity { linear: linear / METER, angular })
            }
            Change::Push { impulse, at: None } => Self::Push(body, impulse / METER),
            Change::Push { impulse, at: Some(point) } => {
                Self::PushAt { body, impulse: impulse / METER, point: point / METER }
            }
            // A torque has the square of a length in it.
            Change::Turn(impulse) => Self::Twist(body, impulse / METER / METER),
            Change::Mass(kilograms) => Self::SetMass(body, kilograms),
            Change::Filter(filter) => Self::SetFilter(body, bits(filter)),
            Change::Wake => Self::Wake(body),
            Change::Sleep => Self::Sleep(body),
            Change::MoveTo { .. }
            | Change::Scale(_)
            | Change::Motion(Motion::Fixed | Motion::Keyframed | Motion::Dynamic) => return None,
        })
    }
}

/// The bits of a filter, as files and the game have them.
fn bits(Filter { layer, part, group, is_linked, is_off }: Filter) -> u32 {
    u32::from(layer)
        | u32::from(part) << 8
        | u32::from(is_off) << 14
        | u32::from(is_linked) << 15
        | u32::from(group) << 16
}

/// The number that Havok would give a body: the index of its key.
fn number(body: BodyKey) -> u32 {
    body.data().as_ffi() as u32
}

impl fmt::Display for Command {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Self::Create { body, motion } => write!(f, "createBody Id={body} motionId={motion}"),
            Self::Add { body, mode, flags, is_last } => {
                write!(f, "addBody Id={body} additionMode={mode} additionFlags={flags} isLastInBatch={is_last}")
            }
            Self::Destroy(body) => write!(f, "destroyBody Id={body}"),
            Self::Remove { body, is_last } => write!(f, "removeBody Id={body} isLastInBatch={is_last}"),
            Self::Attach { body, to, weighing } => write!(f, "attachBody Id={body} to {to} updateInertia={weighing}"),
            Self::Detach { body, weighing } => write!(f, "detachBody Id={body} updateInertia={weighing}"),
            Self::Place { body, pose: Pose { position, rotation }, waking } => {
                let behavior = activation(waking);
                let (rows, position) = (Rows(Mat3::from_quat(rotation)), Parts(position));
                write!(f, "setBodyTransform Id={body} transform={rows}{position} activationBehavior={behavior}")
            }
            Self::Move { body, position, waking } => {
                let (position, behavior) = (Parts(position), activation(waking));
                write!(f, "setBodyPosition Id={body} position={position} activationBehavior={behavior}")
            }
            Self::Turn { body, rotation, pivot, waking } => {
                let [x, y, z, w] = rotation.to_array();
                let pivot = match pivot {
                    Pivot::Origin => 0,
                    Pivot::Center => 1,
                };
                write!(f, "setBodyOrientation Id={body} orientation=[{x:.6},{y:.6},{z:.6},({w:.6})]")?;
                write!(f, " pivot={pivot} activationBehavior={}", activation(waking))
            }
            Self::SetVelocity(body, Velocity { linear, angular }) => {
                let [linear, angular] = [linear, angular].map(Parts);
                write!(f, "setBodyVelocity Id={body} linearVelocity={linear} angularVelocity={angular}")
            }
            Self::SetLinearVelocity(body, velocity) => {
                write!(f, "setBodyLinearVelocity Id={body} linearVelocity={}", Parts(velocity))
            }
            Self::SetAngularVelocity(body, velocity) => {
                write!(f, "setBodyAngularVelocity Id={body} angularVelocity={}", Parts(velocity))
            }
            Self::Push(body, impulse) => write!(f, "applyLinearImpulse Id={body} impulse={}", Parts(impulse)),
            Self::Twist(body, impulse) => write!(f, "applyAngularImpulse Id={body} impulse={}", Parts(impulse)),
            Self::PushAt { body, impulse, point } => {
                write!(f, "applyPointImpulse Id={body} impulse={} position={}", Parts(impulse), Parts(point))
            }
            Self::SetVelocityAt { body, velocity, point } => {
                write!(f, "setPointVelocity Id={body} velocity={} position={}", Parts(velocity), Parts(point))
            }
            Self::TakeBack(body, part) => write!(f, "reintegrateBody Id={body} t={part:.6}"),
            Self::SetMotion { body, motion } => write!(f, "setBodyMotion Id={body} motionId={motion}"),
            Self::SetMass(body, mass) => write!(f, "setBodyMass Id={body} massOrNegativeDensity={mass:.6}"),
            Self::SetCenter(body, center) => write!(f, "setBodyCenterOfMass Id={body} com={}", Parts(center)),
            Self::SetShape(body, shape) => write!(f, "setBodyShape Id={body} shape={shape}"),
            Self::SetProperties(body, properties) => {
                write!(f, "setBodyMotionProperties Id={body} propertiesId={properties}")
            }
            Self::SetMaterial { body, material, contacts } => {
                write!(f, "setBodyMaterial Id={body} materialId={material} cacheBehavior={contacts}")
            }
            Self::SetQuality { body, quality, contacts } => {
                write!(f, "setBodyQuality Id={body} qualityId={quality} cacheBehavior={contacts}")
            }
            Self::Wake(body) => write!(f, "activateBody Id={body}"),
            Self::Sleep(body) => write!(f, "deactivateBody Id={body}"),
            Self::SetFilter(body, filter) => write!(f, "setBodyCollisionFilterInfo Id={body} filterInfo={filter}"),
            Self::SetFlags { body, is_on, flags } => {
                let action = if is_on { "enable" } else { "disable" };
                write!(f, "updateBodyFlagsCommand Id={body} {action} flags={flags}")
            }
            Self::FindContacts(body) => write!(f, "rebuildBodyCollisionCaches Id={body}"),
            Self::CheckContacts(body) => write!(f, "updateBodyCollisionCaches Id={body}"),
            Self::AllowRest(body, is_allowed) => {
                write!(f, "enableBodyDeactivationCommand Id={body} value={is_allowed}")
            }
            Self::LookAhead { body, distance, velocity } => {
                write!(f, "setBodyCollisionLookAheadDistance Id={body} distance={distance:.6}")?;
                write!(f, " tempExpansionVelocity={}", Parts(velocity))
            }
            Self::SetGravity(gravity) => write!(f, "setGravity {}", Parts(gravity)),
            Self::SetFriction(material, friction) => {
                write!(f, "setMaterialFriction Id={material} dynamicFriction={friction:.6}")
            }
            Self::SetBounce(material, bounce) => {
                write!(f, "setMaterialRestitution Id={material} restitution={bounce:.6}")
            }
        }
    }
}

/// Where two bodies touch that the solver has to keep from going through each other within a step.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EarlyContact {
    /// The bodies.
    pub bodies: [u32; 2],
    /// The direction from the second to the first one.
    pub normal: Vec3,
    /// The corners of the area where they touch.
    pub points: [Vec3; 4],
}

impl fmt::Display for EarlyContact {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [first, second] = self.bodies;
        write!(f, "hknpMotionWeldTOICommand bodyIds={first},{second} normal={}", Parts(self.normal))?;
        for (number, &point) in self.points.iter().enumerate() {
            write!(f, " pos{number}={}", Parts(point))?;
        }
        Ok(())
    }
}

/// What an engine tells itself within a step, from one part of the work to the next.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Note {
    /// A body came into another [cell](crate::engine::cells).
    CellChanged {
        /// The body.
        body: u32,
        /// The cell that it was in.
        from: u8,
        /// The cell that it is in now.
        to: u8,
    },
    /// Forces were too large, and were made smaller by this factor.
    ForcesClipped(f32),
    /// It has to be checked whether two bodies really touch, one of which is a trigger.
    CheckTrigger([u32; 2]),
    /// Two bodies could go through each other.
    Early(EarlyContact),
    /// There are new contacts with a body.
    NewContacts(u32),
}

impl fmt::Display for Note {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::CellChanged { body, from, to } => {
                write!(f, "CellIndexModifiedCommand Id={body} OldCellIndex={from} NewCellIndex={to}")
            }
            Self::ForcesClipped(factor) => write!(f, "hknpAtomSolverForceClippedCommand factor={factor:.6}"),
            Self::CheckTrigger([one, other]) => {
                write!(f, "hknpValidateTriggerEventCommand id[0]={one} id[1]={other}")
            }
            Self::Early(contact) => contact.fmt(f),
            Self::NewContacts(body) => write!(f, "hknpAddContactConstraintRangeCommand idA={body}"),
        }
    }
}

/// A line of a [drawing](f4_core::debug::Drawing) as text.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DrawnLine(pub Line);

impl fmt::Display for DrawnLine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Line { ends: [start, end], color } = self.0;
        write!(f, "hkDebugLineCommand Start={} End={} Color={}", Parts(start), Parts(end), color.to_bits())
    }
}

/// What a change of place does to others, as Havok counts it.
fn activation(waking: Waking) -> u8 {
    match waking {
        Waking::Nobody => 0,
        Waking::All => 1,
        Waking::Changed => 2,
    }
}

/// A vector, with the fourth number that all of Havok's have.
struct Parts(Vec3);

impl fmt::Display for Parts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let [x, y, z] = self.0.to_array().map(Short);
        write!(f, "[{x},{y},{z},0]")
    }
}

/// The rows of a rotation.
struct Rows(Mat3);

impl fmt::Display for Rows {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for row in 0..3 {
            let Vec3 { x, y, z } = self.0.row(row);
            writeln!(f, "|{x:.6},{y:.6},{z:.6}|")?;
        }
        Ok(())
    }
}

/// A number with its first six digits, and a power of ten if it is very large or small. C calls that `%g`.
struct Short(f32);

impl fmt::Display for Short {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        const DIGITS: i32 = 6;
        let number = f64::from(self.0);
        if number == 0.0 || !number.is_finite() {
            return write!(f, "{number}");
        }
        // Rounding can make it a digit longer, so that the power comes from the rounded number.
        let text = format!("{number:.*e}", DIGITS as usize - 1);
        let (digits, power) = text.split_once('e').unwrap_or((&text, "0"));
        let power: i32 = power.parse().unwrap_or(0);
        let without_zeros = |text: &str| {
            if text.contains('.') {
                text.trim_end_matches('0').trim_end_matches('.').to_owned()
            } else {
                text.to_owned()
            }
        };
        if (-4..DIGITS).contains(&power) {
            f.write_str(&without_zeros(&format!("{number:.*}", (DIGITS - 1 - power) as usize)))
        } else {
            let sign = if power < 0 { '-' } else { '+' };
            write!(f, "{}e{sign}{:02}", without_zeros(digits), power.abs())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_the_game_asks_is_in_meters() {
        let body = BodyKey::default();
        let push = Change::Push { impulse: Vec3::X * METER, at: Some(Vec3::Z * METER * 2.0) };
        let text = Command::of(body, &push).map(|command| command.to_string());
        let number = number(body);
        assert_eq!(text, Some(format!("applyPointImpulse Id={number} impulse=[1,0,0,0] position=[0,0,2,0]")));
        assert_eq!(Command::of(body, &Change::Scale(2.0)), None);
    }

    #[test]
    fn numbers_have_six_digits() {
        let texts =
            [0.1, -1234.567, 999_999.5, 1e-5, 0.000_123_456_78, 3e20, 100.0].map(|number| Short(number).to_string());
        assert_eq!(texts, ["0.1", "-1234.57", "1e+06", "1e-05", "0.000123457", "3e+20", "100"]);
    }
}
