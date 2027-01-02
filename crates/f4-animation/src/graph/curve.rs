//! How one thing turns into another over time.

use super::variables::limit;

/// The way from nothing to everything.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Curve {
    /// Slow at both ends.
    Smooth,
    Linear,
    /// Begins at full speed, and ends slowly.
    LinearToSmooth,
    /// Begins slowly, and ends at full speed.
    SmoothToLinear,
}

impl Curve {
    /// The curve that a file means by a number.
    pub fn from_number(number: i64) -> Self {
        match number {
            0 => Self::Smooth,
            2 => Self::LinearToSmooth,
            3 => Self::SmoothToLinear,
            _ => Self::Linear,
        }
    }

    /// How much there is after a part of the time, both from 0 to 1.
    pub fn at(self, time: f32) -> f32 {
        let square = time * time;
        let cube = square * time;
        let part = match self {
            Self::Smooth => 3.0 * square - 2.0 * cube,
            Self::Linear => time,
            Self::LinearToSmooth => -cube + square + time,
            Self::SmoothToLinear => -cube + 2.0 * square,
        };
        limit(part, 0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curves_lead_from_nothing_to_everything() {
        for curve in [0, 1, 2, 3].map(Curve::from_number) {
            assert_eq!([curve.at(0.0), curve.at(1.0)], [0.0, 1.0], "{curve:?}");
        }
        assert_eq!(Curve::Smooth.at(0.25), 0.15625);
        assert_eq!(Curve::Linear.at(0.25), 0.25);
        assert_eq!(Curve::LinearToSmooth.at(0.5), 0.625);
        assert_eq!(Curve::SmoothToLinear.at(0.5), 0.375);
    }
}
