//! Keeps the form of thick pieces, such as a braid.

use glam::{Affine3A, Mat3A, Vec3, Vec3A};

use super::super::{Cloth, VolumeFrame, fabric::Volume};

impl Cloth {
    /// Looks where a piece is now as a whole, and pulls its particles to their places in it. `number` is that of the rule.
    pub(super) fn apply_volume(&mut self, volume: &Volume, number: usize, stiffness: f32) {
        let positions = &mut self.particles.positions;
        let frame = &mut self.frames[number];
        frame.fit(volume, positions);
        for point in &volume.moved {
            let position = &mut positions[usize::from(point.particle)];
            let wanted = frame.place.transform_point3(point.place);
            *position += (wanted - *position) * (stiffness * point.weight);
        }
    }
}

impl VolumeFrame {
    /// Puts it where the particles are on average, turned in the way that fits them best.
    fn fit(&mut self, volume: &Volume, positions: &[Vec3]) {
        let points = || volume.frame.iter().map(|point| (point, positions[usize::from(point.particle)]));
        let middle: Vec3 = points().map(|(point, position)| position * point.weight).sum();

        // How the particles lie now, against how they lie in the piece. This turns, but it also stretches.
        let mut stretched = Mat3A::ZERO;
        for (point, position) in points() {
            let weighted = Vec3A::from((position - middle) * point.weight);
            stretched += Mat3A::from_cols(weighted * point.place.x, weighted * point.place.y, weighted * point.place.z);
        }
        let turn = stretched * self.inverse_stretch(stretched);
        self.place = Affine3A { matrix3: turn, translation: middle.into() };
    }

    /// What takes the stretching out of a matrix, so that only a turn is left.
    fn inverse_stretch(&mut self, matrix: Mat3A) -> Mat3A {
        // Flat pieces are not stretched at all along one axis, which would divide by 0.
        let squares = self.diagonalize(matrix.transpose() * matrix);
        let inverse = squares.abs().map(|square| 1.0 / (square.sqrt() + f32::EPSILON));
        self.turn * Mat3A::from_diagonal(inverse.into()) * self.turn.transpose()
    }

    /// Finds the axes along which a symmetric matrix only stretches, beginning with the last ones, and by how much it does
    /// there.
    fn diagonalize(&mut self, symmetric: Mat3A) -> Vec3A {
        const ROUNDS: u32 = 20;
        let squared = |matrix: Mat3A| {
            matrix.x_axis.length_squared() + matrix.y_axis.length_squared() + matrix.z_axis.length_squared()
        };
        let small_enough = f32::EPSILON * f32::EPSILON * squared(symmetric);

        let mut rest = self.turn.transpose() * symmetric * self.turn;
        for _ in 0..ROUNDS {
            let [xy, xz, yz] = [rest.y_axis.x, rest.z_axis.x, rest.z_axis.y];
            if 2.0 * (xy * xy + xz * xz + yz * yz) < small_enough {
                break;
            }
            // The largest number beside the diagonal becomes 0 by a turn around the axis that it does not belong to.
            let turn = if yz.abs() > xy.abs().max(xz.abs()) {
                let (sine, cosine) = turn_to_zero(rest.y_axis.y, rest.z_axis.z, yz);
                Mat3A::from_cols_array(&[1.0, 0.0, 0.0, 0.0, cosine, -sine, 0.0, sine, cosine])
            } else if xz.abs() > xy.abs() {
                let (sine, cosine) = turn_to_zero(rest.x_axis.x, rest.z_axis.z, xz);
                Mat3A::from_cols_array(&[cosine, 0.0, -sine, 0.0, 1.0, 0.0, sine, 0.0, cosine])
            } else {
                let (sine, cosine) = turn_to_zero(rest.x_axis.x, rest.y_axis.y, xy);
                Mat3A::from_cols_array(&[cosine, -sine, 0.0, sine, cosine, 0.0, 0.0, 0.0, 1.0])
            };
            rest = turn.transpose() * rest * turn;
            self.turn *= turn;
        }
        let Mat3A { x_axis, y_axis, z_axis } = self.turn;
        self.turn = Mat3A::from_cols(x_axis.normalize(), y_axis.normalize(), z_axis.normalize());
        Vec3A::new(rest.x_axis.x, rest.y_axis.y, rest.z_axis.z)
    }
}

/// The sine and cosine of the smaller angle that makes a number beside the diagonal of a symmetric matrix 0. `first` and
/// `second` are those on the diagonal in its row and column.
fn turn_to_zero(first: f32, second: f32, beside: f32) -> (f32, f32) {
    if beside == 0.0 {
        return (0.0, 1.0);
    }
    let ratio = (second - first) / (2.0 * beside);
    let root = (1.0 + ratio * ratio).sqrt();
    let tangent = if ratio >= 0.0 { 1.0 / (ratio + root) } else { 1.0 / (ratio - root) };
    let cosine = 1.0 / (1.0 + tangent * tangent).sqrt();
    (tangent * cosine, cosine)
}
