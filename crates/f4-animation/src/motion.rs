//! How an animation moves the whole actor.

use f4_formats::{Result, hkx::Object};
use glam::{Quat, Vec3, Vec4, Vec4Swizzles};

use crate::{members::Members, pose::Placement};

/// The way of an actor while an animation plays.
///
/// The bones stay around the origin, also when somebody walks. Where the actor goes is kept apart from them, here.
#[derive(Clone, Debug, PartialEq)]
pub struct Motion {
    /// The axis about which the actor turns.
    up: Vec3,
    /// How long it takes, in seconds.
    duration: f32,
    /// Places at even distances in time, each with the angle about `up` as its last number. There is at least one.
    samples: Box<[Vec4]>,
}

/// How much of an animation is left out at its start and at its end, in seconds.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Cut {
    /// Left out at the start.
    pub start: f32,
    /// Left out at the end.
    pub end: f32,
}

impl Motion {
    /// Reads a `hkaDefaultAnimatedReferenceFrame`.
    pub(crate) fn read(object: Object) -> Result<Self> {
        let members = Members(object);
        let samples = members.vectors("referenceFrameSamples")?.into_boxed_slice();
        if samples.is_empty() {
            return Err(members.invalid("a motion needs a place"));
        }
        Ok(Self { up: members.vector("up")?.xyz(), duration: members.real("duration")?, samples })
    }

    /// How long it takes, in seconds.
    pub fn duration(&self) -> f32 {
        self.duration
    }

    /// Where the actor is at a time, seen from where it would be without a motion. Before the start and after the end it
    /// stands still.
    pub fn at(&self, time: f32) -> Placement {
        let last = self.samples.len() - 1;
        let sample = if time >= self.duration {
            self.samples[last]
        } else {
            let position = (time / self.duration * last as f32).max(0.0);
            let index = (position as usize).min(last);
            self.samples[index].lerp(self.samples[last.min(index + 1)], position - index as f32)
        };
        Placement { translation: sample.xyz(), rotation: Quat::from_axis_angle(self.up, sample.w), scale: Vec3::ONE }
    }

    /// How the actor moves from one time to another, seen from where it is at the first.
    ///
    /// `loops` says how often the animation has started again between them. It is negative for one that plays backwards.
    pub fn between(&self, from: f32, to: f32, loops: i32, cut: Cut) -> Placement {
        /// Rotations whose numbers differ by no more than this count as the same.
        const SAME: f32 = 0.001;

        let end = self.duration - cut.end;
        if cut.start >= end {
            return Placement::IDENTITY;
        }
        let inside = |time: f32| time.min(end).max(cut.start);
        let start = self.at(inside(from));
        let mut goal = self.at(inside(to));
        if loops != 0 {
            // The original takes it that a motion starts at the origin, unless something is cut off there. The game's own
            // do, but for tiny turns.
            let end = self.at(end);
            let cycle = if cut.start == 0.0 { end } else { self.at(cut.start).inverse() * end };
            // If the goal is turned just like a whole cycle, mostly because nothing turns at all, the original does not
            // add up the turns of the loops.
            let keeps_rotation = loops > 0 && cycle.rotation.abs_diff_eq(goal.rotation, SAME);
            let step = if loops > 0 { cycle } else { cycle.inverse() };
            for _ in 0..loops.unsigned_abs() {
                goal = step * goal;
                if keeps_rotation {
                    goal.rotation = cycle.rotation;
                }
            }
        }
        Placement { scale: Vec3::ONE, ..start.inverse() * goal }
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{FRAC_PI_2, FRAC_PI_4};

    use glam::{Quat, Vec3, Vec4};

    use super::{Cut, Motion};
    use crate::pose::Placement;

    /// Two units along y in two seconds, then a quarter turn to the left in two more.
    fn walk_and_turn() -> Motion {
        let samples = [Vec4::ZERO, Vec4::new(0.0, 2.0, 0.0, 0.0), Vec4::new(0.0, 2.0, 0.0, FRAC_PI_2)];
        Motion { up: Vec3::Z, duration: 4.0, samples: samples.into() }
    }

    fn assert_near(motion: Placement, translation: [f32; 3], angle: f32) {
        let rotation = Quat::from_rotation_z(angle);
        assert!(motion.translation.abs_diff_eq(translation.into(), 1e-5), "{motion:?}");
        assert!(motion.rotation.abs_diff_eq(rotation, 1e-5) || motion.rotation.abs_diff_eq(-rotation, 1e-5));
        assert_eq!(motion.scale, Vec3::ONE);
    }

    #[test]
    fn samples_are_at_even_distances() {
        let motion = walk_and_turn();
        assert_near(motion.at(-1.0), [0.0; 3], 0.0);
        assert_near(motion.at(1.0), [0.0, 1.0, 0.0], 0.0);
        assert_near(motion.at(3.0), [0.0, 2.0, 0.0], FRAC_PI_4);
        assert_near(motion.at(4.0), [0.0, 2.0, 0.0], FRAC_PI_2);
        assert_near(motion.at(9.0), [0.0, 2.0, 0.0], FRAC_PI_2);
    }

    #[test]
    fn a_loop_goes_on_from_the_end() {
        let motion = walk_and_turn();
        // To the end, and then one unit along what is now forward: to the left.
        assert_near(motion.between(0.0, 1.0, 1, Cut::default()), [-1.0, 2.0, 0.0], FRAC_PI_2);
        // The same way back.
        let back = motion.between(1.0, 0.0, -1, Cut::default());
        assert_near(motion.between(0.0, 1.0, 1, Cut::default()) * back, [0.0; 3], 0.0);
    }

    #[test]
    fn loops_count_from_the_origin() {
        let samples = [Vec4::new(1.0, 0.0, 0.0, 0.0), Vec4::new(1.0, 2.0, 0.0, 0.0)];
        let motion = Motion { up: Vec3::Z, duration: 1.0, samples: samples.into() };
        // The way from the start to the end is only along y.
        assert_near(motion.between(0.0, 0.0, 1, Cut::default()), [1.0, 2.0, 0.0], 0.0);
        assert_near(motion.between(0.5, 0.5, 1, Cut { start: 0.5, end: 0.0 }), [0.0, 1.0, 0.0], 0.0);
    }

    #[test]
    fn turns_do_not_add_up_at_the_end_of_a_cycle() {
        let motion = walk_and_turn();
        assert_near(motion.between(0.0, 4.0, 1, Cut::default()), [-2.0, 2.0, 0.0], FRAC_PI_2);
        assert_near(motion.between(0.0, 3.0, 1, Cut::default()), [-2.0, 2.0, 0.0], FRAC_PI_2 + FRAC_PI_4);
    }

    #[test]
    fn what_is_cut_off_does_not_move_the_actor() {
        let motion = walk_and_turn();
        let cut = Cut { start: 1.0, end: 1.0 };
        assert_near(motion.between(0.0, 9.0, 0, cut), [0.0, 1.0, 0.0], FRAC_PI_4);
        assert_near(motion.between(0.0, 9.0, 0, Cut { start: 2.0, end: 2.0 }), [0.0; 3], 0.0);
    }

    #[test]
    fn a_motion_without_a_duration_stands_still() {
        let motion = Motion { duration: 0.0, ..walk_and_turn() };
        assert_near(motion.at(0.0), [0.0, 2.0, 0.0], FRAC_PI_2);
        assert_near(motion.at(-1.0), [0.0; 3], 0.0);
        assert_near(motion.at(f32::NAN), [0.0; 3], 0.0);
    }
}
