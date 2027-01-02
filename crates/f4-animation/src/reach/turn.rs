//! Rotations that bring one direction to another.

use glam::{Quat, Vec3};

/// The shortest rotation from one direction to the other. Both have a length of 1, or are zero if there is no direction
/// and nothing to turn.
pub fn shortest(from: Vec3, to: Vec3) -> Quat {
    const SAME: f32 = 1.0 - 1e-5;
    const NEARLY_OPPOSITE: f32 = -(1.0 - 1e-3);

    let cosine = from.dot(to);
    if cosine > SAME || from == Vec3::ZERO || to == Vec3::ZERO {
        return Quat::IDENTITY;
    }
    if cosine < -SAME {
        return half_turn(from);
    }
    let axis = from.cross(to);
    let half_cosine_squared = 0.5 + 0.5 * cosine;
    let half_cosine = half_cosine_squared.sqrt();
    let scale = if cosine < NEARLY_OPPOSITE {
        // Little is left of the axis, so its own length is more exact than what follows from the angle.
        (half_cosine_squared - cosine).sqrt() / axis.length()
    } else {
        0.5 / half_cosine
    };
    Quat::from_vec4((axis * scale).extend(half_cosine))
}

/// A part of the way from one direction to the other: nothing for 0, and all of it for 1. Both have a length of 1.
///
/// The part is not one of the angle: half of it turns a little more than half as far.
pub fn part(from: Vec3, to: Vec3, part: f32) -> Quat {
    const SAME: f32 = 1.0 - 1e-6;

    let cosine = from.dot(to);
    let half_cosine_squared = (cosine * part + (1.0 - part) + 1.0) * 0.5;
    if cosine < -SAME || half_cosine_squared <= 0.0 {
        return half_turn(from);
    }
    if cosine > SAME {
        return Quat::IDENTITY;
    }
    let half_cosine = half_cosine_squared.sqrt();
    let axis = from.cross(to) * (0.5 * part / half_cosine);
    Quat::from_vec4(axis.extend(half_cosine)).normalize()
}

/// Half a turn about an axis that is at a right angle to `direction`.
fn half_turn(direction: Vec3) -> Quat {
    let Vec3 { x, y, z } = direction;
    let axis = if y * y < z * z { Vec3::new(-z, 0.0, x) } else { Vec3::new(-y, x, 0.0) };
    Quat::from_vec4(axis.normalize_or_zero().extend(0.0))
}

#[cfg(test)]
mod tests {
    use std::f32::consts::FRAC_PI_2;

    use glam::{Quat, Vec3};

    use super::{part, shortest};

    #[test]
    fn a_quarter_turn_is_about_the_axis_between() {
        let quarter = Quat::from_rotation_z(FRAC_PI_2);
        assert!(shortest(Vec3::X, Vec3::Y).abs_diff_eq(quarter, 1e-6));
        assert!(part(Vec3::X, Vec3::Y, 1.0).abs_diff_eq(quarter, 1e-6));
    }

    #[test]
    fn every_direction_gets_there() {
        let directions = [Vec3::X, Vec3::Z, Vec3::new(-0.6, 0.0, 0.8), Vec3::new(-0.999_9, 0.014_141_8, 0.0)];
        for from in directions.map(Vec3::normalize) {
            for to in directions.into_iter().flat_map(|to| [to, -to]).map(Vec3::normalize) {
                for rotation in [shortest(from, to), part(from, to, 1.0)] {
                    assert!((rotation * from).abs_diff_eq(to, 5e-3), "{from} to {to}: {}", rotation * from);
                    assert!((rotation.length() - 1.0).abs() < 1e-3, "{rotation}");
                }
            }
        }
    }

    #[test]
    fn no_part_of_the_way_is_no_turn() {
        assert_eq!(part(Vec3::X, Vec3::Y, 0.0), Quat::IDENTITY);
        // The axis of a half turn is not known, so all of it is taken.
        assert_eq!((part(Vec3::X, -Vec3::X, 0.0) * Vec3::X).round(), -Vec3::X);
    }
}
