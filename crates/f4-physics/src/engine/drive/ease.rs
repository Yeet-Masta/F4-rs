//! Limits of joints that are wider at first.

use crate::{
    SystemKey,
    body::{Joint, Limit},
    engine::{Engine, joint::Held},
};

/// Joints whose limits come back bit by bit.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Easing {
    /// How many seconds that takes.
    seconds: f32,
    passed: f32,
}

impl Engine {
    /// Lets the joints of a system be bent as much as they are now, and takes that back bit by bit. So limbs that an
    /// animation has bent too much do not jump.
    ///
    /// Without any time, all limits are as before at once.
    pub fn ease_joints(&mut self, system: SystemKey, seconds: f32) {
        let Some(mut group) = self.groups.remove(system) else { return };
        for held in &mut group.joints {
            held.restore_limits(1.0);
            // As in the original, one that can break does not give way.
            if seconds > 0.0 && held.joint.strength.is_none() {
                let places = self.places_of(held);
                held.widen_limits(places);
            }
        }
        group.easing = (seconds > 0.0).then_some(Easing { seconds, passed: 0.0 });
        self.groups.insert(system, group);
    }

    /// Takes the wider limits of all joints back a bit, as some time passes.
    pub(in crate::engine) fn narrow_limits(&mut self, seconds: f32) {
        for group in self.groups.values_mut() {
            let Some(easing) = &mut group.easing else { continue };
            let part = seconds / (easing.seconds - easing.passed);
            easing.passed += seconds;
            let is_over = easing.passed >= easing.seconds;
            for held in &mut group.joints {
                held.restore_limits(if is_over { 1.0 } else { part });
            }
            if is_over {
                group.easing = None;
            }
        }
    }
}

impl Held {
    /// Takes the limits a part of the way back to where they were before they were widened.
    fn restore_limits(&mut self, part: f32) {
        let Some(own) = self.own_limits else { return };
        if part >= 1.0 {
            (self.joint.turn, self.joint.lean) = own;
            self.own_limits = None;
            return;
        }
        let Joint { turn, lean, .. } = &mut self.joint;
        for (turn, own) in turn.iter_mut().zip(own.0) {
            if let (Limit::Between(least, most), Limit::Between(own_least, own_most)) = (turn, own) {
                *least += (own_least - *least) * part;
                *most += (own_most - *most) * part;
            }
        }
        for (lean, own) in lean.iter_mut().flatten().zip(own.1.iter().flatten()) {
            lean.angles.0 += (own.angles.0 - lean.angles.0) * part;
            lean.angles.1 += (own.angles.1 - lean.angles.1) * part;
        }
    }
}
