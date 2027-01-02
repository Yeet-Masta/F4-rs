//! Ragdolls that go along with a pose.
//!
//! The bones of somebody are bodies with joints between them, and there are three ways to let an animation move them:
//!
//! | Way | What happens | For |
//! |---|---|---|
//! | [Held](Engine::hold) | Only the game moves the body, with [`MoveTo`](crate::Change::MoveTo) | Somebody who walks around: nothing stops their bones |
//! | [Following](Engine::follow) | The body gets a speed that brings it nearer to the pose | Somebody who was hit and goes on |
//! | [Pulled](Engine::pull) | The motor of the joint turns the body to where the pose has it, seen from the next one | Somebody who falls, and is not limp |
//!
//! Each body of a ragdoll can go its own way, and several can count for one body. What is moved in none of them falls
//! limply.
//!
//! [`Engine::ease_joints`] is for bones that are bent more than their joints allow, as after an animation.

mod ease;
mod follow;

use glam::Quat;

pub use self::follow::{Follow, Following, Most};
pub(super) use self::{ease::Easing, follow::Followed};
use super::{Engine, joint::Pull, properties::Properties};
use crate::{BodyKey, Change, Motion, SystemKey, body::Motor};

/// How the joint of a body pulls it, as seen from the next body towards the middle of a ragdoll.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pulled {
    /// How the body should be turned, seen from the other one.
    pub rotation: Quat,
    /// What the motor of the joint is like from now on.
    pub motor: Motor,
}

/// What a body was like before the game [held](Engine::hold) it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Free {
    kilograms: f32,
    inverse_inertia: glam::Vec3,
    properties: Properties,
}

impl Engine {
    /// Lets only the game move a body, or lets go of it. It is as heavy and as hard to turn then as it was before, unlike
    /// after a [change](Change::Motion), which goes by its shape.
    pub fn hold(&mut self, body: BodyKey, is_held: bool) {
        let Some(motion) = self.motion(body) else { return };
        if motion.is_keyframed() == is_held {
            return;
        }
        if is_held {
            let free = Free {
                kilograms: motion.inverse_mass.recip(),
                inverse_inertia: motion.inverse_inertia,
                properties: motion.properties,
            };
            self.make(body, Change::Motion(Motion::Keyframed));
            self.free.insert(body, free);
        } else if let Some(Free { kilograms, inverse_inertia, properties }) = self.free.remove(body) {
            self.make(body, Change::Mass(kilograms));
            let motion = self.bodies.get(body).and_then(|body| self.motions.get_mut(body.motion?));
            if let Some(motion) = motion {
                (motion.inverse_inertia, motion.properties) = (inverse_inertia, properties);
            }
        } else {
            self.make(body, Change::Motion(Motion::Dynamic));
        }
    }

    /// Lets the joints of a ragdoll pull its bodies, or not. `pulled` has what happens to each body, in the order of the
    /// system. The joint of a body is the one that has it as its first one.
    ///
    /// This has to be said in each frame, also if nothing changes: each time, motors forget how far they were behind.
    pub fn pull(&mut self, system: SystemKey, pulled: &[Option<Pulled>]) {
        let members = self.world.bodies(system);
        let Some(group) = self.groups.get_mut(system) else { return };
        for (body, pulled) in members.iter().zip(pulled) {
            let Some(held) = group.joints.iter_mut().find(|held| held.bodies.0 == *body) else { continue };
            if let (Some(motor), Some(Pulled { motor: new, .. })) = (&mut held.joint.motor, pulled) {
                *motor = *new;
            }
            held.set_pull(pulled.map(|Pulled { rotation, .. }| Pull { apart: rotation, strength: 1.0 }));
        }
    }
}
