//! How heavy things are, and how hard to turn.

use glam::{Mat3, Quat, Vec3};

use super::body::Place;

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
            axes: (Quat::from_mat3(&place.rotation) * self.axes).normalize(),
            ..*self
        }
    }

    /// The same thing, but made of something heavier or lighter.
    #[must_use]
    pub fn times(&self, factor: f32) -> Self {
        Self { kilograms: self.kilograms * factor, inertia: self.inertia * factor, ..*self }
    }

    /// The inertia for axes that are not turned.
    fn tensor(&self) -> Mat3 {
        let axes = Mat3::from_quat(self.axes);
        axes * Mat3::from_diagonal(self.inertia) * axes.transpose()
    }

    /// The weight of several things together. Parts with a negative mass are taken away from the others.
    pub fn of_all(parts: &[Self]) -> Self {
        let kilograms: f32 = parts.iter().map(|part| part.kilograms).sum();
        let center = parts.iter().map(|part| part.center * part.kilograms).sum::<Vec3>() / kilograms;
        let moved = |part: &Self| {
            let arm = part.center - center;
            let outer = Mat3::from_cols(arm * arm.x, arm * arm.y, arm * arm.z);
            part.tensor() + (Mat3::from_diagonal(Vec3::splat(arm.length_squared())) - outer) * part.kilograms
        };
        let (inertia, axes) = principal_axes(parts.iter().map(moved).fold(Mat3::ZERO, |sum, part| sum + part));
        Self { kilograms, center, inertia, axes }
    }
}

/// The axes around which something turns without wobbling, and its inertia around each.
///
/// Turns away the largest number outside of the diagonal, again and again (Jacobi's method). That is how the original
/// does it, so the axes are in the same order.
fn principal_axes(tensor: Mat3) -> (Vec3, Quat) {
    const MOST_TURNS: usize = 10;
    const PAIRS: [(usize, usize); 3] = [(0, 1), (0, 2), (1, 2)];

    let size = tensor.to_cols_array().iter().map(|part| part * part).sum::<f32>();
    let (mut tensor, mut axes) = (tensor, Mat3::IDENTITY);
    for _ in 0..MOST_TURNS {
        let off = |(row, column): (usize, usize)| tensor.col(column)[row].abs();
        let largest = PAIRS.into_iter().fold(PAIRS[0], |best, pair| if off(pair) > off(best) { pair } else { best });
        if off(largest).powi(2) < f32::EPSILON * f32::EPSILON * size {
            break;
        }
        let turn = turn_away(&tensor, largest);
        tensor = turn.transpose() * tensor * turn;
        axes *= turn;
    }
    (Vec3::new(tensor.x_axis.x, tensor.y_axis.y, tensor.z_axis.z), Quat::from_mat3(&axes).normalize())
}

/// The rotation in the plane of two axes after which neither says anything about the other.
fn turn_away(tensor: &Mat3, (first, second): (usize, usize)) -> Mat3 {
    let ratio = (tensor.col(second)[second] - tensor.col(first)[first]) / (2.0 * tensor.col(second)[first]);
    let tangent = (if ratio >= 0.0 { 1.0 } else { -1.0 }) / (ratio.abs() + (1.0 + ratio * ratio).sqrt());
    let cosine = (1.0 + tangent * tangent).sqrt().recip();
    let sine = tangent * cosine;
    let mut turn = Mat3::IDENTITY;
    turn.col_mut(first)[first] = cosine;
    turn.col_mut(second)[second] = cosine;
    turn.col_mut(second)[first] = sine;
    turn.col_mut(first)[second] = -sine;
    turn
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

    #[test]
    fn two_halves_weigh_as_much_as_the_whole() {
        let half = block(Vec3::new(1.0, 2.0, 4.0));
        let halves = [-0.5, 0.5].map(|x| Weight { center: Vec3::new(x, 0.0, 7.0), ..half });
        let whole = Weight::of_all(&halves);
        let expected = block(Vec3::new(2.0, 2.0, 4.0)).times(2.0);
        assert_eq!((whole.kilograms, whole.center), (6.0, Vec3::Z * 7.0));
        assert!(whole.inertia.abs_diff_eq(expected.inertia, 1e-5), "{whole:?}");
        // Without the second half, the first is left.
        let first = Weight::of_all(&[whole, halves[1].times(-1.0)]);
        assert!(first.center.abs_diff_eq(halves[0].center, 1e-5) && first.inertia.abs_diff_eq(half.inertia, 1e-4));
    }

    #[test]
    fn axes_are_found_again() {
        let turned =
            Weight { axes: Quat::from_euler(glam::EulerRot::XYZ, 0.4, -0.3, 0.2), ..block(Vec3::new(1.0, 2.0, 4.0)) };
        let found = Weight::of_all(&[turned]);
        assert!(found.inertia.abs_diff_eq(turned.inertia, 1e-4), "{found:?}");
        assert!(found.tensor().abs_diff_eq(turned.tensor(), 1e-4) && found.axes.angle_between(turned.axes) < 1e-3);
    }
}
