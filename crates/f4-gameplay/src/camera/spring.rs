//! Values that swing softly to a goal and stop there without going past it.

use std::ops::{Add, Mul, Sub};

/// A value that follows a goal as if a spring pulled it, damped just enough not to swing past.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Spring<T> {
    /// Where it is.
    pub position: T,
    /// How far it moves in a second.
    pub velocity: T,
    /// How hard the spring pulls. With 0, it does not pull at all.
    pub strength: f32,
}

impl<T: Default> Default for Spring<T> {
    fn default() -> Self {
        Self::at(T::default())
    }
}

impl<T: Default> Spring<T> {
    /// One that rests at a place.
    pub fn at(position: T) -> Self {
        Self { position, velocity: T::default(), strength: 1.0 }
    }
}

impl<T: Copy + Add<Output = T> + Sub<Output = T> + Mul<f32, Output = T>> Spring<T> {
    /// Lets some time pass, in seconds.
    pub fn follow(&mut self, goal: T, seconds: f32) {
        let frequency = self.strength.sqrt();
        let away = self.position - goal;
        let decay = (-(frequency * seconds)).exp();
        let offset = (away + (self.velocity + away * frequency) * seconds) * decay;
        self.velocity = (self.velocity - (self.velocity * frequency + away * self.strength) * seconds) * decay;
        self.position = goal + offset;
    }
}

#[cfg(test)]
mod tests {
    use super::Spring;

    #[test]
    fn it_comes_to_rest_at_the_goal_and_never_goes_past() {
        let mut spring = Spring { strength: 10.0, ..Spring::at(0.0f32) };
        for _ in 0..200 {
            let before = spring.position;
            spring.follow(5.0, 0.05);
            assert!(spring.position >= before && spring.position <= 5.0);
        }
        assert!((spring.position - 5.0).abs() < 1e-3);
    }
}
