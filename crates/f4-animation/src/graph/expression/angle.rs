//! Sines and angles as graphs work them out.
//!
//! These are the approximations of the Cephes library, whose last digits differ from those of exact ones. Graphs add up what
//! they get here over many frames, and compare it.

use std::f32::consts::FRAC_PI_2;

use super::super::variables::whole;

/// A polynomial, by its factors from that of the highest power to that of the lowest.
fn polynomial<const N: usize>(factors: [f32; N], x: f32) -> f32 {
    factors.into_iter().reduce(|sum, factor| sum * x + factor).unwrap_or_default()
}

/// An angle as how many eighths of a circle it has, made even, and the rest, which is at most an eighth in either direction.
struct Split {
    eighths: i32,
    rest: f32,
}

impl Split {
    fn new(angle: f32) -> Self {
        const EIGHTHS_PER_RADIAN: f32 = 1.273_239_5;
        /// An eighth of a circle in three parts, so that taking away many of them loses no digits.
        const EIGHTH: [f32; 3] = [0.785_156_25, 2.418_756_5e-4, 3.774_895e-8];
        let size = angle.abs();
        let eighths = whole(size * EIGHTHS_PER_RADIAN).wrapping_add(1) & !1;
        let rest = EIGHTH.iter().fold(size, |rest, part| rest - eighths as f32 * part);
        Self { eighths, rest }
    }

    fn sine(&self) -> f32 {
        const FACTORS: [f32; 3] = [-1.951_529_6e-4, 8.332_161e-3, -0.166_666_55];
        let square = self.rest * self.rest;
        polynomial(FACTORS, square) * square * self.rest + self.rest
    }

    fn cosine(&self) -> f32 {
        const FACTORS: [f32; 3] = [2.443_315_7e-5, -1.388_731_6e-3, 0.041_666_646];
        let square = self.rest * self.rest;
        polynomial(FACTORS, square) * square * square - square * 0.5 + 1.0
    }
}

/// Keeps a sine from being more than 1. What is no number becomes 1 too.
fn at_most_one(sine: f32) -> f32 {
    if sine < 1.0 { sine } else { 1.0 }
}

fn negate_if(is_negative: bool, number: f32) -> f32 {
    if is_negative { -number } else { number }
}

/// The sine of an angle in radians. Angles that are far too large give nonsense, as in the original.
pub fn sine(angle: f32) -> f32 {
    let split = Split::new(angle);
    let size = if split.eighths & 2 == 0 { split.sine() } else { split.cosine() };
    negate_if(angle.is_sign_negative() != (split.eighths & 4 != 0), at_most_one(size))
}

/// The cosine of an angle in radians.
pub fn cosine(angle: f32) -> f32 {
    let split = Split::new(angle);
    let eighths = split.eighths.wrapping_sub(2);
    let size = if eighths & 2 == 0 { split.sine() } else { split.cosine() };
    negate_if(eighths & 4 == 0, at_most_one(size))
}

/// The angle in radians that has this sine. Sines beyond 1 count as 1.
pub fn arc_sine(sine: f32) -> f32 {
    const FACTORS: [f32; 5] = [0.042_163_2, 0.024_181_312, 0.045_470_025, 0.074_953_005, 0.166_667_52];
    /// Below this, the angle is as good as its sine.
    const TINY: f32 = 1e-4;
    let size = if sine.abs() > 1.0 { 1.0 } else { sine.abs() };
    let is_large = size > 0.5;
    let half = (1.0 - size) * 0.5;
    let (root, square) = if is_large { (half.sqrt(), half) } else { (size, size * size) };
    let near = polynomial(FACTORS, square) * square * root + root;
    let angle = if size < TINY {
        size
    } else if is_large {
        FRAC_PI_2 - (near + near)
    } else {
        near
    };
    negate_if(sine.is_sign_negative(), angle)
}

/// The angle in radians that has this cosine.
pub fn arc_cosine(cosine: f32) -> f32 {
    FRAC_PI_2 - arc_sine(cosine)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The factors are close to those of the exact series, so angles of everyday size differ in the last digits only.
    #[test]
    fn angles_are_nearly_exact() {
        const TOLERANCE: f32 = 3e-7;
        for step in -700..=700_i16 {
            let angle = f32::from(step) / 100.0;
            assert!((sine(angle) - angle.sin()).abs() < TOLERANCE, "{angle}");
            assert!((cosine(angle) - angle.cos()).abs() < TOLERANCE, "{angle}");
        }
        for step in -100..=100_i8 {
            let sine = f32::from(step) / 100.0;
            assert!((arc_sine(sine) - sine.asin()).abs() < TOLERANCE, "{sine}");
            assert!((arc_cosine(sine) - sine.acos()).abs() < 2.0 * TOLERANCE, "{sine}");
        }
    }

    #[test]
    fn sines_beyond_their_limits_count_as_the_limit() {
        assert_eq!([2.0, -2.0].map(arc_sine), [FRAC_PI_2, -FRAC_PI_2]);
        assert_eq!(arc_cosine(7.0), 0.0);
        assert_eq!(sine(f32::INFINITY), 1.0);
    }
}
