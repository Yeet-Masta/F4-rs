//! How wide the camera sees.

use f4_core::settings::settings;

settings! {
    /// How wide the camera sees when nothing else is going on, in degrees.
    pub struct Widths {
        /// Of the world, with a view from outside.
        world: f32 = Ini("fDefaultWorldFOV:Display", 70.0),
        /// Of the world and of one's own arms, in the first person.
        first_person: f32 = Ini("fDefault1stPersonFOV:Display", 80.0),
    }
}

/// How wide the camera sees now, in degrees.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FieldOfView {
    /// The world, without any change.
    pub world: f32,
    /// One's own arms, without any change.
    pub first_person: f32,
    /// A change that goes on slowly, such as for aiming.
    pub adjustment: f32,
    /// What [`adjustment`](Self::adjustment) goes to.
    goal: f32,
    /// How much it changes in a second.
    per_second: f32,
    /// A change that the animation of the player makes.
    pub animated: f32,
    /// Whether the changes count. They do not in a dialogue.
    pub is_adjusted: bool,
}

impl FieldOfView {
    /// How it is when a game begins.
    pub fn new(widths: &Widths) -> Self {
        Self {
            world: widths.world,
            first_person: widths.first_person,
            adjustment: 0.0,
            goal: 0.0,
            per_second: 0.0,
            animated: 0.0,
            is_adjusted: true,
        }
    }

    /// Changes the width by some degrees, within some seconds, or at once if they are not above 0.
    ///
    /// If this is already the goal, it goes on at the speed that it has.
    pub fn adjust(&mut self, goal: f32, seconds: f32) {
        if goal == self.goal {
            return;
        }
        self.goal = goal;
        if seconds <= 0.0 {
            self.adjustment = goal;
            self.per_second = 0.0;
        } else {
            self.per_second = (goal - self.adjustment) / seconds;
        }
    }

    /// Takes back all that changes the width, at once.
    pub(super) fn reset_adjustment(&mut self) {
        (self.adjustment, self.goal) = (0.0, 0.0);
    }

    /// Lets time pass, in seconds.
    pub(super) fn advance(&mut self, seconds: f32) {
        let step = seconds * self.per_second;
        if step.abs() > (self.goal - self.adjustment).abs() {
            self.adjustment = self.goal;
        } else {
            self.adjustment += step;
        }
    }

    /// How wide the world is seen.
    ///
    /// For creatures whose animations only change the view of their own arms, `arms_only` is true.
    pub fn of_world(&self, arms_only: bool) -> f32 {
        match (self.is_adjusted, arms_only) {
            (false, _) => self.world,
            (true, true) => self.world + self.adjustment,
            (true, false) => self.world + self.adjustment + self.animated,
        }
    }

    /// How wide one's own arms are seen.
    pub fn of_first_person(&self) -> f32 {
        if self.is_adjusted { self.first_person + (self.animated + self.adjustment) } else { self.first_person }
    }
}

/// The width for somebody who looks through sights that make everything `factor` times as large.
pub fn through_sights(width: f32, factor: f32) -> f32 {
    if factor <= 0.0 {
        return width;
    }
    ((width.to_radians() * 0.5).tan() / factor).atan() * 2.0 * (180.0 / std::f32::consts::PI)
}

#[cfg(test)]
mod tests {
    use super::{FieldOfView, Widths, through_sights};

    #[test]
    fn it_reaches_its_goal_in_time() {
        let mut view = FieldOfView::new(&Widths::default());
        view.adjust(-20.0, 0.5);
        view.advance(0.25);
        assert_eq!((view.of_world(false), view.of_first_person()), (60.0, 70.0));
        view.advance(0.5);
        assert_eq!(view.of_world(false), 50.0);
    }

    #[test]
    fn sights_that_enlarge_see_less() {
        assert!((through_sights(90.0, 1.0) - 90.0).abs() < 1e-4);
        // The tangent of half of it is half as large.
        assert!((through_sights(90.0, 2.0) - 53.130_1).abs() < 1e-3);
    }
}
