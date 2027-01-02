//! How things bounce off each other.

use super::Pace;
use crate::engine::contact::Mark;

/// What is remembered of a contact so that it can bounce.
///
/// Contacts are found before two bodies touch, and the solver only slows them down until they do. So how fast they came
/// has to be remembered until they have been stopped. Only then are they sent back.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounce {
    /// How fast both came together at each point, as a number below 0.
    speeds: [f32; 4],
    /// Which point each speed belongs to.
    marks: [Option<Mark>; 4],
}

impl Bounce {
    /// Takes the points of this step, and how fast both go apart there now. Returns the speed with which each point has to
    /// go back, if it has just been stopped. `weight` is how strong gravity is.
    pub fn update(
        &mut self,
        marks: [Option<Mark>; 4],
        speeds: &[f32],
        weight: f32,
        pace: &Pace,
    ) -> Option<[Option<f32>; 4]> {
        /// Things that fell for fewer steps than this do not bounce.
        const STEPS: f32 = 10.0;
        /// Something is stopped if it has no more than this part of its speed.
        const STOPPED: f32 = 0.25;
        /// By how much the remembered speeds get smaller, in meters for each second in a second.
        const FADING: f32 = 1.0;

        let came: [f32; 4] = std::array::from_fn(|point| {
            let is_known = |place: &usize| marks[point].is_some() && self.marks[*place] == marks[point];
            // Points can have the same mark, and then each keeps its own speed. If there are fewer points than before, the
            // original does not look at the last ones of the old, and forgets how fast they came.
            std::iter::once(point).chain(0..speeds.len()).find(is_known).map_or(0.0, |place| self.speeds[place])
        });
        self.marks = marks;

        let slowest = -(STEPS * weight * pace.seconds);
        let mut returns = [None; 4];
        for ((returned, &came), &speed) in returns.iter_mut().zip(&came).zip(speeds) {
            if came < slowest && speed > came * STOPPED {
                *returned = Some(-came);
            }
        }
        self.speeds = [0.0; 4];
        if returns.iter().any(Option::is_some) {
            return Some(returns);
        }
        for ((known, came), &speed) in self.speeds.iter_mut().zip(came).zip(speeds) {
            *known = (came + FADING * pace.seconds).min(speed);
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A mark for each of some corners.
    fn marks(corners: [u8; 4]) -> [Option<Mark>; 4] {
        corners.map(|corner| Some(Mark { faces: None, corner }))
    }

    #[test]
    fn what_was_stopped_goes_back() {
        let pace = Pace::new(1.0 / 60.0);
        let mut bounce = Bounce::default();
        assert_eq!(bounce.update(marks([0, 1, 2, 3]), &[-5.0, -6.0], 9.81, &pace), None);
        // The points have changed places, and one of them has been stopped.
        let returned = bounce.update(marks([1, 0, 2, 3]), &[-0.5, -4.0], 9.81, &pace);
        assert_eq!(returned, Some([Some(6.0), None, None, None]));
        assert_eq!(bounce.speeds, [0.0; 4]);
    }

    #[test]
    fn what_was_slow_stays_down() {
        // Ten steps of falling are 1.635 meters a second.
        let pace = Pace::new(1.0 / 60.0);
        for (speed, goes_back) in [(-1.63, false), (-1.64, true)] {
            let mut bounce = Bounce::default();
            bounce.update(marks([0; 4]), &[speed], 9.81, &pace);
            assert_eq!(bounce.update(marks([0; 4]), &[0.0], 9.81, &pace).is_some(), goes_back);
        }
    }

    #[test]
    fn speeds_are_forgotten_slowly() {
        let pace = Pace::new(0.5);
        let mut bounce = Bounce::default();
        bounce.update(marks([0; 4]), &[-3.0], 9.81, &pace);
        bounce.update(marks([0; 4]), &[-2.0], 9.81, &pace);
        assert_eq!(bounce.speeds[0], -2.5);
        // Another point knows nothing of it.
        bounce.update(marks([7; 4]), &[-1.0], 9.81, &pace);
        assert_eq!(bounce.speeds[0], -1.0);
    }

    #[test]
    fn a_contact_that_loses_points_forgets_the_last_ones() {
        let pace = Pace::new(1.0 / 60.0);
        let stopped = |corners| {
            let mut bounce = Bounce::default();
            bounce.update(marks([0, 1, 2, 3]), &[-5.0, -6.0, -7.0, -8.0], 9.81, &pace);
            bounce.update(marks(corners), &[0.0; 2], 9.81, &pace)
        };
        assert_eq!(stopped([1, 0, 7, 7]), Some([Some(6.0), Some(5.0), None, None]));
        assert_eq!(stopped([2, 0, 7, 7]), Some([None, Some(5.0), None, None]));
    }
}
