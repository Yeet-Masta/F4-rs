//! Steps of somebody whom an animation moves.

use glam::Vec3;

use super::{
    Body, Motion, Step,
    correction::{Nudge, heading_rotation},
};

/// How somebody begins to be moved by their animation.
///
/// While the animations before still blend into it, nobody may change who moves them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Handover {
    /// It has not begun, or nobody could change it anyway.
    #[default]
    None,
    /// The animations before still blend into it.
    Blending,
    /// It is done.
    Done,
}

impl Handover {
    /// Begins. Until [`Self::update`] or [`Self::end`] gives true, nobody may change who moves them.
    pub fn begin() -> Self {
        Self::Blending
    }

    /// Looks whether the animations still blend. Gives whether that has ended now.
    pub fn update(&mut self, is_blending: bool) -> bool {
        let ends = *self == Self::Blending && !is_blending;
        if ends {
            *self = Self::Done;
        }
        ends
    }

    /// Ends, as something else moves them now. Gives whether the animations still blended.
    pub fn end(&mut self) -> bool {
        std::mem::take(self) == Self::Blending
    }
}

/// The step of somebody whose animation moves them by itself: they go on as they do. If they can turn freely, the turn
/// stays what it was in `step`.
pub fn go_on(body: &Body, turns_freely: bool, step: Step) -> Step {
    Step { motion: body.motion, turn: if turns_freely { step.turn } else { body.turn } }
}

/// Somebody whose animation is added to what they do by themselves.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Animated {
    /// How it began.
    pub handover: Handover,
    /// How far the animation moved them in the last frame, in the world.
    pub moved: Nudge,
}

impl Animated {
    /// Adds how far the animation moves somebody in a frame, seen from the body, to a step.
    ///
    /// The original remembers the last movement if the animation gives none, but does not use it for the step.
    pub fn next(&mut self, step: Step, moved: Option<Nudge>, body: &Body, seconds: f32) -> Step {
        if let Some(Nudge { translation, rotation }) = moved {
            self.moved = Nudge { translation: heading_rotation(body) * translation, rotation };
        }
        let Nudge { translation, rotation } = moved.unwrap_or_default();
        let per_second = 1.0 / seconds;
        let velocity: Vec3 = step.motion.velocity() + translation * per_second;
        Step { motion: Motion::of(velocity), turn: step.turn + rotation * per_second }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use glam::Vec3;

    use super::*;
    use crate::walk::fixtures::body;

    #[test]
    fn animations_take_over_when_they_have_blended() {
        let mut handover = Handover::begin();
        assert!(!handover.update(true) && handover.update(false) && !handover.update(false));
        assert!(!handover.end() && handover == Handover::None);
        assert!(Handover::begin().end());
    }

    #[test]
    fn animations_are_added_to_steps() {
        let mut body = body();
        body.angles.z = FRAC_PI_2;
        let step = Step { motion: Motion { direction: Vec3::ZERO, speed: 30.0 }, turn: Vec3::Z };
        let moved = Nudge { translation: Vec3::Y * 2.0, rotation: Vec3::Z * 0.5 };
        let mut animated = Animated::default();
        let next = animated.next(step, Some(moved), &body, 0.1);
        assert!((next.motion.speed - 50.0).abs() < 1e-4 && (next.turn.z - 6.0).abs() < 1e-5, "{next:?}");
        // Ahead is east in the world.
        assert!(animated.moved.translation.abs_diff_eq(Vec3::X * 2.0, 1e-5), "{animated:?}");
        assert_eq!(animated.next(step, None, &body, 0.1).motion.speed, 30.0);
        assert_eq!(go_on(&body, true, step), Step { motion: body.motion, turn: Vec3::Z });
    }
}
