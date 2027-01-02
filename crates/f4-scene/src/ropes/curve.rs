//! Curves through the air, for ropes and for what flies.

use glam::Vec3;

/// A smooth curve between two points that others pull to their side, or a line through points.
#[derive(Clone, Debug, Default)]
pub struct Curve {
    /// Where it begins, what pulls it, and where it ends. Empty for a line through points.
    pulls: Vec<Vec3>,
    samples: Vec<Sample>,
}

/// A point of a curve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sample {
    /// Where it is.
    pub position: Vec3,
    /// How long the way there is from the beginning, over the samples between.
    pub distance: f32,
}

impl Curve {
    /// A Bézier curve. It goes from the first point to the last one, and the others pull it. `samples` says how finely
    /// its length is measured.
    pub fn new(pulls: Vec<Vec3>, samples: u16) -> Self {
        let mut curve = Self { pulls, samples: Vec::with_capacity(samples.into()) };
        if samples == 1 {
            // Only the straight way counts.
            if let [first, .., last] | [first @ last] = curve.pulls[..] {
                curve.samples.push(Sample { position: last, distance: last.distance(first) });
            }
            return curve;
        }
        for sample in 0..samples {
            curve.push(curve.at(f32::from(sample) / f32::from(samples - 1)));
        }
        curve
    }

    /// Adds a point to the end of a line.
    pub fn push(&mut self, position: Vec3) {
        let distance = self.samples.last().map_or(0.0, |last| position.distance(last.position) + last.distance);
        self.samples.push(Sample { position, distance });
    }

    /// The points by which its length is measured.
    pub fn samples(&self) -> &[Sample] {
        &self.samples
    }

    /// Its length, as measured by its samples.
    pub fn length(&self) -> f32 {
        self.samples.last().map_or(0.0, |last| last.distance)
    }

    /// The point at a part of a Bézier curve, from 0 to 1. Equal parts are not equally long.
    pub fn at(&self, part: f32) -> Vec3 {
        let last = self.pulls.len().saturating_sub(1);
        let pull = |(number, &point): (usize, &Vec3)| bernstein(last, number, part) * point;
        self.pulls.iter().enumerate().map(pull).sum()
    }

    /// The point after a way along it. It stays at the end if the way is longer.
    pub fn at_distance(&self, distance: f32) -> Vec3 {
        let distance = distance.max(0.0);
        let steps = self.samples.len().saturating_sub(1) as f32;
        let part = match self.samples.iter().position(|sample| distance < sample.distance) {
            Some(next @ 1..) => {
                let step = 1.0 / steps;
                let (before, after) = (self.samples[next - 1].distance, self.samples[next].distance);
                (distance - before) / (after - before) * step + (next - 1) as f32 * step
            }
            _ => 1.0,
        };
        let Some(&end) = self.pulls.last() else { return self.between_samples(part * steps) };
        // The sum for the whole curve would miss the last bit of its ends.
        match part {
            0.0 => self.pulls[0],
            1.0 => end,
            _ => self.at(part),
        }
    }

    /// The point on the straight way between two samples. A `place` of 2.5 is halfway between the third and the fourth.
    fn between_samples(&self, place: f32) -> Vec3 {
        let index = place as usize;
        match (self.samples.get(index), self.samples.get(index + 1)) {
            (Some(before), Some(after)) => {
                before.position + (place - index as f32) * (after.position - before.position)
            }
            _ => self.samples.last().map_or(Vec3::ZERO, |last| last.position),
        }
    }

    /// Where it leads after a way along it: from one sample to the next. There is nothing without two samples.
    pub fn direction_at(&self, distance: f32) -> Option<Vec3> {
        let distance = distance.min(self.length()).max(0.0);
        let [before, after] = self.samples.array_windows().find(|[_, after]| distance <= after.distance)?;
        Some(after.position - before.position)
    }
}

/// How much one of the points from 0 to `last` counts at a part of a Bézier curve.
fn bernstein(last: usize, number: usize, part: f32) -> f32 {
    let factorial = |number: usize| (1..=number).map(|factor| factor as f32).product::<f32>();
    let choices = factorial(last) / (factorial(last - number) * factorial(number));
    choices * part.powf(number as f32) * (1.0 - part).powf((last - number) as f32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_go_from_point_to_point() {
        let mut line = Curve::default();
        assert_eq!((line.length(), line.at_distance(3.0), line.direction_at(0.0)), (0.0, Vec3::ZERO, None));
        for point in [Vec3::ZERO, Vec3::X * 10.0, Vec3::new(10.0, 4.0, 0.0)] {
            line.push(point);
        }
        assert_eq!(line.length(), 14.0);
        let points = [-1.0, 0.0, 5.0, 10.0, 12.0, 14.0, 20.0].map(|distance| line.at_distance(distance).to_array());
        #[rustfmt::skip]
        let expected = [
            [0.0, 0.0, 0.0], [0.0, 0.0, 0.0], [5.0, 0.0, 0.0], [10.0, 0.0, 0.0],
            [10.0, 2.0, 0.0], [10.0, 4.0, 0.0], [10.0, 4.0, 0.0],
        ];
        assert_eq!(points, expected);
        assert_eq!(line.direction_at(10.0), Some(Vec3::X * 10.0));
        assert_eq!(line.direction_at(99.0), Some(Vec3::Y * 4.0));
    }

    #[test]
    fn points_pull_a_curve() {
        let curve = Curve::new(vec![Vec3::ZERO, Vec3::new(2.0, 4.0, 0.0), Vec3::X * 4.0], 48);
        // Halfway, the one in the middle counts twice as much as each end.
        assert_eq!(curve.at(0.5), Vec3::new(2.0, 2.0, 0.0));
        assert_eq!([curve.at_distance(0.0), curve.at_distance(99.0)], [Vec3::ZERO, Vec3::X * 4.0]);
        assert_eq!(curve.samples().len(), 48);
        // The parabola is as long as an integral says: 2 * sqrt(5) + asinh(2).
        assert!((curve.length() - 5.9158).abs() < 0.01, "{}", curve.length());
        assert_eq!(Curve::new(vec![Vec3::ZERO, Vec3::X], 1).length(), 1.0);
    }
}
