//! How heavy things are, and how hard to turn.

use glam::{Quat, Vec3};

use super::{body::Place, rotation};
use crate::{METER, body::Mass, mass::Matter};

/// How heavy something is and how hard to turn, in meters and kilograms.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Weight {
    /// Its mass.
    pub kilograms: f32,
    /// The center of its mass.
    pub center: Vec3,
    /// How hard it is to turn around each of its [axes](Self::axes).
    pub inertia: Vec3,
    /// How the axes are turned.
    pub axes: Quat,
}

impl Weight {
    /// What nothing can move.
    pub const NONE: Self =
        Self { kilograms: f32::INFINITY, center: Vec3::ZERO, inertia: Vec3::INFINITY, axes: Quat::IDENTITY };

    /// Whether it is known how heavy it is. If not, only the game can move it.
    pub fn is_known(&self) -> bool {
        self.kilograms.is_finite()
    }

    /// The same thing if only the game moves it, and nothing that touches it.
    #[must_use]
    pub fn held(&self) -> Self {
        Self { kilograms: f32::INFINITY, inertia: Vec3::INFINITY, ..*self }
    }

    /// The same thing at a place.
    #[must_use]
    pub fn at(&self, place: &Place) -> Self {
        Self {
            center: place.point(self.center),
            axes: rotation::product(rotation::from_matrix(&place.rotation), self.axes),
            ..*self
        }
    }

    /// The same thing, but made of something heavier or lighter.
    #[must_use]
    pub fn times(&self, factor: f32) -> Self {
        Self { kilograms: self.kilograms * factor, inertia: self.inertia * factor, ..*self }
    }

    /// The same thing with another mass.
    #[must_use]
    pub fn weighing(&self, kilograms: f32) -> Self {
        Self { kilograms, ..self.times(kilograms / self.kilograms) }
    }

    /// The same thing in another size, made of the same.
    #[must_use]
    pub fn scaled(&self, size: f32) -> Self {
        let larger = self.times(size.powi(3));
        Self { center: self.center * size, inertia: larger.inertia * (size * size), ..larger }
    }

    /// The weight of several things together, or nothing if there are none. Parts with a negative mass are taken away
    /// from the others.
    pub fn of_all(parts: &[Self]) -> Option<Self> {
        let all: Matter = parts.iter().map(Matter::from).sum();
        all.weight()
    }
}

/// From what is said in units of the game.
impl From<Mass> for Weight {
    fn from(mass: Mass) -> Self {
        let inertia = mass.inertia.map_or(Vec3::INFINITY, |inertia| inertia / METER / METER);
        Self { kilograms: mass.kilograms, center: mass.center / METER, inertia, axes: mass.axes }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A block of 3 kg with these sides, whose inertia is m / 12 * (a² + b²).
    fn block(sides: Vec3) -> Weight {
        let squares = sides * sides;
        let inertia = Vec3::new(squares.y + squares.z, squares.x + squares.z, squares.x + squares.y) * 0.25;
        Weight { kilograms: 3.0, center: Vec3::ZERO, inertia, axes: Quat::IDENTITY }
    }

    fn of_all(parts: &[Weight]) -> Weight {
        Weight::of_all(parts).expect("there is something")
    }

    #[test]
    fn what_is_twice_as_large_weighs_eight_times_as_much() {
        let small = Weight { center: Vec3::X, ..block(Vec3::new(1.0, 2.0, 4.0)) };
        let large = Weight { center: Vec3::X * 2.0, ..block(Vec3::new(2.0, 4.0, 8.0)).times(8.0) };
        assert_eq!(small.scaled(2.0), large);
        assert_eq!(small.weighing(6.0), small.times(2.0));
    }

    #[test]
    fn two_halves_weigh_as_much_as_the_whole() {
        let half = block(Vec3::new(1.0, 2.0, 4.0));
        let halves = [-0.5, 0.5].map(|x| Weight { center: Vec3::new(x, 0.0, 7.0), ..half });
        let whole = of_all(&halves);
        let expected = block(Vec3::new(2.0, 2.0, 4.0)).times(2.0);
        assert_eq!((whole.kilograms, whole.center), (6.0, Vec3::Z * 7.0));
        assert!(whole.inertia.abs_diff_eq(expected.inertia, 1e-5), "{whole:?}");
        // Without the second half, the first is left.
        let first = of_all(&[whole, halves[1].times(-1.0)]);
        assert!(first.center.abs_diff_eq(halves[0].center, 1e-5) && first.inertia.abs_diff_eq(half.inertia, 1e-4));
    }

    #[test]
    fn axes_are_found_again() {
        let turned =
            Weight { axes: Quat::from_euler(glam::EulerRot::XYZ, 0.4, -0.3, 0.2), ..block(Vec3::new(1.0, 2.0, 4.0)) };
        let found = of_all(&[turned]);
        assert!(found.inertia.abs_diff_eq(turned.inertia, 1e-4), "{found:?}");
        assert!(found.axes.angle_between(turned.axes) < 1e-3);
        assert_eq!(Weight::of_all(&[]), None);
    }
}
